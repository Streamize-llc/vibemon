//! What a product shows to people who never heard of it. Three proposals a
//! week, the pieces that are made from the ones the person picked, and how far
//! each of them went. The files themselves are not here, only what is known
//! about them. Nothing counts as posted, and no number as reached, unless the
//! person or the service said so.
use crate::{
    i18n::tr,
    mask::{self, clean, clip},
    picks::{self, Basis, Idea, Kind},
    promo,
    rules::{self, Summary},
    state::{Draft, Folder, Store, DAY, DONE},
    story,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Proposals in a week, over all products together.
pub const OFFERS: usize = 3;
/// How long what was found may take to reach the phone, in seconds.
const CARRIED: i64 = 300;
/// How often a week may be looked at again when the person wants others.
const AGAIN: u8 = 4;
/// Where a piece goes. The app takes it to the first by itself; for the
/// others it hands over the file and the words.
pub const PLACES: [&str; 6] = ["threads", "instagram", "youtube", "tiktok", "x", "naver"];
const TITLE: usize = 60;
const LINE: usize = 120;
const SCENE: usize = 400;
pub const CAPTION: usize = 450;
const WISH: usize = 300;
const PIECES: usize = 40;
/// Proposals of earlier weeks are kept this long, so that none comes back.
const MEMORY: i64 = 8;
/// A result says something once a feed had this long to show it. The service
/// reads the numbers of what it posted after a day, and again after a week.
const SETTLED: i64 = DAY;
/// Fewer results than this say nothing about a format.
const ENOUGH: usize = 3;
/// A tool that was never heard of again for this long is not making it.
const LOST: i64 = 30 * 60;

/// How a stranger is made to stop and to send it on.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "camelCase")]
pub enum Format {
    /// Two sides, and the viewer takes one.
    #[default]
    Pick,
    /// What happens next?
    Guess,
    /// Something is hidden or wrong in it.
    Find,
    Number,
    WhatIf,
    Change,
    /// A moment everybody in that place knows.
    Feel,
    How,
}
impl Format {
    pub const ALL: [Self; 8] = [
        Self::Pick,
        Self::Guess,
        Self::Find,
        Self::Number,
        Self::WhatIf,
        Self::Change,
        Self::Feel,
        Self::How,
    ];
    pub fn key(self) -> &'static str {
        match self {
            Self::Pick => "pick",
            Self::Guess => "guess",
            Self::Find => "find",
            Self::Number => "number",
            Self::WhatIf => "whatIf",
            Self::Change => "change",
            Self::Feel => "feel",
            Self::How => "how",
        }
    }
    pub fn read(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|f| f.key() == key)
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Pick => tr("Pick a side"),
            Self::Guess => tr("Guess what happens"),
            Self::Find => tr("Find what's off"),
            Self::Number => tr("A surprising number"),
            Self::WhatIf => tr("What if"),
            Self::Change => tr("Before and after"),
            Self::Feel => tr("That happens to me"),
            Self::How => tr("How to"),
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Medium {
    #[default]
    Video,
    Picture,
    Cards,
    /// Words alone, where nothing to look at would help.
    Text,
}
impl Medium {
    pub fn read(key: &str) -> Option<Self> {
        Some(match key {
            "video" => Self::Video,
            "picture" => Self::Picture,
            "cards" => Self::Cards,
            "text" => Self::Text,
            _ => return None,
        })
    }
}
/// Where a proposal came from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Source {
    /// People with the problem ask it.
    Asked,
    /// One of this product's own pieces went far.
    Result,
    /// A form that spreads in the same field.
    Field,
    /// Something to see inside the product.
    #[default]
    Scene,
}
impl Source {
    pub fn read(key: &str) -> Option<Self> {
        Some(match key {
            "asked" => Self::Asked,
            "result" => Self::Result,
            "field" => Self::Field,
            "scene" => Self::Scene,
            _ => return None,
        })
    }
}
/// What stands behind the words of a cover.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Back {
    /// A photograph of the product itself.
    Product,
    /// Drawn by an image model, and said so.
    Drawing,
    #[default]
    Words,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Cover {
    pub back: Back,
    /// What to draw, for the image model.
    pub brief: String,
    /// When the file was made, or 0 while there is none.
    pub at: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Offer {
    pub id: String,
    /// The week it is for, as `promo::week` counts.
    pub n: i64,
    pub made: i64,
    /// The words on the cover.
    pub title: String,
    pub viewer: String,
    /// Why somebody would send it to a friend.
    pub reason: String,
    pub format: Format,
    pub medium: Medium,
    pub seconds: u8,
    pub source: Source,
    /// What is seen, from the first moment to the last.
    pub scene: String,
    pub basis: Vec<Basis>,
    pub cover: Cover,
    /// A text that is posted as it is: X, then Threads.
    pub texts: [String; 2],
    pub seen: bool,
    pub no: bool,
    /// The piece made from it, or the idea when it is a text.
    pub piece: String,
}
impl Offer {
    pub fn open(&self, n: i64) -> bool {
        self.n == n && !self.no && self.piece.is_empty()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Stage {
    /// Picked, and no tool works on it.
    #[default]
    Waiting,
    Making,
    /// Made, and the person decides.
    Ready,
    Posted,
}
/// What the tool has done so far, as its calls showed it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Steps {
    /// The story in a few beats, in the tool's words.
    pub story: String,
    pub scenes: u16,
    /// Pictures that an image model drew.
    pub drawings: u16,
    pub looks: u16,
    /// The file is being put together.
    pub joining: bool,
    /// The session waits for a word of the person's.
    pub asks: bool,
}
/// A number in a piece and where it comes from.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Proof {
    pub number: String,
    pub from: String,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Wish {
    pub text: String,
    pub at: i64,
}
/// Where it went out.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Out {
    pub place: String,
    pub at: i64,
    /// The service's name for the post. Empty when the person said so.
    pub post: String,
    pub url: String,
    pub numbers: Numbers,
    /// How many comments there were when the person had answered them.
    pub heard: u64,
}
/// How many people came to the product from one piece, as its own statistics
/// say. Nobody but the person can know it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Came {
    pub at: i64,
    pub people: u64,
}
/// How it did in one place, when somebody last looked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Numbers {
    pub at: i64,
    pub views: u64,
    /// How many people, where the service tells them from views.
    pub reach: u64,
    pub likes: u64,
    pub replies: u64,
    pub shares: u64,
}
/// What was made, as the files show it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Made {
    pub at: i64,
    /// Goes up each time, so that no screen shows an old one.
    pub version: u32,
    pub files: u8,
    pub width: u32,
    pub height: u32,
    pub seconds: u16,
    pub sound: bool,
    pub bytes: u64,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Piece {
    pub id: String,
    pub offer: String,
    pub created: i64,
    pub title: String,
    pub viewer: String,
    pub reason: String,
    pub format: Format,
    pub medium: Medium,
    pub scene: String,
    /// What the person asked a tool for, where no proposal stood before it.
    pub request: String,
    pub basis: Vec<Basis>,
    pub stage: Stage,
    pub steps: Steps,
    /// Who works on it: 1 is Claude Code, 2 is Codex.
    pub tool: u8,
    /// The tool's name for the session, to open it.
    pub job: String,
    /// When the tool was last heard of.
    pub heard: i64,
    pub error: String,
    pub made: Made,
    pub caption: String,
    /// The person changed the words, so the tool keeps them.
    pub own: bool,
    pub alt: String,
    pub proofs: Vec<Proof>,
    /// What the tool looked at before it called it done.
    pub checks: Vec<String>,
    pub wishes: Vec<Wish>,
    pub out: Vec<Out>,
    pub came: Came,
}
impl Piece {
    /// The best it did anywhere, once it had its time.
    fn went(&self, now: i64) -> Option<u64> {
        self.out
            .iter()
            .filter(|o| o.numbers.at >= o.at + SETTLED && now >= o.at + SETTLED)
            .map(|o| o.numbers.views.max(o.numbers.reach))
            .max()
    }
    /// The wishes that what is there does not answer yet.
    pub fn open_wishes(&self) -> impl Iterator<Item = &Wish> {
        self.wishes.iter().filter(|w| w.at > self.made.at)
    }
}

/// Everything one product has of this.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Book {
    /// The last week it was looked at for.
    pub week: i64,
    /// Newest first.
    pub offers: Vec<Offer>,
    pub pieces: Vec<Piece>,
    /// Questions of people the person answered, without who asked.
    pub asked: Vec<String>,
}
impl Book {
    pub fn piece(&self, id: &str) -> Option<&Piece> {
        self.pieces.iter().find(|p| p.id == id)
    }
    pub fn piece_mut(&mut self, id: &str) -> Option<&mut Piece> {
        self.pieces.iter_mut().find(|p| p.id == id)
    }
    /// Keeps a question somebody asked, as something to make a piece of.
    pub fn heard(&mut self, question: &str) {
        let text = clip(question, 240);
        if clean(&text) && !self.asked.contains(&text) {
            self.asked.insert(0, text);
            self.asked.truncate(6)
        }
    }
    pub(crate) fn fade(&mut self, n: i64) {
        self.offers.retain(|o| o.n > n - MEMORY);
        let mut room = PIECES;
        self.pieces.retain(|p| {
            room = room.saturating_sub(1);
            room > 0 || matches!(p.stage, Stage::Making | Stage::Ready)
        });
    }
    /// How each form did for this product. Nothing is said of one before
    /// enough pieces had their time.
    pub fn forms(&self, now: i64) -> Vec<Form> {
        let known: Vec<(Format, u64, Option<u64>)> = self
            .pieces
            .iter()
            .filter_map(|p| {
                let came = (p.came.at > 0).then_some(p.came.people);
                Some((p.format, p.went(now)?, came))
            })
            .collect();
        let mut all: Vec<u64> = known.iter().map(|k| k.1).collect();
        all.sort_unstable();
        let middle = match all.len() {
            0 => 0,
            n if n % 2 == 1 => all[n / 2],
            n => (all[n / 2 - 1] + all[n / 2]) / 2,
        };
        let sure = all.len() >= ENOUGH && middle > 0;
        let mut by: BTreeMap<Format, Form> = BTreeMap::new();
        for (format, views, came) in known {
            let f = by.entry(format).or_insert(Form {
                format,
                ..Form::default()
            });
            f.tried += 1;
            f.best = f.best.max(views);
            if let Some(people) = came {
                *f.came.get_or_insert(0) += people
            }
            f.far += u8::from(sure && views * 2 >= middle * 3);
            f.short += u8::from(sure && views * 2 < middle);
        }
        let mut forms: Vec<Form> = by.into_values().collect();
        for f in &mut forms {
            f.rests = f.short >= 2 && f.far == 0
        }
        // Being seen is not the aim: of two that went as far, the one that
        // brought people to the product comes first.
        forms.sort_by_key(|f| std::cmp::Reverse((f.far, f.came.unwrap_or(0), f.best)));
        forms
    }
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Form {
    pub format: Format,
    pub tried: u8,
    /// Half as far again as this product's pieces usually go.
    pub far: u8,
    /// Not half as far.
    pub short: u8,
    pub best: u64,
    /// How many came to the product from it, where the person wrote that down.
    pub came: Option<u64>,
    /// Fell short twice and never went far, so it is left out for now.
    pub rests: bool,
}

// ---- what the reading proposes ----------------------------------------------

/// One proposal as the tool returned it.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Raw {
    pub product: usize,
    pub title: String,
    pub viewer: String,
    pub reason: String,
    pub format: String,
    pub medium: String,
    pub seconds: u8,
    pub source: String,
    pub scene: String,
    pub from: Vec<String>,
    pub back: String,
    pub drawing: String,
    pub threads: String,
    pub x: String,
}

/// How many proposals each of `products` is asked for.
pub fn shares(products: usize) -> Vec<usize> {
    let n = products.clamp(1, OFFERS);
    (0..n)
        .map(|i| OFFERS / n + usize::from(i < OFFERS % n))
        .collect()
}

impl Store {
    /// The products this week's proposals are for: the ones that waited
    /// longest first, and no more than there are proposals.
    pub(crate) fn turn(&self, n: i64) -> Vec<u64> {
        let mut all: Vec<(&Folder, usize)> = self
            .folders
            .iter()
            .enumerate()
            .filter(|(_, f)| f.told_about() && !f.promo.skipped(n))
            .map(|(i, f)| (f, i))
            .collect();
        let focus = self.personalize && self.persona.confirmed > 0;
        all.sort_by_key(|(f, i)| {
            let last = f.content.offers.iter().map(|o| o.n).filter(|o| *o < n);
            let first = focus && self.persona.focus.contains(&f.id);
            (last.max().unwrap_or(0), !first, *i)
        });
        all.iter().take(OFFERS).map(|(f, _)| f.id).collect()
    }
    /// Whether the week's proposals should be looked for now.
    pub fn offers_due(&self, now: i64, offset: i32) -> bool {
        let p = &self.picks;
        if !p.on
            || p.old()
            || self.engine == 0
            || self.setup != DONE
            || self.paused
            || p.held_back(now, offset)
        {
            return false;
        }
        let n = promo::week(now, offset);
        // Ready on Monday when the day begins, not in the middle of the night.
        if now < promo::begins(now, offset) + 7 * 3_600 {
            return false;
        }
        let turn = self.turn(n);
        !turn.is_empty()
            && !self
                .folders
                .iter()
                .any(|f| f.on && f.part_of == 0 && f.content.week == n)
    }
    /// How the look for content stands, in one word for the person's phone,
    /// where somebody waits for the first proposals. Names no product.
    pub fn finding(&self, looking: bool, now: i64, offset: i32) -> &'static str {
        let p = &self.picks;
        if !p.on || p.old() || self.engine == 0 {
            return "off";
        }
        let shown = |f: &&Folder| f.told_about() && f.sync;
        if !self.folders.iter().any(|f| shown(&f)) {
            return "hidden";
        }
        let n = promo::week(now, offset);
        // Found a moment ago: they are still on their way to the phone.
        let coming = |o: &Offer| o.open(n) && (0..CARRIED).contains(&(now - o.made));
        if looking
            || self
                .folders
                .iter()
                .filter(shown)
                .any(|f| f.content.offers.iter().any(coming))
        {
            return "looking";
        }
        let over = |f: &Folder| f.on && f.part_of == 0 && f.content.week == n;
        if self.folders.iter().any(over) || self.turn(n).is_empty() {
            return "done";
        }
        "on"
    }
    /// Whether the person may ask for others this week.
    pub fn others(&self, now: i64, offset: i32) -> bool {
        self.picks.again.0 != promo::week(now, offset) || self.picks.again.1 < AGAIN
    }

    /// Takes in what the reading proposed. Returns the ids of what was kept.
    /// A proposal that states a number nothing backs, shows something private
    /// or brings a story back is set aside.
    pub fn take_offers(
        &mut self,
        brief: &picks::Brief,
        raws: &[Raw],
        now: i64,
        home: &str,
    ) -> Vec<(u64, String)> {
        let n = promo::week(now, self.offset);
        let mut kept: Vec<(u64, Offer)> = Vec::new();
        let mut held = 0u8;
        for (at, raw) in raws.iter().enumerate().take(OFFERS * 4) {
            let room = raw
                .product
                .checked_sub(1)
                .and_then(|i| brief.products.get(i))
                .is_some_and(|p| {
                    kept.iter().filter(|(id, _)| *id == p.id).count() < p.offers.max(1)
                });
            if !room {
                continue;
            }
            match self.offer(brief, raw, at, n, now, home) {
                Some(new) if !kept.iter().any(|(_, o)| o.title == new.1.title) => kept.push(new),
                Some(_) => {}
                None => held = held.saturating_add(1),
            }
        }
        for p in &brief.products {
            let Some(f) = self.folders.iter_mut().find(|f| f.id == p.id) else {
                continue;
            };
            let new: Vec<Offer> = kept
                .iter()
                .filter(|(id, _)| *id == p.id)
                .map(|(_, o)| o.clone())
                .collect();
            if new.is_empty() {
                continue;
            }
            // Others were asked for, so the ones nobody picked make room.
            for o in &mut f.content.offers {
                o.no |= o.open(n)
            }
            for o in &new {
                f.remember(&o.title, false)
            }
            f.content.offers.splice(0..0, new);
        }
        for p in &brief.products {
            if let Some(f) = self.folders.iter_mut().find(|f| f.id == p.id) {
                f.content.week = n;
                f.content.fade(n)
            }
        }
        self.picks.held = held;
        kept.into_iter().map(|(id, o)| (id, o.id)).collect()
    }
    fn offer(
        &self,
        brief: &picks::Brief,
        raw: &Raw,
        at: usize,
        n: i64,
        now: i64,
        home: &str,
    ) -> Option<(u64, Offer)> {
        let product = brief.products.get(raw.product.checked_sub(1)?)?;
        let basis: Vec<Basis> = brief
            .records
            .iter()
            .filter(|r| r.product == product.id && raw.from.contains(&r.name))
            .take(6)
            .map(|r| r.basis.clone())
            .collect();
        let evidence = picks::evidence(&product.about, &basis);
        let safe = |t: &str| {
            !story::private(t)
                && clean(t)
                && !picks::banned_in(t, &brief.banned)
                && !picks::banned_in(t, &product.avoid)
        };
        let line = |t: &str, most: usize| clip(&mask::mask(t.trim(), home), most);
        let title = line(&raw.title, TITLE);
        let (viewer, reason) = (line(&raw.viewer, LINE), line(&raw.reason, LINE));
        let scene = line(&raw.scene, SCENE);
        let medium = Medium::read(&raw.medium)?;
        let format = Format::read(&raw.format)?;
        let known = self.folders.iter().find(|f| f.id == product.id)?;
        let again = known.told.iter().any(|t| t.title == title);
        // What a cover claims is claimed in front of everybody.
        if title.is_empty()
            || viewer.is_empty()
            || reason.is_empty()
            || again
            || ![&title, &viewer, &reason, &scene]
                .into_iter()
                .all(|t| safe(t))
            || !picks::grounded(&title, &evidence, basis.iter().any(|b| b.deployed))
        {
            return None;
        }
        let mut texts = [String::new(), String::new()];
        if medium == Medium::Text {
            for (channel, text) in [&raw.x, &raw.threads].into_iter().enumerate() {
                let text = rules::fit(&mask::mask(text.trim(), home), channel);
                let good = safe(&text)
                    && picks::grounded(&text, &evidence, basis.iter().any(|b| b.deployed));
                // A post cut off in the middle is no post.
                if good && !text.ends_with('…') {
                    texts[channel] = text
                }
            }
            if texts.iter().all(String::is_empty) {
                return None;
            }
        }
        let back = match raw.back.as_str() {
            "product" => Back::Product,
            "drawing" if !raw.drawing.trim().is_empty() => Back::Drawing,
            _ => Back::Words,
        };
        let brief = line(&raw.drawing, 600);
        Some((
            product.id,
            Offer {
                id: crate::key(&[
                    "offer",
                    &product.id.to_string(),
                    &now.to_string(),
                    &at.to_string(),
                    &title,
                ]),
                n,
                made: now,
                title,
                viewer,
                reason,
                format,
                medium,
                seconds: if medium == Medium::Video {
                    raw.seconds.clamp(6, 40)
                } else {
                    0
                },
                source: Source::read(&raw.source).unwrap_or_default(),
                scene,
                basis,
                cover: Cover {
                    back: if safe(&brief) { back } else { Back::Words },
                    brief: if safe(&brief) { brief } else { String::new() },
                    at: 0,
                },
                texts,
                ..Offer::default()
            },
        ))
    }
    /// Proposals nobody looked at yet, and pieces that wait for a decision.
    pub fn content_waits(&self, now: i64) -> usize {
        let n = promo::week(now, self.offset);
        self.folders
            .iter()
            .filter(|f| f.on && f.part_of == 0)
            .map(|f| {
                let ready = f.content.pieces.iter().filter(|p| p.stage == Stage::Ready);
                let new = f.content.offers.iter().filter(|o| o.open(n) && !o.seen);
                ready.count() + new.count()
            })
            .sum()
    }
}

// ---- what the person does -----------------------------------------------------

#[derive(Debug, Deserialize)]
#[serde(tag = "do", rename_all = "camelCase", deny_unknown_fields)]
pub enum Change {
    /// The proposals were on a screen in front.
    Seen {},
    Pick {
        offer: String,
    },
    Pass {
        offer: String,
    },
    /// Taken back, a proposal is open again.
    Back {
        offer: String,
    },
    Caption {
        piece: String,
        text: String,
    },
    Wish {
        piece: String,
        text: String,
    },
    /// The tool is not to go on with it.
    Stop {
        piece: String,
    },
    Out {
        piece: String,
        place: String,
        #[serde(default)]
        url: String,
    },
    NotOut {
        piece: String,
        place: String,
    },
    Numbers {
        piece: String,
        place: String,
        views: u64,
        likes: u64,
        replies: u64,
        shares: u64,
    },
    /// The comments under it are answered.
    Heard {
        piece: String,
        place: String,
    },
    Came {
        piece: String,
        people: u64,
    },
    Drop {
        piece: String,
    },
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
/// Only an address somebody could open.
fn link(text: &str) -> Result<String, String> {
    let text = text.trim();
    let good = text.is_empty()
        || (text.starts_with("https://")
            && text.len() <= 400
            && !text.contains(|c: char| c.is_whitespace() || c == '"' || c == '<'));
    ensure(good, tr("That doesn't look like a web address."))?;
    Ok(text.into())
}

/// What stands behind a piece: the product, the work it rests on, and the
/// person's own words about it.
fn behind(about: &str, piece: &Piece) -> String {
    let mut all = picks::evidence(about, &piece.basis);
    for text in [&piece.request]
        .into_iter()
        .chain(piece.wishes.iter().map(|w| &w.text))
    {
        all.push('\n');
        all.push_str(text)
    }
    all
}
impl Folder {
    /// The texts of a piece with a number that nothing backs and nobody
    /// explained.
    pub fn unproved<'a>(
        &self,
        piece: &Piece,
        texts: &'a [String],
        proofs: &[Proof],
    ) -> Vec<&'a str> {
        let mut known = behind(&self.about, piece);
        for p in proofs.iter().filter(|p| !p.from.trim().is_empty()) {
            known.push('\n');
            known.push_str(&p.number)
        }
        texts
            .iter()
            .filter(|t| !picks::grounded(t, &known, true))
            .map(String::as_str)
            .collect()
    }
    /// Why words can't go out with a piece, for whoever writes them.
    pub fn refuses(&self, text: &str) -> Option<&'static str> {
        let low = text.to_lowercase();
        if ["http://", "https://", "www."]
            .iter()
            .any(|w| low.contains(w))
        {
            return Some("it has a link in it. The app adds the address where it belongs");
        }
        if text.contains('@') {
            return Some("it has an @ in it. Nobody is named in it");
        }
        if text.contains('#') {
            return Some("it has a hashtag in it. Leave it out");
        }
        if story::private(text) || !clean(text) {
            return Some(
                "it holds something private, such as a key, a path, a server or an address",
            );
        }
        if picks::banned_in(text, &promo::words(&self.promo.avoid)) {
            return Some("it uses a word the person keeps out of posts of this product");
        }
        None
    }
    fn piece(&mut self, id: &str) -> Result<&mut Piece, String> {
        self.content
            .piece_mut(id)
            .ok_or_else(|| tr("That piece is no longer here.").into())
    }
    /// A new piece, from a proposal or from what the person said to a tool.
    pub fn begin(&mut self, piece: Piece) -> String {
        let id = piece.id.clone();
        self.content.pieces.insert(0, piece);
        id
    }
    /// Picks a proposal. A text becomes the idea on the editor, anything else
    /// a piece that waits for a tool.
    fn choose(&mut self, offer: &str, now: i64, tone: u8) -> Result<(), String> {
        let o = self
            .content
            .offers
            .iter_mut()
            .find(|o| o.id == offer)
            .ok_or(tr("That idea is no longer here."))?;
        if !o.piece.is_empty() {
            return Ok(());
        }
        o.no = false;
        o.seen = true;
        o.piece = crate::key(&["piece", &o.id]);
        let o = o.clone();
        if o.medium == Medium::Text {
            let drafts = o.texts.clone().map(|text| Draft {
                rev: u32::from(!text.is_empty()),
                text,
                tone,
                ..Draft::default()
            });
            self.ideas.insert(
                0,
                Idea {
                    id: o.piece.clone(),
                    kind: if o.format == Format::Number {
                        Kind::Number
                    } else {
                        Kind::Problem
                    },
                    why: o.reason,
                    made: now,
                    seen: true,
                    story: Summary {
                        source: o.id,
                        at: now,
                        title: o.title,
                        ..Summary::default()
                    },
                    basis: o.basis,
                    drafts,
                    ..Idea::default()
                },
            );
            self.idea = o.piece;
            return Ok(());
        }
        self.begin(Piece {
            id: o.piece,
            offer: o.id,
            created: now,
            title: o.title,
            viewer: o.viewer,
            reason: o.reason,
            format: o.format,
            medium: o.medium,
            scene: o.scene,
            basis: o.basis,
            made: Made {
                seconds: o.seconds.into(),
                ..Made::default()
            },
            ..Piece::default()
        });
        Ok(())
    }
    /// The service put it out, or the person said that it is out.
    pub fn piece_out(
        &mut self,
        id: &str,
        to: &str,
        post: &str,
        url: &str,
        now: i64,
    ) -> Result<(), String> {
        let to = place(to)?;
        let url = link(url)?;
        let p = self.piece(id)?;
        ensure(p.made.at > 0, tr("It isn't finished yet."))?;
        p.stage = Stage::Posted;
        match p.out.iter_mut().find(|o| o.place == to) {
            Some(o) => {
                if !url.is_empty() {
                    o.url = url
                }
                if !post.is_empty() {
                    o.post = post.into()
                }
            }
            None => p.out.push(Out {
                place: to,
                at: now,
                post: post.into(),
                url,
                ..Out::default()
            }),
        }
        Ok(())
    }
    pub(crate) fn content(&mut self, change: Change, now: i64, tone: u8) -> Result<(), String> {
        match change {
            Change::Seen {} => {
                for o in &mut self.content.offers {
                    o.seen = true
                }
            }
            Change::Pick { offer } => self.choose(&offer, now, tone)?,
            Change::Pass { offer } | Change::Back { offer }
                if !self.content.offers.iter().any(|o| o.id == offer) =>
            {
                return Err(tr("That idea is no longer here.").into())
            }
            Change::Pass { offer } => {
                let mut title = String::new();
                for o in self.content.offers.iter_mut().filter(|o| o.id == offer) {
                    o.no = true;
                    o.seen = true;
                    title = o.title.clone()
                }
                self.remember(&title, true)
            }
            Change::Back { offer } => {
                for o in self.content.offers.iter_mut().filter(|o| o.id == offer) {
                    o.no = false
                }
            }
            Change::Caption { piece, text } => {
                let text = text.trim();
                ensure(
                    text.chars().count() <= CAPTION,
                    tr("Keep it under 450 characters."),
                )?;
                let p = self.piece(&piece)?;
                p.own |= p.caption != text;
                p.caption = text.into()
            }
            Change::Wish { piece, text } => {
                let text = clip(&text, WISH);
                ensure(!text.is_empty(), tr("Say what should be different."))?;
                let p = self.piece(&piece)?;
                ensure(
                    p.stage != Stage::Posted,
                    tr("It's already posted. Make a new one instead."),
                )?;
                p.wishes.push(Wish {
                    text,
                    // Two in the same second are two wishes, and both are open.
                    at: now.max(p.made.at + 1),
                });
                let extra = p.wishes.len().saturating_sub(12);
                p.wishes.drain(..extra);
                p.error.clear()
            }
            Change::Stop { piece } => {
                let p = self.piece(&piece)?;
                if p.stage == Stage::Making {
                    p.stop("")
                }
            }
            Change::Out { piece, place, url } => self.piece_out(&piece, &place, "", &url, now)?,
            Change::NotOut { piece, place: to } => {
                let to = place(&to)?;
                let p = self.piece(&piece)?;
                p.out.retain(|o| o.place != to);
                if p.out.is_empty() && p.stage == Stage::Posted {
                    p.stage = Stage::Ready
                }
            }
            Change::Numbers {
                piece,
                place: to,
                views,
                likes,
                replies,
                shares,
            } => {
                let to = place(&to)?;
                let numbers = Numbers {
                    at: now,
                    views,
                    reach: 0,
                    likes,
                    replies,
                    shares,
                };
                let o = self.piece(&piece)?.out.iter_mut().find(|o| o.place == to);
                o.ok_or(tr("Say where you posted it first."))?.numbers = numbers
            }
            Change::Heard { piece, place: to } => {
                let to = place(&to)?;
                let o = self.piece(&piece)?.out.iter_mut().find(|o| o.place == to);
                let o = o.ok_or(tr("Say where you posted it first."))?;
                o.heard = o.numbers.replies
            }
            Change::Came { piece, people } => {
                let p = self.piece(&piece)?;
                ensure(!p.out.is_empty(), tr("Say where you posted it first."))?;
                p.came = Came { at: now, people }
            }
            Change::Drop { piece } => {
                self.piece(&piece)?;
                self.content.pieces.retain(|p| p.id != piece);
                for o in self.content.offers.iter_mut().filter(|o| o.piece == piece) {
                    o.piece.clear();
                    o.no = true
                }
            }
        }
        Ok(())
    }
}
impl Piece {
    /// A tool has begun on it.
    pub fn started(&mut self, tool: u8, job: &str, now: i64) {
        self.stage = Stage::Making;
        self.tool = tool;
        self.job = job.into();
        self.heard = now;
        self.error.clear();
        self.steps = Steps {
            scenes: self.steps.scenes,
            drawings: self.steps.drawings,
            story: std::mem::take(&mut self.steps.story),
            ..Steps::default()
        }
    }
    /// It ends without a new file. What was there before is still there.
    pub fn stop(&mut self, why: &str) {
        self.stage = if !self.out.is_empty() {
            Stage::Posted
        } else if self.made.at > 0 {
            Stage::Ready
        } else {
            Stage::Waiting
        };
        self.steps.joining = false;
        self.steps.asks = false;
        self.error = clip(why, 200)
    }
}
impl Store {
    /// Lets go of work nobody heard of for a long time.
    pub fn content_lost(&mut self, now: i64) -> bool {
        let mut any = false;
        for p in self.folders.iter_mut().flat_map(|f| &mut f.content.pieces) {
            if p.stage == Stage::Making && now - p.heard > LOST {
                p.stop(tr("The tool stopped before it was done. Start it again."));
                any = true
            }
        }
        any
    }
}

// ---- what the screens get -------------------------------------------------------

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OfferView {
    pub id: String,
    pub made: i64,
    pub title: String,
    pub viewer: String,
    pub reason: String,
    pub format: Format,
    pub label: &'static str,
    pub medium: Medium,
    pub seconds: u8,
    pub source: Source,
    pub scene: String,
    pub back: Back,
    /// When its cover was made, or 0.
    pub cover: i64,
    pub texts: [String; 2],
    pub seen: bool,
    pub no: bool,
    pub piece: String,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PieceView {
    pub id: String,
    pub offer: String,
    pub created: i64,
    pub title: String,
    pub viewer: String,
    pub reason: String,
    pub request: String,
    pub format: Format,
    pub label: &'static str,
    pub medium: Medium,
    pub stage: Stage,
    pub steps: Steps,
    pub tool: u8,
    /// The tool's name for the session, for a person who wants to open it.
    pub job: String,
    pub heard: i64,
    pub error: String,
    pub made: Made,
    pub caption: String,
    pub alt: String,
    pub proofs: Vec<Proof>,
    pub checks: Vec<String>,
    /// Wishes the file does not answer yet.
    pub wishes: Vec<String>,
    pub out: Vec<Out>,
    pub came: Came,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FormView {
    #[serde(flatten)]
    pub form: Form,
    pub label: &'static str,
}
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    /// This week's, in the order they are shown.
    pub offers: Vec<OfferView>,
    pub pieces: Vec<PieceView>,
    pub forms: Vec<FormView>,
}
impl Book {
    pub fn view(&self, now: i64, offset: i32) -> View {
        let n = promo::week(now, offset);
        View {
            offers: self
                .offers
                .iter()
                .filter(|o| o.n == n)
                .map(|o| OfferView {
                    id: o.id.clone(),
                    made: o.made,
                    title: o.title.clone(),
                    viewer: o.viewer.clone(),
                    reason: o.reason.clone(),
                    format: o.format,
                    label: o.format.label(),
                    medium: o.medium,
                    seconds: o.seconds,
                    source: o.source,
                    scene: o.scene.clone(),
                    back: o.cover.back,
                    cover: o.cover.at,
                    texts: o.texts.clone(),
                    seen: o.seen,
                    no: o.no,
                    piece: o.piece.clone(),
                })
                .collect(),
            pieces: self
                .pieces
                .iter()
                .map(|p| PieceView {
                    id: p.id.clone(),
                    offer: p.offer.clone(),
                    created: p.created,
                    title: p.title.clone(),
                    viewer: p.viewer.clone(),
                    reason: p.reason.clone(),
                    request: p.request.clone(),
                    format: p.format,
                    label: p.format.label(),
                    medium: p.medium,
                    stage: p.stage,
                    steps: p.steps.clone(),
                    tool: p.tool,
                    job: p.job.clone(),
                    heard: p.heard,
                    error: p.error.clone(),
                    made: p.made.clone(),
                    caption: p.caption.clone(),
                    alt: p.alt.clone(),
                    proofs: p.proofs.clone(),
                    checks: p.checks.clone(),
                    wishes: p.open_wishes().map(|w| w.text.clone()).collect(),
                    out: p.out.clone(),
                    came: p.came,
                })
                .collect(),
            forms: self
                .forms(now)
                .into_iter()
                .map(|form| FormView {
                    label: form.format.label(),
                    form,
                })
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        history::{Session, Turn},
        i18n::{self, Lang},
        picks::{Ask, Note, Reply},
        state::{Action, Found, Kept, Live, Scanned},
    };

    const HOME: &str = "/Users/example";
    const SEOUL: i32 = 540;
    /// 2027-01-15, a Friday, 17:00 in Seoul.
    const NOW: i64 = 1_800_000_000;

    /// Products by name, each with one finished request of today.
    fn ready(names: &[&str]) -> (Store, Vec<u64>) {
        i18n::pin(Lang::En);
        let mut store = Store {
            engine: 1,
            setup: DONE,
            offset: SEOUL,
            ..Store::default()
        };
        store.picks.on = true;
        store.picks.terms = picks::TERMS;
        let mut ids = Vec::new();
        for name in names {
            let path = format!("/Users/example/work/{name}");
            let id = store.add(&path, HOME);
            let f = store.folders.iter_mut().find(|f| f.id == id).unwrap();
            f.posts = true;
            f.about = "A zombie game that is played in the browser.".into();
            ids.push(id);
            let turn = Turn {
                at: NOW - 60,
                asked: "Run the experiment".into(),
                report: "Teams that stay together win 38 % of 1,000 games.".into(),
                edits: 1,
                ..Turn::default()
            };
            let session = Session {
                id: format!("s-{name}"),
                started: NOW - 120,
                ended: NOW,
                turns: vec![turn],
                ..Session::default()
            };
            let scanned = Scanned {
                found: store
                    .found
                    .iter()
                    .cloned()
                    .chain([Found {
                        path: path.clone(),
                        ..Found::default()
                    }])
                    .collect(),
                read: vec![(
                    session.id.clone(),
                    Kept {
                        root: path,
                        modified: NOW,
                        session: Some(session),
                        ..Kept::default()
                    },
                )],
                ..Scanned::default()
            };
            store.absorb(NOW, scanned);
        }
        (store, ids)
    }
    fn raw(product: usize, title: &str) -> Raw {
        Raw {
            product,
            title: title.into(),
            viewer: "People who like zombie films".into(),
            reason: "Friends end up on two sides".into(),
            format: "pick".into(),
            medium: "video".into(),
            seconds: 18,
            source: "scene".into(),
            scene: "Two teams, one night, and the count at the end".into(),
            from: vec!["r1".into()],
            back: "drawing".into(),
            drawing: "Four survivors under one street lamp".into(),
            ..Raw::default()
        }
    }
    fn reply(offers: Vec<Raw>) -> Reply {
        Reply {
            offers,
            ..Reply::default()
        }
    }
    fn act(store: &mut Store, id: u64, change: Change, now: i64) -> Result<(), String> {
        store
            .act(Action::Content { id, change }, now, HOME)
            .map(|_| ())
    }

    #[test]
    fn three_proposals_a_week_over_all_products() {
        assert_eq!(shares(1), [3]);
        assert_eq!(shares(2), [2, 1]);
        assert_eq!(shares(7), [1, 1, 1]);
        let (mut store, ids) = ready(&["one", "two", "three", "four"]);
        let brief = store.brief(NOW, Ask::Week);
        assert!(brief.weekly);
        let asked: Vec<_> = brief.products.iter().map(|p| (p.id, p.offers)).collect();
        assert_eq!(asked, [(ids[0], 1), (ids[1], 1), (ids[2], 1)]);
        // Records are named over the whole brief, so each has its own here.
        let all = (1..=3).map(|n| Raw {
            from: vec![format!("r{n}")],
            ..raw(n, &format!("Together or apart {}", ["a", "b", "c"][n - 1]))
        });
        let got = store.take_week(&brief, &reply(all.collect()), NOW, HOME);
        assert_eq!(got.len(), 3);
        assert_eq!(store.content_waits(NOW), 3);
        // Next Monday the one that waited goes first.
        let next = NOW + 4 * DAY;
        let turn = store.turn(promo::week(next, SEOUL));
        assert_eq!(turn, [ids[3], ids[0], ids[1]]);
    }

    #[test]
    fn they_come_on_monday_morning_and_once() {
        let (mut store, _) = ready(&["one"]);
        assert!(store.offers_due(NOW, SEOUL), "the first ones come at once");
        store.picks_started(NOW, SEOUL);
        assert!(!store.offers_due(NOW + 60, SEOUL), "under way");
        store.picks_failed("No room left");
        assert!(store.offers_due(NOW + 3_700, SEOUL), "tried again");
        let brief = store.brief(NOW, Ask::Week);
        let none = Reply {
            products: vec![Note {
                product: 1,
                none: "Nothing to show yet.".into(),
                ..Note::default()
            }],
            none: "Nothing to show yet.".into(),
            ..Reply::default()
        };
        store.take_week(&brief, &none, NOW, HOME);
        assert_eq!(store.picks.none, "Nothing to show yet.");
        assert!(!store.offers_due(NOW + DAY, SEOUL), "one look a week");
        let monday = promo::begins(NOW, SEOUL) + 7 * DAY;
        assert!(!store.offers_due(monday + 3_600, SEOUL), "not at night");
        assert!(store.offers_due(monday + 8 * 3_600, SEOUL));
        store.folders[0]
            .promo
            .this(promo::week(monday, SEOUL))
            .skipped = true;
        assert!(!store.offers_due(monday + 8 * 3_600, SEOUL), "a week off");
    }

    #[test]
    fn the_phone_hears_in_one_word_how_the_look_stands() {
        let (mut store, _) = ready(&["one"]);
        let say = |s: &Store, looking, at| s.finding(looking, at, SEOUL);
        assert_eq!(say(&store, false, NOW), "hidden", "nothing may go there");
        assert_eq!(say(&store, true, NOW), "hidden", "nor would what is found");
        store.folders[0].sync = true;
        assert_eq!(say(&store, false, NOW), "on");
        assert_eq!(say(&store, true, NOW), "looking");

        // Found, and on the way for a few minutes. Then the week is over.
        let brief = store.brief(NOW, Ask::Week);
        let got = store.take_week(
            &brief,
            &reply(vec![raw(1, "Together, 38 % win")]),
            NOW,
            HOME,
        );
        assert_eq!(got.len(), 1);
        assert_eq!(say(&store, false, NOW + 60), "looking");
        assert_eq!(say(&store, false, NOW + CARRIED), "done");
        store.folders[0].content.offers[0].no = true;
        assert_eq!(say(&store, false, NOW + 60), "done", "answered already");
        // Next Monday it starts by itself again.
        assert_eq!(say(&store, false, NOW + 7 * DAY), "on");
        let next = promo::week(NOW + 7 * DAY, SEOUL);
        store.folders[0].promo.this(next).skipped = true;
        assert_eq!(say(&store, false, NOW + 7 * DAY), "done", "a week off");

        // Without a product that is told about, nothing is looked for.
        let about = std::mem::take(&mut store.folders[0].about);
        assert_eq!(say(&store, false, NOW), "hidden");
        store.folders[0].about = about;

        // Everything the person still has to do there counts as off.
        for change in [
            (|s: &mut Store| s.picks.on = false) as fn(&mut Store),
            |s| s.picks.terms = picks::TERMS - 1,
            |s| s.engine = 0,
        ] {
            let mut s = store.clone();
            change(&mut s);
            assert_eq!(say(&s, false, NOW), "off");
            assert_eq!(say(&s, true, NOW), "off");
        }
    }

    #[test]
    fn a_proposal_claims_only_what_the_records_hold() {
        let (mut store, _) = ready(&["one"]);
        let brief = store.brief(NOW, Ask::Week);
        let mut take = |r: Raw| {
            store.folders[0].content = Book::default();
            store.take_offers(&brief, &[r], NOW, HOME).len()
        };
        assert_eq!(take(raw(1, "Together, 38 % win")), 1);
        assert_eq!(take(raw(1, "Together, 59 % win")), 0, "no record says so");
        assert_eq!(take(raw(1, "Together, 38 % win")), 0, "told before");
        let with = |change: fn(&mut Raw)| {
            let mut r = raw(1, "Stay together?");
            change(&mut r);
            r
        };
        for bad in [
            with(|r| r.product = 2),
            with(|r| r.viewer.clear()),
            with(|r| r.format = "poem".into()),
            with(|r| r.medium = "film".into()),
            with(|r| r.scene = "the key sk-abcdefghijklmnopqrstuv".into()),
            with(|r| r.medium = "text".into()),
        ] {
            assert_eq!(take(bad), 0);
        }
        // A cover nothing can be drawn for is made of its words.
        assert_eq!(take(with(|r| r.drawing.clear())), 1);
        assert_eq!(store.folders[0].content.offers[0].cover.back, Back::Words);
    }

    #[test]
    fn others_take_the_place_of_what_nobody_picked() {
        let (mut store, ids) = ready(&["one"]);
        let brief = store.brief(NOW, Ask::Week);
        let n = promo::week(NOW, SEOUL);
        let first = reply(vec![
            raw(1, "First"),
            raw(1, "Second"),
            raw(1, "Third"),
            raw(1, "Fourth"),
        ]);
        let got = store.take_week(&brief, &first, NOW, HOME);
        assert_eq!(got.len(), OFFERS);
        act(
            &mut store,
            ids[0],
            Change::Pick {
                offer: got[0].1.clone(),
            },
            NOW,
        )
        .unwrap();
        store.again(NOW, SEOUL).unwrap();
        store.take_week(&brief, &reply(vec![raw(1, "Fifth")]), NOW + 60, HOME);
        let open: Vec<_> = store.folders[0]
            .content
            .offers
            .iter()
            .filter(|o| o.open(n))
            .map(|o| o.title.as_str())
            .collect();
        assert_eq!(open, ["Fifth"]);
        for _ in 1..AGAIN {
            store.again(NOW, SEOUL).unwrap()
        }
        assert!(store.again(NOW, SEOUL).is_err());
        assert!(store.again(NOW + 7 * DAY, SEOUL).is_ok());
    }

    #[test]
    fn a_picked_one_is_made_looked_at_and_posted() {
        let (mut store, ids) = ready(&["one"]);
        let id = ids[0];
        let brief = store.brief(NOW, Ask::Week);
        let got = store.take_week(
            &brief,
            &reply(vec![raw(1, "Together or apart?")]),
            NOW,
            HOME,
        );
        act(
            &mut store,
            id,
            Change::Pick {
                offer: got[0].1.clone(),
            },
            NOW,
        )
        .unwrap();
        act(
            &mut store,
            id,
            Change::Pick {
                offer: got[0].1.clone(),
            },
            NOW,
        )
        .unwrap();
        assert_eq!(store.folders[0].content.pieces.len(), 1, "picked once");
        let piece = store.folders[0].content.pieces[0].id.clone();
        let out = |place: &str| Change::Out {
            piece: piece.clone(),
            place: place.into(),
            url: String::new(),
        };
        assert!(
            act(&mut store, id, out("threads"), NOW).is_err(),
            "nothing is made yet"
        );
        let p = store.folders[0].content.piece_mut(&piece).unwrap();
        p.started(1, "abc", NOW);
        assert!(!store.content_lost(NOW + 60));
        assert!(store.content_lost(NOW + LOST + 1));
        let p = store.folders[0].content.piece_mut(&piece).unwrap();
        assert_eq!((p.stage, p.error.is_empty()), (Stage::Waiting, false));
        p.started(1, "abc", NOW);
        p.made.at = NOW + 90;
        p.stage = Stage::Ready;
        assert_eq!(store.content_waits(NOW), 1);
        let wish = Change::Wish {
            piece: piece.clone(),
            text: "Start faster".into(),
        };
        act(&mut store, id, wish, NOW + 90).unwrap();
        let view = store.report(NOW, SEOUL, HOME, Live::default());
        assert_eq!(view.projects[0].content.pieces[0].wishes, ["Start faster"]);
        act(&mut store, id, out("threads"), NOW + 100).unwrap();
        assert!(act(&mut store, id, out("myspace"), NOW).is_err());
        assert_eq!(store.folders[0].content.pieces[0].stage, Stage::Posted);
        let back = Change::NotOut {
            piece,
            place: "threads".into(),
        };
        act(&mut store, id, back, NOW + 110).unwrap();
        assert_eq!(store.folders[0].content.pieces[0].stage, Stage::Ready);
    }

    #[test]
    fn a_text_goes_to_the_editor() {
        let (mut store, ids) = ready(&["one"]);
        let brief = store.brief(NOW, Ask::Week);
        let text = Raw {
            medium: "text".into(),
            threads: "Would you stay with your team?".into(),
            x: "Together or apart?".into(),
            ..raw(1, "Together or apart?")
        };
        let got = store.take_week(&brief, &reply(vec![text]), NOW, HOME);
        act(
            &mut store,
            ids[0],
            Change::Pick {
                offer: got[0].1.clone(),
            },
            NOW,
        )
        .unwrap();
        let f = &store.folders[0];
        assert!(f.content.pieces.is_empty());
        let hand = f.at_hand().unwrap();
        assert_eq!(hand.drafts[1].text, "Would you stay with your team?");
        assert_eq!(hand.id, f.content.offers[0].piece);
    }

    #[test]
    fn a_form_is_judged_once_enough_had_their_time() {
        let piece = |format: Format, views: u64| Piece {
            format,
            out: vec![Out {
                place: "instagram".into(),
                at: NOW - 5 * DAY,
                numbers: Numbers {
                    at: NOW - DAY,
                    views,
                    ..Numbers::default()
                },
                ..Out::default()
            }],
            ..Piece::default()
        };
        let mut book = Book {
            pieces: vec![piece(Format::Guess, 2_053), piece(Format::How, 147)],
            ..Book::default()
        };
        assert!(book.forms(NOW).iter().all(|f| f.far + f.short == 0));
        for (format, views) in [
            (Format::Number, 1_727),
            (Format::Pick, 390),
            (Format::WhatIf, 315),
            (Format::How, 120),
        ] {
            book.pieces.push(piece(format, views))
        }
        let forms = book.forms(NOW);
        assert_eq!((forms[0].format, forms[0].far), (Format::Guess, 1));
        let how = forms.iter().find(|f| f.format == Format::How).unwrap();
        assert!(how.rests && how.short == 2);
        assert!(!forms.iter().any(|f| f.format == Format::Pick && f.rests));
        // Of two that went far, the one that brought people comes first.
        let mut same = piece(Format::Find, 2_053);
        same.came = Came {
            at: NOW,
            people: 37,
        };
        let mut more = Book {
            pieces: book.pieces.clone(),
            ..Book::default()
        };
        more.pieces.push(same);
        let first = &more.forms(NOW)[0];
        assert_eq!((first.format, first.came), (Format::Find, Some(37)));
        // Looked at an hour after it went out, a number says nothing yet.
        let mut early = piece(Format::Feel, 9_000);
        early.out[0].at = NOW - DAY - 3_600;
        book.pieces.push(early);
        assert!(!book.forms(NOW).iter().any(|f| f.format == Format::Feel));
    }

    #[test]
    fn an_address_is_one_that_opens() {
        assert!(link("https://www.threads.com/@a/post/1").is_ok());
        assert!(link("").is_ok());
        for bad in [
            "javascript:alert(1)",
            "http://a.b",
            "https://a b",
            "https://a\"b",
        ] {
            assert!(link(bad).is_err(), "{bad}")
        }
    }
}
