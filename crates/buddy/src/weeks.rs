//! One week of each product for the person's own phone, and what they said
//! there. Built from the masked report, only from products whose sync switch
//! is on. This module shapes data; it sends nothing.
use crate::{
    mask,
    promo::{self, Change},
    snapshot::{fit, safe, MAX_PROJECTS},
    state::{Folder, ProjectView, Report, Store},
};
use serde::{Deserialize, Serialize};

const SENT: usize = 6;
const SEARCH: usize = 3;
const TITLE: usize = 120;
const LINE: usize = 300;
const POST: usize = 1500;
/// Marks remembered as taken until the service has let go of them.
const TAKEN: usize = 200;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Upload {
    pub weeks: Vec<Row>,
    /// Marks this computer took. Not part of what makes an upload new.
    pub done: Vec<String>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Row {
    pub local_id: String,
    /// The one word a team may see.
    pub stand: &'static str,
    pub week: Week,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Week {
    pub start: i64,
    pub goal: u8,
    pub launch: bool,
    pub release: String,
    pub none: String,
    pub site: String,
    pub search: Vec<String>,
    pub posted: bool,
    pub replied: bool,
    pub checked: bool,
    pub skipped: bool,
    pub left: bool,
    pub opened: Option<Opened>,
    pub weeks: Vec<bool>,
    pub sent: Vec<Sent>,
    pub idea: Option<Idea>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Opened {
    pub idea: String,
    pub place: String,
    pub at: i64,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Sent {
    pub idea: String,
    pub title: String,
    pub place: String,
    pub at: i64,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Idea {
    pub id: String,
    pub label: String,
    pub title: String,
    pub why: String,
    pub picture: String,
    pub texts: [String; 2],
}

/// Something the person said on the phone.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Mark {
    pub id: String,
    pub local_id: String,
    pub what: String,
    pub idea: String,
    pub place: String,
    pub body: String,
    pub at: i64,
}

/// The name the service knows a folder by.
fn local(path: &str) -> String {
    crate::key(&["project", path])
}
/// Text that may leave as it is, or nothing.
fn whole(text: &str, max: usize) -> String {
    if mask::clean(text) {
        fit(text, max)
    } else {
        String::new()
    }
}

/// Where a product stands, in the order the week page asks for things.
fn stand(p: &ProjectView, picking: bool) -> &'static str {
    let w = &p.week;
    let written = p
        .ideas
        .iter()
        .any(|i| i.id == p.idea && i.texts.iter().any(|t| !t.trim().is_empty()));
    if picking && !w.posted && !written {
        "reading"
    } else if w.opened.is_some() {
        "asked"
    } else if w.skipped {
        "rest"
    } else if !w.posted {
        if w.left {
            "ready"
        } else {
            "quiet"
        }
    } else if w.launch {
        "launch"
    } else if !w.replied {
        "reply"
    } else if !w.checked {
        "check"
    } else {
        "done"
    }
}

/// The weeks of every product that may leave this computer.
pub fn upload(report: &Report, offset: i32) -> Upload {
    let monday = promo::begins(report.now, offset);
    let weeks = report
        .projects
        .iter()
        .filter(|p| p.sync)
        // The service takes a week only for a project it was given.
        .take(MAX_PROJECTS)
        .filter(|p| p.posts && p.part_of == 0)
        .map(|p| {
            let w = &p.week;
            Row {
                local_id: local(&p.path),
                stand: stand(p, report.live.picking),
                week: Week {
                    start: monday,
                    goal: w.goal,
                    launch: w.launch,
                    release: safe(&w.release, TITLE),
                    none: safe(&w.none, LINE),
                    site: whole(&w.site, 200),
                    search: w.search.iter().take(SEARCH).map(|s| safe(s, 80)).collect(),
                    posted: w.posted,
                    replied: w.replied,
                    checked: w.checked,
                    skipped: w.skipped,
                    left: w.left,
                    opened: w.opened.as_ref().map(|o| Opened {
                        idea: o.idea.clone(),
                        place: o.place.clone(),
                        at: o.at,
                    }),
                    weeks: w.weeks.clone(),
                    sent: w
                        .sent
                        .iter()
                        .take(SENT)
                        .map(|s| Sent {
                            idea: s.idea.clone(),
                            title: safe(&s.title, TITLE),
                            place: s.place.clone(),
                            at: s.at,
                        })
                        .collect(),
                    idea: p.ideas.iter().find(|i| i.id == p.idea).map(|i| Idea {
                        id: i.id.clone(),
                        label: fit(i.label, 60),
                        title: safe(&i.title, TITLE),
                        why: safe(&i.why, LINE),
                        picture: safe(&i.picture, LINE),
                        // A post that holds something private stays here.
                        texts: [whole(&i.texts[0], POST), whole(&i.texts[1], POST)],
                    }),
                },
            }
        })
        .collect();
    Upload {
        weeks,
        done: Vec::new(),
    }
}

impl Folder {
    /// Applies one mark. False when it no longer fits what is here: the story
    /// is gone, or it was about a week that is over.
    fn marked(&mut self, m: &Mark, now: i64, offset: i32) -> bool {
        // A phone clock that runs ahead does not post into next week.
        let at = m.at.min(now);
        let this_week = promo::week(at, offset) == promo::week(now, offset);
        let on = !m.what.starts_with("un");
        let change = match m.what.as_str() {
            "text" => return self.reworded(m),
            // A post counts in the week it went out in, even if that is over.
            "sent" if !this_week => {
                return promo::PLACES.contains(&m.place.as_str())
                    && self.sent(&m.idea, &m.place, at)
            }
            "unsent" => return self.unsent(&m.idea, &m.place),
            _ if !this_week => return false,
            "sent" => Change::Sent {
                idea: m.idea.clone(),
                place: m.place.clone(),
            },
            "open" => Change::Open {
                idea: m.idea.clone(),
                place: m.place.clone(),
            },
            "notyet" => Change::NotYet {},
            "skip" | "unskip" => Change::Skip { on },
            "replied" | "unreplied" => Change::Replied { on },
            "checked" | "unchecked" => Change::Checked { on },
            _ => return false,
        };
        self.promote(change, at, offset).is_ok()
    }
    /// The post as the person changed it on the phone.
    fn reworded(&mut self, m: &Mark) -> bool {
        let channel = match m.place.as_str() {
            "x" => 0,
            "threads" => 1,
            _ => return false,
        };
        let Some(i) = self.ideas.iter_mut().find(|i| i.id == m.idea) else {
            return false;
        };
        let d = &mut i.drafts[channel];
        if m.body.chars().count() > POST || d.text == m.body {
            return false;
        }
        d.undo = Some((std::mem::replace(&mut d.text, m.body.clone()), d.tone));
        d.rev += 1;
        d.edited = true;
        true
    }
}

impl Store {
    /// Takes what the person said on the phone, each mark once, and remembers
    /// it until the service lets go of it. True when something changed.
    pub fn marks(&mut self, marks: &[Mark], now: i64) -> bool {
        let offset = self.offset;
        let mut changed = false;
        for m in marks {
            if m.id.is_empty() || m.id.len() > 64 || self.marked.contains(&m.id) {
                continue;
            }
            if self.marked.len() >= TAKEN {
                break;
            }
            if let Some(f) = self
                .folders
                .iter_mut()
                .find(|f| local(&f.path) == m.local_id)
            {
                f.marked(m, now, offset);
            }
            self.marked.push(m.id.clone());
            changed = true;
        }
        changed
    }
    /// The service no longer holds these.
    pub fn unmark(&mut self, done: &[String]) {
        self.marked.retain(|id| !done.contains(id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        i18n::{self, Lang},
        picks::{self, Kind},
        state::{Action, Draft, Live},
    };

    /// 2026-12-18, a Friday, 14:00 in Seoul.
    const NOW: i64 = 1_797_570_000;
    const SEOUL: i32 = 540;
    const HOME: &str = "/Users/example";
    const APP: &str = "/Users/example/work/app";

    fn ready() -> (Store, u64) {
        i18n::pin(Lang::En);
        let mut store = Store {
            offset: SEOUL,
            ..Store::default()
        };
        store.picks.on = true;
        let id = store.add(APP, HOME);
        let f = store.folders.last_mut().unwrap();
        f.posts = true;
        f.sync = true;
        f.about = "An app that turns a script into a video.".into();
        let text = |t: &str| Draft {
            text: t.into(),
            rev: 1,
            ..Draft::default()
        };
        f.ideas = vec![picks::Idea {
            id: "one".into(),
            kind: Kind::Problem,
            made: NOW,
            story: crate::rules::Summary {
                title: "Story one".into(),
                ..Default::default()
            },
            drafts: [text("on x"), text("on threads")],
            ..picks::Idea::default()
        }];
        (store, id)
    }
    fn sent(store: &Store, now: i64) -> Upload {
        upload(&store.report(now, SEOUL, HOME, Live::default()), SEOUL)
    }
    fn mark(id: &str, what: &str, at: i64) -> Mark {
        Mark {
            id: id.into(),
            local_id: local(APP),
            what: what.into(),
            idea: "one".into(),
            place: "threads".into(),
            body: String::new(),
            at,
        }
    }

    #[test]
    fn a_week_leaves_only_for_a_product_with_sync_on() {
        let (mut store, _) = ready();
        let up = sent(&store, NOW);
        assert_eq!(up.weeks.len(), 1);
        let row = &up.weeks[0];
        assert_eq!(
            (row.stand, row.week.start),
            ("ready", NOW - 4 * 86_400 - 14 * 3_600)
        );
        assert_eq!(
            row.week.idea.as_ref().unwrap().texts,
            ["on x", "on threads"]
        );
        store.folders[0].posts = false;
        assert!(sent(&store, NOW).weeks.is_empty(), "not chosen for posts");
        store.folders[0].posts = true;
        store.folders[0].sync = false;
        assert!(sent(&store, NOW).weeks.is_empty(), "sync is off");
    }

    #[test]
    fn nothing_private_leaves_in_a_week() {
        let (mut store, _) = ready();
        let f = &mut store.folders[0];
        f.ideas[0].drafts[1].text = "Look in /Users/example/secret for it".into();
        f.ideas[0].why = "The key sk-abcdefghijklmnopqrstuv works".into();
        f.promo.none = "Read /Users/example/work/app".into();
        f.promo.read = NOW;
        let up = sent(&store, NOW);
        let all = serde_json::to_string(&up).unwrap();
        assert!(!all.contains("/Users/") && !all.contains("sk-abc"), "{all}");
        let idea = up.weeks[0].week.idea.as_ref().unwrap();
        assert_eq!(idea.texts, ["on x", ""], "a post with a private word stays");
    }

    #[test]
    fn what_was_said_on_the_phone_counts_once() {
        let (mut store, _) = ready();
        assert!(store.marks(&[mark("m1", "open", NOW - 60)], NOW));
        assert_eq!(sent(&store, NOW).weeks[0].stand, "asked");
        let said = [mark("m1", "open", NOW - 60), mark("m2", "sent", NOW - 50)];
        assert!(store.marks(&said, NOW));
        let up = sent(&store, NOW);
        assert_eq!(
            (up.weeks[0].stand, up.weeks[0].week.sent[0].at),
            ("reply", NOW - 50)
        );
        assert!(!store.marks(&said, NOW), "nothing new was said");
        assert_eq!(store.marked, ["m1", "m2"]);
        // The person took it back here before the service let go of the marks.
        store.folders[0].unsent("one", "threads");
        assert!(!store.marks(&said, NOW));
        assert_eq!(sent(&store, NOW).weeks[0].stand, "ready");
        store.unmark(&["m1".into(), "m2".into()]);
        assert!(store.marked.is_empty());
        for (id, what, stand) in [
            ("m3", "sent", "reply"),
            ("m4", "replied", "check"),
            ("m5", "checked", "done"),
            ("m6", "unchecked", "check"),
            ("m7", "unsent", "ready"),
            ("m8", "skip", "rest"),
            ("m9", "unskip", "ready"),
        ] {
            store.marks(&[mark(id, what, NOW)], NOW);
            assert_eq!(sent(&store, NOW).weeks[0].stand, stand, "{what}");
        }
    }

    #[test]
    fn a_word_from_last_week_does_not_undo_this_one() {
        let (mut store, id) = ready();
        let said = |change| Action::Promo { id, change };
        store
            .act(said(Change::Replied { on: true }), NOW, HOME)
            .unwrap();
        let last = NOW - 7 * 86_400;
        store.marks(
            &[
                mark("a", "skip", last),
                mark("b", "checked", last),
                mark("c", "open", last),
                mark("d", "sent", last),
            ],
            NOW,
        );
        let week = &sent(&store, NOW).weeks[0].week;
        assert!(week.replied && !week.skipped && !week.checked && week.opened.is_none());
        assert!(!week.posted, "it went out last week, not in this one");
        assert_eq!(week.weeks[6..], [true, false]);
        assert_eq!(store.marked.len(), 4, "taken all the same");
    }

    #[test]
    fn a_post_changed_on_the_phone_keeps_the_words_before_it() {
        let (mut store, _) = ready();
        let mut m = mark("t1", "text", NOW);
        m.body = "Better words".into();
        store.marks(std::slice::from_ref(&m), NOW);
        let d = &store.folders[0].ideas[0].drafts[1];
        assert_eq!(
            (d.text.as_str(), d.rev, d.edited),
            ("Better words", 2, true)
        );
        assert_eq!(d.undo.as_ref().unwrap().0, "on threads");
        // Too long, a place without a composer, a story that is gone.
        for (id, change) in [
            (
                "t2",
                (|m: &mut Mark| m.body = "a".repeat(1501)) as fn(&mut Mark),
            ),
            ("t3", |m| m.place = "naver".into()),
            ("t4", |m| m.idea = "gone".into()),
            ("t5", |m| m.local_id = "other".into()),
            ("t6", |m| m.what = "boost".into()),
        ] {
            let mut n = Mark {
                id: id.into(),
                body: "Other".into(),
                ..m.clone()
            };
            change(&mut n);
            store.marks(&[n], NOW);
        }
        assert_eq!(store.folders[0].ideas[0].drafts[1].text, "Better words");
    }

    #[test]
    fn a_phone_clock_ahead_does_not_post_into_next_week() {
        let (mut store, _) = ready();
        store.marks(&[mark("m", "sent", NOW + 9 * 86_400)], NOW);
        let week = &sent(&store, NOW).weeks[0].week;
        assert_eq!((week.posted, week.sent[0].at), (true, NOW));
    }
}
