//! Answers terminals. The records come from the app's hidden work window,
//! which reads them the way it reads them for a card. It is asked only while a
//! terminal asks, only after something changed, once for every terminal that
//! waits and at most once a second.
use super::*;
use buddy::i18n;
use serde::Deserialize;
use serde_json::{json, Map};
use std::{
    path::Path,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Condvar, Mutex, MutexGuard, OnceLock,
    },
    time::{Duration, Instant},
};
use uuid::Uuid;
use vibemon_terminal::wire::{Answer, Op, Request, State, VERSION};

/// How many terminals are answered at the same time.
const AT_ONCE: usize = 32;
/// How long a widget counts as watched after it was last asked for, in
/// seconds. What is only read for a widget goes on as long.
pub const WATCHED: i64 = 20;
const STILL: Duration = Duration::from_secs(WATCHED as u64);
/// The largest set of records the window may hand over.
pub const FACTS: usize = 4 * 1024 * 1024;
/// The longest id or name that is looked up, in letters.
const WORD: usize = 120;

/// What the app is asked for. The real one is in `shell/terminal.rs`; the
/// tests have one without windows.
pub trait Host: Send + Sync + 'static {
    /// Whether widgets can be shown, and otherwise why not. Nothing at all
    /// while the app is closing.
    fn state(&self) -> Option<State>;
    /// Runs on the person's boards. False when they can't be read.
    fn boards(&self, run: &mut dyn FnMut(&mut Board)) -> bool;
    /// What a widget keeps was changed: save it and tell the screens. `came`
    /// when it is new on the board.
    fn kept(&self, came: bool);
    /// Tells the work window to read the records.
    fn ask(&self, wish: &str) -> bool;
    /// These are being looked at.
    fn watch(&self, ids: &[String]);
    /// Shows the work window, at this record if there is one.
    fn show(&self, record: Option<&str>);
    /// Where the pages of the market come from.
    fn shelf(&self) -> Shelf {
        maker::shelf
    }
}

/// Notes who is looked at until when. Says whether one of them was not before.
pub fn watch(list: &mut Vec<(String, i64)>, ids: &[String], now: i64) -> bool {
    list.retain(|(_, until)| *until > now);
    let mut fresh = false;
    for id in ids {
        match list.iter_mut().find(|(known, _)| known == id) {
            Some(row) => row.1 = now + WATCHED,
            None => {
                fresh = true;
                list.push((id.clone(), now + WATCHED))
            }
        }
    }
    fresh
}
pub fn watched(list: &[(String, i64)], now: i64) -> Vec<String> {
    let on = list.iter().filter(|(_, until)| *until > now);
    on.map(|(id, _)| id.clone()).collect()
}

// ---- the records -------------------------------------------------------------

/// What of the records is only read for a widget that shows it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Wish {
    days: bool,
    asks: bool,
}
impl Wish {
    fn of(widgets: &[Found]) -> Self {
        Self {
            days: widgets.iter().any(Found::days),
            asks: widgets.iter().any(Found::asks),
        }
    }
    fn and(self, other: Self) -> Self {
        Self {
            days: self.days || other.days,
            asks: self.asks || other.asks,
        }
    }
    fn covers(self, other: Self) -> bool {
        self.and(other) == self
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Shape {
    Text,
    Number,
    List,
    Object,
}
/// Everything a terminal gets of the records. The rest never goes there, also
/// when the window hands it over.
const FIELDS: [(&str, Shape); 23] = [
    ("lang", Shape::Text),
    ("today", Shape::Text),
    ("at", Shape::Number),
    ("totalText", Shape::Text),
    ("days", Shape::List),
    ("projects", Shape::List),
    ("waiting", Shape::List),
    ("working", Shape::Number),
    ("now", Shape::List),
    ("limits", Shape::List),
    ("hours", Shape::List),
    ("heat", Shape::List),
    ("race", Shape::List),
    ("streak", Shape::Object),
    ("money", Shape::Object),
    ("lines", Shape::Object),
    ("deploys", Shape::Object),
    ("stars", Shape::Object),
    ("fails", Shape::Object),
    ("pastDays", Shape::List),
    ("asks", Shape::List),
    ("all", Shape::Object),
    ("year", Shape::Object),
];
/// The records if they have the shape they should, without any other field.
fn sound(value: Value) -> Option<Map<String, Value>> {
    let Value::Object(mut all) = value else {
        return None;
    };
    let mut out = Map::new();
    for (name, shape) in FIELDS {
        let Some(v) = all.remove(name).filter(|v| !v.is_null()) else {
            continue;
        };
        let fits = match shape {
            Shape::Text => v.is_string(),
            Shape::Number => v.is_number(),
            Shape::List => v.is_array(),
            Shape::Object => v.is_object(),
        };
        if !fits {
            return None;
        }
        out.insert(name.into(), v);
    }
    let whole = ["lang", "today", "at"].iter().all(|k| out.contains_key(*k));
    whole.then_some(out)
}

/// One reading, and what a terminal gets of it.
struct Facts {
    all: Map<String, Value>,
    wish: Wish,
    /// How often something had changed when it was asked for, and when.
    change: u64,
    began: Instant,
    cuts: [OnceLock<(Value, String)>; 4],
}
impl Facts {
    /// Only what these widgets show, and its mark. The time of the reading is
    /// not part of the mark: a widget counts on by its own clock.
    fn cut(&self, wish: Wish) -> &(Value, String) {
        self.cuts[usize::from(wish.days) + 2 * usize::from(wish.asks)].get_or_init(|| {
            let mut part = self.all.clone();
            for (name, wanted) in [("pastDays", wish.days), ("asks", wish.asks)] {
                if !wanted {
                    part.remove(name);
                }
            }
            let at = part.remove("at");
            let sum = mark([serde_json::to_vec(&part).unwrap_or_default()]);
            part.extend(at.map(|at| ("at".to_owned(), at)));
            (Value::Object(part), sum)
        })
    }
    /// Whether a widget could have shown this record.
    fn holds(&self, record: &str) -> bool {
        fn any(v: &Value, record: &str) -> bool {
            match v {
                Value::Object(o) => {
                    o.get("open").is_some_and(|x| x == record) || o.values().any(|v| any(v, record))
                }
                Value::Array(a) => a.iter().any(|v| any(v, record)),
                _ => false,
            }
        }
        self.all.values().any(|v| any(v, record))
    }
}

/// How long things may take. The tests are in more of a hurry.
#[derive(Clone, Copy, Debug)]
pub struct Pace {
    /// Between two readings.
    pub rest: Duration,
    /// How long one holds when nothing changed. Some of its words count time.
    pub old: Duration,
    /// How long a terminal is kept waiting before it hears "busy".
    pub wait: Duration,
    /// A window that was just opened again missed the question.
    pub again: Duration,
    /// After this a reading that never came is given up.
    pub lost: Duration,
}
impl Default for Pace {
    fn default() -> Self {
        Self {
            rest: Duration::from_secs(1),
            old: Duration::from_secs(60),
            wait: Duration::from_secs(5),
            again: Duration::from_millis(1500),
            lost: Duration::from_secs(30),
        }
    }
}

struct Asked {
    ticket: String,
    wish: Wish,
    change: u64,
    began: Instant,
    /// When the window was last told.
    told: Instant,
}
impl Asked {
    fn text(&self) -> String {
        json!({"ticket": self.ticket, "days": self.wish.days, "asks": self.wish.asks}).to_string()
    }
}
#[derive(Default)]
struct Reading {
    facts: Option<Arc<Facts>>,
    asked: Option<Asked>,
    began: Option<Instant>,
    /// The window could not read them the last time.
    failed: bool,
}
#[derive(Default)]
pub struct Desk {
    pace: Pace,
    /// Goes up whenever the records may read differently.
    change: AtomicU64,
    reading: Mutex<Reading>,
    came: Condvar,
}

/// What the window hands back.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Reply {
    ticket: String,
    payload: Value,
}

impl Desk {
    pub fn new(pace: Pace) -> Self {
        Self {
            pace,
            ..Self::default()
        }
    }
    fn reading(&self) -> MutexGuard<'_, Reading> {
        self.reading.lock().unwrap_or_else(|e| e.into_inner())
    }
    /// Something changed, so the next question is answered anew.
    pub fn stale(&self) {
        self.change.fetch_add(1, Ordering::AcqRel);
    }
    /// Keeps nothing of the records.
    pub fn clear(&self) {
        self.reading().facts = None;
        self.stale()
    }
    /// Takes the records from the window. An answer nobody waits for any more
    /// is left alone. Says whether it could be read.
    pub fn take(&self, text: &str) -> bool {
        let reply = Some(text).filter(|t| t.len() <= FACTS);
        let Some(reply) = reply.and_then(|t| serde_json::from_str::<Reply>(t).ok()) else {
            return false;
        };
        let given_up = reply.payload.is_null();
        let all = sound(reply.payload);
        let fine = all.is_some() || given_up;
        let mut r = self.reading();
        if let Some(asked) = r.asked.take_if(|a| a.ticket == reply.ticket) {
            r.failed = all.is_none();
            if let Some(all) = all {
                r.facts = Some(Arc::new(Facts {
                    all,
                    wish: asked.wish,
                    change: asked.change,
                    began: asked.began,
                    cuts: Default::default(),
                }))
            }
            self.came.notify_all()
        }
        fine
    }

    /// The records as they are now, or nothing when the window takes too long.
    fn facts(&self, host: &impl Host, wish: Wish) -> Option<Arc<Facts>> {
        let until = Instant::now() + self.pace.wait;
        let mut r = self.reading();
        loop {
            let now = Instant::now();
            let change = self.change.load(Ordering::Acquire);
            let rested = r.began.is_none_or(|b| now - b >= self.pace.rest);
            if let Some(f) = r.facts.as_ref().filter(|f| f.wish.covers(wish)) {
                // Changes that follow each other quickly are read together.
                let current = f.change == change && now - f.began < self.pace.old;
                if current || (!rested && r.asked.is_none() && !r.failed) {
                    return Some(f.clone());
                }
            }
            if now >= until {
                return None;
            }
            r.asked.take_if(|a| now - a.began >= self.pace.lost);
            let tell = match &mut r.asked {
                None if rested => {
                    // What another terminal looks at is read along with it.
                    let since = r.began.filter(|b| now - *b < STILL);
                    let before = r.facts.as_ref().filter(|_| since.is_some());
                    let before = before.map(|f| f.wish).unwrap_or_default();
                    let asked = Asked {
                        ticket: Uuid::new_v4().to_string(),
                        wish: wish.and(before),
                        change,
                        began: now,
                        told: now,
                    };
                    r.began = Some(now);
                    Some(r.asked.insert(asked).text())
                }
                Some(a) if now - a.told >= self.pace.again => {
                    a.told = now;
                    Some(a.text())
                }
                _ => None,
            };
            if let Some(text) = tell {
                drop(r);
                if !host.ask(&text) {
                    self.reading().asked = None;
                    return None;
                }
                r = self.reading();
                continue;
            }
            let next = match &r.asked {
                Some(a) => a.told + self.pace.again,
                None => r.began.unwrap_or(now) + self.pace.rest,
            };
            let nap = next.min(until).saturating_duration_since(now);
            let nap = nap.max(Duration::from_millis(1));
            let woken = self.came.wait_timeout(r, nap);
            r = woken.unwrap_or_else(|e| e.into_inner()).0
        }
    }

    /// One question of a terminal. What can't be read as one gets no answer.
    pub fn answer(&self, host: &impl Host, raw: &[u8]) -> Option<Vec<u8>> {
        #[derive(Deserialize)]
        struct Head {
            v: u32,
        }
        let head: Head = serde_json::from_slice(raw).ok()?;
        let state = host.state()?;
        let known = head.v == VERSION;
        let answer = match serde_json::from_slice::<Request>(raw) {
            Ok(request) if known => self.reply(host, state, request.op),
            _ => State::Newer.into(),
        };
        serde_json::to_vec(&Answer {
            v: VERSION,
            lang: i18n::lang().code().into(),
            ..answer
        })
        .ok()
    }
    fn reply(&self, host: &impl Host, state: State, op: Op) -> Answer {
        if !matches!(state, State::Ok | State::Paused) {
            self.clear()
        }
        match (state, op) {
            (State::Off, _) => State::Off.into(),
            // Also when the app has something to say first: that is what the
            // window shows then.
            (_, Op::Open { id }) => {
                let known = self.reading().facts.clone();
                let record = known.filter(|f| state == State::Ok && f.holds(&id));
                host.show(record.map(|_| id.as_str()));
                State::Ok.into()
            }
            (State::Ok | State::Paused, Op::Names { of }) => names(host, &of),
            (State::Ok | State::Paused, Op::Place { id }) => {
                let now = jiff::Timestamp::now().as_second();
                saved(host, |board, shelf| super::place(board, shelf, &id, now))
            }
            (State::Ok | State::Paused, Op::Keep { id, kept, base }) => {
                self.keep(host, &id, base, kept)
            }
            (State::Ok, Op::Show { ids, have }) => self.show(host, &ids, &have),
            (other, _) => other.into(),
        }
    }
    fn show(&self, host: &impl Host, ids: &[String], have: &str) -> Answer {
        if ids.len() > MOST || ids.iter().any(|w| w.chars().count() > WORD) {
            return State::Unknown.into();
        }
        let mut found = None;
        host.boards(&mut |board| found = Some(super::wall(board, host.shelf(), ids)));
        let wall = match found {
            Some(Ok(wall)) => wall,
            Some(Err(why)) => return unknown(why),
            None => return State::Busy.into(),
        };
        let names: Vec<String> = wall.widgets.iter().map(|w| w.id.clone()).collect();
        host.watch(&names);
        let wish = Wish::of(&wall.widgets);
        match self.facts(host, wish) {
            Some(facts) => shown(&wall, &facts, wish, have),
            None => State::Busy.into(),
        }
    }
    fn keep(&self, host: &impl Host, id: &str, base: Option<Value>, kept: Value) -> Answer {
        let now = jiff::Timestamp::now().as_second();
        saved(host, |board, shelf| {
            super::keep(board, shelf, id, base, kept, now)
        })
    }
}
/// Changes the person's board, and tells the app's screens if it did.
fn saved(
    host: &impl Host,
    run: impl FnOnce(&mut Board, super::Shelf) -> Option<super::Saved>,
) -> Answer {
    let (mut run, mut saved) = (Some(run), None);
    let read = host.boards(&mut |board| {
        if let Some(run) = run.take() {
            saved = run(board, host.shelf())
        }
    });
    match saved {
        Some(saved) => {
            if saved.changed {
                host.kept(saved.came)
            }
            Answer {
                kept: saved.kept,
                placed: saved.placed,
                note: saved.note,
                ..Answer::default()
            }
        }
        None if read => State::Unknown.into(),
        None => State::Busy.into(),
    }
}
fn names(host: &impl Host, of: &str) -> Answer {
    let (lang, one) = (i18n::lang(), !of.trim().is_empty());
    let mut found = None;
    host.boards(&mut |board| {
        found = Some(if !one {
            Ok(all(board, host.shelf()))
        } else if let Some(f) = super::find(board, host.shelf(), of) {
            Ok(vec![f])
        } else {
            Err(super::missing(board, of))
        })
    });
    match found {
        Some(Ok(all)) => Answer {
            names: all.iter().map(|f| f.name(lang)).collect(),
            ..Answer::default()
        },
        Some(Err(why)) => unknown(why),
        None => State::Busy.into(),
    }
}
fn unknown(why: super::Missing) -> Answer {
    Answer {
        note: why.note,
        inside: why.inside,
        ..State::Unknown.into()
    }
}

/// The stamp has two halves: the records, and the widgets with their scripts.
/// A terminal hands it back as it is.
fn shown(wall: &Wall, facts: &Facts, wish: Wish, have: &str) -> Answer {
    let (payload, records) = facts.cut(wish);
    let scripts = mark(wall.widgets.iter().flat_map(|w| [&w.id, &w.code]));
    let stamp = format!("{records}.{scripts}");
    let same = have
        .split_once('.')
        .is_some_and(|(_, theirs)| theirs == scripts);
    let lang = i18n::lang();
    Answer {
        payload: (have != stamp).then(|| payload.clone()),
        widgets: wall.widgets.iter().map(|w| w.widget(lang, !same)).collect(),
        note: wall.note.clone(),
        stamp,
        ..Answer::default()
    }
}

/// Answers terminals for as long as the app runs. The app from before an
/// update can still hold the place when this one starts, and a system can take
/// it away later. Nobody would answer until the next start then, so it is
/// tried again.
pub fn serve(dir: &Path, desk: Arc<Desk>, host: impl Host) -> ! {
    let host = Arc::new(host);
    loop {
        let (desk, host) = (desk.clone(), host.clone());
        let _ = os::serve_many(dir, AT_ONCE, move |raw| desk.answer(&*host, raw));
        std::thread::sleep(Duration::from_secs(1))
    }
}
