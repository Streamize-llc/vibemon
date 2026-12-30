//! Optional, device-local habit study. Explicit public-original checks use the
//! same standard on all 28 days. Activity, copies and clicks are never posts.
use crate::{day_key, require, Channel, Delivery, Desk, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
const DAY: i64 = 86_400_000;
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "camelCase")]
pub enum Check {
    Original,
    None,
    Missing,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "camelCase")]
pub enum Issue {
    Exposure,
    NoApproval,
    WrongAccount,
    Duplicate,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Exit {
    TooBusy,
    Notifications,
    NoValue,
    Privacy,
    Technical,
    Other,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "camelCase")]
pub enum Event {
    ProjectAllowed,
    FirstSignal,
    FactVerified,
    DraftReady,
    DraftOpened,
    Reviewed,
    Edited,
    Rejected,
    Copied,
    PostConfirmed,
    Unknown,
    NotificationsOff,
    Disconnected,
    InstallFailed,
    RecoveryFailed,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Interest {
    Products,
    Languages,
    FollowUps,
    Team,
    None,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Survey {
    pub feature: Interest,
    pub usd: u8,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Study {
    pub started: i64,
    pub offset: i32,
    pub api: bool,
    pub channels: BTreeSet<Channel>,
    pub days: [Check; 28],
    pub events: BTreeMap<Event, BTreeSet<u8>>,
    pub first_draft_minutes: Option<u32>,
    pub left: Option<Exit>,
    pub survey: Option<Survey>,
}
#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Findings {
    pub before: u8,
    pub after: u8,
    pub checked: u8,
    pub elapsed: u8,
    pub change: Option<f64>,
    pub week_two: bool,
    pub receipts: BTreeSet<u8>,
    pub uncertain: usize,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    #[serde(flatten)]
    pub study: Study,
    pub findings: Findings,
    pub dates: Vec<String>,
}
#[derive(Deserialize)]
#[serde(
    tag = "op",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum StudyAction {
    Start {
        channels: BTreeSet<Channel>,
        consent: bool,
        api: bool,
    },
    Day {
        index: usize,
        value: Check,
    },
    Stop {
        reason: Exit,
    },
    Forget {},
    Survey {
        answer: Survey,
    },
    Mark {
        event: Event,
    },
    Safety {
        issue: Issue,
    },
}
impl Study {
    pub fn begin(
        now: i64,
        offset: i32,
        channels: BTreeSet<Channel>,
        consent: bool,
        api: bool,
        desk: &Desk,
    ) -> Result<Self> {
        require(
            consent && !channels.is_empty() && (-840..=840).contains(&offset),
            "Agree to a local study and choose at least one channel",
        )?;
        require(
            !api || desk
                .connections
                .values()
                .any(|c| c.writable && channels.contains(&c.channel)),
            "Link an eligible account before starting an API study",
        )?;
        Ok(Self {
            started: now,
            offset,
            api,
            channels,
            days: [Check::Missing; 28],
            events: BTreeMap::new(),
            first_draft_minutes: None,
            left: None,
            survey: None,
        })
    }
    fn day(&self, at: i64) -> i64 {
        let shift = i64::from(self.offset) * 60_000;
        (at + shift).div_euclid(DAY) - (self.started + shift).div_euclid(DAY)
    }
    pub fn mark(&mut self, event: Event, at: i64) {
        let n = self.day(at);
        if self.left.is_some() || !(0..14).contains(&n) || at < self.started {
            return;
        }
        self.events.entry(event).or_default().insert(n as u8);
        if event == Event::DraftReady {
            self.first_draft_minutes
                .get_or_insert(((at - self.started) / 60_000) as u32);
        }
    }
    pub fn check(&mut self, index: usize, value: Check, now: i64) -> Result<()> {
        require(
            self.left.is_none() && index < 28 && (index as i64 - 14) <= self.day(now),
            "Choose a day already observed",
        )?;
        self.days[index] = value;
        Ok(())
    }
    pub fn observe(&mut self, desk: &Desk, now: i64) {
        if !desk.projects.is_empty() {
            self.mark(Event::ProjectAllowed, now)
        }
        if !desk.ledger.0.is_empty() {
            self.mark(Event::FirstSignal, now)
        }
        if desk
            .evidence
            .values()
            .any(|e| e.valid && e.proof.score() > 0)
        {
            self.mark(Event::FactVerified, now)
        }
        if desk
            .drafts
            .values()
            .any(|d| !d.stale && d.rejection.is_none())
        {
            self.mark(Event::DraftReady, now)
        }
        for o in desk.posts.values() {
            if o.created < self.started || !self.channels.contains(&o.approval.channel) {
                continue;
            }
            if matches!(o.status, Delivery::Confirmed | Delivery::LinkPending)
                && o.remote_id.is_some()
            {
                if let Some(at) = o.published_at {
                    self.mark(Event::PostConfirmed, at)
                }
            } else if o.status == Delivery::Unknown {
                self.mark(Event::Unknown, o.created)
            }
        }
    }
    pub fn summary(&self, desk: &Desk, now: i64, stopped: bool) -> Summary {
        let elapsed = self.day(now).clamp(0, 14) as u8;
        let checked = self.days.iter().filter(|s| **s != Check::Missing).count() as u8;
        let count = |slice: &[Check]| slice.iter().filter(|s| **s == Check::Original).count() as u8;
        let before = count(&self.days[..14]);
        let after = count(&self.days[14..]);
        let complete = checked == 28 && elapsed == 14 && !stopped && self.left.is_none();
        let week_two = self
            .events
            .get(&Event::Reviewed)
            .is_some_and(|ds| ds.iter().any(|i| *i >= 7));
        let mut receipts = BTreeSet::new();
        let mut uncertain = 0;
        for row in desk
            .posts
            .values()
            .filter(|o| self.channels.contains(&o.approval.channel))
        {
            if let (Some(at), Some(_)) = (row.published_at, row.remote_id.as_ref()) {
                let day = self.day(at) + 14;
                if (0..28).contains(&day)
                    && at <= now
                    && matches!(row.status, Delivery::Confirmed | Delivery::LinkPending)
                {
                    receipts.insert(day as u8);
                }
            } else if (0..14).contains(&self.day(row.created))
                && !matches!(row.status, Delivery::Cancelled | Delivery::Failed)
            {
                uncertain += 1
            }
        }
        let findings = Findings {
            before,
            after,
            checked,
            elapsed,
            change: complete.then_some((after as f64 - before as f64) / 2.),
            week_two,
            receipts,
            uncertain,
        };
        let dates = (-14..14)
            .map(|n| day_key(self.started + n * DAY, self.offset))
            .collect();
        Summary {
            study: self.clone(),
            findings,
            dates,
        }
    }
}
// Price discovery is separate from subscriptions, model bills and revenue.
impl Survey {
    pub fn validated(self) -> Result<Self> {
        require(
            [0, 5, 10, 20, 40].contains(&self.usd)
                && (self.feature != Interest::None || self.usd == 0),
            "Choose one of the survey options",
        )?;
        Ok(self)
    }
}
#[derive(Debug, PartialEq)]
pub struct Cohort {
    pub enrolled: usize,
    pub complete: usize,
    pub median: Option<f64>,
    pub returned: usize,
    pub eligible: bool,
}
/// Only aggregate within a pre-declared OS + workflow cohort. People who
/// withdraw still count toward the denominator for second-week retention.
pub fn assess(samples: &[Findings], incidents: usize, min_complete: usize) -> Cohort {
    let enrolled = samples.len();
    let mut values: Vec<_> = samples.iter().filter_map(|s| s.change).collect();
    values.sort_by(f64::total_cmp);
    let complete = values.len();
    let returned = samples.iter().filter(|s| s.week_two).count();
    let median = (complete > 0).then(|| (values[(complete - 1) / 2] + values[complete / 2]) / 2.);
    let eligible = incidents == 0
        && complete >= min_complete
        && median.is_some_and(|v| v >= 1.)
        && returned * 2 >= enrolled;
    Cohort {
        enrolled,
        complete,
        median,
        returned,
        eligible,
    }
}
