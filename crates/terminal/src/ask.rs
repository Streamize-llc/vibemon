//! Talking with the app on this computer's private socket. One thread asks
//! for the records again and again, another carries what the person did, and
//! the screen waits for neither.
use crate::wire::{Answer, Op, Request, State};
use std::{
    io,
    path::PathBuf,
    sync::{
        mpsc::{channel, Receiver, RecvTimeoutError, Sender},
        Arc,
    },
    time::{Duration, Instant},
};

/// Between two questions while somebody looks, and while the terminal is in
/// the background.
const OFTEN: Duration = Duration::from_millis(1000);
const SELDOM: Duration = Duration::from_millis(3000);

/// Nothing came back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Silence {
    /// Nobody listens: the app is not open.
    Closed,
    /// Somebody does, but gave no answer that can be read.
    Late,
}
pub type Line = Arc<dyn Fn(&Request) -> Result<Answer, Silence> + Send + Sync>;

/// Where the app listens.
pub fn endpoint() -> io::Result<PathBuf> {
    // For the tests of a development build. What is shipped has no such door.
    if cfg!(debug_assertions) {
        if let Some(dir) = std::env::var_os("VIBEMON_TERMINAL_ENDPOINT") {
            if dir == "panic" {
                std::thread::sleep(Duration::from_millis(500));
                panic!("a test wanted this")
            }
            return Ok(dir.into());
        }
    }
    Ok(crew_platform::root()?.join("buddy").join("terminal"))
}
pub fn line() -> Line {
    Arc::new(|request| {
        let raw = serde_json::to_vec(request).map_err(|_| Silence::Late)?;
        let dir = endpoint().map_err(|_| Silence::Closed)?;
        let got = crew_platform::exchange_wide(&dir, &raw).map_err(|e| match e.kind() {
            io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused => Silence::Closed,
            _ => Silence::Late,
        })?;
        serde_json::from_slice(&got).map_err(|_| Silence::Late)
    })
}

/// An answer to the question for records.
#[derive(Debug)]
pub struct Shown {
    /// When the question was asked: what was kept since then is newer.
    pub asked: Instant,
    pub got: Result<Answer, Silence>,
}
pub enum Want {
    /// Something is missing here, so everything again.
    All,
    /// Whether somebody looks.
    Seen(bool),
}

/// Asks for these widgets until the other end is gone.
pub fn follow<T: Send + 'static>(
    line: Line,
    ids: Vec<String>,
    out: Sender<T>,
    wrap: fn(Shown) -> T,
) -> Sender<Want> {
    let (send, wants) = channel();
    std::thread::spawn(move || {
        let (mut have, mut pause) = (String::new(), OFTEN);
        loop {
            let asked = Instant::now();
            let got = line(&Request::new(Op::Show {
                ids: ids.clone(),
                have: have.clone(),
            }));
            have = match &got {
                Ok(a) if a.state == State::Ok => a.stamp.clone(),
                _ => String::new(),
            };
            if out.send(wrap(Shown { asked, got })).is_err() {
                return;
            }
            let until = asked + pause;
            loop {
                let left = until.saturating_duration_since(Instant::now());
                match wants.recv_timeout(left.max(Duration::from_millis(50))) {
                    Ok(Want::All) => {
                        have.clear();
                        break;
                    }
                    Ok(Want::Seen(seen)) => {
                        pause = if seen { OFTEN } else { SELDOM };
                        if seen {
                            break;
                        }
                    }
                    Err(RecvTimeoutError::Timeout) if Instant::now() < until => {}
                    Err(RecvTimeoutError::Timeout) => break,
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            }
        }
    });
    send
}

/// What the person did.
#[derive(Clone, Debug, PartialEq)]
pub enum Errand {
    Keep {
        id: String,
        kept: serde_json::Value,
        base: Option<serde_json::Value>,
    },
    /// Shows the app's window, and starts the app where it is not open.
    Open { id: String },
}
// One at a time goes by, so its size does not matter.
#[allow(clippy::large_enum_variant)]
#[derive(Debug)]
pub enum Back {
    Kept {
        id: String,
        got: Result<Answer, Silence>,
    },
    /// The app is on its way.
    Opening,
    Opened(bool),
}

/// Runs errands in order until the other end is gone.
pub fn runner<T: Send + 'static>(
    line: Line,
    start: fn() -> bool,
    out: Sender<T>,
    wrap: fn(Back) -> T,
) -> Sender<Errand> {
    let (send, errands): (_, Receiver<Errand>) = channel();
    std::thread::spawn(move || {
        while let Ok(errand) = errands.recv() {
            let back = match errand {
                Errand::Keep { id, kept, base } => {
                    let op = Op::Keep {
                        id: id.clone(),
                        kept,
                        base,
                    };
                    let got = line(&Request::new(op));
                    Back::Kept { id, got }
                }
                Errand::Open { id } => {
                    let ask = || line(&Request::new(Op::Open { id: id.clone() }));
                    let mut got = ask();
                    if got == Err(Silence::Closed) {
                        if out.send(wrap(Back::Opening)).is_err() {
                            return;
                        }
                        let until = Instant::now() + Duration::from_secs(30);
                        let started = start();
                        while started && got == Err(Silence::Closed) && Instant::now() < until {
                            std::thread::sleep(Duration::from_millis(300));
                            got = ask()
                        }
                    }
                    Back::Opened(got.is_ok_and(|a| a.state == State::Ok))
                }
            };
            if out.send(wrap(back)).is_err() {
                return;
            }
        }
    });
    send
}

/// Starts the app, behind everything else: its window comes forward when it
/// has answered. Only ever because of a key the person pressed.
#[cfg(target_os = "macos")]
pub fn start() -> bool {
    let mut open = std::process::Command::new("/usr/bin/open");
    quiet(open.args(["-g", "-b", "com.vibemon.crew"]))
        .status()
        .is_ok_and(|s| s.success())
}
/// The installer puts the app into the same folder as this program.
#[cfg(windows)]
pub fn start() -> bool {
    use std::os::windows::process::CommandExt;
    // DETACHED_PROCESS and CREATE_NEW_PROCESS_GROUP: closing the terminal
    // must not close the app.
    const APART: u32 = 0x0000_0008 | 0x0000_0200;
    let beside = |p: PathBuf| Some(p.parent()?.join("vibemon-desktop.exe"));
    let app = std::env::current_exe().ok().and_then(beside);
    app.filter(|p| p.is_file()).is_some_and(|p| {
        let mut app = std::process::Command::new(p);
        quiet(app.creation_flags(APART)).spawn().is_ok()
    })
}
#[cfg(not(any(target_os = "macos", windows)))]
pub fn start() -> bool {
    false
}
#[cfg(any(target_os = "macos", windows))]
fn quiet(command: &mut std::process::Command) -> &mut std::process::Command {
    use std::process::Stdio;
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    fn answering(all: Vec<Result<Answer, Silence>>) -> (Line, Arc<Mutex<Vec<Request>>>) {
        let asked = Arc::new(Mutex::new(Vec::new()));
        let (log, left) = (asked.clone(), Mutex::new(all.into_iter()));
        let line: Line = Arc::new(move |r| {
            log.lock().unwrap().push(r.clone());
            let next = left.lock().unwrap().next();
            next.unwrap_or(Err(Silence::Late))
        });
        (line, asked)
    }
    fn ok(stamp: &str) -> Result<Answer, Silence> {
        Ok(Answer {
            stamp: stamp.into(),
            ..Answer::default()
        })
    }

    #[test]
    fn says_what_it_has_and_starts_over_after_a_silence() {
        let all = vec![ok("one"), ok("two"), Err(Silence::Closed), ok("three")];
        let (line, asked) = answering(all);
        let (out, news) = channel();
        let want = follow(line, vec!["cost".into()], out, |s| s);
        for _ in 0..4 {
            news.recv().unwrap();
            want.send(Want::Seen(true)).unwrap();
        }
        want.send(Want::All).unwrap();
        news.recv().unwrap();
        let have = |r: &Request| match &r.op {
            Op::Show { have, ids } if ids == &["cost"] => have.clone(),
            _ => panic!(),
        };
        let have: Vec<_> = asked.lock().unwrap().iter().take(4).map(have).collect();
        assert_eq!(have, ["", "one", "two", ""]);
    }
    #[test]
    fn opens_a_closed_app_and_then_its_window() {
        let closed = || Err(Silence::Closed);
        let (line, asked) = answering(vec![closed(), closed(), ok("")]);
        let (out, back) = channel();
        let run = runner(line, || true, out, |b| b);
        run.send(Errand::Open { id: "s1".into() }).unwrap();
        assert!(matches!(back.recv().unwrap(), Back::Opening));
        assert!(matches!(back.recv().unwrap(), Back::Opened(true)));
        assert_eq!(asked.lock().unwrap().len(), 3);
        // It can't be started: that is said at once.
        let (line, _) = answering(vec![closed()]);
        let (out, back) = channel();
        let run = runner(line, || false, out, |b| b);
        run.send(Errand::Open { id: String::new() }).unwrap();
        assert!(matches!(back.recv().unwrap(), Back::Opening));
        assert!(matches!(back.recv().unwrap(), Back::Opened(false)));
    }
}
