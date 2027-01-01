//! A terminal without a socket: the test hands over what the program would
//! send, tells the window when it is asked for the records, and asks again.
use buddy::{board::Board, state::Terminal, Store};
use serde_json::{json, Value};
use std::{
    sync::{Mutex, OnceLock, PoisonError},
    time::Duration,
};
use vibemon_desktop::{
    maker,
    terminal::{
        code,
        desk::{Desk, Host, Pace},
        Shelf, DOTS,
    },
};
use vibemon_terminal::wire::State;

static DESK: Mutex<Option<Desk>> = Mutex::new(None);
/// How the switch answers, as a test sets it.
static MADE: Mutex<Option<Result<Terminal, String>>> = Mutex::new(None);

pub fn reset() {
    *DESK.lock().unwrap() = None;
    *MADE.lock().unwrap() = None;
}
/// Says how the switch goes from now on.
pub fn stage(view: &Value) {
    *MADE.lock().unwrap() = Some(match view["fails"].as_str() {
        Some(why) => Err(why.into()),
        None => serde_json::from_value(view.clone()).map_err(|e| e.to_string()),
    });
}
/// The switch, without this computer's folders.
pub fn switch(on: bool) -> Result<Terminal, String> {
    let usual = Terminal {
        on: true,
        link: format!("{}/.local/bin/vibemon", vibemon_desktop::sample::HOME),
        ..Terminal::default()
    };
    if !on {
        return Ok(Terminal::default());
    }
    MADE.lock().unwrap().clone().unwrap_or(Ok(usual))
}

/// The market's page, or one like it where this version has none.
fn shelf(id: &str) -> Option<String> {
    let page = maker::shelf(id).filter(|p| code(p).is_some());
    let same = || {
        let page = include_str!("../../src/terminal/fixture.html");
        match id {
            "cost" => page.into(),
            _ => page.replace("name: ['Cost', '비용']", &format!("name: '{id}'")), // i18n-ok
        }
    };
    page.or_else(|| DOTS.contains(&id).then(same))
}

/// The app for the length of one question.
struct App {
    state: State,
    board: Mutex<Board>,
    wish: OnceLock<String>,
    watched: Mutex<Vec<String>>,
    shown: Mutex<Option<Option<String>>>,
}
impl Host for App {
    fn state(&self) -> Option<State> {
        Some(self.state)
    }
    fn boards(&self, run: &mut dyn FnMut(&mut Board)) -> bool {
        run(&mut self.board.lock().unwrap());
        true
    }
    fn kept(&self, _: bool) {}
    fn ask(&self, wish: &str) -> bool {
        let _ = self.wish.set(wish.into());
        true
    }
    fn watch(&self, ids: &[String]) {
        *self.watched.lock().unwrap() = ids.to_vec()
    }
    fn show(&self, record: Option<&str>) {
        *self.shown.lock().unwrap() = Some(record.map(Into::into))
    }
    fn shelf(&self) -> Shelf {
        shelf
    }
}
fn quick() -> Desk {
    // The window answers after this question was given up.
    Desk::new(Pace {
        rest: Duration::ZERO,
        wait: Duration::from_millis(20),
        ..Pace::default()
    })
}

/// Gives back the answer, and what the window was asked for on the way.
pub fn ask(store: &mut Store, request: &Value) -> Value {
    let app = App {
        state: if !store.terminal.on {
            State::Off
        } else if store.paused {
            State::Paused
        } else {
            State::Ok
        },
        board: Mutex::new(std::mem::take(&mut store.board)),
        wish: OnceLock::new(),
        watched: Mutex::default(),
        shown: Mutex::default(),
    };
    let raw = {
        let mut desk = DESK.lock().unwrap();
        let desk = desk.get_or_insert_with(quick);
        // Every question here may come after something changed.
        if request["stale"] == true {
            desk.stale()
        }
        desk.answer(&app, request.to_string().as_bytes())
    };
    store.board = app
        .board
        .into_inner()
        .unwrap_or_else(PoisonError::into_inner);
    let answer: Value = raw
        .and_then(|raw| serde_json::from_slice(&raw).ok())
        .unwrap_or_default();
    json!({
        "answer": answer,
        "wish": app.wish.get(),
        "watched": *app.watched.lock().unwrap(),
        "shown": *app.shown.lock().unwrap(),
    })
}
/// The records as the window handed them over.
pub fn facts(value: &str) -> Result<Value, String> {
    let mut desk = DESK.lock().unwrap();
    if desk.get_or_insert_with(quick).take(value) {
        Ok(Value::Null)
    } else {
        Err("Not the records a terminal gets.".into())
    }
}
