//! Facts that are read only while a page asks for them: what today's tokens
//! would cost, how much an open session carries along, lines changed, checks
//! and deploys, and stars. This module holds their shape and nothing that
//! reads them. Every row names its project, so a phone or a team is given
//! only the rows it may see.
use serde::Serialize;

/// Which of them the pages on a board, or in a terminal, ask for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Wants {
    pub money: bool,
    /// How much each open session hands to the model.
    pub tokens: bool,
    pub lines: bool,
    pub deploys: bool,
    pub stars: bool,
}
impl Wants {
    pub fn any(self) -> bool {
        self.money || self.tokens || self.lines || self.outside()
    }
    /// What only a service outside this computer can answer.
    pub fn outside(self) -> bool {
        self.deploys || self.stars
    }
}
impl std::ops::BitOr for Wants {
    type Output = Self;
    fn bitor(self, other: Self) -> Self {
        Self {
            money: self.money || other.money,
            tokens: self.tokens || other.tokens,
            lines: self.lines || other.lines,
            deploys: self.deploys || other.deploys,
            stars: self.stars || other.stars,
        }
    }
}

/// How far one kind of fact is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Stand {
    /// No page asks for it, or the person turned it off.
    #[default]
    Off,
    /// The first look is not finished.
    Reading,
    Ok,
}

/// What today's answers of one model in one project would cost.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Spent {
    pub project: u64,
    /// The model as the record names it, without its date.
    pub model: String,
    /// US dollars at list price since local midnight, and in the last hour.
    pub usd: f64,
    pub hour: f64,
    /// Answers whose price is not known. They are in neither number.
    pub unpriced: u32,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Money {
    pub state: Stand,
    /// The local day it is about, counted from 1970.
    pub day: i64,
    /// The day the list prices were read.
    pub prices: &'static str,
    pub rows: Vec<Spent>,
}

/// Lines added and removed and commits made on the last seven days, today
/// last.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Edited {
    pub project: u64,
    pub days: [[u32; 3]; 7],
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Lines {
    pub state: Stand,
    /// The local day the last of the seven is, counted from 1970.
    pub day: i64,
    pub rows: Vec<Edited>,
}

/// What a service said when it was asked about one project.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Reach {
    Ok,
    /// It answered, and there is nothing to show.
    #[default]
    None,
    /// Its program is missing or nobody is signed in to it.
    Signin,
    /// It could not be reached.
    Offline,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Went {
    Ok,
    Bad,
    #[default]
    Run,
}
/// Checks run on GitHub and deploys on Vercel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum What {
    #[default]
    Check,
    Deploy,
}
/// The newest check or deploy of one project.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Shipped {
    pub project: u64,
    /// The repository or the site, by its name alone.
    pub name: String,
    pub what: What,
    pub reach: Reach,
    pub state: Went,
    pub at: i64,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Deploys {
    pub state: Stand,
    pub rows: Vec<Shipped>,
}
/// The stars of one public repository.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Starred {
    pub project: u64,
    pub repo: String,
    pub reach: Reach,
    pub stars: u32,
    /// The day it was made, as 2026-12-31.
    pub since: String,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Stars {
    pub state: Stand,
    pub rows: Vec<Starred>,
}

/// Everything read so far.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Readings {
    pub money: Money,
    /// Tokens an open session hands to the model with each answer, by the
    /// key its row has among the open sessions.
    pub tokens: std::collections::BTreeMap<String, u64>,
    pub lines: Lines,
    pub deploys: Deploys,
    pub stars: Stars,
}
impl Readings {
    /// What may be shown on local day `today`: only rows of projects that are
    /// read now, and nothing of another day under the name of today.
    pub fn settled(mut self, today: i64, on: impl Fn(u64) -> bool, outside: bool) -> Self {
        self.money.rows.retain(|r| on(r.project));
        if self.money.state == Stand::Ok && self.money.day != today {
            self.money.state = Stand::Reading;
            self.money.rows.clear();
        }
        self.lines.rows.retain(|r| on(r.project));
        let gone = today - self.lines.day;
        if self.lines.state == Stand::Ok && gone != 0 {
            if (1..7).contains(&gone) {
                for row in &mut self.lines.rows {
                    row.days.rotate_left(gone as usize);
                    row.days[7 - gone as usize..].fill([0; 3])
                }
                self.lines.day = today;
            } else {
                self.lines.state = Stand::Reading;
                self.lines.rows.clear();
            }
        }
        if !outside {
            self.deploys = Deploys::default();
            self.stars = Stars::default();
        }
        self.deploys.rows.retain(|r| on(r.project));
        self.stars.rows.retain(|r| on(r.project));
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn full() -> Readings {
        Readings {
            money: Money {
                state: Stand::Ok,
                day: 100,
                prices: "2026-12-31",
                rows: [1, 2]
                    .map(|project| Spent {
                        project,
                        usd: 1.0,
                        ..Spent::default()
                    })
                    .into(),
            },
            lines: Lines {
                state: Stand::Ok,
                day: 100,
                rows: vec![Edited {
                    project: 1,
                    days: std::array::from_fn(|i| [i as u32 + 1, 0, 1]),
                }],
            },
            deploys: Deploys {
                state: Stand::Ok,
                rows: vec![Shipped {
                    project: 2,
                    ..Shipped::default()
                }],
            },
            stars: Stars {
                state: Stand::Ok,
                rows: vec![Starred::default()],
            },
            ..Readings::default()
        }
    }

    #[test]
    fn a_project_that_is_no_longer_read_shows_nothing() {
        let r = full().settled(100, |id| id == 1, true);
        assert_eq!((r.money.rows.len(), r.lines.rows.len()), (1, 1));
        assert!(r.deploys.rows.is_empty() && r.stars.rows.is_empty());
        assert_eq!(r.deploys.state, Stand::Ok);
        // Turned off, it is not a service with nothing to say.
        let r = full().settled(100, |_| true, false);
        assert_eq!((r.deploys.state, r.stars.state), (Stand::Off, Stand::Off));
        assert!(r.deploys.rows.is_empty() && r.stars.rows.is_empty());
        assert_eq!(r.money.rows.len(), 2);
    }

    #[test]
    fn yesterday_is_never_shown_as_today() {
        let r = full().settled(102, |_| true, true);
        assert_eq!((r.money.state, r.money.rows.len()), (Stand::Reading, 0));
        // The days move along, and the new ones have nothing yet.
        let days = r.lines.rows[0].days;
        assert_eq!(days.map(|d| d[0]), [3, 4, 5, 6, 7, 0, 0]);
        assert_eq!((r.lines.state, r.lines.day), (Stand::Ok, 102));
        // A clock set back, or a week away: read again.
        for today in [99, 107] {
            let r = full().settled(today, |_| true, true);
            assert_eq!((r.lines.state, r.lines.rows.len()), (Stand::Reading, 0));
        }
        // What was never read stays what it was.
        let off = Readings::default().settled(5, |_| true, true);
        assert_eq!(off, Readings::default());
    }

    #[test]
    fn asks_are_put_together() {
        let a = Wants {
            money: true,
            ..Wants::default()
        };
        let b = Wants {
            stars: true,
            ..Wants::default()
        };
        assert!((a | b).money && (a | b).stars && !(a | b).lines);
        assert!(!a.outside() && b.outside() && b.any() && !Wants::default().any());
    }
}
