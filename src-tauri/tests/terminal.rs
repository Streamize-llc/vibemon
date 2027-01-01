//! The real program in a terminal nobody sees, and at the other end of the
//! socket the app's real side with a made-up board, the pages of the market
//! and invented records. Only the windows are missing. The door to a socket of
//! the test's own is only in a debug build.
#![cfg(all(unix, debug_assertions))]
// People call their plugins what they like. i18n-ok-start
#[path = "../../crates/terminal/tests/hidden/mod.rs"]
mod hidden;

use buddy::board::{Board, Change, Own, Version, MINE};
use hidden::{given_back, prepare, screen, Terminal, PATIENCE};
use serde_json::{json, Value};
use std::{
    os::unix::net::UnixListener,
    path::PathBuf,
    process::{Command, Output},
    sync::{Arc, Mutex, OnceLock},
    time::{Duration, Instant},
};
use vibemon_desktop::{
    maker,
    terminal::{
        desk::{self, Desk, Host},
        DOTS,
    },
};
use vibemon_terminal::wire::State;

/// The program as it is in the sources now, built the way the app's own copy
/// is. The one that lies there can be older: building the app puts the copy it
/// was given last in that place.
fn program() -> &'static PathBuf {
    static BUILT: OnceLock<PathBuf> = OnceLock::new();
    BUILT.get_or_init(|| {
        let build = ["build", "--locked", "-p", "vibemon-relay", "-p"];
        let built = Command::new(env!("CARGO"))
            .args(build)
            .arg("vibemon-terminal")
            .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/.."))
            .status();
        assert!(built.unwrap().success(), "the program can't be built");
        let here = std::env::current_exe().unwrap();
        here.ancestors().nth(2).unwrap().join("vibemon-terminal")
    })
}

// ---- the app ----------------------------------------------------------------

struct App {
    state: Mutex<Option<State>>,
    board: Mutex<Board>,
    /// Days in a row, which is easy to find on the screen.
    days: Mutex<u32>,
    desk: Arc<Desk>,
    dir: PathBuf,
    _temp: tempfile::TempDir,
}
#[derive(Clone)]
struct There(Arc<App>);
impl Host for There {
    fn state(&self) -> Option<State> {
        *self.0.state.lock().unwrap()
    }
    fn boards(&self, run: &mut dyn FnMut(&mut Board)) -> bool {
        run(&mut self.0.board.lock().unwrap());
        true
    }
    fn kept(&self, came: bool) {
        // A card that is new makes the app look at everything again.
        if came {
            self.0.desk.stale()
        }
    }
    fn ask(&self, wish: &str) -> bool {
        let wish: Value = serde_json::from_str(wish).unwrap();
        let app = self.0.clone();
        // The window answers later and from another thread.
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(20));
            let days = *app.days.lock().unwrap();
            let payload = json!({
                "lang": "en", "today": "2026-12-31", "at": 1, "totalText": "66h",
                "streak": {"days": days, "today": true},
                "projects": [{"name": "framekit", "minutes": 1480, "text": "24h"}],
                "now": [], "waiting": [], "working": 0,
            });
            let answer = json!({"ticket": wish["ticket"], "payload": payload});
            assert!(app.desk.take(&answer.to_string()));
        });
        true
    }
    fn watch(&self, _: &[String]) {}
    fn show(&self, _: Option<&str>) {}
}
impl App {
    /// Not open yet.
    fn new() -> Arc<Self> {
        // The path of a socket has to be short.
        let temp = tempfile::Builder::new().prefix("vbe").tempdir_in("/tmp");
        let temp = temp.unwrap();
        Arc::new(Self {
            state: Mutex::new(Some(State::Ok)),
            board: Mutex::default(),
            days: Mutex::new(12),
            desk: Arc::default(),
            dir: temp.path().join("app"),
            _temp: temp,
        })
    }
    fn open(self: &Arc<Self>) {
        let (dir, desk, host) = (self.dir.clone(), self.desk.clone(), There(self.clone()));
        std::thread::spawn(move || desk::serve(&dir, desk, host));
    }
    /// Open, and somebody can ask.
    fn opened() -> Arc<Self> {
        let app = Self::new();
        app.open();
        app.wait("the app listens", || app.dir.join("crew.sock").exists());
        app
    }
    fn wait(&self, what: &str, there: impl Fn() -> bool) {
        let until = Instant::now() + PATIENCE;
        while !there() {
            assert!(Instant::now() < until, "never: {what}");
            std::thread::sleep(Duration::from_millis(20))
        }
    }
    fn say(&self, state: State) {
        *self.state.lock().unwrap() = Some(state)
    }
    fn put(&self, id: &str) {
        let put = Change::Put {
            board: MINE.into(),
            plugin: id.into(),
            span: 1,
            scope: "all".into(),
            fresh: "now".into(),
            page: maker::shelf(id),
            raw: None,
        };
        self.board.lock().unwrap().change(put, 1).unwrap();
        self.desk.stale()
    }
    fn off(&self, id: &str) {
        let off = Change::Off {
            board: MINE.into(),
            plugin: id.into(),
        };
        self.board.lock().unwrap().change(off, 1).unwrap();
        self.desk.stale()
    }
    /// One the person made. It draws what one of the market draws.
    fn made(&self, id: &str, name: &str, like: &str) {
        self.board.lock().unwrap().own.push(Own {
            id: id.into(),
            name: name.into(),
            versions: vec![Version {
                html: maker::shelf(like).unwrap(),
                free: true,
                ..Version::default()
            }],
            span: 1,
            scope: "all".into(),
            fresh: "now".into(),
            ..Own::default()
        })
    }
    /// What there is to do, and what of it is done.
    fn list(&self) -> Vec<(String, bool)> {
        let board = self.board.lock().unwrap();
        let kept = board.own("todo").and_then(|o| o.kept.clone());
        let list = kept.unwrap_or_default()["list"].as_array().cloned();
        let one = |x: &Value| Some((x["text"].as_str()?.to_owned(), x["done"].as_bool()?));
        list.iter().flatten().filter_map(one).collect()
    }
    fn command(&self, args: &[&str]) -> Command {
        let mut c = Command::new(program());
        prepare(&mut c, &self.dir);
        c.args(args);
        c
    }
    fn terminal(&self, args: &[&str]) -> Terminal {
        Terminal::run(self.command(args), (80, 24))
    }
    fn prints(&self, args: &[&str]) -> (Option<i32>, String, String) {
        let Output {
            status,
            stdout,
            stderr,
        } = self.command(args).output().unwrap();
        let text = |raw| String::from_utf8(raw).unwrap();
        (status.code(), text(stdout), text(stderr))
    }
}
fn gone(t: &Terminal, words: &str) {
    t.until(&format!("end of {words}"), |raw| {
        !screen(raw).contains(words)
    })
}

// ---- the tests -----------------------------------------------------------------

#[test]
fn a_wall_goes_along_with_the_app() {
    let app = App::opened();
    let mut t = app.terminal(&[]);
    // Nothing is on the board yet.
    t.wait("These are to begin with.");
    t.wait("Allowance");
    app.put("campfire");
    app.put("todo");
    gone(&t, "Allowance");
    t.wait("burned for 12 days");
    t.wait("Write down the first thing");
    *app.days.lock().unwrap() = 13;
    app.desk.stale();
    t.wait("burned for 13 days");
    // Paused, what was read stays. Signed out, it goes.
    app.say(State::Paused);
    t.wait("This is from");
    assert!(screen(&t.raw()).contains("burned for 13 days"));
    app.say(State::Signin);
    t.wait("You are not signed in to Vibemon.");
    assert!(!screen(&t.raw()).contains("burned for 13 days"));
    app.say(State::Off);
    t.wait("turned off");
    app.say(State::Ok);
    t.wait("burned for 13 days");
    app.off("campfire");
    gone(&t, "burned for 13 days");
    t.press("q");
    assert_eq!(t.end().code(), Some(0));
    given_back(&t.raw());
}
#[test]
fn an_app_that_starts_while_the_last_one_is_leaving() {
    let app = App::new();
    let mut t = app.terminal(&["campfire"]);
    t.wait("Vibemon is not open on this computer.");
    // The one from before the update takes everything and answers nothing.
    std::fs::create_dir(&app.dir).unwrap();
    let last = UnixListener::bind(app.dir.join("crew.sock")).unwrap();
    app.open();
    std::thread::sleep(Duration::from_millis(1500));
    drop(last);
    t.wait("The fire has burned for 12 days");
    t.press("q");
    assert_eq!(t.end().code(), Some(0));
}
#[test]
fn two_terminals_write_on_one_list() {
    let app = App::opened();
    let (mut one, mut two) = (app.terminal(&["todo"]), app.terminal(&["할 일"]));
    for t in [&one, &two] {
        t.wait("Write down the first thing")
    }
    // It is on no board yet, and both bring it there.
    one.press("abread\rmilk\r");
    two.press("aeggs\rsalt\r");
    app.wait("all four", || app.list().len() == 4);
    for t in [&mut one, &mut two] {
        t.wait("4 things left to do");
        // The line is open for one more, where every letter is one.
        t.wait("Esc back");
        t.press("q");
        t.wait("Something to do: q");
        t.press("\x1b");
        gone(t, "Something to do: q");
    }
    let placed = |board: &Board| {
        board.places[MINE]
            .iter()
            .filter(|t| t.plugin == "todo")
            .count()
    };
    assert_eq!(placed(&app.board.lock().unwrap()), 1);
    // Each ticks one off at the same moment.
    one.press("1");
    two.press("2");
    app.wait("two are done", || {
        app.list().iter().filter(|x| x.1).count() == 2
    });
    for t in [&mut one, &mut two] {
        t.wait("2 of 4 done");
        t.press("q");
        assert_eq!(t.end().code(), Some(0));
    }
    let mut all: Vec<_> = app.list().into_iter().map(|x| x.0).collect();
    all.sort();
    assert_eq!(all, ["bread", "eggs", "milk", "salt"]);
}
#[test]
fn what_is_done_while_the_app_is_away_comes_later() {
    let app = App::opened();
    app.put("todo");
    let mut t = app.terminal(&["todo"]);
    t.wait("Write down the first thing");
    *app.state.lock().unwrap() = None;
    t.press("abread\r\x1b");
    t.wait("Your change waits here until it does.");
    assert!(app.list().is_empty());
    app.say(State::Ok);
    app.wait("it was kept", || app.list() == [("bread".into(), false)]);
    t.wait("Vibemon has your change now.");
    t.press("q");
    assert_eq!(t.end().code(), Some(0));
}
#[test]
fn a_name_is_a_name_whatever_is_in_it() {
    let app = App::opened();
    let names = [
        "my  fire",
        "say \"hi\"",
        "it's",
        "🔥 fire 🔥",
        "$HOME `ls`",
        "list",
        "--once",
    ];
    for (i, name) in names.iter().enumerate() {
        app.made(&format!("m-{i}"), name, "campfire")
    }
    let fire = "The fire has burned for 12 days\n";
    for name in names {
        let (code, out, err) = app.prints(&["--once", "--", name]);
        assert_eq!((code, &*err), (Some(0), ""), "{name}");
        assert!(out.starts_with(fire), "{name}: {out}");
    }
    let (_, list, _) = app.prints(&["list"]);
    for name in names {
        assert!(list.contains(name), "{list}");
    }
    // One that is called like one of the market is meant once it is on the
    // board, in both languages.
    app.made("m-cost", "비용", "campfire");
    assert!(!app.prints(&["--once", "비용"]).1.starts_with(fire));
    app.put("m-cost");
    assert!(app.prints(&["--once", "비용"]).1.starts_with(fire));
    let (code, out, err) = app.prints(&["nothing like it"]);
    assert_eq!((code, &*out), (Some(2), ""));
    assert!(err.contains("There is no plugin called nothing like it"));
}
#[test]
fn a_script_gets_all_fifteen_as_words() {
    let app = App::opened();
    for id in DOTS {
        let (code, out, err) = app.prints(&["--once", id]);
        assert_eq!((code, &*err), (Some(0), ""), "{id}");
        assert!(
            !out.trim().is_empty() && !out.contains("could not"),
            "{id}: {out}"
        );
        assert!(!out.contains('\x1b'), "{id}: {out:?}");
        app.put(id);
    }
    let (code, wall, _) = app.prints(&[]);
    let titles = wall
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with(' '));
    assert_eq!((code, titles.count()), (Some(0), 15), "{wall}");
    *app.state.lock().unwrap() = Some(State::Off);
    let (code, out, err) = app.prints(&["--once"]);
    assert_eq!((code, &*out), (Some(1), ""));
    assert!(err.starts_with("vibemon: "), "{err}");
}
// i18n-ok-end
