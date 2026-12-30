//! What is open right now, asked of the coding tools themselves.
//!
//! A session that waits for an approval writes nothing to its record while
//! it waits, so the record cannot say it is waiting. The tools can:
//!
//! - Claude Code keeps one small state file per open process. It says
//!   whether the session works, finished, or is stopped for the person.
//!   The file is left behind when a process dies, so the process is checked
//!   too, together with the time it started.
//! - A local Codex server answers which threads are open and whether one
//!   waits for an approval or an answer. Only read-only requests are sent.
//! - Where a tool offers neither, the last rows of the session's record say
//!   who has the turn. That is marked as read from the record.
//!
//! Whether the person has been back since a turn ended is asked of the
//! terminal the session runs in: the time it last took input.
//!
//! Reading stays inside what the person allowed: nothing while collection is
//! paused, only the tools that are switched on, and the record fallback only
//! in chosen folders. Of a session in a folder that was not chosen only its
//! state is kept, to count it; the board shows no name for it.
use crate::motion::{self, Turn};
use buddy::{
    history::{self, Tool},
    now::{self, Seat, Source, Status, Visit},
};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc, Mutex,
    },
    time::{Duration, UNIX_EPOCH},
};

/// How often the tools are asked.
pub const LOOK: Duration = Duration::from_millis(2000);
/// Processes are checked again this often, in seconds.
const PROCESSES: i64 = 6;
/// Background sessions are listed again this often.
const JOBS: i64 = 10;
/// The local Codex server is asked this often.
const CODEX: i64 = 4;
/// Hot session files are listed again this often.
const LIST: i64 = 20;
/// A state file larger than this is not one.
const STATE_MAX: u64 = 64 * 1024;
/// Input the terminal took this soon after a turn ended is the tool's own.
const SLACK: i64 = 2;

/// One running process, as the system reports it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Proc {
    /// It started when the tool says its session's process started.
    pub same: bool,
    /// The terminal it runs in.
    pub tty: Option<PathBuf>,
}

/// What the watcher asks of the system. Tests answer from invented data.
pub trait Probe {
    /// The processes among `wanted` that run, each with the start time the
    /// tool wrote down for it.
    fn processes(&self, wanted: &[(u32, String)]) -> BTreeMap<u32, Proc>;
    /// When the terminal last took input, in epoch seconds.
    fn touched(&self, tty: &Path) -> Option<i64>;
    /// The answer of the Codex server under `home` to a request for its
    /// threads.
    fn codex(&self, home: &Path) -> Option<Value>;
}

struct State {
    size: u64,
    /// In nanoseconds: a state can change twice within one second and keep
    /// its length.
    modified: u128,
    seat: Option<Seat>,
}

/// Keeps what it read, so a look costs a few file stats.
#[derive(Default)]
pub struct Watcher {
    states: BTreeMap<PathBuf, State>,
    procs: BTreeMap<u32, Proc>,
    asked: i64,
    jobs: Vec<Seat>,
    jobs_at: i64,
    codex: Vec<Seat>,
    codex_at: i64,
    /// When a state that carries no time was first seen.
    first: BTreeMap<(String, Status), i64>,
    tail: motion::Watch,
    hot: Vec<history::Entry>,
    hot_at: i64,
    scripted: BTreeMap<PathBuf, bool>,
    roots: BTreeMap<String, String>,
    before: BTreeMap<String, Status>,
}

fn stat(path: &Path) -> Option<(u64, u128)> {
    let meta = fs::metadata(path).ok()?;
    let modified = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    Some((meta.len(), modified.as_nanos()))
}
fn small(path: &Path, size: u64) -> Option<String> {
    if size > STATE_MAX {
        return None;
    }
    fs::read_to_string(path).ok()
}
fn stem(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    name.split('.').next().unwrap_or_default().to_owned()
}

/// Whether a script started the session: the first rows of a record name
/// what opened it.
fn by_script(path: &Path, tool: Tool) -> bool {
    let mut head = Vec::new();
    let Ok(file) = fs::File::open(path) else {
        return false;
    };
    if file.take(16 * 1024).read_to_end(&mut head).is_err() {
        return false;
    }
    let text = String::from_utf8_lossy(&head);
    match tool {
        Tool::Claude => text.contains("\"entrypoint\":\"sdk-cli\""),
        // The first row of a Codex record carries the whole instructions and
        // runs past what is read here, so it is searched, not parsed. Inside
        // those instructions a quote is escaped and cannot match.
        Tool::Codex => [
            "\"originator\":\"codex_exec\"",
            "\"thread_source\":\"subagent\"",
            "\"source\":{",
        ]
        .iter()
        .any(|mark| text.contains(mark)),
    }
}

impl Watcher {
    fn states(&mut self, roots: &history::Roots) {
        let mut next = BTreeMap::new();
        for root in &roots.claude {
            let Ok(entries) = fs::read_dir(root.join("sessions")) else {
                continue;
            };
            for path in entries.flatten().map(|e| e.path()) {
                if path.extension().is_none_or(|e| e != "json") {
                    continue;
                }
                let Some((size, modified)) = stat(&path) else {
                    continue;
                };
                let state = match self.states.remove(&path) {
                    Some(s) if s.size == size && s.modified == modified => s,
                    _ => State {
                        size,
                        modified,
                        seat: small(&path, size).and_then(|t| now::claude_state(&t)),
                    },
                };
                next.insert(path, state);
            }
        }
        self.states = next
    }

    /// Background sessions stopped for the person. These files are left
    /// behind for weeks when a run ends badly, so one that has not changed
    /// for a day is not believed.
    fn jobs(roots: &history::Roots, now: i64) -> Vec<Seat> {
        let mut out = Vec::new();
        for root in &roots.claude {
            let Ok(entries) = fs::read_dir(root.join("jobs")) else {
                continue;
            };
            for path in entries.flatten().map(|e| e.path().join("state.json")) {
                let Some((size, modified)) = stat(&path) else {
                    continue;
                };
                let changed = (modified / 1_000_000_000) as i64;
                if now - changed < now::FORGET {
                    out.extend(small(&path, size).and_then(|t| now::claude_job(&t, changed)))
                }
            }
        }
        out
    }

    fn root_of(&mut self, cwd: &str, home: &Path) -> String {
        if cwd.is_empty() {
            return String::new();
        }
        if let Some(root) = self.roots.get(cwd) {
            return root.clone();
        }
        // A second checkout counts under its main repository, as in a scan.
        let root = history::repository(Path::new(cwd), home)
            .map(|r| history::main_repository(&r).to_string_lossy().into_owned())
            .unwrap_or_default();
        if self.roots.len() > 500 {
            self.roots.clear()
        }
        self.roots.insert(cwd.to_owned(), root.clone());
        root
    }

    /// Asks again. Returns the open sessions and how many turns ended since
    /// the last look.
    pub fn look(
        &mut self,
        s: &motion::Settings,
        now: i64,
        probe: &dyn Probe,
    ) -> (Vec<Seat>, usize) {
        if s.paused {
            *self = Watcher::default();
            return (Vec::new(), 0);
        }
        let mut seats: Vec<Seat> = Vec::new();
        if s.sources[0] {
            self.states(&s.roots);
            let mut open: Vec<Seat> = self
                .states
                .values()
                .filter_map(|f| f.seat.clone())
                .collect();
            let wanted: Vec<(u32, String)> = open
                .iter()
                .filter_map(|s| Some((s.pid?, s.proc_start.clone())))
                .collect();
            let pids: BTreeSet<u32> = wanted.iter().map(|w| w.0).collect();
            let known =
                pids.len() == self.procs.len() && pids.iter().all(|p| self.procs.contains_key(p));
            if !known || now - self.asked >= PROCESSES {
                let mut procs = probe.processes(&wanted);
                // A process that is gone is remembered as gone.
                for pid in &pids {
                    procs.entry(*pid).or_default();
                }
                self.procs = procs;
                self.asked = now
            }
            open.retain(|s| {
                s.pid
                    .and_then(|p| self.procs.get(&p))
                    .is_some_and(|p| p.same)
            });
            for seat in &mut open {
                let tty = seat
                    .pid
                    .and_then(|p| self.procs.get(&p))
                    .and_then(|p| p.tty.as_deref());
                seat.visit = match tty.and_then(|t| probe.touched(t)) {
                    Some(at) if at > seat.since + SLACK => Visit::Yes,
                    Some(_) => Visit::No,
                    None => Visit::Unknown,
                }
            }
            if now - self.jobs_at >= JOBS {
                self.jobs = Self::jobs(&s.roots, now);
                self.jobs_at = now
            }
            for job in &self.jobs {
                if !open.iter().any(|s| s.session == job.session) {
                    open.push(job.clone())
                }
            }
            seats.extend(open)
        }
        if s.sources[1] {
            if now - self.codex_at >= CODEX {
                self.codex = s
                    .roots
                    .codex
                    .iter()
                    .filter_map(|home| probe.codex(home))
                    .flat_map(|answer| now::codex_threads(&answer))
                    .collect();
                self.codex_at = now
            }
            seats.extend(self.codex.iter().cloned())
        }
        // A state that came without a time counts from when it was first seen.
        let mut first = BTreeMap::new();
        for seat in &mut seats {
            if seat.since == 0 && seat.status != Status::Done {
                let key = (seat.session.clone(), seat.status);
                let at = self.first.get(&key).copied().unwrap_or(now);
                seat.since = at;
                first.insert(key, at);
            }
        }
        self.first = first;

        // Sessions no tool reported: the last rows of their records.
        if now - self.hot_at >= LIST {
            self.hot = history::index(&s.roots, now - motion::HOT_FOR)
                .into_iter()
                .filter(|e| {
                    let slot = usize::from(e.file.tool == Tool::Codex);
                    s.sources[slot]
                        && !e.file.packed()
                        && s.folders.contains(&*e.root.to_string_lossy())
                })
                .collect();
            self.hot_at = now
        }
        let files: Vec<(PathBuf, Tool)> = self
            .hot
            .iter()
            .map(|e| (e.file.path.clone(), e.file.tool))
            .collect();
        for (path, tool, turn, modified) in self.tail.turns(&files, motion::stat, motion::read) {
            let id = stem(&path);
            let reported = seats
                .iter()
                .any(|s| s.tool == tool && !s.session.is_empty() && id.contains(&s.session));
            let status = match turn {
                Turn::Working if now - modified < motion::WORKING_FOR => Status::Working,
                Turn::Ended if now - modified < motion::WAITING_FOR => Status::Done,
                _ => continue,
            };
            if reported {
                continue;
            }
            // Claude Code that keeps state files names its open sessions
            // itself. A finished record it does not name is a closed window
            // or an earlier file of a session that went on in a new one.
            if tool == Tool::Claude
                && status == Status::Done
                && s.roots
                    .claude
                    .iter()
                    .any(|r| path.starts_with(r) && r.join("sessions").is_dir())
            {
                continue;
            }
            let auto = *self
                .scripted
                .entry(path.clone())
                .or_insert_with(|| by_script(&path, tool));
            let root = self
                .hot
                .iter()
                .find(|e| e.file.path == path)
                .map(|e| e.root.to_string_lossy().into_owned())
                .unwrap_or_default();
            // A Codex record is named after its start time and its thread.
            let session = match tool {
                Tool::Codex if id.len() > 36 && id.is_char_boundary(id.len() - 36) => {
                    id[id.len() - 36..].to_owned()
                }
                _ => id,
            };
            seats.push(Seat {
                tool,
                session,
                pid: None,
                proc_start: String::new(),
                cwd: root.clone(),
                root,
                name: String::new(),
                status,
                since: modified,
                opened: 0,
                auto,
                source: Source::Record,
                visit: Visit::Unknown,
            })
        }
        self.scripted.retain(|p, _| files.iter().any(|f| &f.0 == p));

        let home = s.roots.home.clone();
        for seat in &mut seats {
            if seat.root.is_empty() {
                seat.root = self.root_of(&seat.cwd, &home)
            }
        }
        let mut ended = 0;
        let mut before = BTreeMap::new();
        for seat in &seats {
            let key = format!("{:?}:{}", seat.tool, seat.session);
            if seat.status == Status::Done && self.before.get(&key) == Some(&Status::Working) {
                ended += 1
            }
            before.insert(key, seat.status);
        }
        self.before = before;
        (seats, ended)
    }
}

/// Asks the system itself.
pub struct System;

#[cfg(unix)]
fn ps(pids: &str, utc: bool) -> BTreeMap<u32, (String, String)> {
    let mut out = BTreeMap::new();
    for program in ["/bin/ps", "/usr/bin/ps"] {
        if !Path::new(program).exists() {
            continue;
        }
        let mut command = std::process::Command::new(program);
        command
            .args(["-o", "pid=,lstart=,tty=", "-p", pids])
            .env("LC_ALL", "C")
            .stdin(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        if utc {
            command.env("TZ", "UTC");
        }
        let Ok(result) = command.output() else {
            continue;
        };
        for line in String::from_utf8_lossy(&result.stdout).lines() {
            // "4242 Sat Dec  5 10:11:12 2026 ttys003"
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() < 6 {
                continue;
            }
            if let Ok(pid) = parts[0].parse() {
                let tty = parts.get(6).copied().unwrap_or_default();
                out.insert(pid, (parts[1..6].join(" "), tty.to_owned()));
            }
        }
        break;
    }
    out
}

/// "Sat Dec 5 10:11:12 2026": the form `ps` prints a start time in.
#[cfg(any(unix, test))]
fn start_time(text: &str) -> bool {
    let parts: Vec<&str> = text.split(' ').collect();
    parts.len() == 5
        && ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"].contains(&parts[0])
        && parts[3].split(':').count() == 3
}

impl Probe for System {
    #[cfg(unix)]
    fn processes(&self, wanted: &[(u32, String)]) -> BTreeMap<u32, Proc> {
        if wanted.is_empty() {
            return BTreeMap::new();
        }
        let list = wanted
            .iter()
            .map(|w| w.0.to_string())
            .collect::<Vec<_>>()
            .join(",");
        let running = ps(&list, true);
        // The tool writes the time down in universal time. Should a version
        // use local time instead, that is accepted too.
        let off = |pid: &u32, start: &String| {
            start_time(start) && running.get(pid).is_some_and(|r| &r.0 != start)
        };
        let local = if wanted.iter().any(|(pid, start)| off(pid, start)) {
            ps(&list, false)
        } else {
            BTreeMap::new()
        };
        wanted
            .iter()
            .filter_map(|(pid, start)| {
                let (began, tty) = running.get(pid)?;
                let same = !start_time(start)
                    || began == start
                    || local.get(pid).is_some_and(|l| &l.0 == start);
                let tty =
                    (!tty.is_empty() && !tty.contains('?')).then(|| Path::new("/dev").join(tty));
                Some((*pid, Proc { same, tty }))
            })
            .collect()
    }

    /// Windows names no start time in a form that can be compared and has no
    /// terminal to ask, so only whether the process runs is known.
    #[cfg(windows)]
    fn processes(&self, wanted: &[(u32, String)]) -> BTreeMap<u32, Proc> {
        use std::os::windows::process::CommandExt;
        if wanted.is_empty() {
            return BTreeMap::new();
        }
        const NO_WINDOW: u32 = 0x0800_0000;
        let Ok(result) = std::process::Command::new("tasklist")
            .args(["/FO", "CSV", "/NH"])
            .creation_flags(NO_WINDOW)
            .stdin(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .output()
        else {
            return BTreeMap::new();
        };
        let running: BTreeSet<u32> = String::from_utf8_lossy(&result.stdout)
            .lines()
            .filter_map(|l| l.split("\",\"").nth(1)?.trim_matches('"').parse().ok())
            .collect();
        wanted
            .iter()
            .filter(|w| running.contains(&w.0))
            .map(|w| {
                (
                    w.0,
                    Proc {
                        same: true,
                        tty: None,
                    },
                )
            })
            .collect()
    }

    fn touched(&self, tty: &Path) -> Option<i64> {
        let at = fs::metadata(tty).ok()?.accessed().ok()?;
        Some(at.duration_since(UNIX_EPOCH).ok()?.as_secs() as i64)
    }

    #[cfg(unix)]
    fn codex(&self, home: &Path) -> Option<Value> {
        socket::threads(
            &home
                .join("app-server-control")
                .join("app-server-control.sock"),
        )
    }
    #[cfg(not(unix))]
    fn codex(&self, _home: &Path) -> Option<Value> {
        None
    }
}

/// A few read-only questions to the Codex server on this computer, over its
/// own local socket. Nothing is started, resumed or changed.
#[cfg(unix)]
mod socket {
    use base64::Engine;
    use serde_json::{json, Value};
    use sha2::{Digest, Sha256};
    use std::{
        io::{Read, Write},
        os::unix::net::UnixStream,
        path::Path,
        sync::atomic::{AtomicU64, Ordering},
        time::{Duration, Instant, SystemTime, UNIX_EPOCH},
    };

    /// The whole exchange may take this long.
    const LIMIT: Duration = Duration::from_millis(2500);
    const STEP: Duration = Duration::from_millis(800);
    const MAX: usize = 8 * 1024 * 1024;
    static COUNT: AtomicU64 = AtomicU64::new(0);

    /// Bytes that differ from call to call. The socket is local and the
    /// protocol only asks that they vary.
    fn nonce() -> [u8; 32] {
        let mut h = Sha256::new();
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        h.update(now.to_be_bytes());
        h.update(std::process::id().to_be_bytes());
        h.update(COUNT.fetch_add(1, Ordering::Relaxed).to_be_bytes());
        h.finalize().into()
    }

    struct Line {
        stream: UnixStream,
        buf: Vec<u8>,
        until: Instant,
    }
    impl Line {
        fn need(&mut self, n: usize) -> Option<()> {
            let mut chunk = [0u8; 16 * 1024];
            while self.buf.len() < n {
                if Instant::now() > self.until || n > MAX {
                    return None;
                }
                match self.stream.read(&mut chunk) {
                    Ok(0) | Err(_) => return None,
                    Ok(got) => self.buf.extend_from_slice(&chunk[..got]),
                }
            }
            Some(())
        }
        fn frame(&mut self, code: u8, data: &[u8]) -> Option<()> {
            let mask = &nonce()[..4];
            let mut out = vec![0x80 | code];
            match data.len() {
                n if n < 126 => out.push(0x80 | n as u8),
                n if n < 65_536 => {
                    out.push(0x80 | 126);
                    out.extend((n as u16).to_be_bytes())
                }
                n => {
                    out.push(0x80 | 127);
                    out.extend((n as u64).to_be_bytes())
                }
            }
            out.extend_from_slice(mask);
            out.extend(data.iter().enumerate().map(|(i, b)| b ^ mask[i % 4]));
            self.stream.write_all(&out).ok()
        }
        fn send(&mut self, message: &Value) -> Option<()> {
            self.frame(1, message.to_string().as_bytes())
        }
        /// The next whole message.
        fn next(&mut self) -> Option<Value> {
            let mut message = Vec::new();
            loop {
                self.need(2)?;
                let (first, second) = (self.buf[0], self.buf[1]);
                let masked = second & 0x80 != 0;
                let (mut len, mut at) = ((second & 0x7f) as usize, 2);
                if len == 126 {
                    self.need(4)?;
                    len = u16::from_be_bytes([self.buf[2], self.buf[3]]) as usize;
                    at = 4
                } else if len == 127 {
                    self.need(10)?;
                    len = u64::from_be_bytes(self.buf[2..10].try_into().ok()?) as usize;
                    at = 10
                }
                if len > MAX || message.len() + len > MAX {
                    return None;
                }
                let key_at = at;
                if masked {
                    at += 4
                }
                self.need(at + len)?;
                let mut data = self.buf[at..at + len].to_vec();
                if masked {
                    let key = self.buf[key_at..key_at + 4].to_vec();
                    for (i, b) in data.iter_mut().enumerate() {
                        *b ^= key[i % 4]
                    }
                }
                self.buf.drain(..at + len);
                match first & 0x0f {
                    0 | 1 => {
                        message.extend(data);
                        if first & 0x80 != 0 {
                            return serde_json::from_slice(&message).ok();
                        }
                    }
                    // A ping is answered. A close ends the talk.
                    9 => self.frame(10, &data)?,
                    8 => return None,
                    _ => (),
                }
            }
        }
        /// The answer to the request numbered `id`.
        fn answer(&mut self, id: u64) -> Option<Value> {
            loop {
                let message = self.next()?;
                if message["id"].as_u64() == Some(id) && message.get("method").is_none() {
                    return message.get("result").cloned();
                }
            }
        }
    }

    pub fn threads(path: &Path) -> Option<Value> {
        if !path.exists() {
            return None;
        }
        let stream = UnixStream::connect(path).ok()?;
        stream.set_read_timeout(Some(STEP)).ok()?;
        stream.set_write_timeout(Some(STEP)).ok()?;
        let mut line = Line {
            stream,
            buf: Vec::new(),
            until: Instant::now() + LIMIT,
        };
        let key = base64::engine::general_purpose::STANDARD.encode(&nonce()[..16]);
        let hello = format!(
            "GET / HTTP/1.1\r\nHost: localhost\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
             Sec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n"
        );
        line.stream.write_all(hello.as_bytes()).ok()?;
        let end = loop {
            if let Some(at) = line.buf.windows(4).position(|w| w == b"\r\n\r\n") {
                break at + 4;
            }
            if line.buf.len() > 16 * 1024 {
                return None;
            }
            let have = line.buf.len();
            line.need(have + 1)?
        };
        if !line.buf.starts_with(b"HTTP/1.1 101") {
            return None;
        }
        line.buf.drain(..end);
        line.send(&json!({"id": 1, "method": "initialize", "params": {
            "clientInfo": {"name": "vibemon", "title": "Vibemon", "version": env!("CARGO_PKG_VERSION")},
            "capabilities": {}}}))?;
        line.answer(1)?;
        line.send(&json!({"method": "initialized"}))?;
        line.send(&json!({"id": 2, "method": "thread/list", "params": {"limit": 50, "useStateDbOnly": true}}))?;
        line.answer(2)
    }
}

/// The open sessions, placed in the folders the person chose. Empty while
/// collection is paused or setup is not finished.
pub fn board(store: &buddy::Store, seats: &[Seat], home: &str, now: i64) -> now::Board {
    if store.paused || store.setup != buddy::state::DONE {
        return now::Board::default();
    }
    let places: Vec<now::Place> = store
        .folders
        .iter()
        .filter(|f| f.on)
        .map(|f| now::Place {
            id: f.id,
            path: &f.path,
            name: &f.name,
        })
        .collect();
    // A session started above a project counts where the scan placed it,
    // and one the tool gave no title takes the title the scan read.
    let inside = |s: &Seat| {
        places.iter().any(|p| {
            Path::new(&s.cwd).starts_with(p.path)
                || (!s.root.is_empty() && Path::new(&s.root).starts_with(p.path))
        })
    };
    let mut seats = seats.to_vec();
    if seats.iter().any(|s| s.name.is_empty() || !inside(s)) {
        let read: BTreeMap<&str, &buddy::state::Kept> = store
            .kept
            .values()
            .filter_map(|k| Some((k.session.as_ref()?.id.as_str(), k)))
            .collect();
        for seat in &mut seats {
            let Some(kept) =
                read.get(buddy::history::session_key(seat.tool, &seat.session).as_str())
            else {
                continue;
            };
            if !inside(seat) {
                seat.root = kept.root.clone()
            }
            if seat.name.is_empty() {
                seat.name = kept
                    .session
                    .as_ref()
                    .map(|s| s.title.clone())
                    .unwrap_or_default()
            }
        }
    }
    now::board(&seats, &places, home, now, store.scripted)
}

/// Resolve against a fresh board so a closed session or a disabled
/// project never yields a command from a stale screen.
pub fn resume_command(
    store: &buddy::Store,
    seats: &[Seat],
    home: &str,
    now: i64,
    id: &str,
) -> Option<String> {
    let current = board(store, seats, home, now);
    let row = current.rows.iter().find(|r| r.can_resume && r.id == id)?;
    seats
        .iter()
        .find(|s| {
            s.tool == row.tool && buddy::history::session_key(s.tool, &s.session) == row.session
        })
        .and_then(buddy::now::resume_text)
}

/// The open sessions, shared between the thread that asks and the screens.
#[derive(Clone, Default)]
pub struct Shared {
    seats: Arc<Mutex<Vec<Seat>>>,
    ended: Arc<AtomicUsize>,
    kicked: Arc<AtomicBool>,
}
impl Shared {
    pub fn seats(&self) -> Vec<Seat> {
        self.seats.lock().map(|s| s.clone()).unwrap_or_default()
    }
    /// Replaces the seats. Says whether anything changed.
    pub fn put(&self, seats: Vec<Seat>) -> bool {
        let Ok(mut held) = self.seats.lock() else {
            return false;
        };
        let changed = *held != seats;
        *held = seats;
        changed
    }
    /// Turns that ended since this was last asked.
    pub fn take_ended(&self) -> usize {
        self.ended.swap(0, Ordering::AcqRel)
    }
    /// Look again at once: a setting changed.
    pub fn kick(&self) {
        self.kicked.store(true, Ordering::Release)
    }
}

/// Starts asking on its own thread. `settings` returns `None` once the app
/// may read nothing; `tick` runs after every look and is told whether
/// anything changed; `done` ends the thread.
pub fn spawn(
    shared: Shared,
    settings: impl Fn() -> Option<motion::Settings> + Send + 'static,
    tick: impl Fn(bool) + Send + 'static,
    done: impl Fn() -> bool + Send + 'static,
) {
    std::thread::spawn(move || {
        let mut watcher = Watcher::default();
        while !done() {
            let now = std::time::SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            let (seats, ended) = match settings() {
                Some(s) => watcher.look(&s, now, &System),
                None => (Vec::new(), 0),
            };
            if ended > 0 {
                shared.ended.fetch_add(ended, Ordering::AcqRel);
            }
            tick(shared.put(seats));
            // A change of settings is picked up within a quarter of a second.
            for _ in 0..8 {
                if shared.kicked.swap(false, Ordering::AcqRel) {
                    break;
                }
                std::thread::sleep(LOOK / 8)
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use buddy::history::Roots;
    use serde_json::json;
    use std::cell::RefCell;

    const NOW: i64 = 1_800_010_000;

    #[derive(Default)]
    struct Fake {
        running: BTreeMap<u32, Proc>,
        input: BTreeMap<PathBuf, i64>,
        threads: Option<Value>,
        asked: RefCell<usize>,
    }
    impl Probe for Fake {
        fn processes(&self, wanted: &[(u32, String)]) -> BTreeMap<u32, Proc> {
            *self.asked.borrow_mut() += 1;
            wanted
                .iter()
                .filter_map(|w| Some((w.0, self.running.get(&w.0)?.clone())))
                .collect()
        }
        fn touched(&self, tty: &Path) -> Option<i64> {
            self.input.get(tty).copied()
        }
        fn codex(&self, _home: &Path) -> Option<Value> {
            self.threads.clone()
        }
    }

    fn state(home: &Path, pid: u32, session: &str, status: Value, since: i64) {
        let mut v = json!({"pid": pid, "sessionId": session, "cwd": home.join("work/app").to_string_lossy(),
            "name": format!("{session} title"), "statusUpdatedAt": since * 1000, "startedAt": (NOW - 50_000) * 1000,
            "procStart": "Sat Dec  5 10:11:12 2026", "entrypoint": "cli"});
        v.as_object_mut()
            .unwrap()
            .extend(status.as_object().unwrap().clone());
        let dir = home.join(".claude/sessions");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(format!("{pid}.json")), v.to_string()).unwrap();
    }
    fn settings(home: &Path) -> motion::Settings {
        fs::create_dir_all(home.join(".claude/projects")).unwrap();
        fs::create_dir_all(home.join(".codex/sessions")).unwrap();
        fs::create_dir_all(home.join("work/app/.git")).unwrap();
        motion::Settings {
            paused: false,
            roots: Roots::discover(home, |_| None),
            folders: [home.join("work/app").to_string_lossy().into_owned()].into(),
            sources: [true, true],
            drafts: 0,
        }
    }
    fn proc(tty: &str) -> Proc {
        Proc {
            same: true,
            tty: Some(PathBuf::from(tty)),
        }
    }

    #[test]
    fn asks_the_tools_and_checks_the_processes() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("Users/example");
        let s = settings(&home);
        state(&home, 11, "works", json!({"status": "busy"}), NOW - 30);
        state(
            &home,
            12,
            "asks",
            json!({"status": "waiting", "waitingFor": "permission prompt"}),
            NOW - 200,
        );
        state(&home, 13, "unseen", json!({"status": "idle"}), NOW - 900);
        state(&home, 14, "seen", json!({"status": "idle"}), NOW - 900);
        // Left behind by a process that is gone, and by one whose number
        // another program now has.
        state(&home, 15, "gone", json!({"status": "busy"}), NOW - 5);
        state(
            &home,
            16,
            "reused",
            json!({"status": "waiting", "waitingFor": "input needed"}),
            NOW - 5,
        );
        fs::write(home.join(".claude/sessions/notes.txt"), "not a state file").unwrap();
        // A background session stopped for the person, one that only says
        // it runs, and one left behind weeks ago.
        for (name, state, ago) in [
            ("a", "blocked", 100),
            ("b", "running", 100),
            ("c", "blocked", 20 * 86_400),
        ] {
            let job = home.join(".claude/jobs").join(name);
            fs::create_dir_all(&job).unwrap();
            let path = job.join("state.json");
            fs::write(
                &path,
                json!({"state": state, "sessionId": format!("job-{name}"), "cwd": home.join("work/app").to_string_lossy()}).to_string(),
            )
            .unwrap();
            let changed = UNIX_EPOCH + Duration::from_secs((NOW - ago) as u64);
            fs::File::options()
                .write(true)
                .open(&path)
                .unwrap()
                .set_modified(changed)
                .unwrap();
        }
        let mut fake = Fake::default();
        for (pid, tty) in [
            (11, "/dev/t1"),
            (12, "/dev/t2"),
            (13, "/dev/t3"),
            (14, "/dev/t4"),
        ] {
            fake.running.insert(pid, proc(tty));
        }
        fake.running.insert(
            16,
            Proc {
                same: false,
                tty: None,
            },
        );
        fake.input.insert("/dev/t1".into(), NOW - 10);
        fake.input.insert("/dev/t3".into(), NOW - 901);
        fake.input.insert("/dev/t4".into(), NOW - 100);
        fake.threads = Some(json!({"data": [
            {"id": "t-open", "cwd": home.join("work/app").to_string_lossy(), "status": {"type": "active", "activeFlags": ["waitingOnApproval"]}},
            {"id": "t-closed", "cwd": home.join("work/app").to_string_lossy(), "status": {"type": "notLoaded"}},
        ]}));

        let mut w = Watcher::default();
        let (seats, _) = w.look(&s, NOW, &fake);
        let got: BTreeMap<&str, (Status, Visit)> = seats
            .iter()
            .map(|s| (s.session.as_str(), (s.status, s.visit)))
            .collect();
        assert_eq!(
            got,
            BTreeMap::from([
                ("works", (Status::Working, Visit::Yes)),
                ("asks", (Status::Approval, Visit::Unknown)),
                ("unseen", (Status::Done, Visit::No)),
                ("seen", (Status::Done, Visit::Yes)),
                ("job-a", (Status::Waiting, Visit::Unknown)),
                ("t-open", (Status::Approval, Visit::Unknown)),
            ])
        );
        assert!(seats
            .iter()
            .all(|s| s.root == home.join("work/app").to_string_lossy()));
        // The Codex thread came without a time: it counts from now.
        assert_eq!(
            seats.iter().find(|s| s.session == "t-open").unwrap().since,
            NOW
        );

        // Nothing changed: the processes are not asked again at once, and
        // the first-seen time stays.
        let (again, _) = w.look(&s, NOW + 2, &fake);
        assert_eq!(*fake.asked.borrow(), 1);
        assert_eq!(
            again.iter().find(|s| s.session == "t-open").unwrap().since,
            NOW
        );
        // The working session finishes: one turn ended.
        state(&home, 11, "works", json!({"status": "idle"}), NOW + 3);
        fs::write(home.join(".claude/sessions/11.json.tmp"), "x").unwrap();
        let (_, ended) = w.look(&s, NOW + 4, &fake);
        assert_eq!(ended, 1);
        // Its process ends: the seat goes within a few seconds.
        fake.running.remove(&12);
        let (later, _) = w.look(&s, NOW + 4 + PROCESSES, &fake);
        assert!(!later.iter().any(|s| s.session == "asks"));

        // Paused, nothing is read.
        let paused = motion::Settings { paused: true, ..s };
        assert!(w.look(&paused, NOW + 20, &fake).0.is_empty());
    }

    #[test]
    fn falls_back_to_the_record_where_no_tool_answers() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("Users/example");
        let s = settings(&home);
        let now = std::time::SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        let cwd = home.join("work/app");
        let write = |path: &Path, rows: &[String]| {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            let text: String = rows.iter().map(|r| format!("{r}\n")).collect();
            fs::write(path, text).unwrap();
        };
        let day = home.join(".codex/sessions/2026/12/05");
        // Codex puts its instructions in the first row, after what opened
        // the session, which makes the row longer than the part of the file
        // that is looked at.
        let meta = |id: &str, originator: &str| {
            let long = "Never say \\\"originator\\\":\\\"codex_exec\\\". ".repeat(600);
            format!(
                r#"{{"timestamp":"2026-12-05T03:00:00.000Z","type":"session_meta","payload":{{"id":"{id}","cwd":{cwd},"originator":"{originator}","base_instructions":{{"text":"{long}"}}}}}}"#,
                cwd = json!(cwd.to_string_lossy()),
            )
        };
        let started = json!({"timestamp": "2026-12-05T03:00:01.000Z", "type": "event_msg", "payload": {"type": "task_started"}}).to_string();
        let complete = json!({"timestamp": "2026-12-05T03:00:09.000Z", "type": "event_msg", "payload": {"type": "task_complete"}}).to_string();
        write(
            &day.join("rollout-1-aaa.jsonl"),
            &[meta("aaa", "codex-tui"), started.clone()],
        );
        write(
            &day.join("rollout-2-bbb.jsonl"),
            &[meta("bbb", "codex-tui"), started.clone(), complete],
        );
        write(
            &day.join("rollout-3-ccc.jsonl"),
            &[meta("ccc", "codex_exec"), started.clone()],
        );
        // The server reports this one itself.
        write(
            &day.join("rollout-4-ddd.jsonl"),
            &[meta("ddd", "codex-tui"), started],
        );
        let fake = Fake {
            threads: Some(json!({"data": [
                {"id": "ddd", "cwd": cwd.to_string_lossy(), "status": {"type": "active", "activeFlags": ["waitingOnUserInput"]}}]})),
            ..Fake::default()
        };
        let mut w = Watcher::default();
        let (seats, _) = w.look(&s, now, &fake);
        let mut got: Vec<(String, Status, Source, bool)> = seats
            .iter()
            .map(|s| (s.session.clone(), s.status, s.source, s.auto))
            .collect();
        got.sort();
        assert_eq!(
            got,
            [
                ("ddd".to_owned(), Status::Question, Source::Direct, false),
                (
                    "rollout-1-aaa".to_owned(),
                    Status::Working,
                    Source::Record,
                    false
                ),
                (
                    "rollout-2-bbb".to_owned(),
                    Status::Done,
                    Source::Record,
                    false
                ),
                (
                    "rollout-3-ccc".to_owned(),
                    Status::Working,
                    Source::Record,
                    true
                ),
            ]
        );
        // What the record says never counts as waiting: nobody can tell
        // whether the person saw it.
        let places = [now::Place {
            id: 1,
            path: &cwd.to_string_lossy(),
            name: "app",
        }];
        let board = now::board(&seats, &places, &home.to_string_lossy(), now, false);
        assert_eq!((board.waiting(), board.working()), (1, 1));
        // With Codex switched off nothing of it is read.
        let off = motion::Settings {
            sources: [true, false],
            ..settings(&home)
        };
        assert!(Watcher::default().look(&off, now, &fake).0.is_empty());

        // Claude Code records: one still at work and one whose turn ended.
        let project = home.join(".claude/projects/-Users-example-work-app");
        let asked = json!({"type": "user", "cwd": cwd.to_string_lossy(), "message": {"content": "Sort the list"}}).to_string();
        let tool = json!({"type": "assistant", "cwd": cwd.to_string_lossy(),
            "message": {"stop_reason": "tool_use", "content": [{"type": "tool_use"}]}})
        .to_string();
        let ended =
            json!({"type": "system", "subtype": "turn_duration", "durationMs": 9_000}).to_string();
        write(&project.join("busy.jsonl"), &[asked.clone(), tool.clone()]);
        write(&project.join("closed.jsonl"), &[asked, tool, ended]);
        let only_claude = motion::Settings {
            sources: [true, false],
            ..s
        };
        let claude = |w: &mut Watcher| {
            let mut got: Vec<(String, Status)> = w
                .look(&only_claude, now, &fake)
                .0
                .iter()
                .map(|s| (s.session.clone(), s.status))
                .collect();
            got.sort();
            got
        };
        // An older Claude Code keeps no state files: the record is all there is.
        assert_eq!(
            claude(&mut Watcher::default()),
            [
                ("busy".to_owned(), Status::Working),
                ("closed".to_owned(), Status::Done)
            ]
        );
        // One that keeps them names its open sessions itself. A finished
        // record it does not name is a closed window, not a session to show.
        fs::create_dir_all(home.join(".claude/sessions")).unwrap();
        assert_eq!(
            claude(&mut Watcher::default()),
            [("busy".to_owned(), Status::Working)]
        );
    }

    #[test]
    fn knows_the_form_of_a_start_time() {
        assert!(start_time("Sat Dec 5 10:11:12 2026"));
        assert!(!start_time("12345678"));
        assert!(!start_time(""));
    }
}
