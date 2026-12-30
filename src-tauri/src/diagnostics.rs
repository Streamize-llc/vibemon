//! Crash and handled-error reports. Nothing accepts arbitrary text, URLs or
//! objects from the webview. The same narrow types are used for disk retries.
mod event;
#[cfg(any(target_os = "macos", windows))]
mod native;
use crew_platform as os;
use sentry_types::Dsn;
use serde::{Deserialize, Serialize};
use std::{
    collections::VecDeque,
    fs,
    path::{Path, PathBuf},
    sync::{mpsc, OnceLock},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use uuid::Uuid;

const CAP: usize = 32;
const TTL: u64 = 7 * 86400;
const COOLDOWN: Duration = Duration::from_secs(60);
const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
enum WebSource {
    Startup,
    Script,
    Promise,
    Bridge,
    Action,
    Export,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
enum WebKind {
    Error,
    TypeError,
    RangeError,
    ReferenceError,
    SyntaxError,
    URIError,
    EvalError,
    DOMException,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct WebFault {
    source: WebSource,
    kind: WebKind,
    line: Option<u32>,
    column: Option<u32>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum Operation {
    OpenStore,
    LoadStore,
    SaveStore,
    LockStore,
    AuthResponse,
    SocialResponse,
    AuthServer(u16),
    SocialServer(u16),
    SaveCredential,
    LoadCredential,
    SaveFile,
    ConfigureAutostart,
    OpenBrowser,
    Window,
    Export,
    EraseStore,
    InstallUpdate,
    WritePost,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
enum Fault {
    Startup,
    Native(u32),
    Panic { site: u32, line: u32, column: u32 },
    Ui { popup: bool, fault: WebFault },
    Handled(Operation),
}

impl Fault {
    fn fatal(self) -> bool {
        match self {
            Self::Ui { fault, .. } => fault.source == WebSource::Startup,
            Self::Handled(_) => false,
            _ => true,
        }
    }

    fn unhandled(self) -> bool {
        self.fatal()
            || matches!(self, Self::Ui { fault, .. } if matches!(fault.source, WebSource::Script | WebSource::Promise))
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Pending {
    id: Uuid,
    date: u64,
    version: String,
    fault: Fault,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

impl Pending {
    fn new(fault: Fault) -> Self {
        Self {
            id: Uuid::new_v4(),
            date: now(),
            version: VERSION.into(),
            fault,
        }
    }

    fn valid(&self, time: u64) -> bool {
        self.date <= time.saturating_add(300)
            && time.saturating_sub(self.date) < TTL
            && self.version.split('.').count() == 3
            && self.version.split('.').all(|n| n.parse::<u32>().is_ok())
    }
}

// The endpoint belongs to the distributor, never to a runtime setting or IPC.
fn destination(raw: &str) -> Option<Dsn> {
    let (key, project) = raw
        .strip_prefix("https://")?
        .split_once("@events.streamize.net/v1/errors/")?;
    if key.len() != 32
        || !key
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        || project.is_empty()
        || project.len() > 9
        || project.starts_with('0')
        || !project.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    raw.parse().ok()
}

enum Message {
    Report(Pending),
    Erase,
}

struct Reporter {
    #[cfg(any(target_os = "macos", windows))]
    _handler: Option<crash_handler::CrashHandler>,
    directory: Option<PathBuf>,
    tx: mpsc::SyncSender<Message>,
}
static REPORTER: OnceLock<Reporter> = OnceLock::new();

fn save(dir: &Path, record: &Pending) -> bool {
    let Ok(bytes) = serde_json::to_vec(record) else {
        return false;
    };
    os::atomic(&dir.join(format!("{}.json", record.id)), &bytes).is_ok()
}

fn load(dir: &Path) -> Vec<Pending> {
    let mut records = vec![];
    let Ok(files) = fs::read_dir(dir) else {
        return records;
    };
    let time = now();
    for file in files.flatten() {
        let path = file.path();
        if path.extension().is_none_or(|ext| ext != "json") {
            continue;
        }
        let Some(id) = path
            .file_stem()
            .and_then(|n| n.to_str())
            .and_then(|n| Uuid::parse_str(n).ok())
        else {
            continue;
        };
        match os::read_file(&path, 1024)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Pending>(&bytes).ok())
        {
            Some(record) if record.id == id && record.valid(time) => records.push(record),
            _ => {
                let _ = fs::remove_file(path);
            }
        }
    }
    records.sort_unstable_by_key(|r| r.date);
    for old in records.drain(..records.len().saturating_sub(CAP)) {
        forget(dir, &old);
    }
    records
}

fn forget(dir: &Path, record: &Pending) {
    let _ = fs::remove_file(dir.join(format!("{}.json", record.id)));
}

fn capture(fault: Fault) {
    let Some(reporter) = REPORTER.get() else {
        return;
    };
    let record = Pending::new(fault);
    // An abort or process::exit will not wait for the worker. Persist a
    // crash synchronously but never wait for HTTP on the crashing thread.
    if fault.fatal() {
        if let Some(dir) = reporter.directory.as_deref() {
            save(dir, &record);
        }
    }
    let _ = reporter.tx.try_send(Message::Report(record));
}

pub fn handled(op: Operation) {
    capture(Fault::Handled(op))
}

pub fn web(popup: bool, fault: WebFault) {
    capture(Fault::Ui { popup, fault })
}

pub fn forget_reports() {
    if let Some(reporter) = REPORTER.get() {
        let _ = reporter.tx.try_send(Message::Erase);
    }
}

pub fn startup_failed() {
    capture(Fault::Startup)
}

// Keep build paths (which may include usernames) out of both stores.
fn source_id(file: &str) -> u32 {
    file.rsplit(['/', '\\'])
        .next()
        .unwrap_or("")
        .bytes()
        .fold(0x811c9dc5_u32, |n, b| {
            (n ^ u32::from(b)).wrapping_mul(0x1000193)
        })
}

pub fn start(isolated: bool) {
    if cfg!(debug_assertions) || isolated || REPORTER.get().is_some() {
        return;
    }
    let Some(dsn) = option_env!("VIBEMON_ERRORS_DSN").and_then(destination) else {
        return;
    };
    let directory = os::root()
        .ok()
        .map(|root| root.join("errors"))
        .filter(|dir| os::ensure_private(dir).is_ok());
    #[cfg(any(target_os = "macos", windows))]
    let handler = directory.as_deref().and_then(|dir| {
        native::recover(dir);
        native::attach(dir)
    });
    let pending = directory.as_deref().map(load).unwrap_or_default();
    let (tx, rx) = mpsc::sync_channel(CAP);
    if REPORTER
        .set(Reporter {
            #[cfg(any(target_os = "macos", windows))]
            _handler: handler,
            directory: directory.clone(),
            tx,
        })
        .is_err()
    {
        return;
    }
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let (site, line, column) = info
            .location()
            .map(|l| (source_id(l.file()), l.line(), l.column()))
            .unwrap_or_default();
        capture(Fault::Panic { site, line, column });
        previous(info);
    }));
    let _ = std::thread::Builder::new()
        .name("error-reports".into())
        .spawn(move || worker(dsn, directory.as_deref(), rx, pending));
}

fn retry(status: u16, delay: Option<&str>) -> Option<Duration> {
    match status {
        408 | 429 | 500..=599 => Some(Duration::from_secs(
            delay
                .and_then(|s| s.parse().ok())
                .unwrap_or(60_u64)
                .clamp(5, 86400),
        )),
        _ => None,
    }
}

fn worker(dsn: Dsn, dir: Option<&Path>, rx: mpsc::Receiver<Message>, initial: Vec<Pending>) {
    let Ok(client) = reqwest::blocking::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(5))
        .build()
    else {
        return;
    };
    let auth = format!("Sentry sentry_version=7, sentry_key={}", dsn.public_key());
    let os_name = if cfg!(windows) { "Windows" } else { "macOS" };
    let mut recent = Vec::<(Fault, Instant)>::new();
    let mut pending = VecDeque::from(initial);
    let mut next = Instant::now();
    loop {
        if let Some(record) = pending.front().filter(|_| Instant::now() >= next) {
            if !record.valid(now()) {
                if let Some(dir) = dir {
                    forget(dir, record);
                }
                pending.pop_front();
                continue;
            }
            let wait = record.envelope(os_name).ok().and_then(|body| {
                match client
                    .post(dsn.envelope_api_url())
                    .header("X-Sentry-Auth", &auth)
                    .header("Content-Type", "application/x-sentry-envelope")
                    .body(body)
                    .send()
                {
                    Ok(response) => retry(
                        response.status().as_u16(),
                        response
                            .headers()
                            .get("retry-after")
                            .and_then(|v| v.to_str().ok()),
                    ),
                    Err(_) => Some(COOLDOWN),
                }
            });
            if let Some(delay) = wait {
                next = Instant::now() + delay;
            } else {
                if let Some(dir) = dir {
                    forget(dir, record);
                }
                pending.pop_front();
            }
        }
        let timeout = if pending.is_empty() {
            Duration::from_secs(3600)
        } else {
            next.saturating_duration_since(Instant::now())
        };
        match rx.recv_timeout(timeout) {
            Ok(Message::Report(record)) => {
                recent.retain(|(_, at)| at.elapsed() < COOLDOWN);
                // A burst of ordinary errors must not displace a crash.
                let ordinary = !record.fault.unhandled();
                if (ordinary && recent.len() >= CAP)
                    || recent.iter().any(|(fault, _)| *fault == record.fault)
                {
                    if let Some(dir) = dir {
                        forget(dir, &record);
                    }
                    continue;
                }
                if recent.len() >= CAP {
                    recent.remove(0);
                }
                recent.push((record.fault, Instant::now()));
                if pending.len() >= CAP {
                    let index = pending.iter().position(|r| !r.fault.unhandled());
                    if index.is_none() && ordinary {
                        continue;
                    }
                    if let (Some(dir), Some(old)) = (dir, pending.remove(index.unwrap_or(0))) {
                        forget(dir, &old);
                    }
                }
                // Fatal reports were persisted synchronously. A disk failure
                // must not prevent delivery from memory.
                if !record.fault.fatal() {
                    if let Some(dir) = dir {
                        save(dir, &record);
                    }
                }
                pending.push_back(record);
            }
            Ok(Message::Erase) => {
                recent.clear();
                for item in pending.drain(..) {
                    if let Some(dir) = dir {
                        forget(dir, &item);
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests;
