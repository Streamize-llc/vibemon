//! What a coding tool is given to find this week's content, and how its answer
//! is checked. Once a week the tool the person already uses reads the masked
//! records and proposes what to show people, see `content`. When the person
//! chooses a request themselves, it writes a post from that one. Everything
//! that comes back is checked against those same records, and no report is
//! ever turned into a post by itself.
use crate::{
    content,
    history::{Scope, Session, Tests, Tool, Turn},
    i18n::tr,
    mask::{clip, mask},
    persona, promo,
    rules::{self, Summary},
    state::{found_id, Draft, Folder, Store, DAY},
    story,
};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    sync::OnceLock,
};

/// Characters of one request and of one report that are passed on.
const ASKED: usize = 260;
const SAID: usize = 700;
/// Characters of records for all products together.
const ROOM: usize = 60_000;
const WEEK: i64 = 7 * DAY;
/// How far back work may be that a proposal rests on.
const READ: i64 = 21 * DAY;
/// Ideas kept waiting for one product, and what one run may add to it.
const KEEP: usize = 6;
const EACH: usize = 2;
/// Phrases to look for people with, and changes named in a release.
const PHRASES: usize = 3;
const CHANGES: usize = 4;
/// Titles remembered so the same story is not suggested again.
const TOLD: usize = 40;
pub const ABOUT: usize = 600;
/// A run that failed is tried again after this long, this often in a day.
const AGAIN: i64 = 3_600;
const TRIES: u8 = 3;

/// Why a stranger would read it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    /// Something people can now do.
    New,
    /// A problem the reader has too.
    Problem,
    /// A number or a lesson that surprises someone outside.
    Number,
    /// The person chose the request themselves.
    Asked,
    /// The person wrote it themselves.
    #[default]
    Own,
}
impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::New => tr("Something people can do now"),
            Kind::Problem => tr("A problem others have too"),
            Kind::Number => tr("A surprising number or lesson"),
            Kind::Asked => tr("From the request you chose"),
            Kind::Own => tr("Written by you"),
        }
    }
}

/// One record an idea rests on, kept beside it so the reader can check it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Basis {
    pub event: String,
    pub at: i64,
    pub tool: Tool,
    pub asked: String,
    pub said: String,
    pub deployed: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Idea {
    pub id: String,
    pub kind: Kind,
    /// Why someone outside would care, in one sentence.
    pub why: String,
    /// What picture would show it.
    pub picture: String,
    pub made: i64,
    /// Shown in a window that was in front.
    pub seen: bool,
    pub later: bool,
    pub posted: i64,
    pub basis: Vec<Basis>,
    /// The first record it rests on, with the idea's own title.
    pub story: Summary,
    pub drafts: [Draft; 2],
    pub approved_metric: String,
    /// The same story told for places with their own form, by place.
    pub pieces: BTreeMap<String, Piece>,
}
/// A post for a place that wants a title and more room.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Piece {
    pub title: String,
    pub body: String,
    pub at: i64,
}
impl Idea {
    pub fn open(&self) -> bool {
        self.posted == 0 && !self.later
    }
    /// Open, with something written.
    pub fn waits(&self) -> bool {
        self.open() && self.drafts.iter().any(|d| !d.text.trim().is_empty())
    }
    fn touched(&self) -> bool {
        self.later
            || self.kind == Kind::Own
            || !self.pieces.is_empty()
            || self.drafts.iter().any(|d| d.edited || d.undo.is_some())
    }
}

/// A story already suggested, and whether the person said no to it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Told {
    pub title: String,
    pub no: bool,
}

/// The weekly reading: whether the person agreed to it and how it went.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Picks {
    pub on: bool,
    /// When the person agreed to what is passed on, and to which wording.
    pub agreed: i64,
    pub terms: u8,
    /// The last reading that ended with an answer.
    pub ran: i64,
    /// The week others were asked for, and how often.
    pub again: (i64, u8),
    pub tried: i64,
    pub tries: u8,
    /// Why nothing was worth it, in the tool's words.
    pub none: String,
    /// Ideas set aside because the records did not back them.
    pub held: u8,
    pub error: String,
    /// The opening scene of the content tab was watched or skipped.
    pub met: bool,
}

/// Goes up when more is passed on or done with it than the person agreed to.
pub const TERMS: u8 = 2;
impl Picks {
    /// Agreed to when less was passed on: nothing is read before they say so
    /// again.
    pub fn old(&self) -> bool {
        self.on && self.terms < TERMS
    }
    /// A run that failed waits for a while, and not for ever the same day.
    pub(crate) fn held_back(&self, now: i64, offset: i32) -> bool {
        let day = |t: i64| (t + i64::from(offset) * 60).div_euclid(DAY);
        let today = day(self.tried) == day(now);
        self.tries > 0 && (now - self.tried < AGAIN || (today && self.tries >= TRIES))
    }
}

/// One product as it is described to the tool.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Product {
    pub id: u64,
    pub name: String,
    pub about: String,
    pub told: Vec<Told>,
    /// What posts are for now, see `promo::GOALS`.
    pub goal: u8,
    /// Its own tone, or the usual one.
    pub tone: Option<u8>,
    pub avoid: Vec<String>,
    /// How many proposals it gets.
    pub offers: usize,
    /// How each form did for it so far.
    pub forms: Vec<content::Form>,
    /// What was made of it before, newest first.
    pub made: Vec<String>,
    /// Questions of people the person answered.
    pub asked: Vec<String>,
    /// People can open it by its address.
    pub site: bool,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    /// A short name for this run only: r1, r2, …
    pub name: String,
    pub product: u64,
    pub ago: i64,
    pub tests: Tests,
    pub committed: bool,
    pub basis: Basis,
    pub story: Summary,
}
/// What one channel is for, where the person wrote it down.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Direction {
    pub channel: String,
    pub goal: String,
    pub audience: String,
    pub prefer: String,
    pub avoid: String,
    /// The experience the person said shapes how they see things.
    pub background: String,
}
/// Everything one run may use.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Brief {
    pub products: Vec<Product>,
    pub records: Vec<Record>,
    pub channels: Vec<Direction>,
    /// Words that must not appear, passed on to nobody.
    pub banned: Vec<String>,
    /// The person picked this one record themselves.
    pub chosen: bool,
    /// The look over the week's products, not one the person asked for.
    pub weekly: bool,
}
/// What is to be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask<'a> {
    /// The products whose turn it is.
    Week,
    /// One product, whatever was done with it already.
    One(u64),
    /// One record the person chose, by project and event.
    Record(u64, &'a str),
}

/// One proposal, as the tool returned it.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Raw {
    pub product: usize,
    pub kind: String,
    pub title: String,
    pub why: String,
    pub from: Vec<String>,
    pub threads: String,
    pub x: String,
    pub picture: String,
}
/// What the tool says about one product as a whole.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Note {
    pub product: usize,
    pub none: String,
    pub release: String,
    pub from: Vec<String>,
    pub changes: Vec<String>,
    pub search: Vec<String>,
}
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Reply {
    pub offers: Vec<content::Raw>,
    pub ideas: Vec<Raw>,
    pub products: Vec<Note>,
    pub none: String,
}

/// A number with the unit written right behind it, in one spelling.
fn numbers(text: &str) -> Vec<(String, &'static str)> {
    static NUM: OnceLock<Regex> = OnceLock::new();
    // i18n-ok-start: units as people write them
    let re = NUM.get_or_init(|| {
        Regex::new(r"(?i)(\d+(?:[.,]\d+)*)\s*(milliseconds?|seconds?|minutes?|hours?|ms\b|min\b|s\b|h\b|밀리초|초|분|시간|MB|KB|GB|%|퍼센트|배)?")
            .expect("static expression")
    });
    let unit = |u: &str| match u.to_lowercase().as_str() {
        "" => "",
        "ms" | "millisecond" | "milliseconds" | "밀리초" => "ms",
        "s" | "second" | "seconds" | "초" => "s",
        "min" | "minute" | "minutes" | "분" => "min",
        "h" | "hour" | "hours" | "시간" => "h",
        "%" | "퍼센트" => "%",
        "mb" => "MB",
        "kb" => "KB",
        "gb" => "GB",
        _ => "x",
    };
    // i18n-ok-end
    re.captures_iter(text)
        .map(|c| {
            let digits = c[1].replace(',', "");
            let digits = if digits.contains('.') {
                digits.trim_end_matches('0').trim_end_matches('.').into()
            } else {
                digits
            };
            (digits, unit(c.get(2).map_or("", |m| m.as_str())))
        })
        .collect()
}

/// Every number in a post must stand in what it rests on, with the same
/// unit where both name one. A release may be claimed only when a record or
/// the product's own introduction speaks of one.
pub fn grounded(text: &str, evidence: &str, deployed: bool) -> bool {
    // The digit in the name of a thing everybody knows claims nothing.
    static NAME: OnceLock<Regex> = OnceLock::new();
    let name = NAME.get_or_init(|| {
        Regex::new(r"(?i)(?-u:\b)(?:(?:2|2\.5|3)D|SHA-?(?:1|256|512)|UTF-?8|MP[34]|H\.?26[45]|HTML5|CSS3)(?-u:\b)")
            .expect("static expression")
    });
    let known = numbers(evidence);
    let numbers_ok = numbers(&name.replace_all(text, " "))
        .into_iter()
        .all(|(n, unit)| {
            known
                .iter()
                .any(|(k, u)| *k == n && (unit.is_empty() || u.is_empty() || *u == unit))
        });
    static CLAIM: OnceLock<Regex> = OnceLock::new();
    static PROOF: OnceLock<Regex> = OnceLock::new();
    // i18n-ok-start: how a release is claimed and how a record speaks of one
    let claim = CLAIM.get_or_init(|| {
        Regex::new(r"(?i)출시했|출시됐|공개했|공개됐|배포했|배포됐|\b(?:released|launched|shipped|went live|now available)\b")
            .expect("static expression")
    });
    let proof = PROOF.get_or_init(|| {
        Regex::new(r"(?i)출시|공개|배포|스토어|releas|launch|ship|deploy|live\b|available")
            .expect("static expression")
    });
    // i18n-ok-end
    numbers_ok && (deployed || !claim.is_match(text) || proof.is_match(evidence))
}

pub(crate) fn banned_in(text: &str, banned: &[String]) -> bool {
    let low = text.to_lowercase();
    banned.iter().any(|b| low.contains(b.as_str()))
}
fn terms(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split([',', '，', '\n'])
        .map(|t| t.trim().to_lowercase())
        .filter(|t| !t.is_empty())
}

/// Work a person asked for and that ended. Talk about a post itself is left
/// out, and so is a session that touched nothing.
fn counts(s: &Session, t: &Turn, since: i64, until: i64) -> bool {
    !s.auto
        && !t.open
        && t.at > since
        && t.at <= until
        && !t.report.trim().is_empty()
        && (s.scope != Scope::Outside || t.edits > 0)
        && !story::editorial(t)
}

/// What a record takes up in the reading.
fn size(r: &Record) -> usize {
    r.basis.asked.chars().count() + r.basis.said.chars().count() + 80
}
/// Parts the room between products. What a quiet one leaves over goes to the
/// busy ones.
fn shares(needs: &[usize], room: usize) -> Vec<usize> {
    let mut order: Vec<usize> = (0..needs.len()).collect();
    order.sort_by_key(|i| needs[*i]);
    let mut out = vec![0; needs.len()];
    let mut left = room;
    for (n, i) in order.iter().enumerate() {
        out[*i] = needs[*i].min(left / (needs.len() - n));
        left -= out[*i]
    }
    out
}

impl Brief {
    /// One reading for each product. Asked about many at once, the tool
    /// takes longer than anybody waits.
    pub fn each(&self) -> Vec<Brief> {
        self.products
            .iter()
            .map(|p| Brief {
                products: vec![p.clone()],
                records: self
                    .records
                    .iter()
                    .filter(|r| r.product == p.id)
                    .cloned()
                    .collect(),
                ..self.clone()
            })
            .collect()
    }

    /// Puts the answers to `each` together again. A product without an answer
    /// is left out, so that its work is read the next time.
    pub fn joined(&self, answers: Vec<Option<Reply>>) -> (Brief, Reply) {
        let mut brief = Brief {
            products: Vec::new(),
            records: Vec::new(),
            ..self.clone()
        };
        let mut all = Reply::default();
        for (part, answer) in self.each().into_iter().zip(answers) {
            let Some(mut answer) = answer else { continue };
            brief.products.extend(part.products);
            brief.records.extend(part.records);
            let number = brief.products.len();
            let notes = std::mem::take(&mut answer.products);
            let mut note = notes
                .into_iter()
                .find(|n| n.product == 1)
                .unwrap_or_default();
            note.product = number;
            if note.none.is_empty() && answer.ideas.is_empty() && answer.offers.is_empty() {
                note.none = answer.none
            }
            if number == 1 {
                all.none = note.none.clone()
            } else {
                all.none.clear()
            }
            all.products.push(note);
            all.offers
                .extend(answer.offers.into_iter().map(|o| content::Raw {
                    product: number,
                    ..o
                }));
            all.ideas
                .extend(answer.ideas.into_iter().take(EACH).map(|i| Raw {
                    product: number,
                    ..i
                }));
        }
        (brief, all)
    }
}

fn basis(s: &Session, t: &Turn) -> Basis {
    Basis {
        event: rules::event_key(s, t),
        at: t.at,
        tool: s.tool,
        asked: clip(&t.asked, ASKED),
        said: clip(&t.report, SAID),
        deployed: t.deployed,
    }
}

impl Folder {
    /// Saves what a person wrote into a draft of an older version. What the
    /// app had copied from a report is let go.
    pub(crate) fn rescue(&mut self) {
        let story = std::mem::take(&mut self.old_story);
        let drafts = std::mem::take(&mut self.old_drafts);
        if !drafts.iter().any(|d| d.edited && !d.text.trim().is_empty()) {
            return;
        }
        let id = crate::key(&["rescued", &self.id.to_string(), &story.source]);
        self.ideas.push(Idea {
            made: story.at,
            seen: true,
            later: std::mem::take(&mut self.old_later),
            story: Summary {
                source: if story.source.is_empty() {
                    id.clone()
                } else {
                    story.source.clone()
                },
                ..story
            },
            drafts: drafts.map(|d| if d.edited { d } else { Draft::default() }),
            id,
            ..Idea::default()
        });
    }
    /// The idea on the editor: the one they opened, or the newest waiting.
    /// One just sent stays there, so the other channel can still be posted.
    pub fn at_hand(&self) -> Option<&Idea> {
        self.ideas
            .iter()
            .find(|i| i.id == self.idea)
            .or_else(|| self.ideas.iter().find(|i| i.open()))
    }
    pub fn at_hand_mut(&mut self) -> Option<&mut Idea> {
        let id = self.at_hand()?.id.clone();
        self.ideas.iter_mut().find(|i| i.id == id)
    }
    /// A project chosen for posts, with an introduction the person confirmed.
    pub fn told_about(&self) -> bool {
        self.on && self.posts && self.part_of == 0 && !self.about.trim().is_empty()
    }
    pub(crate) fn remember(&mut self, title: &str, no: bool) {
        if title.is_empty() {
            return;
        }
        self.told.retain(|t| t.title != title);
        self.told.push(Told {
            title: title.into(),
            no,
        });
        if self.told.len() > TOLD {
            self.told.drain(..self.told.len() - TOLD);
        }
    }
    /// A blank page. An empty one already there is used again.
    pub fn blank(&mut self, now: i64, tone: u8) {
        let empty = |i: &Idea| {
            i.kind == Kind::Own && i.open() && i.drafts.iter().all(|d| d.text.trim().is_empty())
        };
        if let Some(i) = self.ideas.iter().find(|i| empty(i)) {
            self.idea = i.id.clone();
            return;
        }
        let id = crate::key(&["own", &self.id.to_string(), &now.to_string()]);
        let page = || Draft {
            tone,
            ..Draft::default()
        };
        self.ideas.insert(
            0,
            Idea {
                story: Summary {
                    source: id.clone(),
                    at: now,
                    ..Summary::default()
                },
                id: id.clone(),
                made: now,
                seen: true,
                drafts: [page(), page()],
                ..Idea::default()
            },
        );
        self.idea = id;
    }
    pub fn drop_idea(&mut self, id: &str) -> bool {
        let Some(at) = self.ideas.iter().position(|i| i.id == id) else {
            return false;
        };
        let gone = self.ideas.remove(at);
        self.remember(&gone.story.title, true);
        true
    }
    /// Lets go of what nobody touched for a week, and of records older than
    /// the person keeps.
    pub(crate) fn fade(&mut self, now: i64, oldest: i64, offset: i32) {
        self.ideas.retain(|i| {
            if i.posted > 0 {
                now - i.posted < WEEK
            } else {
                i.touched() || now - i.made < WEEK
            }
        });
        for i in &mut self.ideas {
            i.basis.retain(|b| b.at >= oldest)
        }
        let week = promo::week(now, offset);
        if !self
            .ideas
            .iter()
            .any(|i| i.id == self.idea && (i.posted == 0 || promo::week(i.posted, offset) == week))
        {
            self.idea.clear()
        }
    }
    /// Fresh ideas go first. The one being edited stays on the editor.
    fn welcome(&mut self, new: Vec<Idea>) {
        let Some(first) = new.first().map(|i| i.id.clone()) else {
            return;
        };
        let busy = self
            .at_hand()
            .is_some_and(|i| i.open() && i.drafts.iter().any(|d| d.edited));
        if busy {
            self.idea = self.at_hand().map(|i| i.id.clone()).unwrap_or_default()
        } else {
            self.idea = first
        }
        for i in &new {
            self.remember(&i.story.title, false)
        }
        self.ideas.splice(0..0, new);
        while self.ideas.iter().filter(|i| i.open()).count() > KEEP {
            let Some(at) = self
                .ideas
                .iter()
                .rposition(|i| i.open() && !i.touched() && i.id != self.idea)
            else {
                break;
            };
            self.ideas.remove(at);
        }
    }
}

impl Store {
    /// The folders whose work belongs to this product.
    pub fn parts(&self, id: u64) -> Vec<&Folder> {
        self.folders
            .iter()
            .filter(|f| f.on && (f.id == id || f.part_of == id))
            .collect()
    }

    /// Repositories that look like parts of a chosen folder: inside it, or
    /// beside it with its name in front. A folder that holds half the disk
    /// is offered none.
    pub fn near(&self, id: u64) -> Vec<(String, bool)> {
        let Some(own) = self.folders.iter().find(|f| f.id == id && f.on) else {
            return Vec::new();
        };
        let base = Path::new(&own.path);
        let stem = base
            .file_name()
            .map(|n| n.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        let inside: Vec<&str> = self
            .found
            .iter()
            .map(|f| f.path.as_str())
            .filter(|p| *p != own.path && Path::new(p).starts_with(base))
            .collect();
        let beside = |p: &str| {
            let p = Path::new(p);
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            p != base
                && p.parent() == base.parent()
                && stem.chars().count() >= 4
                && name
                    .strip_prefix(stem.as_str())
                    .is_some_and(|rest| rest.starts_with(['-', '_', '.']))
        };
        let crowded = inside.len() > 12;
        let mut rows: Vec<(String, bool)> = self
            .folders
            .iter()
            .filter(|f| f.on && f.part_of == id)
            .map(|f| (f.path.clone(), true))
            .collect();
        for f in &self.found {
            let p = f.path.as_str();
            let taken = self
                .folders
                .iter()
                .any(|o| o.on && o.path == p && (o.part_of != 0 || o.posts));
            if taken || rows.iter().any(|(q, _)| q == p) {
                continue;
            }
            if beside(p) || (!crowded && inside.contains(&p)) {
                rows.push((p.to_owned(), false))
            }
        }
        rows.truncate(12);
        rows
    }

    /// Counts a repository to a product, or lets it go again. Returns
    /// whether its sessions must be read now.
    pub(crate) fn group(
        &mut self,
        id: u64,
        folder: &str,
        on: bool,
        home: &str,
    ) -> Result<bool, String> {
        let known = |s: &Store| {
            s.folders
                .iter()
                .any(|f| f.id == id && f.on && f.part_of == 0)
        };
        if !known(self) {
            return Err(tr("Couldn't find that project.").into());
        }
        let path = self
            .near(id)
            .into_iter()
            .map(|(p, _)| p)
            .find(|p| found_id(p) == folder)
            .ok_or(tr("Couldn't find that folder. Refresh the list."))?;
        if on {
            let was = self.folders.iter().any(|f| f.path == path && f.on);
            let part = self.add(&path, home);
            if let Some(f) = self.folders.iter_mut().find(|f| f.id == part) {
                f.part_of = id;
                f.joined = !was;
            }
            for f in &mut self.folders {
                if f.part_of == part {
                    f.part_of = id
                }
            }
            return Ok(!was);
        }
        if let Some(f) = self
            .folders
            .iter_mut()
            .find(|f| f.path == path && f.part_of == id)
        {
            f.part_of = 0;
            if std::mem::take(&mut f.joined) {
                f.on = false
            }
        }
        Ok(false)
    }

    /// What the tool may read now. For a product or a record the person
    /// chose, whatever the week or the introduction says.
    pub fn brief(&self, now: i64, ask: Ask) -> Brief {
        let home = |f: &Folder| if f.part_of == 0 { f.id } else { f.part_of };
        let wanted = match ask {
            Ask::Week => None,
            Ask::One(id) | Ask::Record(id, _) => self
                .folders
                .iter()
                .find(|f| f.id == id)
                .map(home)
                .or(Some(id)),
        };
        let (since, until) = (now - READ, now);
        let n = promo::week(now, self.offset);
        let turn = match wanted {
            Some(id) => vec![id],
            None => self.turn(n),
        };
        let shares_of = content::shares(turn.len());
        // Someone who said they check before they ship is not offered a
        // deploy that no passing test stands behind.
        let careful = self.personalize
            && self.persona.confirmed > 0
            && persona::careful(&self.persona(now, 0, false).axes);
        let products: Vec<Product> = turn
            .iter()
            .zip(&shares_of)
            .filter_map(|(id, offers)| {
                let f = self.folders.iter().find(|f| f.id == *id && f.on)?;
                Some((f, *offers))
            })
            .map(|(f, offers)| Product {
                id: f.id,
                name: f.name.clone(),
                about: f.about.clone(),
                told: f.told.clone(),
                goal: f.promo.goal,
                tone: f.promo.tone,
                avoid: promo::words(&f.promo.avoid),
                offers,
                forms: f.content.forms(now),
                made: f
                    .content
                    .pieces
                    .iter()
                    .take(12)
                    .map(|p| p.title.clone())
                    .collect(),
                asked: f.content.asked.clone(),
                site: !f.promo.site.is_empty(),
            })
            .collect();
        let ids: BTreeSet<String> = products.iter().map(|p| p.id.to_string()).collect();
        let mut channels = Vec::new();
        let mut banned = BTreeSet::new();
        for (key, doc) in &self.channels {
            let data = &doc["data"];
            let rule = &data["rules"];
            let read = |k: &str| clip(rule[k].as_str().unwrap_or_default(), 320);
            banned.extend(terms(&read("privateTerms")));
            let covers = rule["projects"].as_array().is_some_and(|list| {
                list.iter()
                    .any(|p| p.as_str().is_some_and(|p| ids.contains(p)))
            });
            let goal = read("goal");
            let background = clip(data["voice"]["bio"].as_str().unwrap_or_default(), 320);
            if covers && !(goal.is_empty() && background.is_empty()) {
                channels.push(Direction {
                    channel: match key.split('-').next() {
                        Some("x") => "X",
                        Some("threads") => "Threads",
                        _ => "both",
                    }
                    .into(),
                    goal,
                    audience: read("audience"),
                    prefer: read("prefer"),
                    avoid: read("exclude"),
                    background,
                })
            }
        }
        let banned: Vec<String> = banned.into_iter().collect();
        let mut piles = Vec::new();
        for p in &products {
            let mut rows = Vec::new();
            for f in self.parts(p.id) {
                for s in self.sessions_of(&f.path, now) {
                    for t in &s.turns {
                        let wanted = match ask {
                            Ask::Record(_, event) => {
                                !t.open
                                    && !t.report.trim().is_empty()
                                    && rules::event_key(&s, t) == event
                            }
                            _ => {
                                counts(&s, t, since, until)
                                    && !(careful
                                        && t.deployed
                                        && rules::tests_of(t) != Tests::Passed)
                            }
                        };
                        let b = basis(&s, t);
                        if wanted && !banned_in(&b.asked, &banned) && !banned_in(&b.said, &banned) {
                            rows.push(Record {
                                name: String::new(),
                                product: p.id,
                                ago: (now - t.at) / DAY,
                                tests: rules::tests_of(t),
                                committed: t.committed,
                                story: rules::one(&s, t, now),
                                basis: b,
                            })
                        }
                    }
                }
            }
            rows.sort_by(|a, b| (b.basis.at, &b.basis.event).cmp(&(a.basis.at, &a.basis.event)));
            rows.dedup_by(|a, b| a.basis.event == b.basis.event);
            piles.push(rows);
        }
        let needs: Vec<usize> = piles.iter().map(|p| p.iter().map(size).sum()).collect();
        let mut records: Vec<Record> = Vec::new();
        for (mut rows, mut room) in piles.into_iter().zip(shares(&needs, ROOM)) {
            rows.retain(|r| {
                let fits = size(r) <= room;
                room = if fits { room - size(r) } else { 0 };
                fits
            });
            rows.reverse();
            records.extend(rows);
        }
        for (i, r) in records.iter_mut().enumerate() {
            r.name = format!("r{}", i + 1)
        }
        Brief {
            products,
            records,
            channels,
            banned,
            chosen: matches!(ask, Ask::Record(..)),
            weekly: ask == Ask::Week,
        }
    }

    /// Notes the start of a run, so one that dies is not started again at once.
    pub fn picks_started(&mut self, now: i64, offset: i32) {
        let day = |t: i64| (t + offset as i64 * 60).div_euclid(DAY);
        let p = &mut self.picks;
        p.tries = if day(p.tried) == day(now) {
            p.tries.saturating_add(1)
        } else {
            1
        };
        p.tried = now;
    }
    pub fn picks_failed(&mut self, why: &str) {
        self.picks.error = clip(why, 200)
    }

    /// Takes in what the tool proposed. Returns how many ideas were added.
    /// An idea that names no record, goes over a limit, shows something
    /// private or states a number the records do not hold is set aside.
    pub fn take_picks(&mut self, brief: &Brief, reply: Reply, now: i64, home: &str) -> usize {
        let mut held = 0u8;
        let mut added = 0;
        let mut by_product: Vec<(u64, Vec<Idea>)> = Vec::new();
        let most = EACH * brief.products.len().max(1);
        for (n, raw) in reply.ideas.iter().take(most).enumerate() {
            let Some(idea) = self.accept(brief, raw, n, now, home) else {
                held = held.saturating_add(1);
                continue;
            };
            let (id, idea) = idea;
            match by_product.iter_mut().find(|(p, _)| *p == id) {
                Some((_, list)) if list.len() >= EACH => continue,
                Some((_, list)) => list.push(idea),
                None => by_product.push((id, vec![idea])),
            }
            added += 1;
        }
        for (id, new) in by_product {
            if let Some(f) = self.folders.iter_mut().find(|f| f.id == id) {
                if brief.chosen {
                    // They asked for this one, so it goes on the editor.
                    f.idea.clear();
                    if let Some(i) = f.at_hand_mut() {
                        i.seen = true
                    }
                }
                let first = new.first().map(|i| i.id.clone()).unwrap_or_default();
                f.welcome(new);
                if brief.chosen {
                    f.idea = first
                }
            }
        }
        self.picks.held = held;
        added
    }

    /// Takes in what the week's reading proposed, with what it said about each
    /// product. Returns the product and the id of every new proposal.
    pub fn take_week(
        &mut self,
        brief: &Brief,
        reply: &Reply,
        now: i64,
        home: &str,
    ) -> Vec<(u64, String)> {
        let new = self.take_offers(brief, &reply.offers, now, home);
        self.note(brief, reply, now, home);
        let none = mask(reply.none.trim(), home);
        self.picks.ran = now;
        self.picks.tries = 0;
        self.picks.error.clear();
        self.picks.none = if new.is_empty() && !story::private(&none) {
            clip(&none, 200)
        } else {
            String::new()
        };
        new
    }
    /// Counts that the person asked for other proposals this week.
    pub fn again(&mut self, now: i64, offset: i32) -> Result<(), String> {
        if !self.others(now, offset) {
            return Err(tr("That's enough for one week. New ones come on Monday.").into());
        }
        let n = promo::week(now, offset);
        let before = self.picks.again;
        self.picks.again = (n, if before.0 == n { before.1 + 1 } else { 1 });
        Ok(())
    }

    /// Keeps what the reading said about each product: why nothing in it was
    /// worth a post, what came out, and the words to look for people with.
    fn note(&mut self, brief: &Brief, reply: &Reply, now: i64, home: &str) {
        for (at, product) in brief.products.iter().enumerate() {
            let Some(f) = self.folders.iter_mut().find(|f| f.id == product.id) else {
                continue;
            };
            let empty = Note::default();
            let said = reply
                .products
                .iter()
                .find(|n| n.product == at + 1)
                .unwrap_or(&empty);
            let safe =
                |t: &str| !t.is_empty() && !story::private(t) && !banned_in(t, &brief.banned);
            let line = |t: &str, most: usize| {
                let t = clip(&mask(t.trim(), home), most);
                if safe(&t) {
                    t
                } else {
                    String::new()
                }
            };
            let p = &mut f.promo;
            p.read = now;
            p.read_to = brief
                .records
                .iter()
                .filter(|r| r.product == product.id)
                .map(|r| r.basis.at)
                .max()
                .unwrap_or(0)
                .max(p.read_to);
            let own = line(&said.none, 200);
            p.none = if own.is_empty() && brief.products.len() == 1 {
                line(&reply.none, 200)
            } else {
                own
            };
            // Words that name the product find nobody new.
            let name = product.name.to_lowercase();
            let search: Vec<String> = said
                .search
                .iter()
                .map(|t| line(t, 30))
                .filter(|t| !t.is_empty() && !t.to_lowercase().contains(&name))
                .take(PHRASES)
                .collect();
            if !search.is_empty() {
                p.search = search
            }
            let cited: Vec<Basis> = brief
                .records
                .iter()
                .filter(|r| r.product == product.id && said.from.contains(&r.name))
                .map(|r| r.basis.clone())
                .collect();
            let proof = evidence(&product.about, &cited);
            let release = line(&said.release, 40);
            // Only a deploy that is in the records makes a launch week.
            if !release.is_empty()
                && cited.iter().any(|b| b.deployed)
                && grounded(&release, &proof, true)
                && release != p.release
            {
                p.release = release;
                p.released = now;
                p.changes = said
                    .changes
                    .iter()
                    .map(|t| line(t, 80))
                    .filter(|t| !t.is_empty() && grounded(t, &proof, true))
                    .take(CHANGES)
                    .collect()
            }
        }
    }

    fn accept(
        &self,
        brief: &Brief,
        raw: &Raw,
        n: usize,
        now: i64,
        home: &str,
    ) -> Option<(u64, Idea)> {
        let product = brief.products.get(raw.product.checked_sub(1)?)?;
        let cited: Vec<&Record> = brief
            .records
            .iter()
            .filter(|r| r.product == product.id && raw.from.contains(&r.name))
            .take(6)
            .collect();
        let first = cited.first()?;
        let basis: Vec<Basis> = cited.iter().map(|r| r.basis.clone()).collect();
        let evidence = evidence(&product.about, &basis);
        let deployed = basis.iter().any(|b| b.deployed);
        let title = clip(&mask(raw.title.trim(), home), 60);
        let texts = [&raw.x, &raw.threads].map(|t| mask(t.trim(), home));
        let safe = |t: &str| {
            !story::private(t) && !banned_in(t, &brief.banned) && !banned_in(t, &product.avoid)
        };
        if title.is_empty()
            || !safe(&title)
            || self
                .folders
                .iter()
                .any(|f| f.id == product.id && f.told.iter().any(|t| t.title == title))
            || texts
                .iter()
                .any(|t| !safe(t) || !grounded(t, &evidence, deployed))
        {
            return None;
        }
        // A post cut off in the middle is no post. The other channel may do.
        let mut drafts = [Draft::default(), Draft::default()];
        for (channel, text) in texts.into_iter().enumerate() {
            let text = rules::fit(&text, channel);
            drafts[channel].tone = product.tone.unwrap_or(self.style);
            if !text.ends_with('…') {
                drafts[channel].rev = 1;
                drafts[channel].text = text
            }
        }
        if drafts.iter().all(|d| d.text.is_empty()) {
            return None;
        }
        let line = |t: &str| {
            let t = clip(&mask(t.trim(), home), 160);
            if safe(&t) {
                t
            } else {
                String::new()
            }
        };
        let metric = basis
            .iter()
            .find_map(|b| story::metric(&b.said))
            .filter(|m| drafts.iter().any(|d| d.text.contains(&m.after)));
        Some((
            product.id,
            Idea {
                id: crate::key(&[
                    "idea",
                    &product.id.to_string(),
                    &now.to_string(),
                    &n.to_string(),
                    &title,
                ]),
                kind: if brief.chosen {
                    Kind::Asked
                } else {
                    match raw.kind.as_str() {
                        "new" => Kind::New,
                        "problem" => Kind::Problem,
                        _ => Kind::Number,
                    }
                },
                why: line(&raw.why),
                picture: line(&raw.picture),
                made: now,
                story: Summary {
                    title,
                    metric,
                    suggestion: String::new(),
                    ..first.story.clone()
                },
                seen: brief.chosen,
                basis,
                drafts,
                ..Idea::default()
            },
        ))
    }
}

/// What a post about these records may state.
pub fn evidence(about: &str, basis: &[Basis]) -> String {
    let mut all = about.to_owned();
    for b in basis {
        all.push('\n');
        all.push_str(&b.asked);
        all.push('\n');
        all.push_str(&b.said);
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        i18n::{self, Lang},
        state::{Action, Found, Kept, Live, Scanned, DONE},
    };

    const HOME: &str = "/Users/example";
    const NOW: i64 = 1_800_000_000;

    fn turn(at: i64, asked: &str, report: &str) -> Turn {
        Turn {
            at,
            asked: asked.into(),
            report: report.into(),
            edits: 1,
            ..Turn::default()
        }
    }
    fn session(id: &str, turns: Vec<Turn>) -> Session {
        Session {
            id: id.into(),
            title: id.into(),
            started: turns[0].at - 60,
            ended: turns.last().unwrap().at + 60,
            turns,
            ..Session::default()
        }
    }
    fn put(store: &mut Store, path: &str, s: Session) {
        let key = s.id.clone();
        let mut found = store.found.clone();
        if !found.iter().any(|f| f.path == path) {
            found.push(Found {
                path: path.into(),
                ..Found::default()
            })
        }
        store.absorb(
            NOW,
            Scanned {
                found,
                read: vec![(
                    key,
                    Kept {
                        root: path.into(),
                        modified: s.ended,
                        session: Some(s),
                        ..Kept::default()
                    },
                )],
                ..Scanned::default()
            },
        );
    }
    /// One product with one record, set up and agreed to.
    fn ready() -> (Store, u64) {
        i18n::pin(Lang::Ko);
        let mut store = Store {
            setup: DONE,
            engine: 1,
            ..Store::default()
        };
        let id = store.add("/Users/example/work/app", HOME);
        put(
            &mut store,
            "/Users/example/work/app",
            session(
                "s1",
                vec![turn(
                    NOW - 7_200,
                    "긴 영상도 되게 해 줘",
                    "이제 30분짜리 영상도 올릴 수 있어요. 변환은 100초에서 57초로 줄었어요.",
                )],
            ),
        );
        let ids = vec![found_id("/Users/example/work/app")];
        store.act(Action::Products { ids }, NOW, HOME).unwrap();
        store
            .act(
                Action::About {
                    id,
                    text: "말로 설명하면 영상을 만들어 주는 앱이에요.".into(),
                },
                NOW,
                HOME,
            )
            .unwrap();
        store
            .act(
                Action::Picks {
                    on: true,
                    join: Vec::new(),
                },
                NOW,
                HOME,
            )
            .unwrap();
        (store, id)
    }
    fn raw(title: &str, threads: &str) -> Raw {
        Raw {
            product: 1,
            kind: "new".into(),
            title: title.into(),
            why: "긴 영상을 만들던 사람이 바로 써 볼 수 있어요.".into(),
            from: vec!["r1".into()],
            threads: threads.into(),
            x: "이제 30분짜리 영상도 올릴 수 있어요.".into(),
            picture: "올리는 화면".into(),
        }
    }
    fn reply(ideas: Vec<Raw>) -> Reply {
        Reply {
            ideas,
            ..Reply::default()
        }
    }
    const GOOD: &str = "긴 영상은 늘 잘라서 올려야 했어요.\n\n이제 30분짜리도 한 번에 올라가요.";

    #[test]
    fn nothing_is_read_before_the_person_agrees() {
        let (mut store, id) = ready();
        assert!(store.offers_due(NOW, 540));
        store.picks.on = false;
        assert!(!store.offers_due(NOW, 540));
        store.picks.on = true;
        store.engine = 0;
        assert!(!store.offers_due(NOW, 540));
        let agree = || Action::Picks {
            on: true,
            join: Vec::new(),
        };
        assert!(store.act(agree(), NOW, HOME).is_err(), "no tool is chosen");
        store.engine = 1;
        let quiet = Action::About {
            id,
            text: String::new(),
        };
        store.act(quiet, NOW, HOME).unwrap();
        assert!(!store.offers_due(NOW, 540), "nothing says what it is");
        assert!(store.act(agree(), NOW, HOME).is_err());
    }

    #[test]
    fn an_idea_must_rest_on_records_and_say_only_what_they_say() {
        let (mut store, _) = ready();
        let brief = store.brief(NOW, Ask::Week);
        let take = |store: &mut Store, r: Raw| store.take_picks(&brief, reply(vec![r]), NOW, HOME);
        let with = |change: fn(&mut Raw)| {
            let mut r = raw("긴 영상도 한 번에", GOOD);
            change(&mut r);
            r
        };
        for bad in [
            with(|r| r.from.clear()),
            with(|r| r.from = vec!["r9".into()]),
            with(|r| r.product = 2),
            with(|r| r.product = 0),
            with(|r| r.title.clear()),
            with(|r| r.threads = "이제 90분짜리도 올라가요.".into()),
            with(|r| r.threads = "변환이 57분으로 줄었어요.".into()),
            with(|r| r.x = "어제 앱을 출시했어요.".into()),
            with(|r| r.x = "토큰은 sk-abcdefghijklmnop 이에요.".into()),
            with(|r| r.threads = "이번 달 매출이 늘었어요.".into()),
            with(|r| {
                r.threads = "가".repeat(600);
                r.x = "나".repeat(300);
            }),
        ] {
            assert_eq!(take(&mut store, bad.clone()), 0, "{bad:?}");
            assert_eq!(store.picks.held, 1);
        }
        assert_eq!(take(&mut store, with(|_| {})), 1);
        let idea = store.folders[0].at_hand().unwrap().clone();
        assert_eq!((idea.kind, idea.seen), (Kind::New, false));
        assert_eq!(idea.story.title, "긴 영상도 한 번에");
        assert_eq!(idea.basis.len(), 1);
        assert_eq!(idea.drafts[1].text, GOOD);
        // The same story does not come back, also not after a no.
        assert_eq!(take(&mut store, with(|_| {})), 0);
        let pass = Action::Pass {
            id: store.folders[0].id,
            idea: idea.id,
        };
        store.act(pass, NOW, HOME).unwrap();
        assert!(store.folders[0].ideas.is_empty());
        assert_eq!(take(&mut store, with(|_| {})), 0);
        assert!(store.brief(NOW, Ask::Week).products[0].told[0].no);
        // Too long for X, a good one still goes to Threads.
        let long = with(|r| {
            r.title = "길게 쓴 글".into();
            r.x = "가".repeat(300)
        });
        assert_eq!(take(&mut store, long), 1);
        let d = &store.folders[0].at_hand().unwrap().drafts;
        assert!(d[0].text.is_empty() && !d[1].text.is_empty());
    }

    #[test]
    fn numbers_match_across_spellings_but_not_units() {
        for (text, known, ok) in [
            ("57초 걸려요", "It took 57 seconds.", true),
            ("57분 걸려요", "It took 57 seconds.", false),
            ("205개 세션", "205 sessions", true),
            ("1,205명", "1205명", true),
            ("2.50배", "2.5배 빨라졌어요", true),
            ("하루 한 번", "", true),
            ("3배 빨라요", "빨라졌어요", false),
            ("3D로 갈아엎을 뻔했어요", "입체로 갈 필요는 없습니다", true),
            ("Team ID랑 SHA-256 맞추기", "인증 파일", true),
            ("3 dashboards and 13D", "It works.", false),
        ] {
            assert_eq!(grounded(text, known, false), ok, "{text}");
        }
        assert!(!grounded("앱을 출시했어요", "앱을 고쳤어요", false));
        assert!(grounded("앱을 출시했어요", "앱을 고쳤어요", true));
        assert!(grounded("앱을 출시했어요", "앱스토어에 올라갔어요", false));
    }

    #[test]
    fn only_finished_work_of_people_is_read() {
        let (mut store, id) = ready();
        let app = "/Users/example/work/app";
        let mut open = turn(NOW - 600, "진행 중", "하는 중이에요.");
        open.open = true;
        let talk = turn(NOW - 500, "이 초안 어때?", "이건 올릴 사람이 없습니다.");
        let old = turn(NOW - 22 * DAY, "옛날 일", "끝났어요.");
        put(&mut store, app, session("s2", vec![old, open, talk]));
        let mut auto = session("s3", vec![turn(NOW - 400, "자동", "점검했어요.")]);
        auto.auto = true;
        put(&mut store, app, auto);
        let mut out = session("s4", vec![turn(NOW - 300, "뭐 먹지", "국수요.")]);
        out.scope = Scope::Outside;
        out.turns[0].edits = 0;
        put(&mut store, app, out.clone());
        // Work spread over several repositories counts, and so does a
        // project without one.
        let mut mixed = session("s5", vec![turn(NOW - 200, "앱과 웹", "둘 다 바꿨어요.")]);
        mixed.scope = Scope::Mixed;
        put(&mut store, app, mixed);
        out.id = "s6".into();
        out.turns[0].edits = 2;
        out.turns[0].asked = "기획서 정리".into();
        put(&mut store, app, out);
        let asked: Vec<String> = store
            .brief(NOW, Ask::Week)
            .records
            .into_iter()
            .map(|r| r.basis.asked)
            .collect();
        assert_eq!(asked, ["긴 영상도 되게 해 줘", "기획서 정리", "앱과 웹"]);
        // What must never be shared is not even passed on.
        store.channels.insert(
            "threads-1".into(),
            serde_json::json!({"rev": 1, "data": {"rules": {
                "goal": "만들면서 배운 것", "audience": "1인 개발자",
                "privateTerms": "기획서, 비밀",
                "projects": [id.to_string()]
            }}}),
        );
        let brief = store.brief(NOW, Ask::Week);
        assert_eq!(brief.records.len(), 2);
        assert_eq!(brief.channels[0].channel, "Threads");
        assert_eq!(brief.banned, ["기획서", "비밀"]);
    }

    #[test]
    fn only_chosen_projects_are_read_for_posts() {
        let (mut store, id) = ready();
        let other = "/Users/example/work/other";
        store.found.push(Found {
            path: other.into(),
            ..Found::default()
        });
        let choose = |paths: &[&str]| Action::Products {
            ids: paths.iter().map(|p| found_id(p)).collect(),
        };
        // A folder the app did not read yet is turned on by choosing it.
        let effect = store.act(choose(&[other]), NOW, HOME).unwrap();
        assert!(effect.rescan);
        let next = store.folders.iter().find(|f| f.path == other).unwrap();
        assert!(next.on && next.posts && !next.told_about());
        // The one left out stays in the app with its introduction, unread.
        let first = store.folders.iter().find(|f| f.id == id).unwrap();
        assert!(first.on && !first.posts && !first.about.is_empty());
        assert!(store.brief(NOW, Ask::Week).products.is_empty());
        assert!(
            !store
                .act(choose(&[&first.path.clone(), other]), NOW, HOME)
                .unwrap()
                .rescan
        );
        assert_eq!(store.brief(NOW, Ask::Week).products.len(), 1);
        assert!(store.act(choose(&["/etc"]), NOW, HOME).is_err());
        // Taken off the app, it is no longer chosen either.
        let off = Action::Pick {
            id: found_id(other),
            on: false,
        };
        store.act(off, NOW, HOME).unwrap();
        assert!(!store.folders.iter().any(|f| f.path == other && f.posts));
    }

    #[test]
    fn repositories_of_one_product_are_read_together() {
        let (mut store, id) = ready();
        let path = |p: &str| format!("/Users/example/work/{p}");
        for p in ["app-web", "app/hooks", "other", "apparel"] {
            store.found.push(Found {
                path: path(p),
                ..Found::default()
            })
        }
        assert!(store.near(id).iter().all(|(p, on)| p != "app-web" && !on));
        // "app" is too short a name to guess by; what is inside it counts.
        assert_eq!(store.near(id), [(path("app/hooks"), false)]);
        let group = |on: bool| Action::Group {
            id,
            folder: found_id(&path("app/hooks")),
            on,
        };
        assert!(store.act(group(true), NOW, HOME).unwrap().rescan);
        let part = store.folders.iter().find(|f| f.part_of == id).unwrap().id;
        put(
            &mut store,
            &path("app/hooks"),
            session("h1", vec![turn(NOW - 100, "훅 추가", "훅을 넣었어요.")]),
        );
        let brief = store.brief(NOW, Ask::Week);
        assert_eq!((brief.products.len(), brief.records.len()), (1, 2));
        assert!(brief.records.iter().all(|r| r.product == id));
        assert_eq!(store.brief(NOW, Ask::Record(part, "x")).products[0].id, id);
        store.act(group(false), NOW, HOME).unwrap();
        assert!(!store.folders.iter().find(|f| f.id == part).unwrap().on);
        // Chosen by hand first, it stays chosen when it leaves the product.
        store.add(&path("app/hooks"), HOME);
        store.act(group(true), NOW, HOME).unwrap();
        store.act(group(false), NOW, HOME).unwrap();
        assert!(store.folders.iter().find(|f| f.id == part).unwrap().on);
        // A folder that holds half the disk is offered nothing inside it.
        for i in 0..14 {
            store.found.push(Found {
                path: path(&format!("app/x{i}")),
                ..Found::default()
            })
        }
        assert!(store.near(id).is_empty());
    }

    #[test]
    fn ideas_wait_make_room_and_fade() {
        let (mut store, id) = ready();
        let brief = store.brief(NOW, Ask::Week);
        let two = reply(vec![raw("첫째", GOOD), raw("둘째", GOOD)]);
        assert_eq!(store.take_picks(&brief, two, NOW, HOME), 2);
        let at = |s: &Store| s.folders[0].at_hand().map(|i| i.story.title.clone());
        assert_eq!(at(&store).as_deref(), Some("첫째"));
        let later = |on| Action::Mark {
            id,
            key: "later".into(),
            on,
        };
        store.act(later(true), NOW, HOME).unwrap();
        assert_eq!(at(&store).as_deref(), Some("둘째"), "the next one is up");
        let write = Action::Write {
            id,
            channel: 1,
            text: "내가 쓰는 중".into(),
        };
        store.act(write, NOW, HOME).unwrap();
        let third = reply(vec![raw("셋째", GOOD)]);
        store.take_picks(&brief, third, NOW + DAY, HOME);
        assert_eq!(at(&store).as_deref(), Some("둘째"), "not while editing");
        let view = store.report(NOW + DAY, 540, HOME, Live::default());
        let titles: Vec<_> = view.projects[0].ideas.iter().map(|i| &i.title).collect();
        assert_eq!(titles, ["셋째", "첫째", "둘째"]);
        // Nobody touched the third one for a week.
        store.folders[0].fade(NOW + 9 * DAY, NOW, 540);
        assert_eq!(store.folders[0].ideas.len(), 2);
        let done = store.folders[0].at_hand().unwrap().id.clone();
        store
            .act(
                Action::Promo {
                    id,
                    change: promo::Change::Sent {
                        idea: done,
                        place: "x".into(),
                    },
                },
                NOW,
                HOME,
            )
            .unwrap();
        store.folders[0].fade(NOW + 5 * DAY, NOW - DAY, 540);
        assert_eq!(at(&store), None, "one is put off and one is out");
        // Sent, it stays for the other places until the week is over.
        store.act(later(false), NOW, HOME).unwrap_err();
        let first = store.folders[0]
            .ideas
            .iter()
            .find(|i| i.later)
            .unwrap()
            .id
            .clone();
        let open = Action::Idea {
            id,
            idea: first.clone(),
        };
        store.act(open, NOW, HOME).unwrap();
        assert!(store.folders[0].sent(&first, "threads", NOW));
        store.folders[0].fade(NOW + 60, NOW - DAY, 540);
        assert_eq!(at(&store).as_deref(), Some("첫째"));
        store.folders[0].fade(NOW + 5 * DAY, NOW - DAY, 540);
        assert_eq!(at(&store), None);
        assert!(store.folders[0].unsent(&first, "threads"));
        // The service took it and could not put it out: it is waiting again.
        assert!(store.folders[0].sent_as(&first, "threads", "post-1", NOW));
        assert!(!store.folders[0].came_back("post-2"));
        assert!(!store.folders[0].came_back(""));
        assert!(store.folders[0].came_back("post-1"));
        assert!(!store.folders[0].came_back("post-1"));
        // Posted by hand after that: an old refusal does not take it back.
        assert!(store.folders[0].sent_as(&first, "threads", "post-1", NOW));
        assert!(store.folders[0].sent(&first, "threads", NOW + 1));
        assert!(!store.folders[0].came_back("post-1"));
        assert!(store.folders[0].unsent(&first, "threads"));
        assert_eq!(at(&store).as_deref(), Some("첫째"), "called off");
    }

    #[test]
    fn a_reading_says_how_each_product_stands() {
        let (mut store, _) = ready();
        store.offset = 540;
        let mut t = turn(
            NOW - 60,
            "0.6.0 배포해 줘",
            "앱 0.6.0을 배포했어요. 이제 자막을 켜고 끌 수 있어요.",
        );
        t.deployed = true;
        put(
            &mut store,
            "/Users/example/work/app",
            session("s2", vec![t]),
        );
        let brief = store.brief(NOW, Ask::Week);
        let note = |release: &str, from: &str| Reply {
            products: vec![Note {
                product: 1,
                none: "이번 주는 배포만 했어요.".into(),
                release: release.into(),
                from: vec![from.into()],
                changes: vec!["자막을 켜고 끌 수 있어요".into(), "속도가 3배예요".into()],
                search: vec![
                    "영상 자막".into(),
                    "app 자막".into(),
                    "말로 영상 만들기".into(),
                ],
            }],
            ..Reply::default()
        };
        let week = |store: &Store| store.folders[0].week(NOW, 540, true);
        store.take_week(&brief, &note("앱 0.6.0", "r1"), NOW, HOME);
        assert!(!week(&store).launch, "that record holds no deploy");
        store.take_week(&brief, &note("앱 0.7.0", "r2"), NOW, HOME);
        assert!(!week(&store).launch, "no record names that version");
        store.take_week(&brief, &note("앱 0.6.0", "r2"), NOW, HOME);
        let v = week(&store);
        assert!(v.launch);
        assert_eq!(v.release, "앱 0.6.0");
        assert_eq!(v.changes, ["자막을 켜고 끌 수 있어요"]);
        assert_eq!(v.search, ["영상 자막", "말로 영상 만들기"]);
        assert_eq!(v.none, "이번 주는 배포만 했어요.");
        // Said once, it does not start again with the next reading.
        store.take_week(&brief, &note("앱 0.6.0", "r2"), NOW + 9 * DAY, HOME);
        assert!(!store.folders[0].week(NOW + 9 * DAY, 540, true).launch);
    }

    #[test]
    fn words_to_keep_out_hold_a_post_back() {
        let (mut store, id) = ready();
        let avoid = Action::Promo {
            id,
            change: promo::Change::Avoid {
                text: "30분".into(),
            },
        };
        store.act(avoid, NOW, HOME).unwrap();
        let brief = store.brief(NOW, Ask::Week);
        assert_eq!(
            store.take_picks(&brief, reply(vec![raw("첫째", GOOD)]), NOW, HOME),
            0
        );
        assert_eq!(store.picks.held, 1);
    }

    #[test]
    fn the_room_a_quiet_product_leaves_goes_to_the_busy_ones() {
        assert_eq!(shares(&[10, 500, 90], 300), [10, 200, 90]);
        assert_eq!(shares(&[500, 500], 300), [150, 150]);
        assert_eq!(shares(&[10, 20], 300), [10, 20]);
        assert!(shares(&[], 300).is_empty());
    }

    #[test]
    fn a_reading_is_split_by_product_and_put_together_again() {
        let product = |id: u64| Product {
            id,
            name: format!("p{id}"),
            about: String::new(),
            told: Vec::new(),
            goal: 0,
            tone: None,
            avoid: Vec::new(),
            offers: 1,
            forms: Vec::new(),
            made: Vec::new(),
            asked: Vec::new(),
            site: false,
        };
        let (store, _) = ready();
        let one = store.brief(NOW, Ask::Week).records[0].clone();
        let record = |product: u64, name: &str| Record {
            name: name.into(),
            product,
            ..one.clone()
        };
        let brief = Brief {
            products: vec![product(7), product(8), product(9)],
            records: vec![record(7, "r1"), record(8, "r2"), record(9, "r3")],
            ..store.brief(NOW, Ask::Week)
        };
        let parts = brief.each();
        assert_eq!(parts.len(), 3);
        assert!(parts
            .iter()
            .all(|p| p.weekly && p.records.len() == 1 && p.records[0].product == p.products[0].id));
        let said = |none: &str, ideas: usize| Reply {
            ideas: vec![raw("첫째", GOOD); ideas],
            products: vec![Note {
                product: 1,
                none: none.into(),
                ..Note::default()
            }],
            ..Reply::default()
        };
        // The second one never answered. The first had nothing, the third
        // gave more than a product may.
        let (got, all) = brief.joined(vec![Some(said("조용했어요", 0)), None, Some(said("", 5))]);
        let ids: Vec<u64> = got.products.iter().map(|p| p.id).collect();
        assert_eq!(ids, [7, 9]);
        assert!(got.records.iter().all(|r| r.product != 8));
        assert_eq!(all.ideas.len(), EACH);
        assert!(all.ideas.iter().all(|i| i.product == 2));
        assert_eq!(all.products[0].none, "조용했어요");
        assert_eq!(all.products[1].product, 2);
        assert!(all.none.is_empty(), "one line cannot speak for two");
        let (got, all) = brief.joined(vec![None, Some(said("조용했어요", 0)), None]);
        assert_eq!((got.products.len(), all.none.as_str()), (1, "조용했어요"));
    }

    #[test]
    fn a_page_of_ones_own_needs_no_tool() {
        let (mut store, id) = ready();
        store.engine = 0;
        store.act(Action::Blank { id }, NOW, HOME).unwrap();
        store.act(Action::Blank { id }, NOW + 5, HOME).unwrap();
        let p = store
            .report(NOW, 540, HOME, Live::default())
            .projects
            .remove(0);
        assert_eq!(p.ideas.len(), 1, "an empty page is used again");
        assert_eq!(
            (p.idea == p.ideas[0].id, p.ideas[0].kind),
            (true, Kind::Own)
        );
        let save = Action::SaveDraft {
            id,
            channel: 1,
            text: "직접 쓴 글".into(),
            source: p.story.source.clone(),
            rev: p.drafts[1].rev,
        };
        store.act(save, NOW, HOME).unwrap();
        assert_eq!(store.folders[0].ideas[0].drafts[1].text, "직접 쓴 글");
    }

    #[test]
    fn a_request_the_person_chose_goes_on_the_editor() {
        let (mut store, id) = ready();
        store.folders[0].about.clear();
        let event = store.report(NOW, 540, HOME, Live::default()).projects[0].events[0]
            .id
            .clone();
        let brief = store.brief(NOW, Ask::Record(id, &event));
        assert!(brief.chosen && brief.records.len() == 1);
        let mut r = raw("고른 요청", GOOD);
        r.kind = "asked".into();
        assert_eq!(store.take_picks(&brief, reply(vec![r]), NOW, HOME), 1);
        let i = store.folders[0].at_hand().unwrap();
        assert_eq!((i.kind, i.seen), (Kind::Asked, true));
        assert_eq!(store.picks.ran, 0, "the weekly reading is untouched");
    }

    #[test]
    fn the_opening_scene_is_seen_once_and_agrees_to_nothing() {
        // Written by a version that had no such scene.
        let mut old = serde_json::to_value(Picks::default()).unwrap();
        old.as_object_mut().unwrap().remove("met");
        let mut store = Store {
            picks: serde_json::from_value(old).unwrap(),
            ..Store::default()
        };
        assert!(!store.report(NOW, 540, HOME, Live::default()).picks.met);
        let seen = serde_json::from_str(r#"{"op":"contentMet"}"#).unwrap();
        store.act(seen, NOW, HOME).unwrap();
        let kept: Store = serde_json::from_value(serde_json::to_value(&store).unwrap()).unwrap();
        let view = kept.report(NOW, 540, HOME, Live::default()).picks;
        assert!(view.met && !view.on && view.agreed == 0);
    }
}
