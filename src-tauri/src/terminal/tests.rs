// Widgets are found by their names in both languages. i18n-ok-start
use super::{
    desk::{serve, watch, watched, Desk, Host, Pace, FACTS, WATCHED},
    *,
};
use buddy::i18n;
use serde_json::json;
use std::{
    path::Path,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc, Mutex, Weak,
    },
    time::{Duration, Instant},
};
use vibemon_terminal::wire::{Answer, Op, Request, State};

const PAGE: &str = include_str!("fixture.html");
/// The market as it will be: every one of the fifteen is a page. A few say
/// something of their own.
fn shelf(id: &str) -> Option<String> {
    let names = match id {
        "todo" => "['To do', '할 일']",
        "turn" => "['My turn', '차례']",
        "campfire" => "['Campfire', '모닥불']",
        _ => "['Cost', '비용']",
    };
    let page = PAGE.replace("['Cost', '비용']", names);
    let page = match id {
        "campfire" => page.replace("f.totalText", "f.pastDays.length"),
        _ => page,
    };
    // A page of the market that has no dots, and none at all.
    match id {
        "week" => Some("<!doctype html><script>let dots</script>".into()),
        _ => DOTS.contains(&id).then_some(page),
    }
}
fn put_on(board: &mut Board, id: &str) {
    put(board, shelf, id, 1).unwrap()
}
/// One the person made or copied, on their board.
fn made(board: &mut Board, id: &str, name: &str, html: &str) {
    board.own.push(Own {
        id: id.into(),
        name: name.into(),
        versions: vec![buddy::board::Version {
            html: html.into(),
            free: true,
            ..Default::default()
        }],
        span: 1,
        scope: "all".into(),
        fresh: "now".into(),
        ..Own::default()
    });
    put_on(board, id)
}
fn ids(wall: &Wall) -> Vec<&str> {
    wall.widgets.iter().map(|w| &*w.id).collect()
}
fn words(all: &[&str]) -> Vec<String> {
    all.iter().map(|w| (*w).to_owned()).collect()
}

#[test]
fn the_script_and_its_names_are_read_from_the_page() {
    let code = code(PAGE).unwrap();
    assert!(code.starts_with("// A small") && code.ends_with("}))"));
    assert_eq!(said(code, "name"), ["Cost", "비용"]);
    assert_eq!(said(code, "ask")[0], "What today’s tokens would cost");
    // However it is written.
    let page =
        |tag: &str, body: &str| format!("<p>data-dots</p>{tag}{body}</SCRIPT ><script>no</script>");
    let one = page(r#"<SCRIPT type="text/javascript" data-dots>"#, "dots(1)");
    assert_eq!(super::code(&one), Some("dots(1)"));
    for (code, name) in [
        (r#"{ name:["It's","그\"것"] }"#, ["It's", "그\"것"]),
        (r#"{ name: 'Don\'t  stop' }"#, ["Don't stop", "Don't stop"]),
        ("{ name: [`A`,\n  `가`,\n ] }", ["A", "가"]),
        ("{ rename: 1, title: 'x' }", ["", ""]),
        ("{ name }", ["", ""]),
    ] {
        assert_eq!(said(code, "name"), name, "{code}");
    }
    for none in [
        "",
        "<script>dots(1)</script>",
        "<script data-dots>dots(1)",
        "<script data-dots>  </script>",
        "<script data-dotsy>dots(1)</script>",
    ] {
        assert_eq!(super::code(none), None, "{none}");
    }
}

#[test]
fn the_wall_is_the_persons_board_and_a_few_to_begin_with_before_that() {
    let mut board = Board::default();
    let first = wall(&board, shelf, &[]).unwrap();
    assert_eq!(ids(&first), ["turn", "tank", "city", "clock", "campfire"]);
    assert!(!first.note.is_empty() && first.widgets.iter().all(|w| !w.placed));

    put_on(&mut board, "todo");
    made(&mut board, "my-1", "내 불", PAGE);
    made(&mut board, "my-2", "Plain", "<p>no dots</p>");
    put_on(&mut board, "cost");
    let mine = wall(&board, shelf, &[]).unwrap();
    assert_eq!(ids(&mine), ["todo", "my-1", "cost"]);
    assert!(mine.note.is_empty() && mine.widgets.iter().all(|w| w.placed));
    // Theirs goes by the name they gave it.
    assert_eq!(mine.widgets[1].title(Lang::En), "내 불");
    assert_eq!(mine.widgets[0].title(Lang::Ko), "할 일");
    // More than a terminal gets at once is said, not left out in silence.
    let mut full = board.clone();
    for i in 0..MOST {
        made(&mut full, &format!("more-{i}"), "One more", PAGE)
    }
    let first = wall(&full, shelf, &[]).unwrap();
    assert_eq!(first.widgets.len(), MOST);
    assert!(
        first.note.contains("first 24 of your board"),
        "{}",
        first.note
    );
    // A phone or a team is not this wall.
    board.places.insert("t-1".into(), vec![Default::default()]);
    assert_eq!(wall(&board, shelf, &[]).unwrap(), mine);
}

#[test]
fn a_widget_is_found_by_its_id_or_by_a_name_in_either_language() {
    let mut board = Board::default();
    let one = |board: &Board, word: &str| find(board, shelf, word).map(|f| f.id);
    for (word, id) in [
        ("todo", "todo"),
        (" ToDo ", "todo"),
        ("할일", "todo"),
        ("할 일", "todo"),
        ("MY TURN", "turn"),
        ("차례", "turn"),
        ("비용", "cost"),
    ] {
        assert_eq!(one(&board, word).as_deref(), Some(id), "{word}");
    }
    for word in ["", "  ", "week", "nothing", "../todo", "to"] {
        assert_eq!(one(&board, word), None, "{word}");
    }
    // Their own of the same name is meant when it is the one on the board.
    made(&mut board, "my-1", "할 일", PAGE);
    assert_eq!(one(&board, "할 일").as_deref(), Some("my-1"));
    assert_eq!(one(&board, "todo").as_deref(), Some("todo"));

    // The same one twice is shown once, in the order they were asked for.
    let two = wall(&board, shelf, &words(&["비용", "todo", "cost"])).unwrap();
    assert_eq!(ids(&two), ["cost", "todo"]);
    let why = wall(&board, shelf, &words(&["cost", "rain"])).unwrap_err();
    assert!(why.note.contains("rain") && !why.inside, "{why:?}");
    made(&mut board, "my-2", "Plain", "<p>no dots</p>");
    let why = wall(&board, shelf, &words(&["plain"])).unwrap_err();
    assert!(why.note.contains("Plain") && why.inside, "{why:?}");
}

#[test]
fn what_is_kept_comes_to_the_board_first_and_joins_what_changed_meanwhile() {
    let mut board = Board::default();
    let list =
        |ids: &[&str]| json!({"list": ids.iter().map(|i| json!({"id": i})).collect::<Vec<_>>()});
    let first = keep(&mut board, shelf, "todo", None, list(&["a"]), 5).unwrap();
    assert_eq!((first.kept, first.placed), (Some(list(&["a"])), true));
    assert!(first.changed && !first.note.is_empty());
    let tile = board.places[MINE].last().unwrap();
    assert_eq!(
        (&*tile.plugin, &*tile.scope, &*tile.fresh),
        ("todo", "all", "now")
    );
    // Said once.
    let base = Some(list(&["a"]));
    let next = keep(
        &mut board,
        shelf,
        "todo",
        base.clone(),
        list(&["a", "b"]),
        6,
    )
    .unwrap();
    assert!(next.changed && next.note.is_empty());
    // The phone added one since.
    let other = keep(
        &mut board,
        shelf,
        "todo",
        base.clone(),
        list(&["a", "c"]),
        7,
    )
    .unwrap();
    let all = other.kept.unwrap()["list"].to_string();
    assert!(["a", "b", "c"].iter().all(|i| all.contains(i)), "{all}");
    let kept = board.own("todo").unwrap().kept.clone();
    let same = keep(
        &mut board,
        shelf,
        "todo",
        kept.clone(),
        kept.clone().unwrap(),
        8,
    )
    .unwrap();
    assert!(!same.changed);

    // Too much, or not what a widget keeps: what there is stays.
    let much = json!({"text": "x".repeat(buddy::board::KEPT)});
    for wrong in [much.clone(), json!([1]), json!("x"), json!(null)] {
        let no = keep(&mut board, shelf, "todo", base.clone(), wrong, 9).unwrap();
        assert!(!no.changed && !no.note.is_empty());
        assert_eq!(no.kept, kept);
    }
    // And nothing comes to the board for it.
    let no = keep(&mut board, shelf, "cost", None, much, 9).unwrap();
    assert!(!no.placed && !no.note.is_empty() && !placed(&board, "cost"));
    assert_eq!(keep(&mut board, shelf, "nothing", None, json!({}), 9), None);
    assert_eq!(keep(&mut board, shelf, "week", None, json!({}), 9), None);

    // A full board says so.
    let tiles = board.places.get_mut(MINE).unwrap();
    for i in tiles.len()..40 {
        tiles.push(buddy::board::Tile {
            plugin: format!("x{i}"),
            ..Default::default()
        })
    }
    let full = keep(&mut board, shelf, "cost", None, json!({"a": 1}), 9).unwrap();
    assert!(!full.placed && !full.note.is_empty());
    assert!(board.own("cost").is_none());
}

#[test]
fn a_widget_that_was_taken_off_comes_back_the_way_it_was() {
    let mut board = Board::default();
    made(&mut board, "my-1", "Mine", PAGE);
    board.own[0].span = 2;
    let off = Change::Off {
        board: MINE.into(),
        plugin: "my-1".into(),
    };
    board.change(off, 1).unwrap();
    let back = keep(&mut board, shelf, "my-1", None, json!({"a": 1}), 2).unwrap();
    assert!(back.placed && board.places[MINE].last().unwrap().span == 2);
    assert_eq!(board.own("my-1").unwrap().shown, Some(0));
}

#[test]
fn who_is_looked_at_is_forgotten_twenty_seconds_later() {
    let mut list = Vec::new();
    assert!(watch(&mut list, &words(&["cost", "todo"]), 100));
    assert!(!watch(&mut list, &words(&["cost"]), 110));
    assert_eq!(watched(&list, 119), ["cost", "todo"]);
    assert_eq!(watched(&list, 100 + WATCHED), ["cost"]);
    assert!(watched(&list, 110 + WATCHED).is_empty());
    assert!(watch(&mut list, &words(&["todo"]), 200));
    assert_eq!(list.len(), 1);
}

// ---- the whole way, over the socket ------------------------------------------

/// The app without its windows.
#[derive(Default)]
struct App {
    state: Mutex<Option<State>>,
    board: Mutex<Board>,
    /// Every question the window got.
    asked: Mutex<Vec<Value>>,
    /// What the window does with one.
    window: Mutex<Option<Window>>,
    watching: Mutex<Vec<String>>,
    shown: Mutex<Vec<Option<String>>>,
    kept: Mutex<Vec<bool>>,
    locked: AtomicBool,
    desk: Weak<Desk>,
}
type Window = Arc<dyn Fn(&Desk, &str) + Send + Sync>;
#[derive(Clone)]
struct There(Arc<App>);
impl Host for There {
    fn state(&self) -> Option<State> {
        *self.0.state.lock().unwrap()
    }
    fn boards(&self, run: &mut dyn FnMut(&mut Board)) -> bool {
        if self.0.locked.load(Ordering::Acquire) {
            return false;
        }
        run(&mut self.0.board.lock().unwrap());
        true
    }
    fn kept(&self, came: bool) {
        self.0.kept.lock().unwrap().push(came)
    }
    fn ask(&self, wish: &str) -> bool {
        let wish: Value = serde_json::from_str(wish).unwrap();
        let ticket = wish["ticket"].as_str().unwrap().to_owned();
        self.0.asked.lock().unwrap().push(wish);
        let (window, desk) = (self.0.window.lock().unwrap().clone(), self.0.desk.upgrade());
        // The real window answers from another thread, too.
        std::thread::spawn(move || {
            if let (Some(window), Some(desk)) = (window, desk) {
                window(&desk, &ticket)
            }
        });
        true
    }
    fn watch(&self, ids: &[String]) {
        *self.0.watching.lock().unwrap() = ids.to_vec()
    }
    fn show(&self, record: Option<&str>) {
        self.0.shown.lock().unwrap().push(record.map(Into::into))
    }
    fn shelf(&self) -> Shelf {
        shelf
    }
}
fn records(n: i64) -> Value {
    json!({"lang": "en", "today": "2026-07-10", "at": n, "totalText": format!("{n}h"),
        "days": [], "projects": [{"name": "app", "minutes": 90, "text": "1h 30m"}],
        "now": [{"title": "One", "open": "4:9f2c"}], "working": 1,
        "pastDays": [{"date": "2026-07-09"}], "asks": [{"words": "again"}],
        "sessions": [{"summary": "not for a terminal"}], "agreed": {}, "readText": "x"})
}
fn hand(desk: &Desk, ticket: &str, payload: Value) -> bool {
    desk.take(&json!({"ticket": ticket, "payload": payload}).to_string())
}

struct Run {
    app: Arc<App>,
    desk: Arc<Desk>,
    dir: PathBuf,
    _temp: tempfile::TempDir,
}
impl Run {
    fn new(pace: Pace) -> Self {
        // A socket's path has to be short.
        let mut place = tempfile::Builder::new();
        let place = place.prefix("vt");
        let temp = if cfg!(unix) {
            place.tempdir_in("/tmp")
        } else {
            place.tempdir()
        };
        let temp = temp.unwrap();
        let dir = temp.path().join("t");
        let desk = Arc::new(Desk::new(pace));
        let app = Arc::new(App {
            state: Mutex::new(Some(State::Ok)),
            desk: Arc::downgrade(&desk),
            ..App::default()
        });
        let (at, on, host) = (dir.clone(), desk.clone(), There(app.clone()));
        std::thread::spawn(move || serve(&at, on, host));
        let run = Self {
            app,
            desk,
            dir,
            _temp: temp,
        };
        run.window(|desk, ticket| {
            hand(desk, ticket, records(1));
        });
        let until = Instant::now() + Duration::from_secs(30);
        while run.raw(&json!({"v": 9})).is_none() {
            assert!(Instant::now() < until, "nobody listens");
            std::thread::sleep(Duration::from_millis(5))
        }
        run
    }
    fn quick() -> Self {
        Self::new(Pace {
            rest: Duration::from_millis(40),
            old: Duration::from_secs(60),
            wait: Duration::from_millis(3_000),
            again: Duration::from_millis(120),
            lost: Duration::from_secs(5),
        })
    }
    fn window(&self, does: impl Fn(&Desk, &str) + Send + Sync + 'static) {
        *self.app.window.lock().unwrap() = Some(Arc::new(does))
    }
    fn say(&self, state: Option<State>) {
        *self.app.state.lock().unwrap() = state
    }
    fn asked(&self) -> usize {
        self.app.asked.lock().unwrap().len()
    }
    /// Readings. On a busy computer the window is told twice about one.
    fn tickets(&self) -> usize {
        let asked = self.app.asked.lock().unwrap();
        let all: std::collections::BTreeSet<_> =
            asked.iter().map(|a| a["ticket"].to_string()).collect();
        all.len()
    }
    fn raw(&self, request: &Value) -> Option<Answer> {
        ask(&self.dir, request.to_string().as_bytes())
    }
    fn op(&self, op: Op) -> Answer {
        let request = serde_json::to_vec(&Request::new(op)).unwrap();
        // On a busy computer the program asks again as well.
        let until = Instant::now() + Duration::from_secs(30);
        loop {
            if let Some(answer) = ask(&self.dir, &request) {
                return answer;
            }
            assert!(Instant::now() < until, "an answer");
        }
    }
    fn show(&self, ids: &[&str], have: &str) -> Answer {
        self.op(Op::Show {
            ids: words(ids),
            have: have.into(),
        })
    }
    fn rest(&self) {
        std::thread::sleep(Duration::from_millis(60))
    }
}
/// What the program in the terminal does.
fn ask(dir: &Path, request: &[u8]) -> Option<Answer> {
    let raw = os::exchange_wide(dir, request).ok()?;
    Some(serde_json::from_slice(&raw).unwrap())
}

#[test]
fn a_terminal_gets_the_records_once_and_then_only_what_changed() {
    let run = Run::quick();
    let first = run.show(&["비용", "todo"], "");
    assert_eq!((first.v, first.state), (1, State::Ok));
    let payload = first.payload.unwrap();
    assert_eq!(payload["totalText"], "1h");
    assert_eq!(payload["at"], 1);
    // Only the fields that were agreed on, and none a widget did not ask for.
    for gone in ["sessions", "agreed", "readText", "pastDays", "asks"] {
        assert!(payload.get(gone).is_none(), "{gone}");
    }
    let all: Vec<_> = first.widgets.iter().map(|w| (&*w.id, &*w.title)).collect();
    assert_eq!(all, [("cost", "Cost"), ("todo", "To do")]);
    assert!(first.widgets.iter().all(|w| w.code.contains("dots((")));
    assert_eq!(*run.app.watching.lock().unwrap(), ["cost", "todo"]);
    assert_eq!(run.tickets(), 1);
    assert_eq!(run.app.asked.lock().unwrap()[0]["days"], false);

    // Nothing changed: the window is left alone.
    run.rest();
    let same = run.show(&["cost", "todo"], &first.stamp);
    assert_eq!((same.payload, &same.stamp), (None, &first.stamp));
    assert!(same.widgets.len() == 2 && same.widgets.iter().all(|w| w.code.is_empty()));
    assert_eq!(run.tickets(), 1);

    // Read again with nothing new in it but the time.
    run.window(|desk, ticket| {
        let mut later = records(1);
        later["at"] = json!(99);
        hand(desk, ticket, later);
    });
    run.desk.stale();
    assert_eq!(run.show(&["cost", "todo"], &first.stamp).payload, None);
    assert_eq!(run.tickets(), 2);

    // Something new: the records again, but not the scripts.
    run.window(|desk, ticket| {
        hand(desk, ticket, records(2));
    });
    run.desk.stale();
    run.rest();
    let new = run.show(&["cost", "todo"], &first.stamp);
    assert_eq!(new.payload.unwrap()["totalText"], "2h");
    assert_ne!(new.stamp, first.stamp);
    assert!(new.widgets.iter().all(|w| w.code.is_empty()));
    // Another widget: its script comes, too.
    let other = run.show(&["turn"], &new.stamp);
    assert!(other.payload.is_some() && other.widgets[0].code.contains("My turn"));
}

#[test]
fn older_days_and_what_was_typed_come_only_to_a_widget_that_shows_them() {
    let run = Run::quick();
    let fire = run.show(&["campfire"], "").payload.unwrap();
    assert!(fire.get("pastDays").is_some() && fire.get("asks").is_none());
    assert_eq!(run.app.asked.lock().unwrap()[0]["days"], true);
    let asks = PAGE.replace("f.projects", "f.asks");
    made(&mut run.app.board.lock().unwrap(), "my-1", "Again", &asks);
    let mine = run.show(&["again"], "").payload.unwrap();
    assert!(mine.get("asks").is_some() && mine.get("pastDays").is_none());
    // One reading holds what both need.
    run.rest();
    run.show(&["campfire"], "");
    run.show(&["again"], "");
    assert_eq!(run.tickets(), 2);
}

#[test]
fn many_terminals_are_answered_from_one_reading() {
    let run = Run::quick();
    run.window(|desk, ticket| {
        std::thread::sleep(Duration::from_millis(200));
        hand(desk, ticket, records(1));
    });
    std::thread::scope(|all| {
        let each: Vec<_> = (0..20)
            .map(|_| all.spawn(|| run.show(&["cost"], "")))
            .collect();
        for one in each {
            let answer = one.join().unwrap();
            assert_eq!(answer.state, State::Ok);
            assert!(answer.payload.is_some());
        }
    });
    assert_eq!(run.tickets(), 1);
}

#[test]
fn changes_in_a_row_are_read_together() {
    let run = Run::new(Pace {
        rest: Duration::from_millis(400),
        ..Pace::default()
    });
    let began = Instant::now();
    let mut n = 0;
    // A slow computer needs longer for as many.
    while n <= 10 || began.elapsed() < Duration::from_millis(1000) {
        run.desk.stale();
        assert_eq!(run.show(&["cost"], "").state, State::Ok);
        n += 1;
        std::thread::sleep(Duration::from_millis(10))
    }
    let most = began.elapsed().as_millis() as usize / 400 + 2;
    let asked = run.asked();
    assert!((2..=most).contains(&asked), "{n} {asked}");
}

#[test]
fn a_reading_is_done_again_after_a_while_although_nothing_changed() {
    let run = Run::new(Pace {
        rest: Duration::from_millis(10),
        old: Duration::from_millis(2_000),
        ..Pace::default()
    });
    let first = run.show(&["cost"], "");
    run.show(&["cost"], &first.stamp);
    assert_eq!(run.tickets(), 1);
    std::thread::sleep(Duration::from_millis(2_050));
    assert_eq!(run.show(&["cost"], &first.stamp).payload, None);
    assert_eq!(run.tickets(), 2);
}

#[test]
fn a_window_that_is_slow_reloading_or_wrong_is_no_harm() {
    let run = Run::quick();
    // It never answers.
    run.window(|_, _| {});
    let began = Instant::now();
    assert_eq!(run.show(&["cost"], "").state, State::Busy);
    assert!(began.elapsed() < Duration::from_secs(8));
    // It was asked again, by the same ticket: it may have been reloading.
    let tickets: Vec<Value> = run.app.asked.lock().unwrap().clone();
    assert!(tickets.len() > 2 && tickets.iter().all(|t| t == &tickets[0]));

    // It comes back while a terminal waits.
    let tries = Arc::new(AtomicUsize::new(0));
    let counted = tries.clone();
    run.window(move |desk, ticket| {
        if counted.fetch_add(1, Ordering::AcqRel) >= 2 {
            hand(desk, ticket, records(1));
        }
    });
    assert_eq!(run.show(&["cost"], "").state, State::Ok);
    assert!(tries.load(Ordering::Acquire) >= 3);

    // Nobody waits for these, or they are no records.
    assert!(hand(&run.desk, "old", records(7)));
    for wrong in [
        "",
        "no",
        "[]",
        r#"{"ticket": "old"}"#,
        r#"{"ticket": "old", "payload": {"lang": "en"}}"#,
        r#"{"ticket": "old", "payload": [1]}"#,
        r#"{"ticket": "old", "payload": {}, "more": 1}"#,
        &json!({"ticket": "old", "payload": {"lang": "en", "today": "", "at": 1, "days": "x"}})
            .to_string(),
        &format!(
            r#"{{"ticket": "old", "payload": null, "x": "{}"}}"#,
            "x".repeat(FACTS)
        ),
    ] {
        assert!(!run.desk.take(wrong), "{}", &wrong[..wrong.len().min(80)]);
    }
    let still = run.show(&["cost"], "");
    assert_eq!(still.payload.unwrap()["totalText"], "1h");

    // It gives up: the next terminal asks anew and gets an answer.
    let tries = AtomicUsize::new(0);
    run.window(move |desk, ticket| {
        let first = tries.fetch_add(1, Ordering::AcqRel) == 0;
        hand(desk, ticket, if first { Value::Null } else { records(3) });
    });
    run.desk.stale();
    run.rest();
    let answer = run.show(&["cost"], "");
    assert_eq!(answer.payload.unwrap()["totalText"], "3h");
}

#[test]
fn the_app_says_what_is_in_the_way() {
    let run = Run::quick();
    run.show(&["cost"], "");
    for state in [State::Signin, State::Setup, State::Update, State::Off] {
        run.say(Some(state));
        for op in [
            Op::Show {
                ids: vec![],
                have: String::new(),
            },
            Op::Names { of: String::new() },
            Op::Keep {
                id: "todo".into(),
                kept: json!({}),
                base: None,
            },
        ] {
            let answer = run.op(op);
            assert_eq!((answer.state, answer.payload), (state, None));
            assert!(answer.widgets.is_empty() && answer.lang == i18n::lang().code());
        }
    }
    // The window can say it itself, unless the switch is off.
    assert_eq!(
        run.op(Op::Open {
            id: "4:9f2c".into()
        })
        .state,
        State::Off
    );
    assert!(run.app.shown.lock().unwrap().is_empty());
    run.say(Some(State::Signin));
    assert_eq!(
        run.op(Op::Open {
            id: "4:9f2c".into()
        })
        .state,
        State::Ok
    );
    assert_eq!(*run.app.shown.lock().unwrap(), [None]);
    // Paused, nothing is read, but the names are known and a list goes on.
    run.say(Some(State::Paused));
    assert_eq!(run.show(&[], "").state, State::Paused);
    assert_eq!(run.op(Op::Names { of: String::new() }).names.len(), 15);
    // Nothing of before is left after that.
    run.say(Some(State::Ok));
    let before = run.tickets();
    run.show(&["cost"], "");
    assert_eq!(run.tickets(), before + 1);
    // The app is closing.
    run.say(None);
    assert_eq!(run.raw(&json!({"v": 1, "op": "names"})), None);
}

#[test]
fn a_record_is_opened_only_when_a_widget_could_have_shown_it() {
    let run = Run::quick();
    run.show(&["cost"], "");
    for id in ["4:9f2c", "4:other", "", "../x"] {
        assert_eq!(run.op(Op::Open { id: id.into() }).state, State::Ok);
    }
    let shown = run.app.shown.lock().unwrap().clone();
    assert_eq!(shown, [Some("4:9f2c".into()), None, None, None]);
}

#[test]
fn names_and_what_is_kept_go_through() {
    let run = Run::quick();
    let mut board = Board::default();
    made(&mut board, "my-1", "Mine", PAGE);
    made(&mut board, "my-2", "Plain", "<p>no dots</p>");
    *run.app.board.lock().unwrap() = board;
    let names = run.op(Op::Names { of: String::new() }).names;
    let all: Vec<_> = names.iter().map(|n| &*n.id).collect();
    assert_eq!(all, [&DOTS[..], &["my-1"]].concat());
    assert_eq!((&*names[6].title, names[6].placed), ("To do", false));
    assert!(names[15].placed && !names[15].ask.is_empty());

    let keep = |id: &str, kept: Value| {
        run.op(Op::Keep {
            id: id.into(),
            kept,
            base: None,
        })
    };
    let kept = json!({"list": [{"id": "가"}]});
    let first = keep("todo", kept.clone());
    assert_eq!((first.kept, first.placed), (Some(kept.clone()), true));
    assert!(!first.note.is_empty());
    assert_eq!(*run.app.kept.lock().unwrap(), [true]);
    // The same again is nothing new.
    assert!(keep("todo", kept.clone()).note.is_empty());
    assert_eq!(run.app.kept.lock().unwrap().len(), 1);
    keep("todo", json!({"list": [{"id": "가"}, {"id": "b"}]}));
    assert_eq!(*run.app.kept.lock().unwrap(), [true, false]);
    let kept = json!({"list": [{"id": "가"}, {"id": "b"}]});
    let shown = run.show(&["todo"], "");
    assert_eq!(shown.widgets[0].kept, Some(kept));
    assert_eq!(keep("nothing", json!({})).state, State::Unknown);
    let unknown = run.show(&["rain"], "");
    assert!(unknown.state == State::Unknown && unknown.note.contains("rain"));
    // The store can't be opened.
    run.app.locked.store(true, Ordering::Release);
    assert_eq!(keep("todo", json!({})).state, State::Busy);
    assert_eq!(run.show(&["todo"], "").state, State::Busy);
}

#[test]
fn a_draft_is_found_by_its_name_and_comes_to_the_board_when_told() {
    let run = Run::quick();
    let mut board = Board::default();
    made(&mut board, "my-1", "오늘 비용", PAGE);
    made(&mut board, "my-2", "Plain one", "<p>no dots</p>");
    let off = Change::Off {
        board: MINE.into(),
        plugin: "my-1".into(),
    };
    board.change(off, 1).unwrap();
    *run.app.board.lock().unwrap() = board;
    let of = |word: &str| run.op(Op::Names { of: word.into() });
    let one = of("오늘  비용").names;
    assert_eq!((one.len(), &*one[0].id, one[0].placed), (1, "my-1", false));
    assert_eq!(&*of("할 일").names[0].id, "todo");
    // A wish goes by no name, and one for the app only is not a wish.
    let wish = of("오늘 쓴 비용 보여줘");
    assert_eq!((wish.state, wish.inside), (State::Unknown, false));
    assert!(wish.names.is_empty());
    let page = of("plain one");
    assert_eq!((page.state, page.inside), (State::Unknown, true));

    let place = |id: &str| run.op(Op::Place { id: id.into() });
    let on = |id: &str| of(id).names[0].placed;
    assert!(place("my-1").placed && on("my-1"));
    assert_eq!(*run.app.kept.lock().unwrap(), [true]);
    let tile = run.app.board.lock().unwrap().places[MINE].last().cloned();
    assert!(tile.is_some_and(|t| t.plugin == "my-1" && t.raw));
    // Once is enough.
    assert!(place("my-1").placed);
    assert_eq!(run.app.kept.lock().unwrap().len(), 1);
    assert_eq!(place("my-2").state, State::Unknown);
    assert_eq!(place("../todo").state, State::Unknown);
    // No room is said, and nothing else changes.
    let mut board = Board::default();
    made(&mut board, "my-1", "Mine", PAGE);
    let tile = board.places[MINE][0].clone();
    let others = (0..).map(|i| buddy::board::Tile {
        plugin: format!("other-{i}"),
        ..tile.clone()
    });
    // As many as a board holds.
    let many = others.take(40).collect();
    board.places.insert(MINE.into(), many);
    *run.app.board.lock().unwrap() = board;
    let no = place("my-1");
    assert!(no.state == State::Ok && !no.placed && !no.note.is_empty());
    assert_eq!(run.app.kept.lock().unwrap().len(), 1);
    run.say(Some(State::Off));
    assert_eq!(place("my-1").state, State::Off);
}

#[test]
fn a_question_that_is_none_does_no_harm() {
    let run = Run::quick();
    for garbage in [
        &b"\0\xff\xfe"[..],
        b"{",
        b"[]",
        b"null",
        br#"{"op":"show"}"#,
        br#"{"v":"1"}"#,
    ] {
        assert!(os::exchange_wide(&run.dir, garbage).is_err());
    }
    assert!(os::exchange_wide(&run.dir, &vec![b' '; os::WIDE_PACKET + 1]).is_err());
    let deep = "[".repeat(200_000);
    assert!(os::exchange_wide(&run.dir, deep.as_bytes()).is_err());
    // From a later program.
    for later in [json!({"v": 2, "op": "show"}), json!({"v": 1, "op": "sing"})] {
        assert_eq!(run.raw(&later).unwrap().state, State::Newer);
    }
    let many: Vec<&str> = std::iter::repeat_n("cost", MOST + 1).collect();
    assert_eq!(run.show(&many, "").state, State::Unknown);
    assert_eq!(run.show(&[&"x".repeat(5000)], "").state, State::Unknown);
    assert_eq!(run.asked(), 0);
    assert_eq!(run.show(&["cost"], "no stamp of ours").state, State::Ok);
}
// i18n-ok-end
