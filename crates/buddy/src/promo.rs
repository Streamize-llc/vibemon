//! One product, one week: a post, an answer to one person and a look at the
//! replies. Holds what posts of a product are for, what the last reading
//! said about it, and what the person did. Nothing here is guessed: a post
//! counts as out only when the person or the service said so.
use crate::{
    i18n::tr,
    mask::clean,
    state::{Folder, DAY},
    story,
};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

/// Where a post can go. The first two have a composer that takes the text.
pub const PLACES: [&str; 8] = [
    "threads",
    "x",
    "naver",
    "disquiet",
    "geeknews",
    "showhn",
    "producthunt",
    "indiehackers",
];
/// 0 not said, then before launch, first users, a new version.
pub const GOALS: u8 = 4;
/// Posts remembered for one product, and how many of them are shown.
const KEEP: usize = 80;
const SHOWN: usize = 40;
/// Weeks in the row that shows how often a product was told about.
const WEEKS: i64 = 8;
const AVOID: usize = 200;
const SITE: usize = 200;

/// The number of the week a moment falls in, Monday first, where the person
/// is. `offset` is minutes east of UTC.
pub fn week(at: i64, offset: i32) -> i64 {
    // Day 0 was a Thursday.
    ((at + i64::from(offset) * 60).div_euclid(DAY) + 3).div_euclid(7)
}
/// The moment that week began: Monday at midnight, where the person is.
pub fn begins(at: i64, offset: i32) -> i64 {
    (week(at, offset) * 7 - 3) * DAY - i64::from(offset) * 60
}

/// A post that went out.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sent {
    pub idea: String,
    pub title: String,
    pub place: String,
    pub at: i64,
    pub text: String,
    /// The service's name for the post, when the service took it. Empty when a
    /// person said it went out.
    pub post: String,
}
/// A composer was opened with a post, and nobody said yet whether it went out.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Opened {
    pub idea: String,
    pub place: String,
    pub at: i64,
}
/// What the person did in one week.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Week {
    pub n: i64,
    pub skipped: bool,
    pub replied: bool,
    pub checked: bool,
    /// The person said this is no launch week.
    pub plain: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Promo {
    pub goal: u8,
    /// The tone of this product's posts, or the usual one.
    pub tone: Option<u8>,
    /// Words the posts must not use, separated by commas.
    pub avoid: String,
    /// The product's own address, for the first reply.
    pub site: String,
    /// Places besides Threads and X.
    pub places: Vec<String>,
    /// When its records were last read, and the newest record seen then.
    pub read: i64,
    pub read_to: i64,
    /// Why the last reading found nothing, in the tool's words.
    pub none: String,
    /// Words people with this problem would write, to look for them.
    pub search: Vec<String>,
    /// What came out this week and what changed in it.
    pub release: String,
    pub changes: Vec<String>,
    pub released: i64,
    pub opened: Opened,
    pub week: Week,
    pub sent: Vec<Sent>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "do", rename_all = "camelCase", deny_unknown_fields)]
pub enum Change {
    Goal {
        goal: u8,
    },
    Tone {
        tone: Option<u8>,
    },
    Avoid {
        text: String,
    },
    Site {
        text: String,
    },
    Place {
        place: String,
        on: bool,
    },
    /// The composer of a place was opened with this idea.
    Open {
        idea: String,
        place: String,
    },
    /// It was opened and did not go out.
    NotYet {},
    Sent {
        idea: String,
        place: String,
    },
    Unsent {
        idea: String,
        place: String,
    },
    /// No post this week.
    Skip {
        on: bool,
    },
    Replied {
        on: bool,
    },
    Checked {
        on: bool,
    },
    /// Not a launch week after all.
    Plain {
        on: bool,
    },
    /// A story that was turned down may be offered again.
    Forgive {
        title: String,
    },
}

/// How one product stands this week.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    pub goal: u8,
    pub tone: Option<u8>,
    pub avoid: String,
    pub site: String,
    pub places: Vec<String>,
    pub read: i64,
    pub none: String,
    pub search: Vec<String>,
    pub release: String,
    pub changes: Vec<String>,
    pub launch: bool,
    /// The idea whose composer was opened, the place and when, or nothing.
    pub opened: Option<OpenedView>,
    pub skipped: bool,
    pub posted: bool,
    pub replied: bool,
    pub checked: bool,
    /// Something is left for this week.
    pub left: bool,
    /// The last eight weeks, oldest first: whether a post went out.
    pub weeks: Vec<bool>,
    pub sent: Vec<SentView>,
    /// Stories the person turned down.
    pub passed: Vec<String>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenedView {
    pub idea: String,
    pub place: String,
    pub at: i64,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SentView {
    pub idea: String,
    pub title: String,
    pub place: String,
    pub at: i64,
}

fn ensure(ok: bool, message: &str) -> Result<(), String> {
    if ok {
        Ok(())
    } else {
        Err(message.into())
    }
}
fn place(name: &str) -> Result<String, String> {
    PLACES
        .iter()
        .find(|p| **p == name)
        .map(|p| (*p).to_owned())
        .ok_or_else(|| tr("Choose where to post.").into())
}
/// An address as a person would paste it, with https in front, or nothing.
pub fn site(text: &str) -> Option<String> {
    static SITE_RE: OnceLock<Regex> = OnceLock::new();
    let re = SITE_RE.get_or_init(|| {
        Regex::new(r"^(?:https?://)?((?:[a-zA-Z0-9](?:[a-zA-Z0-9-]*[a-zA-Z0-9])?\.)+[a-zA-Z]{2,})(/[A-Za-z0-9._~/%+=&?#-]*)?$")
            .expect("static expression")
    });
    let c = re.captures(text.trim())?;
    let rest = c.get(2).map_or("", |m| m.as_str());
    let out = format!(
        "https://{}{}",
        c[1].to_lowercase(),
        if rest == "/" { "" } else { rest }
    );
    (out.len() <= SITE).then_some(out)
}
/// Words to keep out, lowercase, as the check needs them.
pub fn words(text: &str) -> Vec<String> {
    text.split([',', '，', '\n'])
        .map(|t| t.trim().to_lowercase())
        .filter(|t| !t.is_empty())
        .collect()
}

impl Promo {
    /// This week's page, blank when a new week has begun.
    pub(crate) fn this(&mut self, n: i64) -> &mut Week {
        if self.week.n != n {
            self.week = Week {
                n,
                ..Week::default()
            }
        }
        &mut self.week
    }
    /// Whether a post of this product went out in week `n`.
    pub fn out(&self, n: i64, offset: i32) -> bool {
        self.sent.iter().any(|s| week(s.at, offset) == n)
    }
    pub fn skipped(&self, n: i64) -> bool {
        self.week.n == n && self.week.skipped
    }
    fn launch(&self, n: i64, offset: i32) -> bool {
        let out = self.released > 0 && week(self.released, offset) == n;
        (out || self.goal == 3) && !(self.week.n == n && self.week.plain)
    }
}

impl Folder {
    /// Notes that a post went out somewhere.
    pub fn sent(&mut self, id: &str, to: &str, now: i64) -> bool {
        self.sent_as(id, to, "", now)
    }
    /// The same, for a post the service took: `post` is its name there.
    pub fn sent_as(&mut self, id: &str, to: &str, post: &str, now: i64) -> bool {
        let Some(i) = self.ideas.iter_mut().find(|i| i.id == id) else {
            return false;
        };
        i.posted = now;
        i.later = false;
        i.seen = true;
        let channel = usize::from(to != "x");
        let text = i
            .pieces
            .get(to)
            .map(|p| p.body.clone())
            .unwrap_or_else(|| i.drafts[channel].text.clone());
        let title = if i.story.title.is_empty() {
            crate::mask::clip(&text, 60)
        } else {
            i.story.title.clone()
        };
        if self.promo.opened.idea == id && self.promo.opened.place == to {
            self.promo.opened = Opened::default()
        }
        self.promo.sent.retain(|s| s.idea != id || s.place != to);
        self.promo.sent.push(Sent {
            idea: id.into(),
            title,
            place: to.into(),
            at: now,
            text,
            post: post.into(),
        });
        if self.promo.sent.len() > KEEP {
            let extra = self.promo.sent.len() - KEEP;
            self.promo.sent.drain(..extra);
        }
        true
    }
    /// The service took this post and could not put it out, or called it off.
    /// What a person marked by hand stays.
    pub fn came_back(&mut self, post: &str) -> bool {
        let Some(s) = self
            .promo
            .sent
            .iter()
            .find(|s| !post.is_empty() && s.post == post)
        else {
            return false;
        };
        let (idea, place) = (s.idea.clone(), s.place.clone());
        self.unsent(&idea, &place)
    }
    /// It did not go out after all.
    pub fn unsent(&mut self, id: &str, to: &str) -> bool {
        let before = self.promo.sent.len();
        self.promo.sent.retain(|s| s.idea != id || s.place != to);
        if before == self.promo.sent.len() {
            return false;
        }
        let still = self.promo.sent.iter().any(|s| s.idea == id);
        if let Some(i) = self.ideas.iter_mut().find(|i| i.id == id && !still) {
            i.posted = 0
        }
        true
    }

    pub(crate) fn promote(&mut self, change: Change, now: i64, offset: i32) -> Result<(), String> {
        let n = week(now, offset);
        let gone = tr("That idea is no longer here.");
        match change {
            Change::Goal { goal } => {
                ensure(goal < GOALS, tr("Choose a goal from the list."))?;
                self.promo.goal = goal
            }
            Change::Tone { tone } => {
                ensure(
                    tone.is_none_or(|t| (t as usize) < crate::rules::TONES),
                    tr("Choose a tone from the list."),
                )?;
                self.promo.tone = tone
            }
            Change::Avoid { text } => {
                let text = text.trim();
                ensure(
                    text.chars().count() <= AVOID && clean(text),
                    tr("Keep it under 200 characters, without private details."),
                )?;
                self.promo.avoid = text.into()
            }
            Change::Site { text } => {
                self.promo.site = if text.trim().is_empty() {
                    String::new()
                } else {
                    site(&text).ok_or(tr("That doesn't look like a web address."))?
                }
            }
            Change::Place { place: to, on } => {
                let to = place(&to)?;
                self.promo.places.retain(|p| *p != to);
                if on {
                    self.promo.places.push(to)
                }
            }
            Change::Open { idea, place: to } => {
                let to = place(&to)?;
                ensure(self.ideas.iter().any(|i| i.id == idea), gone)?;
                self.promo.opened = Opened {
                    idea,
                    place: to,
                    at: now,
                }
            }
            Change::NotYet {} => self.promo.opened = Opened::default(),
            Change::Sent { idea, place: to } => {
                let to = place(&to)?;
                ensure(self.sent(&idea, &to, now), gone)?;
                self.promo.this(n).skipped = false
            }
            Change::Unsent { idea, place: to } => ensure(self.unsent(&idea, &place(&to)?), gone)?,
            Change::Skip { on } => {
                self.promo.this(n).skipped = on;
                self.promo.opened = Opened::default()
            }
            Change::Replied { on } => self.promo.this(n).replied = on,
            Change::Checked { on } => self.promo.this(n).checked = on,
            Change::Plain { on } => {
                self.promo.this(n).plain = on;
                if on && self.promo.goal == 3 {
                    self.promo.goal = 0
                }
            }
            Change::Forgive { title } => self.told.retain(|t| !(t.no && t.title == title)),
        }
        Ok(())
    }

    /// How this product stands in the week `now` falls in.
    pub fn week(&self, now: i64, offset: i32, reading: bool) -> View {
        let p = &self.promo;
        let n = week(now, offset);
        let this = |f: fn(&Week) -> bool| p.week.n == n && f(&p.week);
        let posted = p.out(n, offset);
        let skipped = this(|w| w.skipped);
        let replied = this(|w| w.replied);
        let checked = this(|w| w.checked);
        let opened =
            (!p.opened.idea.is_empty() && week(p.opened.at, offset) == n).then(|| OpenedView {
                idea: p.opened.idea.clone(),
                place: p.opened.place.clone(),
                at: p.opened.at,
            });
        let ready = self.ideas.iter().any(|i| i.waits());
        View {
            goal: p.goal,
            tone: p.tone,
            avoid: p.avoid.clone(),
            site: p.site.clone(),
            places: p.places.clone(),
            read: p.read,
            // A reason is about the week it was given in.
            none: if week(p.read, offset) == n {
                p.none.clone()
            } else {
                String::new()
            },
            search: p.search.clone(),
            release: if week(p.released, offset) == n {
                p.release.clone()
            } else {
                String::new()
            },
            changes: if week(p.released, offset) == n {
                p.changes.clone()
            } else {
                Vec::new()
            },
            launch: p.launch(n, offset),
            left: reading
                && self.told_about()
                && !skipped
                && if posted {
                    // A launch week is about the places, one at a time.
                    opened.is_some() || !(p.launch(n, offset) || replied && checked)
                } else {
                    ready || opened.is_some()
                },
            opened,
            skipped,
            posted,
            replied,
            checked,
            weeks: (n - WEEKS + 1..=n).map(|w| p.out(w, offset)).collect(),
            sent: p
                .sent
                .iter()
                .rev()
                .take(SHOWN)
                .map(|s| SentView {
                    idea: s.idea.clone(),
                    title: s.title.clone(),
                    place: s.place.clone(),
                    at: s.at,
                })
                .collect(),
            passed: self
                .told
                .iter()
                .rev()
                .filter(|t| t.no && !story::private(&t.title))
                .map(|t| t.title.clone())
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        i18n::{self, Lang},
        picks::{Idea, Kind, Told},
        state::{Action, Draft, Store},
    };

    /// 2026-12-18, a Friday, 14:00 in Seoul.
    const NOW: i64 = 1_797_570_000;
    const SEOUL: i32 = 540;
    const HOME: &str = "/Users/example";

    fn ready() -> (Store, u64) {
        i18n::pin(Lang::En);
        let mut store = Store {
            offset: SEOUL,
            ..Store::default()
        };
        let id = store.add("/Users/example/work/app", HOME);
        let f = store.folders.last_mut().unwrap();
        f.posts = true;
        f.about = "An app that turns a script into a video.".into();
        let text = |t: &str| Draft {
            text: t.into(),
            ..Draft::default()
        };
        f.ideas = ["one", "two"]
            .map(|k| Idea {
                id: k.into(),
                kind: Kind::Problem,
                made: NOW,
                story: crate::rules::Summary {
                    title: format!("Story {k}"),
                    ..Default::default()
                },
                drafts: [text("on x"), text("on threads")],
                ..Idea::default()
            })
            .to_vec();
        (store, id)
    }
    fn act(store: &mut Store, id: u64, change: Change, now: i64) -> Result<(), String> {
        store
            .act(Action::Promo { id, change }, now, HOME)
            .map(|_| ())
    }
    fn view(store: &Store, now: i64) -> View {
        store.folders[0].week(now, SEOUL, true)
    }

    #[test]
    fn a_week_starts_on_monday_where_the_person_is() {
        let monday = NOW - 4 * DAY - 14 * 3_600; // Monday 00:00 in Seoul
        assert_eq!(week(monday, SEOUL), week(NOW, SEOUL));
        assert_eq!(week(monday - 1, SEOUL), week(NOW, SEOUL) - 1);
        // The same moment is still Sunday further west.
        assert_eq!(week(monday, 0), week(NOW, 0) - 1);
    }

    #[test]
    fn a_post_is_out_only_when_the_person_says_so() {
        let (mut store, id) = ready();
        let open = || Change::Open {
            idea: "one".into(),
            place: "threads".into(),
        };
        assert!(view(&store, NOW).left);
        act(&mut store, id, open(), NOW).unwrap();
        let v = view(&store, NOW);
        assert_eq!(v.opened.as_ref().map(|o| o.place.as_str()), Some("threads"));
        assert!(!v.posted, "opening the composer is not posting");
        act(&mut store, id, Change::NotYet {}, NOW).unwrap();
        assert_eq!(view(&store, NOW).opened, None);
        act(&mut store, id, open(), NOW).unwrap();
        let sent = |place: &str| Change::Sent {
            idea: "one".into(),
            place: place.into(),
        };
        act(&mut store, id, sent("threads"), NOW + 60).unwrap();
        let v = view(&store, NOW + 60);
        assert!(v.posted && v.opened.is_none() && v.left);
        assert_eq!((v.sent.len(), v.sent[0].title.as_str()), (1, "Story one"));
        assert_eq!(store.folders[0].promo.sent[0].text, "on threads");
        act(&mut store, id, sent("x"), NOW + 90).unwrap();
        assert_eq!(store.folders[0].promo.sent[1].text, "on x");
        // The other two steps finish the week.
        act(&mut store, id, Change::Replied { on: true }, NOW).unwrap();
        assert!(view(&store, NOW).left);
        act(&mut store, id, Change::Checked { on: true }, NOW).unwrap();
        let v = view(&store, NOW);
        assert!(!v.left && v.weeks == [false, false, false, false, false, false, false, true]);
        // Taken back, it waits again.
        for place in ["x", "threads"] {
            let undo = Change::Unsent {
                idea: "one".into(),
                place: place.into(),
            };
            act(&mut store, id, undo, NOW).unwrap();
        }
        assert!(!view(&store, NOW).posted);
        assert!(store.folders[0].ideas[0].open());
        assert!(act(&mut store, id, sent("myspace"), NOW).is_err());
    }

    #[test]
    fn a_new_week_starts_blank_and_the_past_is_kept() {
        let (mut store, id) = ready();
        let sent = Change::Sent {
            idea: "one".into(),
            place: "x".into(),
        };
        act(&mut store, id, sent, NOW).unwrap();
        for change in [Change::Replied { on: true }, Change::Checked { on: true }] {
            act(&mut store, id, change, NOW).unwrap()
        }
        let next = NOW + 4 * DAY;
        let v = view(&store, next);
        assert!(!v.posted && !v.replied && !v.checked && v.left, "{v:?}");
        assert_eq!(v.weeks[6..], [true, false]);
        act(&mut store, id, Change::Skip { on: true }, next).unwrap();
        assert!(view(&store, next).skipped && !view(&store, next).left);
        assert!(!view(&store, next + 7 * DAY).skipped);
    }

    #[test]
    fn a_launch_week_ends_by_itself_or_when_told() {
        let (mut store, id) = ready();
        let p = &mut store.folders[0].promo;
        p.release = "App 0.6.0".into();
        p.changes = vec!["Longer videos".into()];
        p.released = NOW;
        assert!(view(&store, NOW).launch);
        act(&mut store, id, Change::Plain { on: true }, NOW).unwrap();
        assert!(!view(&store, NOW).launch);
        act(&mut store, id, Change::Plain { on: false }, NOW).unwrap();
        let v = view(&store, NOW + 7 * DAY);
        assert!(!v.launch && v.release.is_empty() && v.changes.is_empty());
        act(&mut store, id, Change::Goal { goal: 3 }, NOW + 7 * DAY).unwrap();
        assert!(view(&store, NOW + 7 * DAY).launch);
        assert!(act(&mut store, id, Change::Goal { goal: 4 }, NOW).is_err());
    }

    #[test]
    fn settings_are_checked_and_a_story_can_come_back() {
        let (mut store, id) = ready();
        for (typed, kept) in [
            ("Hantacut.app", "https://hantacut.app"),
            ("http://a.dev/", "https://a.dev"),
            (
                "https://www.streamize.net/products/x",
                "https://www.streamize.net/products/x",
            ),
            ("  ", ""),
        ] {
            let text = typed.into();
            act(&mut store, id, Change::Site { text }, NOW).unwrap();
            assert_eq!(view(&store, NOW).site, kept);
        }
        for bad in [
            "javascript:alert(1)",
            "me@host.com",
            "just words",
            "https://",
        ] {
            let text = bad.into();
            assert!(
                act(&mut store, id, Change::Site { text }, NOW).is_err(),
                "{bad}"
            );
        }
        let avoid = Change::Avoid {
            text: "Version numbers, TESTS ".into(),
        };
        act(&mut store, id, avoid, NOW).unwrap();
        assert_eq!(
            words(&store.folders[0].promo.avoid),
            ["version numbers", "tests"]
        );
        for place in ["naver", "naver"] {
            let place = place.into();
            act(&mut store, id, Change::Place { place, on: true }, NOW).unwrap();
        }
        assert_eq!(view(&store, NOW).places, ["naver"]);
        store.folders[0].told = vec![
            Told {
                title: "No".into(),
                no: true,
            },
            Told {
                title: "Yes".into(),
                no: false,
            },
        ];
        assert_eq!(view(&store, NOW).passed, ["No"]);
        let title = "No".into();
        act(&mut store, id, Change::Forgive { title }, NOW).unwrap();
        assert!(view(&store, NOW).passed.is_empty() && store.folders[0].told.len() == 1);
    }
}
