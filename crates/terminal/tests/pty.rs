//! The real program in a terminal nobody sees, with a stand-in for the app on
//! a socket of its own. The door to that socket is only in a debug build.
#![cfg(all(unix, debug_assertions))]
mod hidden;
use hidden::{given_back, modes, prepare, screen, window, Terminal, PATIENCE};
use serde_json::json;
use std::{
    os::{fd::AsRawFd, unix::process::ExitStatusExt},
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
use vibemon_terminal::wire::{Answer, Name, Op, Request, State, Widget};

const PROGRAM: &str = env!("CARGO_BIN_EXE_vibemon-terminal");
const TODO: &str = include_str!("widgets/todo.js");
const FIRE: &str = include_str!("widgets/campfire.js");
const COST: &str = include_str!("widgets/cost.js");
const ENDLESS: &str = "dots(() => ({ draw() { for (;;); }, say() { for (;;); } }))";

// ---- the app ----------------------------------------------------------------

#[derive(Clone)]
struct App {
    path: PathBuf,
    /// Not in the thread that answers, which never ends: the folder goes with
    /// the test.
    dir: Option<Arc<tempfile::TempDir>>,
    state: Arc<Mutex<State>>,
    kept: Arc<Mutex<Vec<serde_json::Value>>>,
    gone: Arc<AtomicBool>,
}
impl App {
    /// Not open yet.
    fn new() -> Self {
        // The path of a socket has to be short.
        let dir = tempfile::Builder::new().prefix("vbt").tempdir_in("/tmp");
        let dir = dir.unwrap();
        Self {
            path: dir.path().join("app"),
            dir: Some(Arc::new(dir)),
            state: Arc::new(Mutex::new(State::Ok)),
            kept: Arc::default(),
            gone: Arc::default(),
        }
    }
    fn path(&self) -> PathBuf {
        self.path.clone()
    }
    fn open(self) -> Self {
        let mut app = self.clone();
        app.dir = None;
        self.gone.store(false, Ordering::SeqCst);
        std::thread::spawn(move || {
            let path = app.path();
            crew_platform::serve_wide(&path, move |raw| {
                if app.gone.load(Ordering::SeqCst) {
                    return None;
                }
                let request: Request = serde_json::from_slice(raw).ok()?;
                serde_json::to_vec(&app.answer(request.op)).ok()
            })
        });
        let until = Instant::now() + PATIENCE;
        while !self.path().join("crew.sock").exists() {
            assert!(Instant::now() < until, "the stand-in does not listen");
            std::thread::sleep(Duration::from_millis(10));
        }
        self
    }
    fn close(&self) {
        self.gone.store(true, Ordering::SeqCst);
        std::fs::remove_file(self.path().join("crew.sock")).unwrap();
    }
    fn answer(&self, op: Op) -> Answer {
        let base = Answer {
            v: 1,
            state: *self.state.lock().unwrap(),
            lang: "en".into(),
            ..Answer::default()
        };
        if base.state != State::Ok {
            return base;
        }
        let evil = "evil\x1b]0;owned\x07\x1b[2J\u{202e}";
        let all = [
            ("todo", TODO),
            ("cost", COST),
            ("fire", FIRE),
            ("endless", ENDLESS),
        ];
        match op {
            Op::Show { ids, have } => {
                let wanted =
                    |id: &str| ids.is_empty() && id != "endless" || ids.iter().any(|i| i == id);
                let widgets: Vec<Widget> = all
                    .iter()
                    .filter(|(id, _)| wanted(id))
                    .map(|(id, code)| Widget {
                        id: id.to_string(),
                        title: format!("{id} {evil}"),
                        code: if have.is_empty() {
                            code.to_string()
                        } else {
                            String::new()
                        },
                        kept: self
                            .kept
                            .lock()
                            .unwrap()
                            .last()
                            .cloned()
                            .filter(|_| *id == "todo"),
                        placed: true,
                    })
                    .collect();
                if widgets.is_empty() {
                    return Answer {
                        state: State::Unknown,
                        ..base
                    };
                }
                Answer {
                    stamp: "1".into(),
                    payload: (have != "1").then(|| json!({
                        "lang": "en", "at": 1, "streak": {"days": 15, "today": true},
                        "money": {"state": "ok", "today": 12.5, "projects": [{"name": evil, "usd": 12.5, "text": "$12.50"}]}
                    })),
                    widgets,
                    ..base
                }
            }
            Op::Names { of } => {
                let name = |id: &str, title: &str, placed| Name {
                    id: id.into(),
                    title: title.into(),
                    ask: "What it cost".into(),
                    placed,
                };
                let mut names = vec![name("cost", evil, true)];
                // The stand-in for the coding tool says that it drew one.
                if self.path.join("drawn").exists() {
                    names.push(name("fire", &format!("My fire {evil}"), false))
                }
                match &*of {
                    "" => {}
                    "the cost" => names.truncate(1),
                    _ => {
                        return Answer {
                            state: State::Unknown,
                            inside: of == "in the app",
                            ..base
                        }
                    }
                }
                Answer { names, ..base }
            }
            Op::Place { id } => {
                self.kept.lock().unwrap().push(json!({ "placed": id }));
                Answer {
                    placed: true,
                    ..base
                }
            }
            Op::Keep { kept, .. } => {
                self.kept.lock().unwrap().push(kept.clone());
                Answer {
                    kept: Some(kept),
                    placed: true,
                    ..base
                }
            }
            Op::Open { .. } => base,
        }
    }
}

// ---- the terminal -------------------------------------------------------------

fn program(dir: &Path) -> Command {
    let mut c = Command::new(PROGRAM);
    prepare(&mut c, dir);
    c
}
// ---- the tests --------------------------------------------------------------------

#[test]
fn every_way_out_gives_the_terminal_back() {
    let app = App::new().open();
    let ways: [(&str, i32, i32); 6] = [
        ("q", 0, 0),
        ("\x03", 0, 130),
        ("", libc::SIGINT, 130),
        ("", libc::SIGTERM, 143),
        ("", libc::SIGHUP, 129),
        ("", libc::SIGQUIT, 131),
    ];
    std::thread::scope(|s| {
        for (keys, signal, code) in ways {
            let path = app.path();
            s.spawn(move || {
                let mut c = program(&path);
                c.arg("fire");
                let mut t = Terminal::start(c, (80, 24), false);
                let before = t.before;
                t.wait("The fire has burned for 15 days");
                assert_ne!(modes(t.line.as_ref().unwrap()), before);
                if keys.is_empty() {
                    t.signal(signal)
                } else {
                    t.press(keys)
                }
                assert_eq!(t.end().code(), Some(code));
                t.wait_raw(0, "\x1b[?1049l");
                given_back(&t.raw());
                assert_eq!(modes(t.line.as_ref().unwrap()), before);
            });
        }
    });
}
#[test]
fn a_panic_can_be_read_afterwards() {
    let mut t = Terminal::start(program(Path::new("panic")), (80, 24), false);
    let before = t.before;
    assert_eq!(t.end().code(), Some(1));
    t.wait("a test wanted this");
    let raw = t.raw();
    given_back(&raw);
    assert!(raw.rfind("a test wanted this") > raw.rfind("\x1b[?1049l"));
    assert_eq!(modes(t.line.as_ref().unwrap()), before);
}
#[test]
fn a_closed_window_ends_it() {
    let app = App::new().open();
    // The system says so to the program a terminal belongs to. Another one
    // has to find out.
    for own in [true, false] {
        let mut t = Terminal::start(program(&app.path()), (80, 24), own);
        t.wait("Nothing to do yet");
        t.close();
        let status = t.end();
        assert_eq!((status.code(), status.signal()), (Some(129), None), "{own}");
    }
}
#[test]
fn away_and_back_in_a_shell() {
    let app = App::new().open();
    let mut shell = Command::new("/bin/bash");
    shell
        .args(["--noprofile", "--norc", "-i"])
        .env("PS1", "ready> ");
    prepare(&mut shell, &app.path());
    let mut t = Terminal::run(shell, (80, 24));
    t.wait("ready> ");
    t.press(&format!("'{PROGRAM}' fire\n"));
    t.wait("burned");
    t.press("\x1a");
    t.wait("Stopped");
    given_back(&t.raw());
    t.press("stty -a | tr ' ' '\\n' | grep -x -e icanon -e echo | tr '\\n' '+'; echo\n");
    t.until("icanon+echo+", |raw| {
        screen(raw)
            .lines()
            .any(|l| l == "icanon+echo+" || l == "echo+icanon+")
    });
    let from = t.raw().len();
    t.press("fg\n");
    t.wait_raw(from, "\x1b[?1049h");
    // Everything is drawn again.
    t.wait_raw(from, "burned");
    t.wait("The fire has burned for 15 days");
    t.press("q");
    t.wait_raw(from, "\x1b[?1049l");
    t.press("echo code-$?\n");
    t.wait("code-0");
    t.press("exit\n");
    t.end();
}
#[test]
fn it_goes_on_by_itself_when_the_app_comes_back() {
    let app = App::new();
    let mut c = program(&app.path());
    c.arg("todo");
    let mut t = Terminal::run(c, (80, 24));
    t.wait("Vibemon is not open on this computer.");
    let app = app.open();
    t.wait("Nothing to do yet");
    t.press("a우유 사기\r");
    t.wait("우유 사기");
    t.press("\x1b");
    let kept = |n: usize| {
        let until = Instant::now() + PATIENCE;
        while app.kept.lock().unwrap().len() < n {
            assert!(Instant::now() < until, "nothing was kept");
            std::thread::sleep(Duration::from_millis(20));
        }
        app.kept.lock().unwrap()[n - 1].clone()
    };
    assert_eq!(kept(1)["items"][0]["text"], "우유 사기");
    app.close();
    t.wait("Vibemon is not open. This is from");
    // A change in the meantime is sent later.
    t.press("1");
    t.wait("Your change waits here until it does.");
    app.clone().open();
    assert_eq!(kept(2)["items"][0]["done"], true);
    t.wait("Vibemon has your change now.");
    *app.state.lock().unwrap() = State::Signin;
    t.wait("You are not signed in to Vibemon.");
    *app.state.lock().unwrap() = State::Ok;
    t.wait("우유 사기");
    // One that is lost is said.
    app.close();
    t.press("1");
    t.wait("Your change waits here until it does.");
    t.press("q");
    assert_eq!(t.end().code(), Some(0));
    t.wait(
        "vibemon: Your last change in todo evil]0;owned[2J was not kept: Vibemon did not answer.",
    );
}
#[test]
fn nothing_from_a_record_acts_on_the_terminal() {
    let app = App::new().open();
    let mut t = Terminal::run(program(&app.path()), (120, 40));
    t.wait("The fire has burned for 15 days");
    t.wait("evil]0;owned");
    for size in [(1, 1), (30, 3), (500, 200), (25, 9), (90, 30)] {
        window(t.keys.as_ref().unwrap().as_raw_fd(), size);
        std::thread::sleep(Duration::from_millis(150));
    }
    let from = t.raw().len();
    window(t.keys.as_ref().unwrap().as_raw_fd(), (100, 30));
    t.wait_raw(from, "choose");
    t.press("q");
    assert_eq!(t.end().code(), Some(0));
    let raw = t.raw();
    assert!(!raw.contains("\x1b]") && !raw.contains('\x07') && !raw.contains('\u{202e}'));
}
/// A home with the command in it, and a `claude` that says what it was given,
/// goes on after Ctrl+C, and draws when it is told to.
fn with_claude(app: &App, c: &mut Command) -> PathBuf {
    let home = app.path().parent().unwrap().join("home");
    let write = |path: &str, words: &str| {
        let path = home.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, words).unwrap();
        path
    };
    write(
        ".claude-work/skills/vibemon/SKILL.md",
        "Call plugin_guide first.",
    );
    let drawn = app.path().join("drawn");
    let claude = format!(
        "#!/bin/bash\ntrap 'echo held' INT\necho \"given: $# $1\"\necho \"account: ${{CLAUDE_CONFIG_DIR##*/}}\"\n\
         while :; do read -r word || continue; case $word in draw) : > '{}'; echo drew;; away) kill -STOP $$; echo again;; out) exit 3;; esac; done\n",
        drawn.display()
    );
    let claude = write("bin/claude", &claude);
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&claude, std::fs::Permissions::from_mode(0o755)).unwrap();
    c.env("HOME", &home)
        .env(
            "PATH",
            format!("{}:/usr/bin:/bin", home.join("bin").display()),
        )
        .env_remove("CLAUDE_CONFIG_DIR")
        .env_remove("CODEX_HOME");
    claude
}
#[test]
fn a_wish_is_drawn_by_the_persons_own_tool_and_shown_here() {
    let app = App::new().open();
    let mut c = program(&app.path());
    with_claude(&app, &mut c);
    c.args(["show", "what", "I \"spent\""]);
    let mut t = Terminal::run(c, (80, 24));
    t.wait("Claude Code opens here and draws it.");
    t.wait("given: 1 /vibemon show what I \"spent\" (Asked from my terminal:");
    t.wait("account: .claude-work");
    // It is for the tool, and this goes on waiting.
    t.press("\x03");
    t.wait("held");
    t.press("draw\nout\n");
    t.wait("“My fire evil]0;owned[2J” is ready. Put it on your board?");
    assert!(app.kept.lock().unwrap().is_empty());
    t.press("\n");
    t.wait("The fire has burned for 15 days");
    assert_eq!(*app.kept.lock().unwrap(), [json!({"placed": "fire"})]);
    t.press("q");
    assert_eq!(t.end().code(), Some(0));
    given_back(&t.raw());
    assert!(!t.raw().contains('\u{202e}'));
}
#[test]
fn a_wish_can_be_typed_or_left_and_a_name_is_none() {
    let app = App::new().open();
    let start = |args: &[&str]| {
        let mut c = program(&app.path());
        with_claude(&app, &mut c);
        c.args(args);
        Terminal::run(c, (80, 24))
    };
    // Nothing typed, nothing made.
    let mut t = start(&["new"]);
    t.wait("What do you want to see?");
    t.press("\n");
    assert_eq!(t.end().code(), Some(0));
    assert!(!t.raw().contains("given:"));
    // Asked for, and left without a drawing.
    let mut t = start(&["new"]);
    t.wait("What do you want to see?");
    t.press("오늘 쓴 비용?\n");
    t.wait("given: 1 /vibemon 오늘 쓴 비용? (");
    t.press("out\n");
    t.wait("There is no new plugin for the terminal.");
    assert_eq!(t.end().code(), Some(0));
    // Drawn, but not for the board.
    let mut t = start(&["new", "fire"]);
    t.wait("given: 1 /vibemon fire (");
    t.press("draw\nout\n");
    t.wait("Put it on your board?");
    t.press("n\n");
    t.wait("The fire has burned for 15 days");
    t.press("q");
    assert_eq!(t.end().code(), Some(0));
    assert!(app.kept.lock().unwrap().is_empty());
    // One there is opens, and one word alone is a name.
    let mut t = start(&["in", "the", "app"]);
    t.wait("vibemon: There is no plugin called “in the app”.");
    assert_eq!(t.end().code(), Some(2));
    let mut t = start(&["fier"]);
    t.wait("There is no plugin called “fier”.");
    t.wait("`vibemon new` makes a new one.");
    assert_eq!(t.end().code(), Some(2));
    assert!(!t.raw().contains("given:"));
}
#[test]
fn what_is_in_the_way_of_a_wish_is_said_before_it() {
    let app = App::new();
    let start = |ready: bool, args: &[&str]| {
        let mut c = program(&app.path());
        let claude = with_claude(&app, &mut c);
        if !ready {
            std::fs::remove_file(claude).unwrap()
        }
        c.args(args);
        Terminal::run(c, (80, 24))
    };
    let mut t = start(true, &["a", "wish"]);
    t.wait("vibemon: Vibemon is not open on this computer.");
    assert_eq!(t.end().code(), Some(1));
    let app = app.clone().open();
    *app.state.lock().unwrap() = State::Signin;
    let mut t = start(true, &["new"]);
    t.wait("You are not signed in to Vibemon.");
    assert_eq!(t.end().code(), Some(1));
    *app.state.lock().unwrap() = State::Ok;
    let mut t = start(false, &["new"]);
    t.wait("Claude Code or Codex draws the plugins, and neither was found here.");
    assert_eq!(t.end().code(), Some(1));
    let skill = app
        .path()
        .with_file_name("home/.claude-work/skills/vibemon/SKILL.md");
    let mut c = program(&app.path());
    with_claude(&app, &mut c);
    std::fs::remove_file(skill).unwrap();
    c.args(["a", "wish"]);
    let mut t = Terminal::run(c, (80, 24));
    t.wait("Claude Code and Codex do not have the command of Vibemon.");
    assert_eq!(t.end().code(), Some(1));
    // Nobody could type to the tool here.
    let out = program(&app.path()).args(["new", "a"]).output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    let out = program(&app.path()).args(["a", "wish"]).output().unwrap();
    assert_eq!(out.status.code(), Some(2));
}
#[test]
fn the_tool_can_be_put_aside_and_taken_up_again() {
    let app = App::new().open();
    let mut shell = Command::new("/bin/bash");
    shell
        .args(["--noprofile", "--norc", "-i"])
        .env("PS1", "ready> ");
    prepare(&mut shell, &app.path());
    with_claude(&app, &mut shell);
    let mut t = Terminal::run(shell, (80, 24));
    t.wait("ready> ");
    t.press(&format!("'{PROGRAM}' a wish\n"));
    t.wait("given: 1 /vibemon a wish (");
    t.press("\x1a");
    t.wait("Stopped");
    t.press("echo still-$((1+1))\n");
    t.wait("still-2");
    t.press("fg\n");
    t.press("draw\n");
    t.wait("drew");
    // By itself, the way Claude Code does it.
    t.press("away\n");
    t.press("echo more-$((1+2))\n");
    t.wait("more-3");
    t.press("fg\n");
    t.wait("again");
    t.press("out\n");
    t.wait("Put it on your board?");
    t.press("n\n");
    t.wait("The fire has burned for 15 days");
    let from = t.raw().len();
    t.press("q");
    t.wait_raw(from, "\x1b[?1049l");
    t.press("echo code-$?\n");
    t.wait("code-0");
    t.press("exit\n");
    t.end();
}
#[test]
fn printing_and_leaving() {
    let app = App::new().open();
    let run = |args: &[&str]| -> Output { program(&app.path()).args(args).output().unwrap() };
    let text = |o: &Output| String::from_utf8(o.stdout.clone()).unwrap();
    // A pipe gets plain words, with and without the switch.
    for args in [&["--once"][..], &[]] {
        let all = run(args);
        assert!(all.status.success() && all.stderr.is_empty());
        let words = text(&all);
        assert!(!words.contains(['\x1b', '\x07']), "{words}");
        assert!(
            words.contains("fire evil]0;owned[2J\n  The fire has burned for 15 days"),
            "{words}"
        );
    }
    let one = run(&["--once", "endless"]);
    assert_eq!(
        (one.status.code(), text(&one).trim()),
        (Some(0), "This one could not be drawn.")
    );
    let list = run(&["list"]);
    assert_eq!(
        text(&list),
        "cost  evil]0;owned[2J  What it cost · on your board\n"
    );
    assert_eq!(
        text(&run(&["--version"])),
        format!("vibemon {}\n", env!("CARGO_PKG_VERSION"))
    );
    assert!(text(&run(&["-h"])).contains("vibemon --once"));
    let wrong = |args: &[&str], code, words: &str| {
        let o = run(args);
        let err = String::from_utf8(o.stderr).unwrap();
        assert_eq!((o.status.code(), o.stdout.len()), (Some(code), 0), "{err}");
        assert!(err.starts_with("vibemon: ") && err.contains(words), "{err}");
    };
    wrong(&["nope"], 2, "There is no plugin called “nope”.");
    wrong(&[&"x".repeat(9000)], 2, "x…”");
    wrong(&["--colour"], 2, "“--colour” is not known here.");
    *app.state.lock().unwrap() = State::Off;
    wrong(&["--once"], 1, "turned off");
    app.close();
    wrong(&["list"], 1, "not open");
    // Nobody reads any more.
    let mut c = program(&app.path());
    let mut child = c
        .arg("--help")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    drop(child.stdout.take());
    let end = child.wait_with_output().unwrap();
    assert!(
        end.stderr.is_empty(),
        "{:?}",
        String::from_utf8_lossy(&end.stderr)
    );
}
#[test]
fn a_picture_in_a_terminal_that_stays() {
    let app = App::new().open();
    let mut c = program(&app.path());
    c.args(["--once", "fire"]);
    let mut t = Terminal::run(c, (80, 24));
    assert_eq!(t.end().code(), Some(0));
    t.wait("The fire has burned for 15 days");
    let raw = t.raw();
    assert!(raw.contains("48;2;") && raw.contains('▀') && !raw.contains("\x1b[?"));
    let mut c = program(&app.path());
    c.env("TERM", "dumb").arg("fire");
    let mut t = Terminal::run(c, (80, 24));
    assert_eq!(t.end().code(), Some(0));
    t.wait("The fire has burned for 15 days");
    assert!(!t.raw().contains('\x1b'));
    // The keys come from somewhere else: a picture, not nothing at all.
    for from in [
        format!("echo q | '{PROGRAM}'"),
        format!("'{PROGRAM}' </dev/null"),
    ] {
        let mut shell = Command::new("/bin/sh");
        shell.arg("-c").arg(format!("{from}; echo code-$?"));
        prepare(&mut shell, &app.path());
        let mut t = Terminal::run(shell, (80, 24));
        assert_eq!(t.end().code(), Some(0));
        t.wait("The fire has burned for 15 days");
        t.wait("code-0");
        assert!(!t.raw().contains("\x1b[?"));
    }
}
