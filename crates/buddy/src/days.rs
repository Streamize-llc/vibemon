//! What each day held, short enough to look back over a year of them: the
//! projects, how long, and the sessions that took most of the time.
use crate::history::{Session, Tool};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

const DAY: i64 = 86_400;
/// How far back a plugin can look.
pub const REACH: i64 = 400;
/// Projects and sessions told for one day. The longest ones stay.
const PROJECTS: usize = 12;
const WORK: usize = 12;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Day {
    /// Local days since the epoch.
    pub day: i64,
    pub rows: Vec<Row>,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Row {
    pub project: u64,
    pub name: String,
    pub seconds: u32,
    pub sessions: u32,
    pub fails: u32,
    pub work: Vec<Work>,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Work {
    pub title: String,
    pub tool: Tool,
    pub seconds: u32,
}

/// Counts the days one project was worked on, from the sessions kept of it.
pub fn count<'a>(
    into: &mut BTreeMap<i64, Vec<Row>>,
    project: u64,
    name: &str,
    sessions: impl Iterator<Item = &'a Session>,
    offset: i32,
) {
    let day = |at: i64| (at + i64::from(offset) * 60).div_euclid(DAY);
    let mut rows: BTreeMap<i64, Row> = BTreeMap::new();
    for s in sessions.filter(|s| !s.auto) {
        let mut spent: BTreeMap<i64, u32> = s.turns.iter().map(|t| (day(t.at), 0)).collect();
        for (hour, seconds) in &s.hours {
            *spent.entry(day(*hour)).or_default() += seconds
        }
        for (at, seconds) in spent {
            let row = rows.entry(at).or_default();
            row.sessions += 1;
            row.seconds += seconds;
            row.work.push(Work {
                title: crate::mask::clip(&s.title, 80),
                tool: s.tool,
                seconds,
            })
        }
        for (at, _) in s.checks.iter().filter(|(_, passed)| !passed) {
            if let Some(row) = rows.get_mut(&day(*at)) {
                row.fails += 1
            }
        }
    }
    for (at, mut row) in rows {
        (row.project, row.name) = (project, name.to_owned());
        into.entry(at).or_default().push(row)
    }
}

/// Puts what was kept of older days next to what the records still show. The
/// records lose their oldest hours first, so the fuller row of a day wins.
pub fn join(kept: &[Day], counted: BTreeMap<i64, Vec<Row>>, today: i64) -> Vec<Day> {
    let mut all = counted;
    for d in kept {
        let rows = all.entry(d.day).or_default();
        for row in &d.rows {
            match rows.iter_mut().find(|r| r.project == row.project) {
                Some(now) if now.seconds >= row.seconds => {}
                Some(now) => *now = row.clone(),
                None => rows.push(row.clone()),
            }
        }
    }
    all.into_iter()
        .filter(|(day, rows)| (today - REACH + 1..=today).contains(day) && !rows.is_empty())
        .map(|(day, rows)| short(day, rows))
        .collect()
}
fn short(day: i64, mut rows: Vec<Row>) -> Day {
    rows.sort_by(|a, b| b.seconds.cmp(&a.seconds).then(a.project.cmp(&b.project)));
    rows.truncate(PROJECTS);
    let mut order: Vec<(u32, usize, usize)> = Vec::new();
    for (r, row) in rows.iter_mut().enumerate() {
        row.work.sort_by(|a, b| b.seconds.cmp(&a.seconds));
        order.extend(row.work.iter().enumerate().map(|(n, w)| (w.seconds, r, n)))
    }
    order.sort_by(|a, b| b.0.cmp(&a.0).then((a.1, a.2).cmp(&(b.1, b.2))));
    let told: BTreeSet<(usize, usize)> = order.iter().take(WORK).map(|o| (o.1, o.2)).collect();
    for (r, row) in rows.iter_mut().enumerate() {
        let most = told.iter().filter(|t| t.0 == r).count();
        row.work.truncate(most)
    }
    Day { day, rows }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::Turn;

    const NOON: i64 = 20_000 * DAY + 12 * 3_600;

    fn session(title: &str, hours: &[(i64, u32)]) -> Session {
        Session {
            title: title.into(),
            hours: hours.to_vec(),
            ..Session::default()
        }
    }
    fn counted(list: &[Session]) -> BTreeMap<i64, Vec<Row>> {
        let mut out = BTreeMap::new();
        count(&mut out, 1, "framekit", list.iter(), 0);
        out
    }

    #[test]
    fn a_session_is_told_on_each_day_it_took() {
        let mut long = session("Reuse frames", &[(NOON - DAY, 600), (NOON, 900)]);
        long.checks = vec![(NOON, false), (NOON, true)];
        let script = Session {
            auto: true,
            ..session("nightly", &[(NOON, 9_000)])
        };
        let quiet = Session {
            turns: vec![Turn {
                at: NOON,
                ..Turn::default()
            }],
            ..session("Ask", &[])
        };
        let days = join(&[], counted(&[long, script, quiet]), 20_000);
        assert_eq!(days.len(), 2);
        assert_eq!((days[0].day, days[0].rows[0].seconds), (19_999, 600));
        let today = &days[1].rows[0];
        assert_eq!((today.seconds, today.sessions, today.fails), (900, 2, 1));
        assert_eq!(today.work[0].title, "Reuse frames");
    }
    #[test]
    fn a_day_stays_whole_when_the_records_shrink() {
        let whole = join(&[], counted(&[session("A", &[(NOON, 900)])]), 20_000);
        // Later the records hold less of that day, then nothing.
        let less = counted(&[session("A", &[(NOON, 300)])]);
        assert_eq!(join(&whole, less, 20_020), whole);
        assert_eq!(join(&whole, BTreeMap::new(), 20_090), whole);
        // More of it was found, as when an old file came back.
        let more = counted(&[session("A", &[(NOON, 1_200)])]);
        assert_eq!(join(&whole, more, 20_020)[0].rows[0].seconds, 1_200);
        // A year and a month later it is gone.
        assert!(join(&whole, BTreeMap::new(), 20_000 + REACH).is_empty());
    }
    #[test]
    fn a_busy_day_keeps_its_longest_work() {
        let many: Vec<_> = (0..40)
            .map(|i| session(&format!("s{i}"), &[(NOON, 100 + i)]))
            .collect();
        let day = &join(&[], counted(&many), 20_000)[0];
        assert_eq!(day.rows[0].work.len(), WORK);
        assert_eq!(day.rows[0].work[0].title, "s39");
        assert_eq!(day.rows[0].sessions, 40);
    }
}
