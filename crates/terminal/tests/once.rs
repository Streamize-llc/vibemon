//! The real program without a terminal, on every system: it asks a stand-in for
//! the app over a real socket or pipe and prints what it draws in words. The
//! door to that place is only in a debug build.
#![cfg(debug_assertions)]
use serde_json::json;
use std::{
    path::Path,
    process::{Command, Output, Stdio},
    time::{Duration, Instant},
};
use vibemon_terminal::wire::{Answer, Name, Op, Request, State, Widget};

const COST: &str = include_str!("widgets/cost.js");

fn run(app: &Path, words: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_vibemon-terminal"))
        .args(words)
        .env("VIBEMON_TERMINAL_ENDPOINT", app)
        .stdin(Stdio::null())
        .output()
        .unwrap()
}
fn answer(op: Op) -> Answer {
    let base = Answer {
        v: 1,
        state: State::Ok,
        lang: "ko".into(),
        ..Answer::default()
    };
    match op {
        Op::Names { .. } => Answer {
            names: vec![Name {
                id: "cost".into(),
                title: "비용".into(),
                ask: String::new(),
                placed: true,
            }],
            ..base
        },
        Op::Show { ids, .. } if ids.iter().all(|id| id == "cost") => Answer {
            stamp: "1".into(),
            payload: Some(json!({
                "lang": "ko", "at": 1,
                "money": {"state": "ok", "today": 12.5, "hour": 1, "projects": [{"name": "가격 비교", "usd": 12.5, "text": "$12.50"}]}
            })),
            widgets: vec![Widget {
                id: "cost".into(),
                title: "비용".into(),
                code: COST.into(),
                kept: None,
                placed: true,
            }],
            ..base
        },
        _ => Answer {
            state: State::Unknown,
            ..base
        },
    }
}

#[test]
fn it_asks_the_app_and_prints_what_the_widget_says() {
    // The path of a socket has to be short.
    let mut place = tempfile::Builder::new();
    place.prefix("vbo");
    let dir = if cfg!(unix) {
        place.tempdir_in("/tmp")
    } else {
        place.tempdir()
    };
    let dir = dir.unwrap();
    let app = dir.path().join("app");

    let alone = run(&app, &["--once"]);
    assert_eq!(alone.status.code(), Some(1), "{alone:?}");
    assert!(alone.stdout.is_empty() && !alone.stderr.is_empty());

    let at = app.clone();
    std::thread::spawn(move || {
        crew_platform::serve_many(&at, 4, |raw| {
            let request: Request = serde_json::from_slice(raw).ok()?;
            serde_json::to_vec(&answer(request.op)).ok()
        })
    });
    let until = Instant::now() + Duration::from_secs(20);
    let list = loop {
        let got = run(&app, &["list"]);
        if got.status.success() {
            break got;
        }
        assert!(Instant::now() < until, "{got:?}");
        std::thread::sleep(Duration::from_millis(50));
    };
    let words = |got: &Output| String::from_utf8(got.stdout.clone()).unwrap();
    assert!(words(&list).starts_with("cost"), "{list:?}");

    let cost = run(&app, &["--once", "cost"]);
    assert_eq!(cost.status.code(), Some(0), "{cost:?}");
    // From the records through the engine to the letters of Korean.
    assert!(words(&cost).contains("$12.50"), "{cost:?}");
    assert!(words(&cost).contains("가격 비교"), "{cost:?}");
    assert!(!words(&cost).contains('\u{1b}'), "{cost:?}");

    assert_eq!(run(&app, &["--once", "nothing"]).status.code(), Some(2));
}
