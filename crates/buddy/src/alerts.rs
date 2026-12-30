//! When an app a person made tells them something. The app never decides this
//! in its own page: it names a date, a time or a value to watch, and this
//! looks at them while the page is closed. Nothing rings at night, before the
//! person allowed it, or more than a few times a day.
use crate::mask::clip;
use jiff::{
    civil::{Date, Time},
    tz::Offset,
    Timestamp, ToSpan,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

const DAY: i64 = 86_400;
/// The most one app may keep, and the most it may send in a day.
pub const MOST: usize = 12;
pub const DAILY: u32 = 5;
/// Nothing rings from here to there, by the clock on the wall.
pub const NIGHT: [i64; 2] = [23 * 3_600, 8 * 3_600];
/// A computer that was off when a day came still tells it this much later.
const LATE_DATE: i64 = DAY;
const LATE_CLOCK: i64 = 3 * 3_600;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    /// A day, at a time, or some days before it.
    #[default]
    Date,
    /// The same time every day, or on some days of the week.
    Clock,
    /// A value is over, under or equal to something, for long enough.
    When,
    /// A value has not changed for long enough.
    Still,
    /// Work the app handed to a session ended.
    Done,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Is {
    #[default]
    Over,
    Under,
    Equals,
}

/// One reason to tell the person something.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Alert {
    pub id: String,
    pub title: String,
    /// When it rings, in words, for the kinds that have no plain time.
    pub how: String,
    pub kind: Kind,
    /// A day such as "2026-12-30". Empty when `key` holds it.
    pub date: String,
    pub before: u32,
    /// "09:00", by the clock on the wall.
    pub time: String,
    /// 1 is Monday. Empty means every day.
    pub days: Vec<u8>,
    /// A value the app keeps, or one of the app's own such as "app.waiting".
    pub key: String,
    pub is: Is,
    pub value: f64,
    pub minutes: u32,
    pub text: String,
    /// The person asked for it, rather than the tool suggesting it.
    pub asked: bool,
    pub on: bool,
    /// The value as last seen, since when, and what was last told.
    pub seen: String,
    pub since: i64,
    pub told: i64,
}

/// What can be said without opening the app: what it keeps, and a few facts
/// of the records.
#[derive(Clone, Debug, Default)]
pub struct Facts {
    pub now: i64,
    /// Minutes east of UTC.
    pub offset: i32,
    /// The app's own values, without the "app." in front.
    pub app: BTreeMap<&'static str, f64>,
    /// The person's own quiet hours.
    pub quiet: bool,
}
impl Facts {
    /// Seconds on a clock that shows the person's time.
    fn wall(&self) -> i64 {
        self.now + i64::from(self.offset) * 60
    }
    pub fn day(&self) -> i64 {
        self.wall().div_euclid(DAY)
    }
    pub fn resting(&self) -> bool {
        let t = self.wall().rem_euclid(DAY);
        self.quiet || t >= NIGHT[0] || t < NIGHT[1]
    }
}

/// A value the app keeps as a number, when it can be one. A list counts.
fn number(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::Bool(b) => Some(f64::from(u8::from(*b))),
        Value::Array(a) => Some(a.len() as f64),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}
fn plain(n: f64) -> String {
    if (n - n.round()).abs() < 1e-9 {
        format!("{}", n.round() as i64)
    } else {
        format!("{n:.1}")
    }
}
fn look<'a>(kept: Option<&'a Value>, key: &str) -> Option<&'a Value> {
    kept?.as_object()?.get(key)
}
fn reading(kept: Option<&Value>, facts: &Facts, key: &str) -> Option<f64> {
    match key.strip_prefix("app.") {
        Some(own) => facts.app.get(own).copied(),
        None => number(look(kept, key)?),
    }
}
fn worded(kept: Option<&Value>, facts: &Facts, key: &str) -> String {
    if let Some(own) = key.strip_prefix("app.") {
        return facts.app.get(own).map(|n| plain(*n)).unwrap_or_default();
    }
    match look(kept, key) {
        Some(Value::String(s)) => clip(s.trim(), 60),
        Some(v) => number(v).map(plain).unwrap_or_default(),
        None => String::new(),
    }
}
/// The sentence with the values it names filled in. `gap` stands for a value
/// that is not there yet; without one the result is nothing.
fn fill(text: &str, kept: Option<&Value>, facts: &Facts, gap: Option<&str>) -> Option<String> {
    let mut out = String::new();
    let mut rest = text;
    while let Some(a) = rest.find('{') {
        out.push_str(&rest[..a]);
        let Some(b) = rest[a..].find('}') else {
            rest = &rest[a..];
            break;
        };
        let value = worded(kept, facts, rest[a + 1..a + b].trim());
        out.push_str(if value.is_empty() { gap? } else { &value });
        rest = &rest[a + b + 1..]
    }
    out.push_str(rest);
    Some(clip(
        &out.split_whitespace().collect::<Vec<_>>().join(" "),
        160,
    ))
}
/// The words before anything rings, where a value not there yet shows as a
/// blank to be filled.
pub fn preview(text: &str, kept: Option<&Value>, facts: &Facts) -> String {
    fill(text, kept, facts, Some("○")).unwrap_or_default()
}
/// The words as they are sent. A sentence that names a value the app has not
/// got is left out, so nothing arrives with a hole in it.
fn sentence(text: &str, kept: Option<&Value>, facts: &Facts) -> String {
    let mut parts = Vec::new();
    let mut from = 0;
    for (at, c) in text.char_indices() {
        let next = at + c.len_utf8();
        if matches!(c, '.' | '!' | '?' | '。') && text[next..].starts_with([' ', '\n']) {
            parts.push(&text[from..next]);
            from = next
        }
    }
    parts.push(&text[from..]);
    let whole: Vec<String> = parts
        .into_iter()
        .filter_map(|p| fill(p, kept, facts, None))
        .filter(|p| !p.is_empty())
        .collect();
    clip(&whole.join(" "), 160)
}

fn clock(text: &str) -> Option<Time> {
    let (h, m) = text.trim().split_once(':')?;
    Time::new(h.parse().ok()?, m.get(..2)?.parse().ok()?, 0, 0).ok()
}
fn epoch(day: Date, time: Time, offset: i32) -> Option<i64> {
    let wall = day.to_datetime(time);
    let at = Offset::UTC.to_timestamp(wall).ok()?.as_second();
    Some(at - i64::from(offset) * 60)
}
fn today(facts: &Facts) -> Option<Date> {
    Some(
        Offset::UTC
            .to_datetime(Timestamp::from_second(facts.wall()).ok()?)
            .date(),
    )
}

impl Alert {
    /// What arrives. Its title when no sentence could be filled in.
    fn words(&self, kept: Option<&Value>, facts: &Facts) -> String {
        let text = sentence(&self.text, kept, facts);
        if text.is_empty() {
            self.title.clone()
        } else {
            text
        }
    }
    /// The moment it stands for, for a kind that has one: the day it names,
    /// or the time today.
    fn due(&self, kept: Option<&Value>, facts: &Facts) -> Option<i64> {
        let time = clock(&self.time).unwrap_or(Time::constant(9, 0, 0, 0));
        match self.kind {
            Kind::Date => {
                let text = if self.key.is_empty() {
                    self.date.clone()
                } else {
                    worded(kept, facts, &self.key)
                };
                let day: Date = text.get(..10)?.parse().ok()?;
                let day = day.checked_sub(i64::from(self.before).days()).ok()?;
                epoch(day, time, facts.offset)
            }
            Kind::Clock => {
                let day = today(facts)?;
                let which = day.weekday().to_monday_one_offset() as u8;
                (self.days.is_empty() || self.days.contains(&which))
                    .then(|| epoch(day, time, facts.offset))
                    .flatten()
            }
            _ => None,
        }
    }
    /// When it rings next, for a kind that has a time.
    pub fn next(&self, kept: Option<&Value>, facts: &Facts) -> Option<i64> {
        match self.kind {
            Kind::Date => self.due(kept, facts).filter(|at| *at > facts.now),
            Kind::Clock => (0..8).find_map(|ahead| {
                let later = Facts {
                    now: facts.now + ahead * DAY,
                    ..facts.clone()
                };
                self.due(kept, &later).filter(|at| *at > facts.now)
            }),
            _ => None,
        }
    }
    /// Whether it holds now. Remembers what it saw, so one stretch is told
    /// once however often this is asked.
    fn holds(&mut self, kept: Option<&Value>, facts: &Facts) -> bool {
        let now = facts.now;
        let hold = i64::from(self.minutes) * 60;
        match self.kind {
            Kind::Date | Kind::Clock => {
                let late = if self.kind == Kind::Date {
                    LATE_DATE
                } else {
                    LATE_CLOCK
                };
                self.due(kept, facts)
                    .is_some_and(|at| now >= at && now < at + late && self.told < at)
            }
            Kind::When => {
                let holds = reading(kept, facts, &self.key).is_some_and(|n| match self.is {
                    Is::Over => n > self.value,
                    Is::Under => n < self.value,
                    Is::Equals => (n - self.value).abs() < 1e-9,
                });
                if !holds {
                    self.since = 0;
                    return false;
                }
                if self.since == 0 {
                    self.since = now
                }
                now - self.since >= hold && self.told < self.since
            }
            Kind::Still => {
                let own = self.key.starts_with("app.");
                let Some(value) = (if own {
                    reading(kept, facts, &self.key).map(plain)
                } else {
                    look(kept, &self.key).map(|v| crate::key(&[&v.to_string()]))
                }) else {
                    self.since = 0;
                    return false;
                };
                if value != self.seen || self.since == 0 {
                    self.seen = value;
                    self.since = now;
                    return false;
                }
                now - self.since >= hold.max(60) && self.told < self.since
            }
            // Told when the work ends, not by looking.
            Kind::Done => false,
        }
    }
}

/// Something to tell the person.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Ring {
    pub own: String,
    pub alert: String,
    pub name: String,
    pub text: String,
    pub phone: bool,
    pub mac: bool,
}
/// A dated one still to come. The phone's server can ring it while this
/// computer is off.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Coming {
    pub own: String,
    pub alert: String,
    pub name: String,
    pub text: String,
    pub at: i64,
}

/// How an app's alerts are kept with it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Bell {
    pub list: Vec<Alert>,
    /// The person was asked, and what they said.
    pub asked: bool,
    pub allowed: bool,
    pub phone: bool,
    pub mac: bool,
    /// The day the count is of, and how many went out on it.
    pub day: i64,
    pub sent: u32,
}
impl Default for Bell {
    fn default() -> Self {
        Self {
            list: Vec::new(),
            asked: false,
            allowed: false,
            phone: true,
            mac: true,
            day: 0,
            sent: 0,
        }
    }
}
impl Bell {
    /// Takes the list a tool wrote. One the person already had keeps its
    /// switch and what it saw. A new one is on only when they asked for it.
    pub fn take(&mut self, list: Vec<Alert>, now: i64) {
        let old = std::mem::take(&mut self.list);
        let mut fresh = false;
        for mut a in list.into_iter().take(MOST) {
            a.id =
                a.id.chars()
                    .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
                    .take(24)
                    .collect::<String>()
                    .to_ascii_lowercase();
            a.title = clip(a.title.trim(), 40);
            a.how = clip(a.how.trim(), 80);
            a.text = clip(a.text.trim(), 160);
            a.key = clip(a.key.trim(), 40);
            a.days.retain(|d| (1..=7).contains(d));
            a.before = a.before.min(365);
            a.minutes = a.minutes.min(60 * 24 * 60);
            if a.id.is_empty()
                || a.title.is_empty()
                || a.text.is_empty()
                || !a.value.is_finite()
                || self.list.iter().any(|x| x.id == a.id)
            {
                continue;
            }
            match old.iter().find(|x| x.id == a.id) {
                Some(was) => {
                    a.on = was.on || a.asked;
                    let same = (&was.key, was.kind, was.is, was.minutes, &was.date)
                        == (&a.key, a.kind, a.is, a.minutes, &a.date)
                        && was.value == a.value
                        && was.time == a.time;
                    if same {
                        (a.seen, a.since, a.told) = (was.seen.clone(), was.since, was.told)
                    }
                }
                None => {
                    a.on = a.asked;
                    fresh |= a.asked;
                    // A time that has passed today is not told late.
                    if matches!(a.kind, Kind::Date | Kind::Clock) {
                        a.told = now
                    }
                }
            }
            self.list.push(a)
        }
        // Asked for again after saying no: they may say otherwise now.
        if fresh && !self.allowed {
            self.asked = false
        }
    }
    fn open(&self) -> bool {
        self.allowed && (self.phone || self.mac)
    }
    /// One more today, if the day still has room.
    fn room(&mut self, day: i64) -> bool {
        if self.day != day {
            (self.day, self.sent) = (day, 0)
        }
        self.sent < DAILY
    }
    /// What to tell now for one app.
    pub fn ring(
        &mut self,
        own: &str,
        name: &str,
        kept: Option<&Value>,
        facts: &Facts,
    ) -> Vec<Ring> {
        let mut out = Vec::new();
        if !self.open() {
            return out;
        }
        for i in 0..self.list.len() {
            // Looked at even at night, so a stretch counts from its start.
            if !self.list[i].on || !self.list[i].holds(kept, facts) || facts.resting() {
                continue;
            }
            if !self.room(facts.day()) {
                break;
            }
            self.sent += 1;
            self.list[i].told = facts.now;
            out.push(self.word(i, own, name, kept, facts))
        }
        out
    }
    /// What to tell because handed-over work ended.
    pub fn ended(
        &mut self,
        own: &str,
        name: &str,
        kept: Option<&Value>,
        facts: &Facts,
    ) -> Vec<Ring> {
        let mut out = Vec::new();
        if !self.open() || facts.resting() {
            return out;
        }
        for i in 0..self.list.len() {
            if !self.list[i].on || self.list[i].kind != Kind::Done || !self.room(facts.day()) {
                continue;
            }
            self.sent += 1;
            self.list[i].told = facts.now;
            out.push(self.word(i, own, name, kept, facts))
        }
        out
    }
    pub fn word(
        &self,
        i: usize,
        own: &str,
        name: &str,
        kept: Option<&Value>,
        facts: &Facts,
    ) -> Ring {
        Ring {
            own: own.into(),
            alert: self.list[i].id.clone(),
            name: name.into(),
            text: self.list[i].words(kept, facts),
            phone: self.phone,
            mac: self.mac,
        }
    }
    pub fn coming(
        &self,
        own: &str,
        name: &str,
        kept: Option<&Value>,
        facts: &Facts,
    ) -> Vec<Coming> {
        if !self.allowed || !self.phone {
            return Vec::new();
        }
        let mut out: Vec<_> = self
            .list
            .iter()
            .filter(|a| a.on && a.kind == Kind::Date)
            .filter_map(|a| {
                let due = a.due(kept, facts)?;
                let at = morning(due, facts.offset);
                (at > facts.now && a.told < due).then(|| Coming {
                    own: own.into(),
                    alert: a.id.clone(),
                    name: name.into(),
                    text: a.words(kept, facts),
                    at,
                })
            })
            .collect();
        // The service rings these alone, so the day's limit is set here.
        out.sort_by_key(|c| c.at);
        let day = |at: i64| (at + i64::from(facts.offset) * 60).div_euclid(DAY);
        let mut left = (i64::MIN, 0);
        out.retain(|c| {
            if left.0 != day(c.at) {
                left = (day(c.at), DAILY)
            }
            let room = left.1 > 0;
            left.1 = left.1.saturating_sub(1);
            room
        });
        out
    }
}
/// A time at night becomes the end of that night.
fn morning(at: i64, offset: i32) -> i64 {
    let wall = at + i64::from(offset) * 60;
    let time = wall.rem_euclid(DAY);
    let wait = if time < NIGHT[1] {
        NIGHT[1] - time
    } else if time >= NIGHT[0] {
        DAY - time + NIGHT[1]
    } else {
        0
    };
    at + wait
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// 2026-12-26 12:00 in Seoul.
    const NOON: i64 = 1_798_254_000;
    fn facts(now: i64) -> Facts {
        Facts {
            now,
            offset: 540,
            app: BTreeMap::from([("waiting", 4.0), ("minutesToday", 130.0)]),
            quiet: false,
        }
    }
    fn bell(a: Alert) -> Bell {
        let mut b = Bell::default();
        b.take(
            vec![Alert {
                id: "a".into(),
                title: "A".into(),
                asked: true,
                ..a
            }],
            NOON - 60,
        );
        (b.asked, b.allowed) = (true, true);
        b
    }
    fn count(b: &mut Bell, kept: &Value, now: i64) -> usize {
        b.ring("x", "X", Some(kept), &facts(now)).len()
    }

    #[test]
    fn the_test_clock_is_noon_on_the_day() {
        assert_eq!(today(&facts(NOON)).unwrap().to_string(), "2026-12-26");
        assert!(!facts(NOON).resting());
        assert!(facts(NOON + 11 * 3_600).resting() && facts(NOON - 5 * 3_600).resting());
        assert!(!facts(NOON - 4 * 3_600).resting());
    }

    #[test]
    fn a_day_the_app_keeps_is_told_once_the_day_before() {
        let kept = json!({"launch": "2026-12-30", "left": 3});
        let mut b = bell(Alert {
            kind: Kind::Date,
            key: "launch".into(),
            before: 1,
            time: "09:00".into(),
            text: "Launch is tomorrow. {left} left.".into(),
            ..Alert::default()
        });
        let at = b.list[0].next(Some(&kept), &facts(NOON)).unwrap();
        assert_eq!(at, NOON + 3 * DAY - 3 * 3_600);
        assert_eq!(b.coming("x", "X", Some(&kept), &facts(NOON)).len(), 1);
        assert_eq!(count(&mut b, &kept, at - 1), 0);
        let rung = b.ring("x", "X", Some(&kept), &facts(at + 30));
        assert_eq!(rung[0].text, "Launch is tomorrow. 3 left.");
        assert_eq!(count(&mut b, &kept, at + 90), 0);
        // The day moved, so it is told for the new one.
        let moved = json!({"launch": "2027-01-02"});
        assert_eq!(count(&mut b, &moved, at + 3 * DAY + 60), 1);
        // A day that is not one says nothing.
        assert_eq!(count(&mut b, &json!({"launch": "soon"}), at), 0);
    }

    #[test]
    fn what_the_service_rings_waits_for_the_morning_and_keeps_to_the_limit() {
        let one = |id: &str, time: &str| Alert {
            id: id.into(),
            title: "x".into(),
            on: true,
            kind: Kind::Date,
            date: "2026-12-28".into(),
            time: time.into(),
            text: "Today".into(),
            ..Alert::default()
        };
        let midnight = NOON + DAY + 12 * 3_600;
        let mut b = bell(one("early", "06:30"));
        let at = |b: &Bell, now: i64| -> Vec<i64> {
            let list = b.coming("x", "X", None, &facts(now));
            list.iter().map(|c| c.at - midnight).collect()
        };
        assert_eq!(at(&b, NOON), [8 * 3_600]);
        // Between the time it names and the morning it is still to come.
        assert_eq!(at(&b, midnight + 7 * 3_600), [8 * 3_600]);
        assert!(at(&b, midnight + 8 * 3_600).is_empty());
        b.list = vec![one("late", "23:30")];
        assert_eq!(at(&b, NOON), [DAY + 8 * 3_600]);
        b.list = (0..9)
            .map(|n| one(&format!("a{n}"), &format!("1{n}:00")))
            .collect();
        assert_eq!(at(&b, NOON).len(), DAILY as usize);
        assert_eq!(at(&b, NOON)[0], 10 * 3_600);
        b.phone = false;
        assert!(at(&b, NOON).is_empty());
    }

    #[test]
    fn a_value_that_is_not_there_leaves_no_hole() {
        let text = "Launch is tomorrow! {left} left. Version 1.5 is ready.";
        let full = json!({"left": 3});
        let day = facts(NOON);
        assert_eq!(
            sentence(text, Some(&full), &day),
            "Launch is tomorrow! 3 left. Version 1.5 is ready."
        );
        assert_eq!(
            sentence(text, None, &day),
            "Launch is tomorrow! Version 1.5 is ready."
        );
        assert_eq!(
            preview(text, None, &day),
            "Launch is tomorrow! ○ left. Version 1.5 is ready."
        );
        assert_eq!(
            sentence("{who} said yes", Some(&json!({"who": ""})), &day),
            ""
        );
        let mut b = bell(Alert {
            kind: Kind::Clock,
            time: "10:00".into(),
            text: "{who} said yes".into(),
            ..Alert::default()
        });
        let rung = b.ring("x", "X", None, &facts(NOON + DAY - 2 * 3_600 + 5));
        assert_eq!(rung[0].text, "A");
    }

    #[test]
    fn a_time_every_monday_rings_on_monday_only() {
        let mut b = bell(Alert {
            kind: Kind::Clock,
            time: "10:30".into(),
            days: vec![1],
            text: "Week plan".into(),
            ..Alert::default()
        });
        let monday = NOON + 2 * DAY - 3_600 * 3 / 2;
        assert_eq!(b.list[0].next(None, &facts(NOON)), Some(monday));
        assert_eq!(count(&mut b, &Value::Null, monday - DAY + 5), 0);
        assert_eq!(count(&mut b, &Value::Null, monday + 5), 1);
        assert_eq!(count(&mut b, &Value::Null, monday + 95), 0);
        assert_eq!(count(&mut b, &Value::Null, monday + 7 * DAY + 5), 1);
    }

    #[test]
    fn a_value_over_the_mark_is_told_once_per_stretch() {
        let mut b = bell(Alert {
            kind: Kind::When,
            key: "app.waiting".into(),
            value: 3.0,
            minutes: 10,
            text: "{app.waiting} wait".into(),
            ..Alert::default()
        });
        assert_eq!(count(&mut b, &Value::Null, NOON), 0);
        assert_eq!(count(&mut b, &Value::Null, NOON + 599), 0);
        let rung = b.ring("x", "X", None, &facts(NOON + 600));
        assert_eq!(rung[0].text, "4 wait");
        assert_eq!(count(&mut b, &Value::Null, NOON + 700), 0);
        let mut calm = facts(NOON + 800);
        calm.app.insert("waiting", 1.0);
        assert!(b.ring("x", "X", None, &calm).is_empty());
        assert_eq!(count(&mut b, &Value::Null, NOON + 900), 0);
        assert_eq!(count(&mut b, &Value::Null, NOON + 1_500), 1);
    }

    #[test]
    fn a_list_that_did_not_change_for_days_is_told() {
        let mut b = bell(Alert {
            kind: Kind::Still,
            key: "done".into(),
            minutes: 3 * 24 * 60,
            text: "Nothing done for three days".into(),
            ..Alert::default()
        });
        let kept = json!({"done": ["a"]});
        assert_eq!(count(&mut b, &kept, NOON), 0);
        assert_eq!(count(&mut b, &kept, NOON + 3 * DAY - 1), 0);
        assert_eq!(count(&mut b, &kept, NOON + 3 * DAY), 1);
        assert_eq!(count(&mut b, &kept, NOON + 4 * DAY), 0);
        let more = json!({"done": ["a", "b"]});
        assert_eq!(count(&mut b, &more, NOON + 5 * DAY), 0);
        assert_eq!(count(&mut b, &more, NOON + 8 * DAY), 1);
    }

    #[test]
    fn nights_and_a_full_day_keep_it_quiet() {
        let night = NOON + 12 * 3_600;
        let mut b = bell(Alert {
            kind: Kind::When,
            key: "app.waiting".into(),
            value: 1.0,
            text: "x".into(),
            ..Alert::default()
        });
        assert_eq!(count(&mut b, &Value::Null, night), 0);
        // It has held since the night, so the morning tells it.
        assert_eq!(count(&mut b, &Value::Null, NOON + 20 * 3_600), 1);
        (b.day, b.sent, b.list[0].told) = (facts(NOON + DAY).day(), DAILY, 0);
        assert_eq!(count(&mut b, &Value::Null, NOON + DAY), 0);
        assert_eq!(count(&mut b, &Value::Null, NOON + 2 * DAY), 1);
        // Their own quiet hours count as well.
        b.list[0].told = 0;
        let hush = Facts {
            quiet: true,
            ..facts(NOON + 2 * DAY + 60)
        };
        assert!(b.ring("x", "X", None, &hush).is_empty());
    }

    #[test]
    fn nothing_rings_before_the_person_allows_it() {
        let asked = Alert {
            id: "a".into(),
            title: "A".into(),
            kind: Kind::When,
            key: "app.waiting".into(),
            text: "x".into(),
            asked: true,
            ..Alert::default()
        };
        let mut b = Bell::default();
        b.take(
            vec![
                asked.clone(),
                Alert {
                    id: "b".into(),
                    asked: false,
                    ..asked.clone()
                },
            ],
            NOON,
        );
        assert_eq!((b.list[0].on, b.list[1].on, b.asked), (true, false, false));
        assert_eq!(count(&mut b, &Value::Null, NOON), 0);
        (b.asked, b.allowed) = (true, true);
        assert_eq!(count(&mut b, &Value::Null, NOON), 1);
        // A tool that writes the list again does not turn one back on.
        b.list[0].on = false;
        let again = Alert {
            asked: false,
            ..asked
        };
        b.take(vec![again], NOON);
        assert_eq!((b.list.len(), b.list[0].on, b.asked), (1, false, true));
        b.phone = false;
        b.mac = false;
        b.list[0].on = true;
        assert_eq!(count(&mut b, &Value::Null, NOON + 5), 0);
    }

    #[test]
    fn work_that_ended_is_told_with_what_is_kept() {
        let mut b = bell(Alert {
            kind: Kind::Done,
            text: "Done: {last}. {gone}".into(),
            ..Alert::default()
        });
        let kept = json!({"last": "Refund notice"});
        assert_eq!(count(&mut b, &kept, NOON), 0);
        let rung = b.ended("x", "X", Some(&kept), &facts(NOON));
        assert_eq!(rung[0].text, "Done: Refund notice.");
    }
}
