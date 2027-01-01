//! This week's proposals and the pieces for the person's own phone, what they
//! decided there, and what the service says became of a piece it posted. Built
//! only from products whose sync switch is on. This module shapes data; it
//! sends nothing and starts nothing.
use crate::{
    content::{Back, Change, Format, Medium, Numbers, Piece, Source, Stage},
    mask, promo,
    snapshot::{fit, safe, MAX_PROJECTS},
    state::{Folder, Store, DAY},
};
use serde::{Deserialize, Serialize};

/// Rows in one upload, and pieces among them.
const ROWS: usize = 120;
const PIECES: usize = 60;
/// How long the phone can still play a piece that is out.
const REPLAY: i64 = 14 * DAY;
const TITLE: usize = 120;
const TAKEN: usize = 200;

/// A file by what is in it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct File {
    pub sha256: String,
    pub size: u64,
    #[serde(rename = "type")]
    pub kind: &'static str,
}
/// What there is on the disk of one proposal or piece.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Files {
    pub cover: Option<File>,
    pub all: Vec<File>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Upload {
    pub contents: Vec<Row>,
    /// Marks this computer took. Not part of what makes an upload new.
    pub done: Vec<String>,
}
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Row {
    pub id: String,
    pub local_id: String,
    pub kind: &'static str,
    pub content: Content,
}
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(untagged)]
pub enum Content {
    Offer(Box<Offered>),
    Piece(Box<Carried>),
}
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Offered {
    title: String,
    viewer: String,
    reason: String,
    format: Format,
    medium: Medium,
    at: i64,
    cover: Option<File>,
    /// The picture was drawn by an image model, and that is said beside it.
    drawn: bool,
    scene: String,
    seconds: u8,
    source: Source,
    no: bool,
}
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Carried {
    title: String,
    viewer: String,
    reason: String,
    format: Format,
    medium: Medium,
    at: i64,
    cover: Option<File>,
    drawn: bool,
    offer: String,
    stage: Stage,
    asks: bool,
    steps: Far,
    error: String,
    story: String,
    caption: String,
    alt: String,
    made: Option<Made>,
    files: Vec<File>,
    wishes: Vec<String>,
    out: Vec<Went>,
}
/// How far the tool is, in numbers only.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Far {
    scenes: u16,
    drawings: u16,
    looks: u16,
    joining: bool,
}
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Made {
    at: i64,
    seconds: u16,
    width: u32,
    height: u32,
    sound: bool,
}
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Went {
    place: String,
    at: i64,
    url: String,
    views: u64,
    reach: u64,
    likes: u64,
    replies: u64,
    shares: u64,
}

/// Something the person decided on the phone.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Mark {
    pub id: String,
    pub content_id: String,
    pub what: String,
    pub body: String,
    pub at: i64,
}

/// One post of a piece, as the service tells of it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Told {
    pub piece: String,
    pub place: &'static str,
    pub post: String,
    pub url: String,
    pub at: i64,
    /// The newest reading, when there is one.
    pub numbers: Option<Numbers>,
}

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
/// An address the service takes, or nothing.
fn address(url: &str) -> String {
    let host = url.strip_prefix("https://").map(|rest| {
        rest.split_once(['/', '?', '#'])
            .map_or((rest, '/'), |(host, _)| {
                let after = rest[host.len()..].chars().next().unwrap_or('/');
                (host, after)
            })
    });
    let good = host.is_some_and(|(host, after)| {
        after == '/' && host.contains('.') && !host.starts_with('.') && !host.contains('@')
    });
    if good && url.len() <= 300 && !url.contains(char::is_whitespace) {
        url.into()
    } else {
        String::new()
    }
}

impl Store {
    /// What the phone shows: this week's proposals and the pieces, in the order
    /// of the screen. `files` says what is on the disk, by id.
    pub fn carry(&self, now: i64, files: &mut dyn FnMut(&str, Option<&Piece>) -> Files) -> Upload {
        let n = promo::week(now, self.offset);
        // What goes to the phone is said where the weekly proposals are turned
        // on. Without that yes nothing of it leaves this computer.
        let agreed = self.picks.terms >= crate::picks::TERMS;
        let mine: Vec<&Folder> = self
            .folders
            .iter()
            .filter(|_| agreed)
            .filter(|f| f.on && f.sync)
            // The service takes content only for a project it was given.
            .take(MAX_PROJECTS)
            .filter(|f| f.posts && f.part_of == 0)
            .collect();
        let mut contents = Vec::new();
        for f in &mine {
            // One that was picked is the piece below, or a text on the editor.
            let left = |o: &&crate::content::Offer| o.n == n && o.piece.is_empty();
            for o in f.content.offers.iter().filter(left) {
                contents.push(Row {
                    id: o.id.clone(),
                    local_id: local(&f.path),
                    kind: "offer",
                    content: Content::Offer(Box::new(Offered {
                        title: safe(&o.title, TITLE),
                        viewer: safe(&o.viewer, 200),
                        reason: safe(&o.reason, 300),
                        format: o.format,
                        medium: o.medium,
                        at: o.made,
                        cover: files(&o.id, None).cover,
                        drawn: o.cover.back == Back::Drawing,
                        scene: safe(&o.scene, 600),
                        seconds: o.seconds,
                        source: o.source,
                        no: o.no,
                    })),
                })
            }
        }
        let mut pieces: Vec<(&Folder, &Piece)> = mine
            .iter()
            .flat_map(|f| f.content.pieces.iter().map(move |p| (*f, p)))
            .collect();
        pieces.sort_by_key(|(_, p)| std::cmp::Reverse(p.created));
        for (f, p) in pieces.into_iter().take(PIECES) {
            let there = if p.made.at > 0 {
                files(&p.id, Some(p))
            } else {
                Files::default()
            };
            // Until there is something of its own, it wears the cover it was
            // picked by.
            let picked = f.content.offers.iter().find(|o| o.id == p.offer);
            let worn = picked.filter(|_| p.made.at == 0);
            let plays = p.stage == Stage::Ready || now - p.made.at < REPLAY;
            contents.push(Row {
                id: p.id.clone(),
                local_id: local(&f.path),
                kind: "piece",
                content: Content::Piece(Box::new(Carried {
                    title: safe(&p.title, TITLE),
                    viewer: safe(&p.viewer, 200),
                    reason: safe(&p.reason, 300),
                    format: p.format,
                    medium: p.medium,
                    at: p.created,
                    cover: there
                        .cover
                        .or_else(|| worn.and_then(|o| files(&o.id, None).cover)),
                    drawn: worn.is_some_and(|o| o.cover.back == Back::Drawing),
                    offer: p.offer.clone(),
                    stage: p.stage,
                    asks: p.steps.asks,
                    steps: Far {
                        scenes: p.steps.scenes,
                        drawings: p.steps.drawings,
                        looks: p.steps.looks,
                        joining: p.steps.joining,
                    },
                    error: safe(&p.error, 400),
                    story: safe(&p.steps.story, 2000),
                    // Words that hold something private stay here.
                    caption: whole(&p.caption, crate::content::CAPTION),
                    alt: safe(&p.alt, 800),
                    made: (p.made.at > 0).then_some(Made {
                        at: p.made.at,
                        seconds: p.made.seconds,
                        width: p.made.width,
                        height: p.made.height,
                        sound: p.made.sound,
                    }),
                    files: if plays { there.all } else { Vec::new() },
                    wishes: p.open_wishes().map(|w| safe(&w.text, 450)).collect(),
                    out: p
                        .out
                        .iter()
                        .map(|o| Went {
                            place: o.place.clone(),
                            at: o.at,
                            url: address(&o.url),
                            views: o.numbers.views,
                            reach: o.numbers.reach,
                            likes: o.numbers.likes,
                            replies: o.numbers.replies,
                            shares: o.numbers.shares,
                        })
                        .collect(),
                })),
            })
        }
        contents.truncate(ROWS);
        Upload {
            contents,
            done: Vec::new(),
        }
    }

    /// Takes what was decided on the phone, each mark once, and remembers it
    /// until the service lets go of it. Answers whether something changed, and
    /// with the pieces a tool is to make now.
    pub fn decide(&mut self, marks: &[Mark], now: i64) -> (bool, Vec<String>) {
        let style = self.style;
        let (mut changed, mut make) = (false, Vec::new());
        for m in marks {
            if m.id.is_empty() || m.id.len() > 64 || self.decided.contains(&m.id) {
                continue;
            }
            if self.decided.len() >= TAKEN {
                break;
            }
            self.decided.push(m.id.clone());
            changed = true;
            // Only a product that is on the phone is decided about there.
            let about = self.folders.iter_mut().filter(|f| f.on && f.sync);
            let Some(f) = about.into_iter().find(|f| {
                f.content.piece(&m.content_id).is_some()
                    || f.content.offers.iter().any(|o| o.id == m.content_id)
            }) else {
                continue;
            };
            make.extend(f.decided(m, now, style))
        }
        make.dedup();
        (changed, make)
    }
    /// The service no longer holds these.
    pub fn undecide(&mut self, done: &[String]) {
        self.decided.retain(|id| !done.contains(id))
    }

    /// Takes in what became of the pieces the service posted. Only one that is
    /// out counts, and numbers never go back to an older reading.
    pub fn told(&mut self, all: &[Told], now: i64) -> bool {
        let mut changed = false;
        for t in all {
            let mut mine = self.folders.iter_mut();
            let Some(f) = mine.find(|f| f.content.piece(&t.piece).is_some()) else {
                continue;
            };
            let known = |f: &Folder| {
                let p = f.content.piece(&t.piece)?;
                p.out.iter().find(|o| o.place == t.place).cloned()
            };
            let before = known(f);
            // Said to be not out after all, it stays that way.
            if before
                .as_ref()
                .is_none_or(|o| o.post != t.post || o.url != t.url)
            {
                let at = if t.at > 0 { t.at.min(now) } else { now };
                if f.piece_out(&t.piece, t.place, &t.post, &t.url, at).is_err() {
                    continue;
                }
            }
            if let (Some(new), Some(p)) = (t.numbers, f.content.piece_mut(&t.piece)) {
                for o in p.out.iter_mut().filter(|o| o.place == t.place) {
                    if new.at > o.numbers.at {
                        o.numbers = new
                    }
                }
            }
            changed |= known(f) != before
        }
        changed
    }
    /// Whether the service has something new to say about a post of a piece: a
    /// first reading after a day, and another after a week.
    pub fn reading_due(&self, now: i64) -> bool {
        self.folders
            .iter()
            .flat_map(|f| &f.content.pieces)
            .flat_map(|p| &p.out)
            .filter(|o| !o.post.is_empty())
            .any(|o| {
                let due = |days: i64| {
                    let from = o.at + days * DAY;
                    now >= from && now < from + 2 * DAY && o.numbers.at < from
                };
                due(1) || due(7)
            })
    }
}
impl Folder {
    /// Applies one mark. Answers with a piece that is to be made now.
    fn decided(&mut self, m: &Mark, now: i64, style: u8) -> Option<String> {
        let tone = self.promo.tone.unwrap_or(style);
        let id = m.content_id.clone();
        let offer = self.content.offers.iter().find(|o| o.id == id);
        let open = offer.map(|o| o.piece.is_empty());
        let stage = self.content.piece(&id).map(|p| p.stage);
        match (m.what.as_str(), open, stage) {
            ("pick", Some(true), _) => {
                self.content(Change::Pick { offer: id.clone() }, now, tone)
                    .ok()?;
                let made = &self.content.offers.iter().find(|o| o.id == id)?.piece;
                // A text needs nothing made.
                self.content.piece(made).map(|p| p.id.clone())
            }
            ("pass", Some(true), _) => {
                let _ = self.content(Change::Pass { offer: id }, now, tone);
                None
            }
            ("back", Some(true), _) => {
                let _ = self.content(Change::Back { offer: id }, now, tone);
                None
            }
            ("caption", _, Some(_)) => {
                let text = m.body.clone();
                let _ = self.content(Change::Caption { piece: id, text }, now, tone);
                None
            }
            // One that is being changed already is not changed twice at once.
            ("wish", _, Some(Stage::Ready | Stage::Waiting)) => {
                let (piece, text) = (id.clone(), m.body.clone());
                self.content(Change::Wish { piece, text }, now, tone).ok()?;
                Some(id)
            }
            // It stopped, and the person wants it to go on.
            ("again", _, Some(Stage::Waiting)) => Some(id),
            // Handed to another app on the phone, and posted there.
            ("out", _, Some(Stage::Ready | Stage::Posted)) => {
                let known = self
                    .content
                    .piece(&id)?
                    .out
                    .iter()
                    .any(|o| o.place == m.body);
                let at = if m.at > 0 { m.at.min(now) } else { now };
                if !known {
                    let _ = self.piece_out(&id, &m.body, "", "", at);
                }
                None
            }
            ("unout", _, Some(Stage::Posted)) => {
                let (piece, place) = (id, m.body.clone());
                let _ = self.content(Change::NotOut { piece, place }, now, tone);
                None
            }
            // One that is being made is stopped first, on the computer.
            ("drop", _, Some(Stage::Ready | Stage::Waiting | Stage::Posted)) => {
                let _ = self.content(Change::Drop { piece: id }, now, tone);
                None
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        content::{Cover, Made as Done, Offer, Steps, Wish},
        i18n::{self, Lang},
    };

    /// 2026-12-18, a Friday, 14:00 in Seoul.
    const NOW: i64 = 1_797_570_000;
    const O: &str = "0a1b2c3d4e5f60718293a4b5";
    const T: &str = "1a1b2c3d4e5f60718293a4b5";
    const P: &str = "2a1b2c3d4e5f60718293a4b5";

    fn store() -> Store {
        i18n::pin(Lang::En);
        let mut store = Store {
            offset: 540,
            ..Store::default()
        };
        store.add("/Users/example/work/game", "/Users/example");
        let f = store.folders.last_mut().unwrap();
        (f.posts, f.sync) = (true, true);
        store.picks.terms = crate::picks::TERMS;
        let f = store.folders.last_mut().unwrap();
        let offer = |id: &str, medium| Offer {
            id: id.into(),
            n: promo::week(NOW, 540),
            made: NOW - 3600,
            title: "Open the door?".into(),
            viewer: "People who play with friends".into(),
            reason: "To ask what they would do".into(),
            scene: "From /Users/example/work/game, the train leaves.".into(),
            medium,
            seconds: 20,
            cover: Cover {
                at: 5,
                ..Cover::default()
            },
            texts: ["short".into(), "longer".into()],
            ..Offer::default()
        };
        f.content.offers = vec![offer(O, Medium::Video), offer(T, Medium::Text)];
        f.content.pieces = vec![Piece {
            id: P.into(),
            title: "Will it hold?".into(),
            created: NOW - 7200,
            stage: Stage::Ready,
            caption: "Would you hold it?".into(),
            steps: Steps {
                story: "A question".into(),
                ..Steps::default()
            },
            made: Done {
                at: NOW - 600,
                files: 1,
                seconds: 18,
                width: 1080,
                height: 1920,
                ..Done::default()
            },
            wishes: vec![
                Wish {
                    text: "done already".into(),
                    at: NOW - 900,
                },
                Wish {
                    text: "shorter".into(),
                    at: NOW - 60,
                },
            ],
            ..Piece::default()
        }];
        store
    }
    fn disk(id: &str, piece: Option<&Piece>) -> Files {
        let file = |kind| File {
            sha256: format!("{id:0<64}"),
            size: 9,
            kind,
        };
        Files {
            cover: Some(file("image/jpeg")),
            all: piece.map(|_| file("video/mp4")).into_iter().collect(),
        }
    }
    fn rows(s: &Store) -> serde_json::Value {
        serde_json::to_value(s.carry(NOW, &mut disk)).unwrap()["contents"].clone()
    }
    fn mark(id: &str, what: &str, about: &str, body: &str) -> Mark {
        Mark {
            id: id.into(),
            content_id: about.into(),
            what: what.into(),
            body: body.into(),
            at: NOW,
        }
    }

    #[test]
    fn the_phone_gets_what_is_on_the_screen_and_nothing_private() {
        let mut s = store();
        let all = rows(&s);
        let kinds: Vec<&str> = all
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|r| r["kind"].as_str())
            .collect();
        assert_eq!(kinds, ["offer", "offer", "piece"]);
        let c = &all[0]["content"];
        assert!(!c["scene"].as_str().unwrap().contains("example"));
        assert_eq!(c["format"], "pick");
        assert_eq!(c["cover"]["type"], "image/jpeg");
        assert_eq!(all[1]["content"]["medium"], "text");
        let p = &all[2]["content"];
        assert_eq!(p["wishes"], serde_json::json!(["shorter"]));
        assert_eq!(p["files"][0]["type"], "video/mp4");
        assert_eq!(p["made"]["seconds"], 18);
        assert_eq!(p["offer"], "");
        assert_eq!((&c["drawn"], &p["drawn"]), (&false.into(), &false.into()));
        assert_eq!(p["steps"]["looks"], 0);

        // While it is made it wears the cover it was picked by, and says how
        // far it is.
        let mut early = s.clone();
        let content = &mut early.folders[0].content;
        content.offers[0].cover.back = Back::Drawing;
        content.offers[0].piece = P.into();
        let p = &mut content.pieces[0];
        (p.offer, p.stage, p.made) = (O.into(), Stage::Making, Done::default());
        p.steps.scenes = 2;
        let all = rows(&early);
        let p = &all[1]["content"];
        assert_eq!(p["cover"]["sha256"], format!("{O:0<64}"));
        assert_eq!(
            (&p["drawn"], &p["steps"]["scenes"]),
            (&true.into(), &2.into())
        );
        assert_eq!(p["files"], serde_json::json!([]));

        // Words with a key in them stay here, whole.
        s.folders[0].content.pieces[0].caption = format!("key {}{}", "sk-proj-", "a1".repeat(20));
        assert_eq!(rows(&s)[2]["content"]["caption"], "");
        // A piece that went out long ago is not kept there to play.
        let p = &mut s.folders[0].content.pieces[0];
        p.stage = Stage::Posted;
        p.made.at = NOW - 20 * DAY;
        let all = rows(&s);
        assert_eq!(all[2]["content"]["files"], serde_json::json!([]));
        assert!(all[2]["content"]["cover"].is_object());
        // Somebody who never read what goes there sends nothing.
        s.picks.terms = 1;
        assert_eq!(rows(&s), serde_json::json!([]));
        s.picks.terms = crate::picks::TERMS;
        // A switch that is off keeps everything here.
        s.folders[0].sync = false;
        assert_eq!(rows(&s), serde_json::json!([]));
    }

    #[test]
    fn a_decision_counts_once_and_starts_only_what_was_picked() {
        let mut s = store();
        let all = [
            mark("m1", "pick", O, ""),
            mark("m2", "pick", T, ""),
            mark("m3", "caption", P, "Other words"),
            mark("m4", "wish", P, "Start sooner"),
            mark("m5", "pick", "gone0000", ""),
        ];
        let (changed, make) = s.decide(&all, NOW);
        let of = s.folders[0].content.offers[0].piece.clone();
        assert!(changed);
        assert_eq!(make, [of.as_str(), P]);
        assert_eq!(s.folders[0].ideas.len(), 1, "a text goes to the editor");
        let p = s.folders[0].content.piece(P).unwrap();
        assert_eq!((p.caption.as_str(), p.own), ("Other words", true));
        assert_eq!(p.wishes.last().unwrap().text, "Start sooner");
        // The service still holds them: nothing happens twice.
        assert_eq!(s.decide(&all, NOW), (false, vec![]));
        s.undecide(&["m1".into(), "m2".into()]);
        assert_eq!(s.decided, ["m3", "m4", "m5"]);
        // Picked already, or being made: a late mark changes nothing.
        s.folders[0].content.piece_mut(P).unwrap().stage = Stage::Making;
        let late = [
            mark("n1", "pick", O, ""),
            mark("n2", "pass", O, ""),
            mark("n3", "wish", P, "Again"),
            mark("n4", "dance", P, ""),
        ];
        assert_eq!(s.decide(&late, NOW), (true, vec![]));
        assert!(!s.folders[0].content.offers[0].no);
        // Handed on by the phone: where it went, that it did not, and that it
        // is not wanted.
        let mut s = store();
        let said = [
            mark("o1", "out", P, "youtube"),
            mark("o2", "out", P, "nowhere"),
            mark("o3", "again", P, ""),
        ];
        assert_eq!(s.decide(&said, NOW + 5), (true, vec![]));
        let p = s.folders[0].content.piece(P).unwrap();
        assert_eq!((p.stage, p.out.len(), p.out[0].at), (Stage::Posted, 1, NOW));
        s.decide(&[mark("o4", "unout", P, "youtube")], NOW);
        assert_eq!(s.folders[0].content.pieces[0].stage, Stage::Ready);
        s.folders[0].content.pieces[0].stage = Stage::Waiting;
        assert_eq!(s.decide(&[mark("o5", "again", P, "")], NOW).1, [P]);
        s.folders[0].content.pieces[0].stage = Stage::Making;
        s.decide(&[mark("o6", "drop", P, "")], NOW);
        assert_eq!(s.folders[0].content.pieces.len(), 1);
        s.folders[0].content.pieces[0].stage = Stage::Ready;
        s.decide(&[mark("o7", "drop", P, "")], NOW);
        assert!(s.folders[0].content.pieces.is_empty());
        // A product that left the phone is not decided about there.
        let mut s = store();
        s.folders[0].sync = false;
        assert_eq!(s.decide(&[mark("m1", "pick", O, "")], NOW).1.len(), 0);
        assert!(s.folders[0].content.offers[0].piece.is_empty());
    }

    #[test]
    fn what_the_service_says_is_out_is_out_and_its_numbers_only_get_newer() {
        let mut s = store();
        let mut t = Told {
            piece: P.into(),
            place: "threads",
            post: "post-1".into(),
            url: "https://www.threads.com/@a/post/b".into(),
            at: NOW - 30,
            numbers: None,
        };
        assert!(s.told(std::slice::from_ref(&t), NOW));
        assert!(!s.told(std::slice::from_ref(&t), NOW));
        let p = s.folders[0].content.piece(P).unwrap();
        assert_eq!((p.stage, p.out[0].at), (Stage::Posted, NOW - 30));
        assert!(!s.reading_due(NOW));
        assert!(s.reading_due(NOW + DAY));
        let read = |at, views| {
            Some(Numbers {
                at,
                views,
                ..Numbers::default()
            })
        };
        t.numbers = read(NOW + DAY, 1900);
        assert!(s.told(std::slice::from_ref(&t), NOW + DAY));
        assert!(!s.reading_due(NOW + 2 * DAY));
        t.numbers = read(NOW + 3600, 7);
        assert!(!s.told(std::slice::from_ref(&t), NOW + DAY));
        let out = &s.folders[0].content.piece(P).unwrap().out;
        assert_eq!((out.len(), out[0].numbers.views), (1, 1900));
        assert!(s.reading_due(NOW + 7 * DAY));
        t.piece = "gone0000".into();
        assert!(!s.told(&[t], NOW));
        let all = rows(&s);
        assert_eq!(all[2]["content"]["out"][0]["views"], 1900);
    }

    #[test]
    fn an_address_the_service_would_refuse_is_left_out() {
        for (url, good) in [
            ("https://www.threads.com/@a/post/b?x=1", true),
            ("https://x.com", true),
            ("http://x.com/a", false),
            ("https://x.com?a=1", false),
            ("https://me@x.com/a", false),
            ("https://local/a", false),
            ("", false),
        ] {
            assert_eq!(address(url) == url && !url.is_empty(), good, "{url}")
        }
    }
}
