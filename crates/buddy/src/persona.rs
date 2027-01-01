//! How a person works, read from the session digests this computer already
//! keeps. Nothing here reads a file: it looks only at the masked summaries the
//! history reader kept, and only after the person asked for it. The four axes
//! are counted from what the records show. What the person says back about
//! them decides what the rest of the app may use.
use crate::{
    history::{Session, Tests, Tool},
    i18n::{tr, trf},
    rules,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Sessions a person started before a type is shown.
pub const MIN_SESSIONS: u32 = 20;
/// Days between the first and the last of them.
pub const MIN_DAYS: u32 = 7;
/// Projects the person can name as the ones they grow now.
pub const MAX_FOCUS: usize = 3;
const WINDOW: i64 = 600;
const DAY: i64 = 86_400;
/// A request this short is a signal to carry on, not a new task.
const SHORT: usize = 12;
/// A first request this long already holds a plan.
const LONG_FIRST: usize = 200;
/// How long before a commit a test run still counts for it.
const TESTED_FOR: i64 = 6 * 3_600;
/// How often the type is read again against what the person confirmed.
pub const RECHECK: i64 = 30 * DAY;

pub const AXES: [&str; 4] = ["start", "width", "finish", "handoff"];
/// The two ends of each axis, first and second.
pub const LETTERS: [[&str; 2]; 4] = [["B", "J"], ["F", "O"], ["V", "S"], ["D", "P"]];

/// What the person said about themselves. Kept in the store.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Persona {
    /// When the person asked for it. Nothing is worked out before this.
    pub asked: i64,
    /// Per axis: 0 not answered, 1 yes, 2 partly, 3 no.
    pub answers: [u8; 4],
    /// The end each answer was given to. When the axis turns to the other
    /// end, the sentence shown is a different one and the answer is set aside.
    pub poles: [u8; 4],
    /// What is different, for an axis answered "partly" or "no".
    pub notes: [String; 4],
    /// Folders the person grows now, at most three.
    pub focus: Vec<u64>,
    pub intro: String,
    /// When the person last said "this is me". 0 when they have not.
    pub confirmed: i64,
    /// The person has looked at the result.
    pub seen: bool,
    /// Where each axis leaned when the person last confirmed or looked at a
    /// change; -1 where there was too little to say.
    pub base: [i8; 4],
    /// When the type was last checked with the person. The next check is a
    /// month later.
    pub checked: i64,
    /// No notification when the type moves. The page still says so.
    pub quiet: bool,
}
impl Persona {
    pub fn answer(&self, axis: usize) -> u8 {
        self.answers.get(axis).copied().unwrap_or(0)
    }
}

/// How sure an axis is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Strength {
    /// Too little in the record to say.
    #[default]
    Unknown,
    /// Enough to say, and it sits in the middle.
    Even,
    Slight,
    Clear,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Axis {
    pub key: &'static str,
    /// 0 is all the way to the first letter, 100 to the second.
    pub lean: u8,
    /// 0 the first letter, 1 the second.
    pub pole: u8,
    /// The letter shown, or "?" when the record or the person leaves it open.
    pub letter: String,
    pub strength: Strength,
    /// Sessions, turns or shipped results the axis was counted from.
    pub evidence: u32,
    /// The sentence the person is asked to agree with.
    pub claim: String,
    pub answer: u8,
    pub note: String,
}

/// The counts behind the axes. Percentages are whole numbers.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Metrics {
    pub sessions: u32,
    pub days: u32,
    pub turns: u32,
    /// Active ten-minute windows, and the share with two sessions or more.
    pub windows: u32,
    pub overlap: u8,
    /// The most sessions at work in one window.
    pub most: u32,
    /// Sessions whose helpers ran commands or made edits.
    pub helpers: u8,
    /// Median seconds the agent worked on one request.
    pub took: u32,
    /// Requests of twelve characters or fewer.
    pub short: u8,
    /// Commits, pushes and deploys, and the share with a test run before.
    pub ships: u32,
    pub tested: u8,
    /// Shipped results followed by more edits in the same session.
    pub fixed: u8,
    /// Sessions that opened with a plan.
    pub planned: u8,
    /// Median characters of a session's first request.
    pub first: u32,
    /// Sessions in Claude Code; the rest are Codex.
    pub claude: u8,
    /// When most of the work happened: 0 morning, 1 afternoon, 2 evening, 3 night.
    pub peak: u8,
    pub projects: u32,
}

/// An axis that now leans another way than when the person last checked.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Shift {
    pub axis: usize,
    /// The end it leans to now.
    pub pole: u8,
    /// The person had answered the old sentence; that answer is set aside.
    pub answered: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub id: u64,
    pub name: String,
    pub sessions: u32,
    pub worked: i64,
    pub focus: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    /// idle (not asked), reading, early (too little yet) or ready.
    pub state: &'static str,
    pub asked: i64,
    pub confirmed: i64,
    pub seen: bool,
    /// Four letters joined by dots, "?" where the axis is open.
    pub code: String,
    /// Index of the character in the sixteen, or -1 for the all-rounder.
    pub kind: i8,
    pub axes: [Axis; 4],
    pub metrics: Metrics,
    pub projects: Vec<Project>,
    pub focus: Vec<u64>,
    pub intro: String,
    /// Sessions still needed before a type is shown.
    pub need: u32,
    /// What the answers change in the app once the person confirms them.
    pub effects: Vec<&'static str>,
    /// The short note for coding agents, from the answers alone. It is used
    /// only after the person confirms.
    pub memo: String,
    pub checked: i64,
    /// When the type is read again against what was confirmed. 0 before.
    pub due: i64,
    /// What moved since then. Shown once the month is up, or at once when
    /// an answer was set aside.
    pub shifts: Vec<Shift>,
    pub quiet: bool,
}

/// One chosen folder and the sessions kept for it.
pub struct Source<'a> {
    pub id: u64,
    pub name: &'a str,
    pub sessions: Vec<&'a Session>,
}

fn pct(part: usize, whole: usize) -> u8 {
    if whole == 0 {
        0
    } else {
        ((part * 100 + whole / 2) / whole).min(100) as u8
    }
}
fn clamp(v: f64) -> u8 {
    v.round().clamp(0.0, 100.0) as u8
}
fn median(mut v: Vec<u32>) -> u32 {
    if v.is_empty() {
        return 0;
    }
    v.sort_unstable();
    v[v.len() / 2]
}
/// A first request that already holds a plan, or asks for one.
fn plans(text: &str) -> bool {
    let lower = text.to_lowercase();
    let words = [
        "plan",
        "plans",
        "planning",
        "spec",
        "specs",
        "prd",
        "roadmap",
        "milestones",
    ];
    // Korean runs words together, so these match inside a longer word.
    let stems = ["계획", "설계", "기획", "스펙", "명세"]; // i18n-ok: words people type
    lower.chars().count() >= LONG_FIRST
        || lower
            .split(|c: char| !c.is_alphanumeric())
            .any(|w| words.contains(&w))
        || stems.iter().any(|s| lower.contains(s))
}
fn ships(t: &crate::history::Turn) -> bool {
    t.committed || t.pushed || t.deployed
}

/// Counts everything the axes are made of.
pub fn measure(sources: &[Source], offset_minutes: i32) -> Metrics {
    // Every session weighs the same here, so a long one counts its newest few.
    let people: Vec<&Session> = sources
        .iter()
        .flat_map(|s| rules::by_people(&s.sessions))
        .filter(|s| !s.turns.is_empty())
        .collect();
    let mut m = Metrics {
        sessions: people.len() as u32,
        projects: sources
            .iter()
            .filter(|s| s.sessions.iter().any(|x| !x.auto))
            .count() as u32,
        ..Metrics::default()
    };
    if people.is_empty() {
        return m;
    }
    let first = people.iter().map(|s| s.started).min().unwrap_or(0);
    let last = people.iter().map(|s| s.ended).max().unwrap_or(0);
    m.days = ((last - first).max(0) / DAY) as u32 + 1;

    // Width: which sessions were at work in each ten-minute window.
    let mut windows: BTreeMap<i64, BTreeSet<usize>> = BTreeMap::new();
    for (i, s) in people.iter().enumerate() {
        for t in s.latest() {
            let end = t.at;
            let start = end - i64::from(t.took).max(60);
            for w in start.div_euclid(WINDOW)..=end.div_euclid(WINDOW) {
                windows.entry(w).or_default().insert(i);
            }
        }
    }
    m.windows = windows.len() as u32;
    m.overlap = pct(
        windows.values().filter(|s| s.len() >= 2).count(),
        windows.len(),
    );
    m.most = windows.values().map(|s| s.len() as u32).max().unwrap_or(0);
    m.helpers = pct(
        people
            .iter()
            .filter(|s| s.helpers[0] + s.helpers[1] > 0)
            .count(),
        people.len(),
    );

    // Handing over: how long the agent works alone, and how often the person
    // only says to carry on.
    let turns: Vec<&crate::history::Turn> = people.iter().flat_map(|s| s.latest()).collect();
    m.turns = turns.len() as u32;
    m.took = median(
        turns
            .iter()
            .filter(|t| t.took > 0)
            .map(|t| t.took)
            .collect(),
    );
    m.short = pct(
        turns
            .iter()
            .filter(|t| {
                let n = t.asked.trim().chars().count();
                n > 0 && n <= SHORT
            })
            .count(),
        turns.len(),
    );

    // Finishing: what came before a commit, push or deploy, and what after.
    let (mut shipped, mut tested, mut fixed) = (0usize, 0usize, 0usize);
    for s in &people {
        for (i, t) in s.latest().iter().enumerate() {
            if !ships(t) {
                continue;
            }
            shipped += 1;
            let before = s.latest()[..=i]
                .iter()
                .rev()
                .find(|u| rules::tests_of(u) != Tests::None);
            if before
                .is_some_and(|u| rules::tests_of(u) != Tests::Failed && t.at - u.at <= TESTED_FOR)
            {
                tested += 1
            }
            if s.latest()[i + 1..]
                .iter()
                .any(|u| u.edits > 0 && u.at - t.at <= DAY)
            {
                fixed += 1
            }
        }
    }
    m.ships = shipped as u32;
    m.tested = pct(tested, shipped);
    m.fixed = pct(fixed, shipped);

    // Starting: what the first request of a session looked like.
    m.planned = pct(
        people
            .iter()
            .filter(|s| plans(&s.latest()[0].asked))
            .count(),
        people.len(),
    );
    m.first = median(
        people
            .iter()
            .map(|s| s.latest()[0].asked.chars().count() as u32)
            .collect(),
    );

    m.claude = pct(
        people.iter().filter(|s| s.tool == Tool::Claude).count(),
        people.len(),
    );
    let mut parts = [0i64; 4];
    let offset = i64::from(offset_minutes) * 60;
    for s in &people {
        for (hour, seconds) in &s.hours {
            let local = (hour + offset).rem_euclid(DAY) / 3_600;
            let part = match local {
                6..=11 => 0,
                12..=17 => 1,
                18..=23 => 2,
                _ => 3,
            };
            parts[part] += i64::from(*seconds)
        }
    }
    m.peak = (0..4).max_by_key(|&i| (parts[i], -(i as i64))).unwrap_or(0) as u8;
    m
}

/// Where each axis leans, from the counts alone.
fn leans(m: &Metrics) -> [(u8, u32, bool); 4] {
    let start = 100 - clamp(50.0 + (f64::from(m.planned) - 25.0) * 1.5);
    let width = clamp(50.0 + (f64::from(m.overlap) - 25.0) * 1.3);
    let finish = clamp(0.6 * (100.0 - f64::from(m.tested)) + 0.4 * f64::from(m.fixed));
    let took = ((f64::from(m.took) - 45.0) / (300.0 - 45.0) * 100.0).clamp(0.0, 100.0);
    let short = (f64::from(m.short) * 4.0).min(100.0);
    let helpers = (f64::from(m.helpers) * 2.0).min(100.0);
    let handoff = 100 - clamp(0.6 * took + 0.25 * short + 0.15 * helpers);
    [
        (start, m.sessions, m.sessions >= 8),
        (width, m.sessions, m.windows >= 12 && m.sessions >= 4),
        (finish, m.ships, m.ships >= 4),
        (handoff, m.turns, m.turns >= 30),
    ]
}

fn strength(lean: u8, enough: bool) -> Strength {
    let d = (i32::from(lean) - 50).abs();
    if !enough {
        Strength::Unknown
    } else if d < 8 {
        Strength::Even
    } else if d < 20 {
        Strength::Slight
    } else {
        Strength::Clear
    }
}
const fn leaning(s: Strength) -> bool {
    matches!(s, Strength::Slight | Strength::Clear)
}

/// Where each axis leans now, to compare with later; -1 where it is unknown.
pub fn snapshot(v: &View) -> [i8; 4] {
    v.axes.each_ref().map(|a| {
        if a.strength == Strength::Unknown {
            -1
        } else {
            a.lean as i8
        }
    })
}

fn claim(axis: usize, pole: u8) -> &'static str {
    match (axis, pole) {
        (0, 0) => tr("I plan before building: I ask for a plan or a spec first."),
        (0, _) => tr("I start right away and shape it while it's being built."),
        (1, 0) => tr("I work in one session at a time."),
        (1, _) => tr("I run several sessions at once. A slow reply means I'm in another one."),
        (2, 0) => tr("I check before shipping: the tests run first."),
        (2, _) => tr("I ship first and fix right after."),
        (3, 0) => tr("I hand the work over and review the result. A short reply means carry on."),
        _ => tr("I stay close and steer each step myself."),
    }
}

/// The person's type and everything the screens show about it.
pub fn view(
    p: &Persona,
    sources: &[Source],
    now: i64,
    offset_minutes: i32,
    scanning: bool,
) -> View {
    let mut out = View {
        state: "idle",
        asked: p.asked,
        confirmed: p.confirmed,
        seen: p.seen,
        focus: p.focus.clone(),
        intro: p.intro.clone(),
        kind: -1,
        checked: p.checked,
        due: if p.confirmed > 0 {
            p.checked + RECHECK
        } else {
            0
        },
        quiet: p.quiet,
        ..View::default()
    };
    if p.asked == 0 {
        return out;
    }
    let m = measure(sources, offset_minutes);
    out.need = MIN_SESSIONS.saturating_sub(m.sessions);
    out.state = if scanning {
        "reading"
    } else if m.sessions < MIN_SESSIONS || m.days < MIN_DAYS {
        "early"
    } else {
        "ready"
    };
    let mut bits = 0usize;
    let mut open = 0;
    let mut set_aside = [false; 4];
    for (i, (lean, evidence, enough)) in leans(&m).into_iter().enumerate() {
        let strength = strength(lean, enough);
        // An axis in the middle keeps the sentence the person answered, so
        // it does not flip back and forth around the line.
        let pole = if strength == Strength::Even && p.answer(i) != 0 {
            p.poles[i]
        } else {
            u8::from(lean >= 50)
        };
        // An answer counts only for the sentence it was given to.
        let fits = p.poles[i] == pole;
        set_aside[i] = !fits && p.answer(i) != 0;
        let answer = if fits { p.answer(i) } else { 0 };
        let shown = leaning(strength) && answer != 3;
        if !shown {
            open += 1
        }
        bits |= usize::from(pole) << (3 - i);
        out.axes[i] = Axis {
            key: AXES[i],
            lean,
            pole,
            letter: if shown {
                LETTERS[i][pole as usize].into()
            } else {
                "?".into()
            },
            strength,
            evidence,
            claim: claim(i, pole).into(),
            answer,
            note: if fits {
                p.notes[i].clone()
            } else {
                String::new()
            },
        };
    }
    out.code = out
        .axes
        .iter()
        .map(|a| a.letter.as_str())
        .collect::<Vec<_>>()
        .join("·");
    out.kind = if open >= 3 { -1 } else { bits as i8 };
    let focus: BTreeSet<u64> = p.focus.iter().copied().collect();
    let mut projects: Vec<Project> = sources
        .iter()
        .map(|s| {
            let people = rules::by_people(&s.sessions);
            Project {
                id: s.id,
                name: s.name.to_owned(),
                sessions: people.len() as u32,
                worked: people.iter().map(|x| x.worked).sum(),
                focus: focus.contains(&s.id),
            }
        })
        .filter(|x| x.sessions > 0 || x.focus)
        .collect();
    projects.sort_by(|a, b| b.worked.cmp(&a.worked).then_with(|| a.name.cmp(&b.name)));
    out.metrics = m;
    out.projects = projects;
    if p.confirmed > 0 && out.state == "ready" {
        let moved: Vec<Shift> = out
            .axes
            .iter()
            .enumerate()
            .filter(|(i, a)| {
                let was = p.base[*i];
                leaning(a.strength)
                    && (was < 0
                        || !leaning(strength(was as u8, true))
                        || u8::from(was >= 50) != a.pole)
            })
            .map(|(i, a)| Shift {
                axis: i,
                pole: a.pole,
                answered: set_aside[i],
            })
            .collect();
        if now >= out.due || moved.iter().any(|s| s.answered) {
            out.shifts = moved
        }
    }
    // What the answers would change. It applies once the person confirms.
    out.memo = memo(&out);
    if careful(&out.axes) {
        out.effects.push("careful")
    }
    if !p.focus.is_empty() {
        out.effects.push("focus")
    }
    if !out.memo.is_empty() {
        out.effects.push("writer")
    }
    out
}

/// True when the person said they check before they ship, or not quite that
/// they ship first. A deploy is then worth a post only after a passing test.
pub fn careful(axes: &[Axis; 4]) -> bool {
    let a = &axes[2];
    if a.strength == Strength::Unknown {
        return false;
    }
    matches!((a.pole, a.answer), (0, 1 | 2) | (1, 2 | 3))
}

/// The note a coding agent may be given. Only answers the person gave.
fn memo(v: &View) -> String {
    let mut lines: Vec<String> = Vec::new();
    for a in &v.axes {
        if a.strength == Strength::Unknown {
            continue;
        }
        match a.answer {
            1 => lines.push(format!("- {}", a.claim)),
            2 if !a.note.trim().is_empty() => {
                lines.push(format!("- {} ({})", a.claim, a.note.trim()))
            }
            2 => lines.push(format!("- {} ({})", a.claim, tr("partly"))),
            _ => {}
        }
    }
    let focus: Vec<&str> = v
        .projects
        .iter()
        .filter(|p| p.focus)
        .map(|p| p.name.as_str())
        .collect();
    if !focus.is_empty() {
        lines.push(format!(
            "- {}",
            trf(
                "Building now: {projects}",
                &[("projects", &focus.join(", "))]
            )
        ))
    }
    let intro = v.intro.trim();
    if !intro.is_empty() {
        lines.push(format!(
            "- {}",
            trf("In my own words: {intro}", &[("intro", intro)])
        ))
    }
    if lines.is_empty() {
        return String::new();
    }
    format!(
        "# {}\n{}",
        tr("About me (from Vibemon, only what I confirmed)"),
        lines.join("\n")
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::Turn;

    const H: i64 = 3_600;

    fn turn(at: i64, asked: &str, took: u32) -> Turn {
        Turn {
            at,
            asked: asked.into(),
            report: "done".into(),
            took,
            edits: 1,
            ..Turn::default()
        }
    }
    fn session(id: &str, turns: Vec<Turn>) -> Session {
        Session {
            id: id.into(),
            started: turns.first().map_or(0, |t| t.at - 60),
            ended: turns.last().map_or(0, |t| t.at),
            requests: turns.len() as u32,
            hours: turns.iter().map(|t| (t.at - t.at % H, t.took)).collect(),
            worked: turns.iter().map(|t| i64::from(t.took)).sum(),
            turns,
            ..Session::default()
        }
    }
    /// Many sessions that overlap in pairs, long agent turns, short replies,
    /// commits without tests and edits after them.
    fn conductor() -> Vec<Session> {
        let mut out = Vec::new();
        for d in 0..12 {
            let base = 1_800_000_000 + d * DAY;
            for k in 0..2 {
                let start = base + k * 120;
                let mut turns: Vec<Turn> = (0..4)
                    .map(|i| {
                        turn(
                            start + i * 900,
                            if i == 0 { "fix the list" } else { "go on" },
                            600,
                        )
                    })
                    .collect();
                turns[2].committed = true;
                turns[2].pushed = true;
                out.push(session(&format!("s{d}{k}"), turns));
            }
        }
        out
    }

    #[test]
    fn nothing_is_worked_out_before_the_person_asks() {
        let sessions = conductor();
        let refs: Vec<&Session> = sessions.iter().collect();
        let sources = [Source {
            id: 1,
            name: "app",
            sessions: refs,
        }];
        let v = view(&Persona::default(), &sources, 0, 0, false);
        assert_eq!(v.state, "idle");
        assert_eq!(v.metrics, Metrics::default());
        assert!(v.code.is_empty());
    }

    #[test]
    fn reads_a_conductor_from_overlapping_handed_over_sessions() {
        let sessions = conductor();
        let refs: Vec<&Session> = sessions.iter().collect();
        let sources = [Source {
            id: 1,
            name: "app",
            sessions: refs,
        }];
        let p = Persona {
            asked: 1,
            ..Persona::default()
        };
        let v = view(&p, &sources, 0, 0, false);
        assert_eq!(v.state, "ready");
        assert_eq!(v.metrics.sessions, 24);
        assert!(v.metrics.overlap >= 80, "{:?}", v.metrics);
        assert_eq!(v.metrics.most, 2);
        assert_eq!(v.axes[1].letter, "O");
        assert_eq!(v.axes[2].letter, "S", "no tests before the commits");
        assert_eq!(v.axes[3].letter, "D", "ten-minute turns and short replies");
        assert_eq!(v.axes[0].letter, "J", "short first requests");
        assert_eq!(v.code, "J·O·S·D");
        assert_eq!(v.kind, 0b1110);
        assert!(v.memo.is_empty(), "nothing answered yet");
        assert!(v.effects.is_empty());
    }

    #[test]
    fn too_little_history_is_early_and_a_scan_is_reading() {
        let sessions: Vec<Session> = conductor().into_iter().take(6).collect();
        let refs: Vec<&Session> = sessions.iter().collect();
        let sources = [Source {
            id: 1,
            name: "app",
            sessions: refs,
        }];
        let p = Persona {
            asked: 1,
            ..Persona::default()
        };
        let v = view(&p, &sources, 0, 0, false);
        assert_eq!(v.state, "early");
        assert_eq!(v.need, 14);
        assert_eq!(view(&p, &sources, 0, 0, true).state, "reading");
    }

    #[test]
    fn scripted_sessions_do_not_count() {
        let mut sessions = conductor();
        for s in &mut sessions {
            s.auto = true
        }
        let refs: Vec<&Session> = sessions.iter().collect();
        let sources = [Source {
            id: 1,
            name: "app",
            sessions: refs,
        }];
        let p = Persona {
            asked: 1,
            ..Persona::default()
        };
        let v = view(&p, &sources, 0, 0, false);
        assert_eq!(v.metrics.sessions, 0);
        assert_eq!(v.code, "?·?·?·?");
        assert_eq!(v.kind, -1);
    }

    #[test]
    fn only_confirmed_answers_reach_the_memo_and_the_rules() {
        let sessions = conductor();
        let refs: Vec<&Session> = sessions.iter().collect();
        let sources = [Source {
            id: 7,
            name: "app",
            sessions: refs,
        }];
        let mut p = Persona {
            asked: 1,
            confirmed: 2,
            answers: [0, 1, 2, 3],
            poles: [1, 1, 1, 0],
            focus: vec![7],
            intro: "One person, many products.".into(),
            ..Persona::default()
        };
        p.notes[2] = "tests before a deploy".into();
        let v = view(&p, &sources, 0, 0, false);
        assert_eq!(v.axes[3].letter, "?", "the person said no");
        assert_eq!(v.code, "J·O·S·?");
        assert!(v.memo.contains(claim(1, 1)));
        assert!(v.memo.contains("tests before a deploy"));
        assert!(!v.memo.contains(claim(3, 0)), "a no stays out");
        assert!(
            !v.memo.contains(claim(0, 1)),
            "an unanswered axis stays out"
        );
        assert!(v.memo.contains("app"));
        assert!(v.memo.contains("One person, many products."));
        assert_eq!(v.effects, vec!["careful", "focus", "writer"]);
        assert!(careful(&v.axes), "ship first, only partly");
    }

    #[test]
    fn tests_before_each_commit_lean_to_checking() {
        let mut sessions = conductor();
        for s in &mut sessions {
            s.turns[1].tested = true;
            s.turns[1].tests = Tests::Passed;
            for t in &mut s.turns[3..] {
                t.edits = 0
            }
        }
        let refs: Vec<&Session> = sessions.iter().collect();
        let sources = [Source {
            id: 1,
            name: "app",
            sessions: refs,
        }];
        let p = Persona {
            asked: 1,
            ..Persona::default()
        };
        let v = view(&p, &sources, 0, 0, false);
        assert_eq!(v.metrics.tested, 100);
        assert_eq!(v.metrics.fixed, 0);
        assert_eq!(v.axes[2].letter, "V");
    }

    /// The conductor's sessions, now with a passing test before every
    /// commit and nothing fixed after.
    fn checked_first() -> Vec<Session> {
        let mut sessions = conductor();
        for s in &mut sessions {
            s.turns[1].tested = true;
            s.turns[1].tests = Tests::Passed;
            for t in &mut s.turns[3..] {
                t.edits = 0
            }
        }
        sessions
    }
    fn confirmed_on(sessions: &[Session], at: i64) -> Persona {
        let refs: Vec<&Session> = sessions.iter().collect();
        let sources = [Source {
            id: 1,
            name: "app",
            sessions: refs,
        }];
        let mut p = Persona {
            asked: 1,
            ..Persona::default()
        };
        p.base = snapshot(&view(&p, &sources, at, 0, false));
        p.confirmed = at;
        p.checked = at;
        p
    }

    #[test]
    fn a_month_after_confirming_the_type_is_compared_again() {
        let before = conductor();
        let p = confirmed_on(&before, 1_000);
        let after = checked_first();
        let refs: Vec<&Session> = after.iter().collect();
        let sources = [Source {
            id: 1,
            name: "app",
            sessions: refs,
        }];
        let soon = view(&p, &sources, 1_000 + RECHECK - 1, 0, false);
        assert_eq!(soon.due, 1_000 + RECHECK);
        assert!(soon.shifts.is_empty(), "not before the month is up");
        let later = view(&p, &sources, 1_000 + RECHECK, 0, false);
        assert_eq!(
            later.shifts,
            vec![Shift {
                axis: 2,
                pole: 0,
                answered: false
            }],
            "finishing moved to checking first"
        );
        let same = view(
            &p,
            &[Source {
                id: 1,
                name: "app",
                sessions: before.iter().collect(),
            }],
            1_000 + RECHECK,
            0,
            false,
        );
        assert!(same.shifts.is_empty(), "nothing moved");
    }

    #[test]
    fn an_answered_axis_that_turns_is_set_aside_at_once() {
        let before = conductor();
        let mut p = confirmed_on(&before, 1_000);
        p.answers[2] = 2;
        p.poles[2] = 1;
        p.notes[2] = "tests before a deploy".into();
        let after = checked_first();
        let refs: Vec<&Session> = after.iter().collect();
        let sources = [Source {
            id: 1,
            name: "app",
            sessions: refs,
        }];
        let v = view(&p, &sources, 1_001, 0, false);
        assert_eq!(
            v.shifts,
            vec![Shift {
                axis: 2,
                pole: 0,
                answered: true
            }],
            "told at once, not a month later"
        );
        assert_eq!(v.axes[2].answer, 0, "the answer was for the other sentence");
        assert!(v.axes[2].note.is_empty());
        assert!(!careful(&v.axes));
        assert!(!v.memo.contains(claim(2, 1)) && !v.memo.contains("tests before a deploy"));
    }

    #[test]
    fn a_long_or_planning_first_request_counts_as_a_plan() {
        assert!(plans("Write a plan for the import first"));
        assert!(plans(&"x".repeat(LONG_FIRST)));
        assert!(!plans("fix the list"));
        assert!(!plans("explanation of the planet view"), "only whole words");
        assert!(plans("로그인 화면 설계부터 해줘")); // i18n-ok: a request as typed
    }
}
