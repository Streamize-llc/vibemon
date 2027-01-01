//! Hands a piece of work to a session the person already has, the way each
//! tool offers it. It is sent only after the person saw who gets it and the
//! exact words. The session then works under its own permissions: what it
//! has to ask, it asks the person, and nothing here answers for them.
use crate::writer::{setting, Writer};
use buddy::{
    history::{self, Roots, Tool},
    i18n::{tr, trf},
    now::{Seat, Status},
};
use std::{
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

const PATIENCE: Duration = Duration::from_secs(60);
/// How far back a closed session can be picked up.
const RECENT: i64 = 30 * 86_400;
/// Sent and never seen working for this long, it did not start.
const LOST: i64 = 15 * 60;

/// A session as its tool knows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub tool: Writer,
    pub id: String,
    /// The folder the session runs in. Claude Code finds it by that.
    pub cwd: String,
    /// The folder of the account it belongs to, when it is not the usual one.
    pub dir: Option<PathBuf>,
}

/// Only the canonical form may become an argument.
fn uuid(id: &str) -> bool {
    id.len() == 36
        && id.bytes().enumerate().all(|(i, c)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                c == b'-'
            } else {
                c.is_ascii_hexdigit()
            }
        })
}
fn name(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let stem = name.split('.').next().unwrap_or_default();
    // A Codex record is named after its start time and its thread.
    stem.get(stem.len().saturating_sub(36)..)
        .unwrap_or_default()
        .to_owned()
}
/// The folder written into the first rows of a record.
fn started_in(path: &Path) -> Option<String> {
    let mut head = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(256 * 1024)
        .read_to_end(&mut head)
        .ok()?;
    let text = String::from_utf8_lossy(&head);
    let at = text.find("\"cwd\":\"")? + 7;
    let end = at + text[at..].find('"')?;
    serde_json::from_str(&format!("\"{}\"", &text[at..end])).ok()
}

/// Finds a session by the key the records give it: one that is open now, or
/// one from the last weeks.
pub fn find(roots: &Roots, seats: &[Seat], key: &str, now: i64) -> Option<Target> {
    let record = history::index(roots, now - RECENT)
        .into_iter()
        .map(|e| e.file)
        .filter(|f| !f.packed())
        .find(|f| history::session_key(f.tool, &name(&f.path)) == key);
    let seat = seats
        .iter()
        .find(|s| history::session_key(s.tool, &s.session) == key);
    let (tool, id) = match (&seat, &record) {
        (Some(s), _) => (s.tool, s.session.clone()),
        (None, Some(f)) => (f.tool, name(&f.path)),
        _ => return None,
    };
    if !uuid(&id) {
        return None;
    }
    let (tool, folders, usual) = match tool {
        Tool::Claude => (Writer::Claude, &roots.claude, ".claude"),
        Tool::Codex => (Writer::Codex, &roots.codex, ".codex"),
    };
    let dir = record.as_ref().and_then(|f| {
        folders
            .iter()
            .find(|d| f.path.starts_with(d) && **d != roots.home.join(usual))
            .cloned()
    });
    let cwd = record
        .as_ref()
        .and_then(|f| started_in(&f.path))
        .or_else(|| seat.map(|s| s.cwd.clone()))?;
    Path::new(&cwd)
        .is_dir()
        .then_some(Target { tool, id, cwd, dir })
}

/// How it went out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sent {
    /// The start of the session's name now. A copy is made when the session
    /// is open somewhere, and then this is not the one it was sent to.
    pub job: String,
    /// Left in the session. It starts when the person opens it.
    pub waits: bool,
}

/// Why it could not be sent, in the person's words.
pub(crate) fn explain(tool: Writer, folder: &str, said: &str) -> String {
    let lower = said.to_lowercase();
    let short = Path::new(folder)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    if lower.contains("not trusted") {
        trf(
            "Open Claude Code in the {folder} folder once and say that you trust it. Then this can be sent.",
            &[("folder", &short)],
        )
    } else if ["login", "log in", "logged", "auth", "credential"]
        .iter()
        .any(|w| lower.contains(w))
    {
        trf(
            "The account of this session isn't signed in to {tool}.",
            &[("tool", tool.name())],
        )
    } else {
        trf(
            "{tool} couldn't take the work. Try again.",
            &[("tool", tool.name())],
        )
    }
}

/// Runs a command that leaves a session behind, and gives back what it said.
/// An error is what it said as well.
pub(crate) fn said_by(mut cmd: Command, tool: Writer) -> Result<String, String> {
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| trf("Couldn't start {tool}.", &[("tool", tool.name())]))?;
    // What the tool leaves running keeps these pipes, so they are read
    // beside the wait and not to their end.
    let (send, parts) = std::sync::mpsc::channel::<String>();
    fn drain(from: Option<impl Read + Send + 'static>, send: std::sync::mpsc::Sender<String>) {
        std::thread::spawn(move || {
            let Some(mut from) = from else { return };
            let mut part = [0u8; 4096];
            while let Ok(n) = from.read(&mut part) {
                if n == 0
                    || send
                        .send(String::from_utf8_lossy(&part[..n]).into_owned())
                        .is_err()
                {
                    break;
                }
            }
        });
    }
    drain(child.stdout.take(), send.clone());
    drain(child.stderr.take(), send);
    let up = Instant::now();
    let status = loop {
        if let Ok(Some(status)) = child.try_wait() {
            break status;
        }
        if up.elapsed() > PATIENCE {
            let _ = child.kill();
            let _ = child.wait();
            return Err(String::new());
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    let mut said = String::new();
    while let Ok(part) = parts.recv_timeout(Duration::from_millis(300)) {
        said.push_str(&part)
    }
    if !status.success() {
        return Err(said);
    }
    Ok(said)
}
/// The name of the session that `claude --bg` left in the background.
pub(crate) fn job(said: &str) -> Option<String> {
    said.split_once("backgrounded")
        .map(|(_, rest)| {
            rest.chars()
                .skip_while(|c| !c.is_ascii_hexdigit())
                .take_while(|c| c.is_ascii_hexdigit() || *c == '-')
                .collect::<String>()
        })
        .filter(|j| j.len() >= 8)
}

pub fn send(target: &Target, program: &Path, text: &str) -> Result<Sent, String> {
    let failed = |said: &str| explain(target.tool, &target.cwd, said);
    let mut cmd = setting(target.tool, program, target.dir.as_deref());
    cmd.current_dir(&target.cwd);
    match target.tool {
        Writer::Claude => cmd.args(["--bg", "--resume", &target.id, "--", text]),
        Writer::Codex => cmd.args([
            "queue",
            "--thread",
            &target.id,
            &format!("--message={text}"),
            "--resume",
        ]),
    };
    let said = said_by(cmd, target.tool).map_err(|said| failed(&said))?;
    match target.tool {
        Writer::Claude => job(&said)
            .map(|job| Sent { job, waits: false })
            .ok_or_else(|| failed(&said)),
        Writer::Codex => Ok(Sent {
            job: target.id.clone(),
            waits: said.to_lowercase().contains("warning"),
        }),
    }
}

/// How handed-over work stands, from the sessions that are open now.
pub fn stands(
    job: &str,
    state: &str,
    at: i64,
    seats: &[Seat],
    now: i64,
) -> Option<(&'static str, &'static str)> {
    let seat = seats
        .iter()
        .find(|s| !job.is_empty() && s.session.starts_with(job));
    match seat.map(|s| (s.status, s.since)) {
        Some((Status::Working | Status::Background, _)) => Some(("working", "")),
        Some((s, _)) if s.blocked() => Some(("waiting", "")),
        // The turn that ended has to be this one, not the one before it.
        Some((Status::Done, since)) if state != "sent" || since > at + 2 => Some(("done", "")),
        Some(_) => None,
        // It was seen at work and its session is gone.
        None if state != "sent" => Some(("done", "")),
        None if now - at > LOST => Some((
            "failed",
            tr("The session never started on it. Open it to see why."),
        )),
        None => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use buddy::now::{Source, Visit};

    const ID: &str = "8e55dba0-43e7-4606-9889-3d2f345b5a4b";

    fn seat(status: Status, since: i64) -> Seat {
        Seat {
            tool: Tool::Claude,
            session: ID.into(),
            pid: None,
            proc_start: String::new(),
            cwd: "/".into(),
            root: String::new(),
            name: String::new(),
            status,
            since,
            opened: 0,
            auto: false,
            source: Source::Direct,
            visit: Visit::Unknown,
        }
    }

    #[test]
    fn work_is_done_when_its_own_turn_ends() {
        let at =
            |state, seats: &[Seat], now| stands("8e55dba0", state, 100, seats, now).map(|s| s.0);
        assert_eq!(at("sent", &[seat(Status::Done, 40)], 110), None);
        assert_eq!(
            at("sent", &[seat(Status::Working, 104)], 110),
            Some("working")
        );
        assert_eq!(
            at("working", &[seat(Status::Approval, 120)], 121),
            Some("waiting")
        );
        assert_eq!(at("working", &[seat(Status::Done, 160)], 161), Some("done"));
        // Short work can end between two looks.
        assert_eq!(at("sent", &[seat(Status::Done, 108)], 110), Some("done"));
        assert_eq!(at("working", &[], 170), Some("done"));
        assert_eq!(at("sent", &[], 170), None);
        assert_eq!(at("sent", &[], 100 + LOST + 1), Some("failed"));
    }

    #[cfg(unix)]
    #[test]
    fn a_session_is_found_by_its_key_with_its_folder_and_account() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        let work = home.join("work");
        std::fs::create_dir_all(&work).unwrap();
        let folder = home.join(".claude-second/projects/-work");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(
            folder.join(format!("{ID}.jsonl")),
            format!("{{\"type\":\"user\",\"cwd\":\"{}\"}}\n", work.display()),
        )
        .unwrap();
        let roots = Roots::discover(home, |_| None);
        let key = history::session_key(Tool::Claude, ID);
        let now = jiff::Timestamp::now().as_second();
        let found = find(&roots, &[], &key, now).unwrap();
        assert_eq!((found.id.as_str(), found.tool), (ID, Writer::Claude));
        assert_eq!(found.dir, Some(home.join(".claude-second")));
        assert_eq!(found.cwd, work.to_string_lossy());
        assert!(find(&roots, &[], "other", now).is_none());
    }

    #[cfg(unix)]
    #[test]
    fn the_words_go_out_as_they_are_and_faults_are_said_plainly() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let program = |body: &str| {
            let file = dir.path().join("tool");
            std::fs::write(&file, format!("#!/bin/sh\n{body}\n")).unwrap();
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
            file
        };
        let mut target = Target {
            tool: Writer::Claude,
            id: ID.into(),
            cwd: dir.path().to_string_lossy().into_owned(),
            dir: None,
        };
        let words = "--help $(touch nope); \"fix\" it";
        let tool = program("for a; do last=$a; done; printf '%s' \"$last\" > got; echo \"backgrounded · 8e55dba0\"");
        let sent = send(&target, &tool, words).unwrap();
        assert_eq!((sent.job.as_str(), sent.waits), ("8e55dba0", false));
        let got = std::fs::read_to_string(dir.path().join("got")).unwrap();
        assert_eq!(got, words);
        assert!(!dir.path().join("nope").exists());
        buddy::i18n::pin(buddy::i18n::Lang::En);
        let why = send(
            &target,
            &program("echo 'Workspace not trusted.' >&2; exit 1"),
            "x",
        );
        assert!(why.unwrap_err().contains("trust"));
        target.tool = Writer::Codex;
        let tool = program("echo 'warning: could not resume' >&2");
        assert!(send(&target, &tool, "x").unwrap().waits);
    }
}
