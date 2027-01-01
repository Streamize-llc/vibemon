//! The boards a person arranges, and the plugins they make by talking.
//! A plugin a person made is one page of markup drawn in a closed frame. It is
//! kept here, encrypted with everything else. A team gets a still picture of
//! what it shows. Their own phone gets the page as well, unless they keep it
//! on this computer, and what they do there is put together with this one's.
use crate::{
    alerts::{Alert, Bell, Coming, Facts, Ring},
    i18n::tr,
    mask::clip,
    merge::merge,
    pace,
    readings::Wants,
};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    hash::{DefaultHasher, Hash, Hasher},
    sync::{LazyLock, Mutex},
};

/// The board that belongs to the person rather than to a team.
pub const MINE: &str = "me";
const TILES: usize = 40;
const BOARDS: usize = 40;
pub const OWN: usize = 60;
const SAYS: usize = 240;
const VERSIONS: usize = 60;
/// The largest page a plugin may be, and the largest reading a tile keeps.
pub const PAGE: usize = 256 * 1024;
const READING: usize = 192 * 1024;
/// All the looks of one plugin together. The oldest go first.
const PAGES: usize = 2 * 1024 * 1024;
/// The most a plugin may keep for itself.
pub const KEPT: usize = 64 * 1024;
/// How many pieces of handed-over work are remembered.
const ERRANDS: usize = 40;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tile {
    pub plugin: String,
    /// How big its box is: 1 as usual, 2 wide, 3 large. A team's board has
    /// only the first two.
    pub span: u8,
    /// Shown in the plugin's own colours instead of the board's.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub raw: bool,
    /// "all", or the project it reads.
    pub scope: String,
    /// When it reads the records again, as `pace` writes it.
    pub fresh: String,
    /// What it read last, for tiles that do not read on every change.
    pub read: i64,
    pub data: Option<serde_json::Value>,
    /// The same moment as my phone may see it, and the projects it was for.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub away: Option<serde_json::Value>,
}
impl Tile {
    /// Forgets what it read, so it reads again.
    fn blank(&mut self) {
        (self.read, self.data, self.away) = (0, None, None)
    }
}
/// A place on a board a team arranged together.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spot {
    pub plugin: String,
    pub span: u8,
    pub fresh: String,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Say {
    pub mine: bool,
    pub text: String,
    pub at: i64,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Version {
    pub label: String,
    /// Empty for the first look of a plugin the app draws itself.
    pub html: String,
    /// Drawn in the person's own style rather than the app's.
    pub free: bool,
    pub at: i64,
    /// What the plugin was called with this look.
    pub name: String,
    /// The language written into the page, such as "ko". Empty means the
    /// app's own.
    pub lang: String,
    /// The page also draws a large view the person opens from the card.
    pub full: bool,
    /// Whether that view was found to work at the size of a phone: 1 yes,
    /// -1 no, 0 not looked at yet.
    pub fit: i8,
}
/// Whether a page has a look of its own for the full view. One drawn in dots
/// always has, because the app draws it at any size.
pub fn draws_full(html: &str) -> bool {
    [".full", "'full'", "\"full\"", "<script data-dots>"]
        .iter()
        .any(|x| html.contains(x))
}
fn dotted(html: &str) -> bool {
    html.contains("data-dots>")
}
impl Version {
    /// Shows what the person typed. Such a picture never leaves this computer.
    pub fn quotes(&self) -> bool {
        // As a word of its own: a page with "tasks" on it quotes nothing.
        let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
        let mut all = self.html.match_indices("asks");
        all.any(|(at, _)| !self.html[..at].ends_with(word))
    }
    /// Drawn with dots.
    pub fn dots(&self) -> bool {
        dotted(&self.html)
    }
    /// Shows days from before this week.
    pub fn past(&self) -> bool {
        self.html.contains("pastDays") || asked(&self.html, "streak")
    }
    /// The facts nobody reads before a page asks for them. The app wants to
    /// know every two seconds, so a page is only read through once.
    pub fn wants(&self) -> Wants {
        static KNOWN: LazyLock<Mutex<HashMap<u64, Wants>>> = LazyLock::new(Mutex::default);
        let mut sum = DefaultHasher::new();
        self.html.hash(&mut sum);
        let Ok(mut known) = KNOWN.lock() else {
            return self.read_through();
        };
        if known.len() > 1_000 {
            known.clear()
        }
        *known
            .entry(sum.finish())
            .or_insert_with(|| self.read_through())
    }
    fn read_through(&self) -> Wants {
        let asks = |field| asked(&self.html, field);
        Wants {
            money: asks("money"),
            tokens: asks("tokens"),
            lines: asks("lines"),
            deploys: asks("deploys"),
            stars: asks("stars"),
        }
    }
}
/// Facts a page may ask for: the name, the parts it has, and words only this
/// fact has.
const FACTS: [(&str, &str, &str); 6] = [
    (
        "money",
        r"\s*\??\.\s*(state|today|hour|projects|models)",
        "todayText|hourText|unpriced",
    ),
    ("tokens", "(Text)?", "tokensText"),
    (
        "lines",
        r"\s*\??\.\s*(state|days|today|added|removed|commits)",
        "addedText|removedText",
    ),
    ("deploys", r"\s*\??\.\s*(state|rows|missing)", "deploys"),
    ("stars", r"\s*\??\.\s*(state|rows)", "repo"),
    ("streak", r"\s*\??\.\s*(days|today)", "streak=never"),
];
/// Whether a page reads one of them from what the app hands it. A page can
/// keep "money" or draw "stars" of its own, so the word alone does not say
/// it: `data.money.today` does, and so does `money` taken out of the data
/// next to a word only this fact has. In a page of dots `f.money` is always
/// the app's.
fn asked(html: &str, field: &str) -> bool {
    static RULES: LazyLock<Vec<(&str, [Regex; 3])>> = LazyLock::new(|| {
        let rule = |text: String| Regex::new(&text).expect("fixed words");
        let rules = FACTS.map(|(f, part, own)| {
            // `{ money, stars = {} } = data`, or the same in a function's head.
            let any = r"(?:[^{}()]|\{\})*";
            let taken = format!(r"\{{{any}\b{f}\b{any}\}}\s*(=[^=>]|[,)])");
            let named = format!(r#"\.{f}\b|\[['"]{f}['"]\]|{taken}"#);
            (
                f,
                [
                    rule(format!(r"\.{f}{part}\b")),
                    rule(named),
                    rule(format!(r"\b({own})\b")),
                ],
            )
        });
        rules.into()
    });
    let Some((_, [direct, named, own])) = RULES.iter().find(|(f, _)| *f == field) else {
        return false;
    };
    html.contains(field)
        && (direct.is_match(html)
            || (html.contains("data-dots") || own.is_match(html)) && named.is_match(html))
}
/// Work a plugin handed to a session, and how it went.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Errand {
    /// The plugin's own name for it, so it can show how it went.
    pub id: String,
    pub text: String,
    pub project: u64,
    /// The session it went to, as the records know it, and its title.
    pub session: String,
    pub title: String,
    pub tool: String,
    /// "sent", "working", "waiting", "done" or "failed".
    pub state: String,
    pub at: i64,
    pub ended: i64,
    pub why: String,
    /// The start of the name of the session that works on it.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub job: String,
}
impl Errand {
    pub fn open(&self) -> bool {
        matches!(self.state.as_str(), "sent" | "working" | "waiting")
    }
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Own {
    pub id: String,
    pub name: String,
    /// The market plugin it started from, or nothing.
    pub base: String,
    /// A page of the market itself, put on a board as it is. It goes by the
    /// market's own id, and the person can't talk about it: a copy is made for
    /// that. The record holds what it keeps and how it may be used.
    pub shelf: bool,
    pub scope: String,
    /// The one rhythm its card, its full view and its phone share.
    pub fresh: String,
    pub span: u8,
    pub free: bool,
    pub says: Vec<Say>,
    pub versions: Vec<Version>,
    /// The version on screen in the conversation.
    pub cur: usize,
    /// The version the board shows. The board keeps it until the person
    /// sends another one there.
    pub shown: Option<usize>,
    pub chips: Vec<String>,
    pub made: i64,
    /// What the plugin keeps between visits, in its own words.
    pub kept: Option<serde_json::Value>,
    pub bell: Bell,
    /// Sends work to sessions without asking each time.
    pub trusted: bool,
    pub errands: Vec<Errand>,
    /// Stays on this computer: the phone shows a picture of the card only.
    pub stay: bool,
    /// Looks back only as far as the records are kept.
    pub brief: bool,
    /// The change from the phone that is already in `kept`, until the service
    /// has let go of it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub took: Option<Stroke>,
}
/// What was changed on the phone, as the service hands it over. `rev` is never
/// used twice, and `base` is what the app kept when the person began there.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stroke {
    pub app: String,
    pub rev: i64,
    pub base: serde_json::Value,
    pub kept: serde_json::Value,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Board {
    pub places: BTreeMap<String, Vec<Tile>>,
    pub own: Vec<Own>,
    /// The conversation left open, so it can be picked up again.
    pub open: String,
    /// The week's tile was offered once. Taken off, it stays off.
    #[serde(default)]
    pub told: bool,
    /// The signed-in tool that draws plugins. Empty until the person chose.
    pub ai: String,
}
impl Default for Board {
    fn default() -> Self {
        let tile = |plugin: &str, span, fresh: &str| Tile {
            plugin: plugin.into(),
            span,
            scope: "all".into(),
            fresh: fresh.into(),
            ..Tile::default()
        };
        Self {
            places: BTreeMap::from([(
                MINE.to_owned(),
                vec![
                    tile("tell", 3, "now"),
                    tile("wait", 1, "now"),
                    tile("hours", 1, "open"),
                    tile("post", 2, "now"),
                    tile("limit", 1, "turn"),
                    tile("launch", 1, "turn"),
                    tile("chat", 1, "night"),
                ],
            )]),
            own: Vec::new(),
            open: String::new(),
            told: true,
            ai: String::new(),
        }
    }
}

impl Own {
    /// A page of the market as a person's board uses it.
    fn of_market(id: &str, html: String, scope: &str, now: i64) -> Self {
        Self {
            id: id.into(),
            shelf: true,
            free: true,
            scope: scope.into(),
            made: now,
            shown: Some(0),
            versions: vec![Version {
                free: true,
                full: draws_full(&html),
                at: now,
                html,
                ..Version::default()
            }],
            ..Self::default()
        }
    }
}
impl Board {
    /// Puts the pages this version of the app comes with in place of those an
    /// older one did. What they keep stays.
    pub fn stock(&mut self, page: impl Fn(&str) -> Option<String>, now: i64) -> bool {
        let mut changed = false;
        for own in self.own.iter_mut().filter(|o| o.shelf) {
            let Some(html) = page(&own.id) else {
                continue;
            };
            if own.versions.first().is_none_or(|v| v.html != html) {
                own.versions = Own::of_market(&own.id, html, &own.scope, now).versions;
                (own.cur, own.shown) = (0, Some(0));
                changed = true
            }
        }
        changed
    }

    /// Forgets what the tiles read, so the next look is in another language.
    pub(crate) fn reread(&mut self) {
        for t in self.places.values_mut().flatten() {
            t.blank()
        }
    }

    /// A board from before the week's tile gets it once, first in line.
    pub(crate) fn offer_week(&mut self) {
        if std::mem::replace(&mut self.told, true) {
            return;
        }
        let Some(mine) = self.places.get_mut(MINE) else {
            return;
        };
        if mine.len() < TILES && !mine.iter().any(|t| t.plugin == "tell") {
            let tile = Tile {
                plugin: "tell".into(),
                span: 2,
                scope: "all".into(),
                fresh: "now".into(),
                ..Tile::default()
            };
            mine.insert(0, tile)
        }
    }

    /// The tile with the suggested post kept a copy for a day, so a draft of
    /// an older version could outlive the version. It reads directly now.
    pub(crate) fn live_posts(&mut self) {
        let copies: Vec<String> = self
            .own
            .iter()
            .filter(|o| o.base == "post")
            .map(|o| o.id.clone())
            .collect();
        for t in self.places.values_mut().flatten() {
            if t.plugin == "post" || copies.contains(&t.plugin) {
                t.blank();
                if t.fresh == "night" {
                    t.fresh = "now".into()
                }
            }
        }
    }
}

/// One spot of a page to change, and what goes there.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Edit {
    pub find: String,
    pub replace: String,
}
/// What a coding tool answered while making a plugin.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Made {
    pub say: String,
    pub name: String,
    pub label: String,
    pub html: String,
    pub chips: Vec<String>,
    /// The person asked a question. Nothing was drawn.
    pub drawn: bool,
    pub lang: String,
    /// It drew a full view next to the card.
    pub full: bool,
    /// Spots to change instead of a whole page. Put in before it is kept.
    pub edits: Vec<Edit>,
    /// The alerts were written anew. Otherwise the ones there stay.
    pub alerts_changed: bool,
    pub alerts: Vec<Alert>,
    /// The rhythm the person asked for, or nothing.
    #[serde(skip)]
    pub again: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "do", rename_all = "camelCase", deny_unknown_fields)]
pub enum Change {
    /// Puts a plugin on a board, or changes the one that is there.
    Put {
        board: String,
        plugin: String,
        span: u8,
        scope: String,
        fresh: String,
        /// The page of a market plugin that has a full view. The app puts it
        /// in: whatever a screen says here is replaced.
        #[serde(default)]
        page: Option<String>,
        /// In its own colours, or in the board's. Left out, it stays as it is.
        #[serde(default)]
        raw: Option<bool>,
    },
    Off {
        board: String,
        plugin: String,
    },
    /// Puts the tiles of a board in this order, each as wide as it says.
    /// Those named in `off` leave it, an app of the person's own that was not
    /// there comes to it, and what was not named follows at the end.
    Arrange {
        board: String,
        tiles: Vec<(String, u8)>,
        #[serde(default)]
        off: Vec<String>,
    },
    /// Keeps what a tile read, until it is due again.
    Read {
        board: String,
        plugin: String,
        data: serde_json::Value,
        #[serde(default)]
        away: Option<serde_json::Value>,
    },
    /// Starts a conversation. `base` is the plugin it starts from.
    New {
        id: String,
        base: String,
        name: String,
        html: String,
        free: bool,
        scope: String,
        fresh: String,
        span: u8,
        say: String,
        chips: Vec<String>,
    },
    Say {
        id: String,
        text: String,
    },
    Pick {
        id: String,
        version: usize,
    },
    Set {
        id: String,
        name: String,
        scope: String,
        fresh: String,
        span: u8,
        free: bool,
    },
    /// Sends the version on screen to a board.
    Show {
        id: String,
        board: String,
    },
    Drop {
        id: String,
    },
    /// Leaves the conversation open for later, or closes it.
    Open {
        id: String,
    },
    /// Which signed-in tool draws plugins from now on.
    Ai {
        account: String,
    },
    /// Turns one alert on or off.
    Alert {
        id: String,
        alert: String,
        on: bool,
    },
    /// Answers whether a plugin may send alerts at all.
    Allow {
        id: String,
        on: bool,
    },
    /// Where a plugin's alerts go.
    Bell {
        id: String,
        phone: bool,
        mac: bool,
    },
    /// Whether a plugin sends work to sessions without asking each time.
    Trust {
        id: String,
        on: bool,
    },
    /// Whether a plugin opens on the person's phone.
    Phone {
        id: String,
        on: bool,
    },
    /// Whether a plugin keeps short days past the time records are kept.
    Past {
        id: String,
        on: bool,
    },
    /// Whether the look made at `at` works at the size of a phone.
    Fit {
        id: String,
        at: i64,
        fits: bool,
    },
}

fn ensure(ok: bool) -> Result<(), String> {
    ok.then_some(())
        .ok_or_else(|| tr("That request isn't valid.").to_owned())
}
pub fn named(id: &str) -> bool {
    (1..=48).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}
fn scoped(scope: &str) -> bool {
    scope == "all" || (!scope.is_empty() && scope.len() < 20 && scope.parse::<u64>().is_ok())
}
fn placed(span: u8, scope: &str, fresh: &str) -> Result<(), String> {
    ensure((1..=3).contains(&span) && scoped(scope) && pace::read(fresh).is_some())
}
/// The largest box a board has. A team's board is shared with the service and
/// with versions that know two sizes.
fn largest(board: &str) -> u8 {
    if board == MINE {
        3
    } else {
        2
    }
}
pub fn line(text: &str, most: usize) -> String {
    clip(text.trim(), most)
}

/// How keeping something went.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kept {
    Same,
    New,
    /// Something else had come in meanwhile, so the page that sent it does
    /// not show all of it yet.
    Joined,
}
/// Two sides together may weigh more than a plugin may keep. The newer one is
/// then taken alone.
fn fitting(both: serde_json::Value, newer: &serde_json::Value) -> serde_json::Value {
    if both.to_string().len() > KEPT {
        newer.clone()
    } else {
        both
    }
}

/// Drawn as scenes, these look better the larger they are.
const SCENES: [&str; 12] = [
    "pet", "king", "office", "building", "launch", "cal", "subway", "sheet", "run", "diary",
    "gameboy", "wrap",
];

/// The pages of the market that are drawn with dots.
pub const DOTS: [&str; 15] = [
    "turn", "cost", "tank", "city", "clock", "memory", "todo", "deploy", "rocket", "timer", "race",
    "star", "lines", "campfire", "jump",
];

impl Board {
    /// Whether a plugin comes to a board in its own colours. A picture in dots
    /// does: its sky, grass and night are gone in the colours of the board.
    /// The person changes that as for any other.
    fn vivid(&self, id: &str) -> bool {
        let shown = self
            .own(id)
            .and_then(|o| o.versions.get(o.shown.unwrap_or(o.cur)));
        shown.map_or(DOTS.contains(&id), Version::dots)
    }
    /// A board from before boxes had sizes gets one or two large ones, so it
    /// looks put together the first time. The person changes them as any other.
    pub fn box_sizes(&mut self) {
        let Some(tiles) = self.places.get_mut(MINE) else {
            return;
        };
        if tiles.len() < 4 || tiles.iter().any(|t| t.span > 2) {
            return;
        }
        tiles[0].span = 3;
        let mut large = vec![tiles[0].plugin.clone()];
        if tiles.len() > 8 {
            let scene = |t: &&mut Tile| SCENES.contains(&t.plugin.as_str());
            if let Some(tile) = tiles.iter_mut().skip(4).find(scene) {
                tile.span = 3;
                large.push(tile.plugin.clone())
            }
        }
        for own in self.own.iter_mut().filter(|o| large.contains(&o.id)) {
            own.span = 3
        }
    }
    fn at(&mut self, id: &str) -> Result<&mut Own, String> {
        self.own
            .iter_mut()
            .find(|o| o.id == id)
            .ok_or_else(|| tr("That plugin is gone.").to_owned())
    }
    pub fn own(&self, id: &str) -> Option<&Own> {
        self.own.iter().find(|o| o.id == id)
    }
    fn board(&mut self, name: &str) -> Result<&mut Vec<Tile>, String> {
        ensure(named(name) && (self.places.contains_key(name) || self.places.len() < BOARDS))?;
        Ok(self.places.entry(name.into()).or_default())
    }
    /// An app that is on no board any more shows its latest look when it is
    /// put on one again.
    fn unshown(&mut self, id: &str) {
        if !self.places.values().flatten().any(|t| t.plugin == id) {
            if let Ok(own) = self.at(id) {
                own.shown = None
            }
        }
    }
    /// The page to draw for a plugin: a version on screen, or the one a
    /// board shows.
    pub fn page(&self, id: &str, version: Option<usize>) -> Option<&str> {
        let own = self.own(id)?;
        let version = version.or(own.shown).unwrap_or(own.cur);
        own.versions
            .get(version)
            .map(|v| v.html.as_str())
            .filter(|h| !h.is_empty())
    }
    /// A project the person stopped reading leaves no tile pointing at it.
    pub fn forget(&mut self, project: u64) {
        let gone = project.to_string();
        for tile in self.places.values_mut().flatten() {
            if tile.scope == gone {
                tile.scope = "all".into();
                tile.blank()
            }
        }
        for own in &mut self.own {
            if own.scope == gone {
                own.scope = "all".into()
            }
        }
    }
    /// Takes over the layout a team agreed on. What a tile reads on this
    /// computer, and what it read last, stays with it.
    pub fn lay(&mut self, name: &str, spots: &[Spot]) {
        if !named(name) || (!self.places.contains_key(name) && self.places.len() >= BOARDS) {
            return;
        }
        let old = self.places.remove(name).unwrap_or_default();
        let kind = |fresh: &str| pace::read(fresh).map(|p| p.kind.to_owned());
        let tiles = spots
            .iter()
            .filter(|s| {
                named(&s.plugin)
                    && (1..=2).contains(&s.span)
                    && pace::KINDS.contains(&s.fresh.as_str())
            })
            .take(TILES)
            .map(|s| {
                let kept = old.iter().find(|t| t.plugin == s.plugin).cloned();
                // The service knows no moments. The one chosen here stays.
                let mine = self.own(&s.plugin).map(|o| &o.fresh);
                let mine = mine.or(kept.as_ref().map(|t| &t.fresh));
                let mine = mine.filter(|f| kind(f).as_deref() == Some(s.fresh.as_str()));
                Tile {
                    plugin: s.plugin.clone(),
                    span: s.span,
                    fresh: mine.unwrap_or(&s.fresh).clone(),
                    ..kept.unwrap_or(Tile {
                        scope: "all".into(),
                        raw: self.vivid(&s.plugin),
                        ..Tile::default()
                    })
                }
            })
            .collect();
        self.places.insert(name.into(), tiles);
    }
    /// Boards of teams this person is no longer in go away.
    pub fn keep_teams(&mut self, names: &[String]) {
        self.places
            .retain(|name, _| !name.starts_with("t-") || names.contains(name))
    }
    /// Readings hold project names and titles, so they go when records do.
    pub fn clear_readings(&mut self) {
        for tile in self.places.values_mut().flatten() {
            tile.blank()
        }
    }
    /// Changes when a plugin the person made reads again. It has one rhythm,
    /// wherever it is shown.
    pub fn pace(&mut self, id: &str, fresh: &str) -> Result<(), String> {
        ensure(pace::read(fresh).is_some())?;
        self.at(id)?.fresh = fresh.into();
        for tile in self.places.values_mut().flatten() {
            if tile.plugin == id {
                tile.fresh = fresh.into()
            }
        }
        Ok(())
    }
    /// Whether what a tile keeps is older than its rhythm allows.
    fn due(&self, tile: &Tile, now: i64, offset: i32) -> bool {
        let Some(last) = pace::read(&tile.fresh).and_then(|p| p.last(now, offset)) else {
            return false;
        };
        // A reading from before full views shared it holds only the card.
        let page = self
            .own(&tile.plugin)
            .and_then(|o| o.versions.get(o.shown.unwrap_or(o.cur)))
            .is_some_and(|v| !v.html.is_empty());
        tile.read < last || (tile.data.as_ref()).is_none_or(|d| page && d.get("today").is_none())
    }
    /// Whether any tile should read the records again now.
    pub fn any_due(&self, now: i64, offset: i32) -> bool {
        self.places
            .values()
            .flatten()
            // A team's two tiles are never kept, so they are never late.
            .filter(|t| !matches!(t.plugin.as_str(), "twait" | "tnow"))
            .any(|t| self.due(t, now, offset))
    }
    /// What the pages on the boards ask to be read, and those a terminal
    /// shows by the names in `watched`.
    pub fn wants(&self, watched: &[String]) -> Wants {
        let placed = self.places.values().flatten().map(|t| t.plugin.as_str());
        let ids: BTreeSet<&str> = placed.chain(watched.iter().map(String::as_str)).collect();
        let shown = ids.iter().filter_map(|id| {
            let own = self.own(id)?;
            own.versions.get(own.shown.unwrap_or(own.cur))
        });
        shown.fold(Wants::default(), |sum, v| sum | v.wants())
    }
    /// Whether a plugin that shows older days may keep them after the records
    /// are gone. One from the market counts only while it is on a board.
    pub fn looks_back(&self) -> bool {
        let placed = |id: &str| self.places.values().flatten().any(|t| t.plugin == id);
        self.own.iter().any(|o| {
            !o.brief && o.versions.iter().any(Version::past) && (!o.shelf || placed(&o.id))
        })
    }

    pub fn change(&mut self, change: Change, now: i64) -> Result<(), String> {
        match change {
            Change::Put {
                board,
                plugin,
                span,
                scope,
                fresh,
                page,
                raw,
            } => {
                placed(span, &scope, &fresh)?;
                ensure(named(&plugin) && span <= largest(&board))?;
                let there = self.places.get(&board);
                let there = there.is_some_and(|b| b.iter().any(|t| t.plugin == plugin));
                ensure(there || self.places.get(&board).is_none_or(|b| b.len() < TILES))?;
                if let Some(html) = page.filter(|_| self.own(&plugin).is_none()) {
                    ensure(html.len() <= PAGE)?;
                    self.own.push(Own::of_market(&plugin, html, &scope, now))
                }
                if self.own(&plugin).is_some() {
                    self.pace(&plugin, &fresh)?;
                    self.at(&plugin)?.span = span
                }
                let vivid = self.vivid(&plugin);
                let tiles = self.board(&board)?;
                if let Some(tile) = tiles.iter_mut().find(|t| t.plugin == plugin) {
                    if tile.scope != scope {
                        tile.blank()
                    }
                    (tile.span, tile.scope, tile.fresh) = (span, scope, fresh);
                    tile.raw = raw.unwrap_or(tile.raw)
                } else {
                    ensure(tiles.len() < TILES)?;
                    tiles.push(Tile {
                        plugin,
                        span,
                        scope,
                        fresh,
                        raw: raw.unwrap_or(vivid),
                        ..Tile::default()
                    })
                }
            }
            Change::Off { board, plugin } => {
                self.board(&board)?.retain(|t| t.plugin != plugin);
                self.unshown(&plugin)
            }
            Change::Arrange { board, tiles, off } => {
                let most = largest(&board);
                ensure(
                    tiles
                        .iter()
                        .all(|(id, n)| named(id) && (1..=most).contains(n)),
                )?;
                let mut old = self.board(&board)?.clone();
                old.retain(|t| !off.contains(&t.plugin));
                let mut new: Vec<Tile> = Vec::new();
                for (id, span) in tiles {
                    if off.contains(&id) || new.iter().any(|t| t.plugin == id) {
                        continue;
                    }
                    let there = old.iter().position(|t| t.plugin == id);
                    let own = self.own.iter_mut().find(|o| o.id == id);
                    let mut tile = match (there, &own) {
                        (Some(at), _) => old.remove(at),
                        (None, Some(own)) if own.cur < own.versions.len() => Tile {
                            plugin: id,
                            scope: own.scope.clone(),
                            fresh: own.fresh.clone(),
                            raw: own
                                .versions
                                .get(own.shown.unwrap_or(own.cur))
                                .is_some_and(Version::dots),
                            ..Tile::default()
                        },
                        _ => continue,
                    };
                    tile.span = span;
                    if let Some(own) = own {
                        // Its next look comes to the board as wide as this.
                        own.span = span;
                        own.shown = own.shown.or(Some(own.cur))
                    }
                    new.push(tile)
                }
                new.append(&mut old);
                ensure(new.len() <= TILES)?;
                *self.board(&board)? = new;
                for id in &off {
                    self.unshown(id)
                }
            }
            Change::Read {
                board,
                plugin,
                data,
                away,
            } => {
                let small = |v: &serde_json::Value| v.to_string().len() <= READING;
                ensure(small(&data) && away.as_ref().is_none_or(small))?;
                let tiles = self.board(&board)?;
                let tile = tiles.iter_mut().find(|t| t.plugin == plugin);
                let tile = tile.ok_or_else(|| tr("That plugin is gone.").to_owned())?;
                (tile.read, tile.data, tile.away) = (now, Some(data), away)
            }
            Change::New {
                id,
                base,
                name,
                html,
                free,
                scope,
                fresh,
                span,
                say,
                chips,
            } => {
                placed(span, &scope, &fresh)?;
                ensure(
                    named(&id)
                        && (base.is_empty() || named(&base))
                        && html.len() <= PAGE
                        && self.own(&id).is_none()
                        && self.own.iter().filter(|o| !o.shelf).count() < OWN,
                )?;
                // What was typed into the market's own page goes along.
                let from = self.own(&base).filter(|o| o.shelf);
                let (kept, brief) = (
                    from.and_then(|o| o.kept.clone()),
                    from.is_some_and(|o| o.brief),
                );
                let versions = if base.is_empty() {
                    Vec::new()
                } else {
                    vec![Version {
                        label: tr("Original look").into(),
                        free,
                        at: now,
                        name: line(&name, 40),
                        full: draws_full(&html),
                        html,
                        ..Version::default()
                    }]
                };
                self.own.push(Own {
                    name: line(&name, 40),
                    base,
                    scope,
                    fresh,
                    span,
                    free,
                    // A new one starts with what the person says, a copy with
                    // a word from the app about where it came from.
                    says: Some(line(&say, 600))
                        .filter(|text| !text.is_empty())
                        .map(|text| Say {
                            mine: false,
                            text,
                            at: now,
                        })
                        .into_iter()
                        .collect(),
                    versions,
                    chips: chips.iter().take(4).map(|c| line(c, 60)).collect(),
                    made: now,
                    id: id.clone(),
                    kept,
                    brief,
                    ..Own::default()
                });
                self.open = id
            }
            Change::Say { id, text } => {
                let text = line(&text, 600);
                ensure(!text.is_empty() && self.own(&id).is_none_or(|o| !o.shelf))?;
                let own = self.at(&id)?;
                own.says.push(Say {
                    mine: true,
                    text,
                    at: now,
                });
                let extra = own.says.len().saturating_sub(SAYS);
                own.says.drain(..extra);
                self.open = id
            }
            Change::Pick { id, version } => {
                let own = self.at(&id)?;
                ensure(version < own.versions.len())?;
                own.cur = version;
                own.free = own.versions[version].free;
                if !own.versions[version].name.is_empty() {
                    own.name = own.versions[version].name.clone()
                }
            }
            Change::Set {
                id,
                name,
                scope,
                fresh,
                span,
                free,
            } => {
                placed(span, &scope, &fresh)?;
                let own = self.at(&id)?;
                let name = line(&name, 40);
                if !name.is_empty() {
                    own.name = name
                }
                (own.scope, own.span, own.free) = (scope, span, free);
                self.pace(&id, &fresh)?
            }
            Change::Show { id, board } => {
                let own = self.at(&id)?;
                ensure(own.cur < own.versions.len())?;
                let (span, scope, fresh, base, dots) = (
                    own.span,
                    own.scope.clone(),
                    own.fresh.clone(),
                    own.base.clone(),
                    own.versions[own.cur].dots(),
                );
                // A changed copy takes the place of the plugin it came from.
                let tiles = self.places.get(&board).map_or(&[][..], Vec::as_slice);
                let place = tiles
                    .iter()
                    .position(|t| t.plugin == id)
                    .or_else(|| tiles.iter().position(|t| t.plugin == base));
                // The colours stay as they are. Drawn with dots for the first
                // time, it comes in its own like any other in dots.
                let raw = match place.map(|at| &tiles[at]) {
                    Some(old) => old.raw || dots && !self.vivid(&old.plugin),
                    None => dots,
                };
                let most = largest(&board);
                let own = self.at(&id)?;
                own.shown = Some(own.cur);
                let tiles = self.board(&board)?;
                let tile = Tile {
                    plugin: id,
                    span: span.min(most),
                    scope,
                    fresh,
                    raw,
                    ..Tile::default()
                };
                match place {
                    Some(at) => tiles[at] = tile,
                    None => {
                        ensure(tiles.len() < TILES)?;
                        tiles.insert(0, tile)
                    }
                }
            }
            Change::Drop { id } => {
                self.at(&id)?;
                self.own.retain(|o| o.id != id);
                for tiles in self.places.values_mut() {
                    tiles.retain(|t| t.plugin != id)
                }
                if self.open == id {
                    self.open.clear()
                }
            }
            Change::Open { id } => {
                ensure(id.is_empty() || self.own(&id).is_some())?;
                self.open = id
            }
            Change::Ai { account } => {
                ensure(account.is_empty() || named(&account))?;
                self.ai = account
            }
            Change::Alert { id, alert, on } => {
                let own = self.at(&id)?;
                let found = own.bell.list.iter_mut().find(|a| a.id == alert);
                let found = found.ok_or_else(|| tr("That plugin is gone.").to_owned())?;
                // Turned on now, it counts from now.
                if on && !found.on {
                    (found.since, found.told) = (0, now)
                }
                found.on = on
            }
            Change::Allow { id, on } => {
                let own = self.at(&id)?;
                (own.bell.asked, own.bell.allowed) = (true, on)
            }
            Change::Bell { id, phone, mac } => {
                let own = self.at(&id)?;
                (own.bell.phone, own.bell.mac) = (phone, mac)
            }
            Change::Trust { id, on } => self.at(&id)?.trusted = on,
            Change::Phone { id, on } => self.at(&id)?.stay = !on,
            Change::Past { id, on } => self.at(&id)?.brief = !on,
            Change::Fit { id, at, fits } => {
                let own = self.at(&id)?;
                for v in own.versions.iter_mut().filter(|v| v.at == at) {
                    v.fit = if fits { 1 } else { -1 }
                }
            }
        }
        Ok(())
    }

    /// Keeps what a plugin saves for itself. `base` is what the page had been
    /// given: when something else came in since, both are put together.
    pub fn keep(
        &mut self,
        id: &str,
        base: Option<&serde_json::Value>,
        kept: serde_json::Value,
    ) -> Result<Kept, String> {
        let own = self.at(id)?;
        if kept.to_string().len() > KEPT {
            return Err(tr("This app is keeping too much. Remove something first.").into());
        }
        let mine = own.kept.clone().unwrap_or_default();
        let next = match base {
            Some(base) => fitting(merge(base, &kept, &mine), &kept),
            None => kept.clone(),
        };
        if next == mine {
            return Ok(if next == kept {
                Kept::Same
            } else {
                Kept::Joined
            });
        }
        let joined = next != kept;
        own.kept = Some(next).filter(|k| !k.is_null());
        Ok(if joined { Kept::Joined } else { Kept::New })
    }
    /// Puts in what was done on the phone, once for each change. `waiting` is
    /// everything the service still holds for this computer. Says whether an
    /// app keeps something else now.
    pub fn take(&mut self, waiting: &[Stroke]) -> bool {
        let mut changed = false;
        for own in &mut self.own {
            let Some(stroke) = waiting.iter().find(|s| s.app == own.id) else {
                own.took = None;
                continue;
            };
            let last = own.took.as_ref();
            if last.is_some_and(|t| t.rev == stroke.rev) {
                continue;
            }
            // More of the same change: only what came after the part taken.
            let from = last
                .filter(|t| t.base == stroke.base)
                .map_or(&stroke.base, |t| &t.kept);
            let mine = own.kept.clone().unwrap_or_default();
            let next = fitting(merge(from, &stroke.kept, &mine), &stroke.kept);
            changed |= next != mine;
            own.kept = Some(next).filter(|k| !k.is_null());
            own.took = Some(stroke.clone())
        }
        changed
    }
    /// The look of a plugin the person can open on their phone, if it may.
    pub fn away(&self, id: &str) -> Option<(&Own, &Version)> {
        let placed = self.places.get(MINE)?.iter().any(|t| t.plugin == id);
        let own = self.own(id).filter(|o| placed && !o.stay)?;
        let look = own.versions.get(own.shown.unwrap_or(own.cur))?;
        (look.full && !look.html.is_empty() && !look.quotes()).then_some((own, look))
    }

    /// What every plugin has to tell the person now.
    pub fn ring(&mut self, facts: &Facts) -> Vec<Ring> {
        self.own
            .iter_mut()
            .flat_map(|o| o.bell.ring(&o.id, &o.name, o.kept.as_ref(), facts))
            .collect()
    }
    /// The dated alerts still to come, over every plugin.
    pub fn coming(&self, facts: &Facts) -> Vec<Coming> {
        self.own
            .iter()
            .flat_map(|o| o.bell.coming(&o.id, &o.name, o.kept.as_ref(), facts))
            .take(60)
            .collect()
    }
    /// One alert as it would arrive, for a try.
    pub fn sample(&self, id: &str, alert: &str, facts: &Facts) -> Option<Ring> {
        let own = self.own(id)?;
        let at = own.bell.list.iter().position(|a| a.id == alert)?;
        Some(own.bell.word(at, id, &own.name, own.kept.as_ref(), facts))
    }

    /// Remembers work a plugin handed to a session.
    pub fn hand(&mut self, id: &str, errand: Errand) -> Result<(), String> {
        let own = self.at(id)?;
        own.errands.retain(|e| e.id != errand.id);
        own.errands.push(errand);
        let extra = own.errands.len().saturating_sub(ERRANDS);
        own.errands.drain(..extra);
        Ok(())
    }
    /// Notes how handed-over work stands. Returns what to tell when it ended.
    pub fn went(
        &mut self,
        id: &str,
        errand: &str,
        state: &str,
        why: &str,
        facts: &Facts,
    ) -> Vec<Ring> {
        let Ok(own) = self.at(id) else {
            return Vec::new();
        };
        let Some(e) = own.errands.iter_mut().find(|e| e.id == errand) else {
            return Vec::new();
        };
        if e.state == state || !e.open() {
            return Vec::new();
        }
        e.state = state.into();
        e.why = line(why, 240);
        if e.open() {
            return Vec::new();
        }
        e.ended = facts.now;
        if state != "done" {
            return Vec::new();
        }
        own.bell.ended(&own.id, &own.name, own.kept.as_ref(), facts)
    }

    /// Adds what a coding tool made. `fixing` replaces the version on screen
    /// instead of adding one: the app found a fault and sent it back.
    pub fn made(&mut self, id: &str, made: Made, fixing: bool, now: i64) -> Result<(), String> {
        ensure(made.html.len() <= PAGE && self.own(id).is_none_or(|o| !o.shelf))?;
        if let Some(again) = made.again.as_deref().filter(|_| !fixing) {
            self.pace(id, again)?
        }
        let own = self.at(id)?;
        if made.alerts_changed && !fixing {
            own.bell.take(made.alerts.clone(), now)
        }
        let say = line(&made.say, 600);
        if !say.is_empty() && !fixing {
            own.says.push(Say {
                mine: false,
                text: say,
                at: now,
            })
        }
        if !made.drawn || made.html.trim().is_empty() {
            return Ok(());
        }
        // A conversation can turn to something else, and the name follows it.
        let name = line(&made.name, 40);
        if !name.is_empty() && (!fixing || own.name.is_empty()) {
            own.name = name
        }
        let lang: String = made
            .lang
            .trim()
            .chars()
            .take_while(char::is_ascii_alphabetic)
            .take(3)
            .collect();
        // What is pressed and typed in a picture in dots is in its full view.
        let full = made.full || dotted(&made.html);
        let version = Version {
            label: line(&made.label, 24),
            html: made.html,
            free: own.free,
            at: now,
            name: own.name.clone(),
            lang: lang.to_ascii_lowercase(),
            full,
            fit: 0,
        };
        match own.versions.last_mut().filter(|_| fixing) {
            Some(last) => {
                last.html = version.html;
                (last.at, last.fit) = (now, 0);
                // A repair keeps what the person asked for: a full view goes
                // only when the page no longer draws one.
                last.full &= draws_full(&last.html);
                if !version.lang.is_empty() {
                    last.lang = version.lang
                }
            }
            None => own.versions.push(version),
        }
        // The first look stays, so a person can always go back to it, and so
        // does the one the board shows.
        while own.versions.len() > 3
            && (own.versions.len() > VERSIONS
                || own.versions.iter().map(|v| v.html.len()).sum::<usize>() > PAGES)
        {
            let old = if own.shown == Some(1) { 2 } else { 1 };
            own.versions.remove(old);
            own.shown = own.shown.map(|n| if n > old { n - 1 } else { n });
        }
        own.cur = own.versions.len() - 1;
        if !made.chips.is_empty() {
            own.chips = made.chips.iter().take(4).map(|c| line(c, 60)).collect()
        }
        Ok(())
    }

    /// Takes back the newest look, for a better one in its place. Only one that
    /// was drawn at this moment and that no board shows.
    pub fn retract(&mut self, id: &str, drawn: i64) -> bool {
        let Ok(own) = self.at(id) else { return false };
        let last = own.versions.len().wrapping_sub(1);
        let mine = own.versions.last().is_some_and(|v| v.at == drawn);
        if own.shelf || !mine || own.shown == Some(last) {
            return false;
        }
        own.versions.pop();
        own.cur = own.versions.len().saturating_sub(1);
        true
    }

    /// Keeps a line from the app in the conversation, such as why making it
    /// did not work.
    pub fn tell(&mut self, id: &str, text: &str, now: i64) -> Result<(), String> {
        self.at(id)?.says.push(Say {
            mine: false,
            text: line(text, 600),
            at: now,
        });
        Ok(())
    }
}

// ---- what the screens get ------------------------------------------------

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TileView {
    pub plugin: String,
    pub span: u8,
    pub raw: bool,
    pub scope: String,
    pub fresh: String,
    pub read: i64,
    pub data: Option<serde_json::Value>,
    pub away: Option<serde_json::Value>,
    pub due: bool,
}
/// A version without its page. Pages are drawn by the closed frame, which
/// asks for them by number.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionView {
    pub label: String,
    pub free: bool,
    pub at: i64,
    /// The app draws this one itself.
    pub plain: bool,
    pub name: String,
    pub lang: String,
    /// Shows what the person typed, so its picture stays on this computer.
    pub quotes: bool,
    /// Shows days from before this week.
    pub past: bool,
    /// Shows facts that are read only for the pages that ask for them.
    pub asks: bool,
    /// Drawn with dots, so a terminal can show it as well.
    pub dots: bool,
    pub full: bool,
    pub fit: i8,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OwnView {
    pub id: String,
    pub name: String,
    pub base: String,
    pub shelf: bool,
    pub scope: String,
    pub fresh: String,
    pub span: u8,
    pub free: bool,
    pub says: Vec<Say>,
    pub versions: Vec<VersionView>,
    pub cur: usize,
    pub shown: Option<usize>,
    pub chips: Vec<String>,
    pub made: i64,
    pub kept: Option<serde_json::Value>,
    pub alerts: Vec<AlertView>,
    /// The person was asked about alerts, and what they said.
    pub asked: bool,
    pub allowed: bool,
    pub phone: bool,
    pub mac: bool,
    pub trusted: bool,
    pub errands: Vec<Errand>,
    pub stay: bool,
    pub brief: bool,
    /// The last change from the phone that is in here and that the service
    /// has not been told about, 0 for none.
    pub took: i64,
}
/// An alert as the screens list it, with the words as they would arrive now.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AlertView {
    pub id: String,
    pub title: String,
    pub how: String,
    pub kind: crate::alerts::Kind,
    /// When it rings next, or 0 when nothing but a value decides.
    pub next: i64,
    pub days: Vec<u8>,
    pub time: String,
    pub text: String,
    pub on: bool,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    pub places: BTreeMap<String, Vec<TileView>>,
    pub own: Vec<OwnView>,
    pub open: String,
    pub ai: String,
}
impl Board {
    pub fn view(&self, facts: &Facts) -> View {
        View {
            places: self
                .places
                .iter()
                .map(|(name, tiles)| {
                    let tiles = tiles
                        .iter()
                        .map(|t| TileView {
                            plugin: t.plugin.clone(),
                            span: t.span,
                            raw: t.raw,
                            scope: t.scope.clone(),
                            fresh: t.fresh.clone(),
                            read: t.read,
                            data: t.data.clone(),
                            away: t.away.clone(),
                            due: self.due(t, facts.now, facts.offset),
                        })
                        .collect();
                    (name.clone(), tiles)
                })
                .collect(),
            own: self
                .own
                .iter()
                .map(|o| OwnView {
                    id: o.id.clone(),
                    name: o.name.clone(),
                    base: o.base.clone(),
                    shelf: o.shelf,
                    scope: o.scope.clone(),
                    fresh: o.fresh.clone(),
                    span: o.span,
                    free: o.free,
                    says: o.says.clone(),
                    versions: o
                        .versions
                        .iter()
                        .map(|v| VersionView {
                            label: v.label.clone(),
                            free: v.free,
                            at: v.at,
                            plain: v.html.is_empty(),
                            name: v.name.clone(),
                            lang: v.lang.clone(),
                            quotes: v.quotes(),
                            past: v.past(),
                            asks: v.wants().any(),
                            dots: v.dots(),
                            full: v.full,
                            fit: v.fit,
                        })
                        .collect(),
                    cur: o.cur,
                    shown: o.shown,
                    chips: o.chips.clone(),
                    made: o.made,
                    kept: o.kept.clone(),
                    alerts: o
                        .bell
                        .list
                        .iter()
                        .map(|a| AlertView {
                            id: a.id.clone(),
                            title: a.title.clone(),
                            how: a.how.clone(),
                            kind: a.kind,
                            next: a.next(o.kept.as_ref(), facts).unwrap_or(0),
                            days: a.days.clone(),
                            time: a.time.clone(),
                            text: crate::alerts::preview(&a.text, o.kept.as_ref(), facts),
                            on: a.on,
                        })
                        .collect(),
                    asked: o.bell.asked,
                    allowed: o.bell.allowed,
                    phone: o.bell.phone,
                    mac: o.bell.mac,
                    trusted: o.trusted,
                    errands: o.errands.clone(),
                    stay: o.stay,
                    brief: o.brief,
                    took: o.took.as_ref().map_or(0, |t| t.rev),
                })
                .collect(),
            open: self.open.clone(),
            ai: self.ai.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_team_layout_replaces_the_places_and_keeps_the_readings() {
        let mut b = Board::default();
        let spot = |plugin: &str, span| Spot {
            plugin: plugin.into(),
            span,
            fresh: "open".into(),
        };
        b.lay("t-1", &[spot("tnow", 1), spot("own-1", 2), spot("../x", 1)]);
        assert_eq!(b.places["t-1"].len(), 2);
        b.places.get_mut("t-1").unwrap()[1].scope = "7".into();
        b.places.get_mut("t-1").unwrap()[1].read = 9;
        b.lay("t-1", &[spot("own-1", 1)]);
        let tile = &b.places["t-1"][0];
        assert_eq!((tile.span, tile.scope.as_str(), tile.read), (1, "7", 9));
        b.lay("t-2", &[]);
        b.keep_teams(&["t-2".into()]);
        assert_eq!(b.places.keys().collect::<Vec<_>>(), ["me", "t-2"]);
    }
    fn new(id: &str, base: &str) -> Change {
        Change::New {
            id: id.into(),
            base: base.into(),
            name: "Mine".into(),
            html: String::new(),
            free: false,
            scope: "all".into(),
            fresh: "open".into(),
            span: 1,
            say: "Hello".into(),
            chips: vec![],
        }
    }
    fn made(html: &str) -> Made {
        Made {
            say: "Done".into(),
            name: "Fail map".into(),
            label: "First".into(),
            html: html.into(),
            chips: vec!["Bigger".into()],
            drawn: true,
            lang: "en".into(),
            ..Made::default()
        }
    }

    #[test]
    fn a_page_is_read_for_what_it_asks() {
        let page = |html: &str| Version {
            html: html.into(),
            ..Version::default()
        };
        let wants = |html: &str| {
            let w = page(html).wants();
            let all = [w.money, w.tokens, w.lines, w.deploys, w.stars];
            let names = ["money", "tokens", "lines", "deploys", "stars"];
            let on = names.into_iter().zip(all).filter(|x| x.1);
            on.map(|x| x.0).collect::<Vec<_>>().join(" ")
        };
        // Pages of dots are handed the app's facts and nothing else.
        let dots = |body: &str| {
            wants(&format!(
                "<script data-dots>dots(({{t}}) => ({{ {body} }}))</script>"
            ))
        };
        assert_eq!(dots("say: (f) => [usd(f.money.today)]"), "money");
        assert_eq!(
            dots("say: (f) => { const m = f.money ?? {}; return m.x }"),
            "money"
        );
        assert_eq!(
            dots("rows: ({ now, stars }) => stars.rows.map(x => x)"),
            "stars"
        );
        assert_eq!(
            dots("rows(f) { const { lines, deploys = {} } = f; }"),
            "lines deploys"
        );
        assert_eq!(dots("rows: (f) => f.now.map((x) => x.tokens)"), "tokens");
        assert_eq!(
            dots("draw(p, f) { p.text('money', f.limits, stars, lines) }"),
            ""
        );
        // Any other page has names of its own.
        assert_eq!(
            wants("<script>const b = data.money?.state === 'ok'</script>"),
            "money"
        );
        assert_eq!(
            wants("<script>const m = data.money; show(m.todayText)</script>"),
            "money"
        );
        assert_eq!(
            wants("<script>const { lines } = data; show(lines.addedText)</script>"),
            "lines"
        );
        assert_eq!(
            wants("<script>for (const r of data.deploys.rows) go(r)</script>"),
            "deploys"
        );
        assert_eq!(
            wants("<script>const s = data['stars']; show(s.rows[0].repo)</script>"),
            "stars"
        );
        assert_eq!(
            wants("<script>const won = kept.money || 'usd'; h('b', T.money)</script>"),
            ""
        );
        assert_eq!(
            wants("<style>.stars{top:0}.card .lines b{top:0}</style><b>money</b>"),
            ""
        );
        assert_eq!(
            wants("<script>film.stars = 5; text.lines.push(1)</script>"),
            ""
        );
        // Days in a row reach back before this week.
        assert!(page("<script data-dots>f.streak.days</script>").past());
        assert!(page("<script>data.streak.days</script>").past());
        assert!(page("<script>data.pastDays</script>").past());
        assert!(!page("<script>const run = streak(list); data.year.streak</script>").past());
    }

    #[test]
    fn only_pages_on_a_board_or_watched_are_asked() {
        let mut b = Board::default();
        b.places.clear();
        let mut add = |id: &str, html: &str| {
            b.change(new(id, ""), 10).unwrap();
            b.made(id, made(html), false, 11).unwrap();
        };
        add("mine-1", "<p>data.money.state</p>");
        add("mine-2", "<p>data.stars.rows</p>");
        assert_eq!(b.wants(&[]), Wants::default());
        assert!(b.wants(&["mine-2".into(), "gone".into()]).stars);
        b.lay(
            "t-1",
            &[Spot {
                plugin: "mine-1".into(),
                span: 1,
                fresh: "open".into(),
            }],
        );
        assert!(b.wants(&[]).money && !b.wants(&[]).stars);
        let both = b.wants(&["mine-2".into()]);
        assert!(both.money && both.stars);
        // The look on the board counts, not a newer one still being talked
        // about, until that one is put there.
        b.change(
            Change::Show {
                id: "mine-1".into(),
                board: "t-1".into(),
            },
            12,
        )
        .unwrap();
        b.made("mine-1", made("<p>nothing</p>"), false, 13).unwrap();
        assert!(b.wants(&[]).money);
        b.change(
            Change::Show {
                id: "mine-1".into(),
                board: "t-1".into(),
            },
            14,
        )
        .unwrap();
        assert_eq!(b.wants(&[]), Wants::default());
    }

    #[test]
    fn a_look_is_taken_back_only_while_nobody_uses_it() {
        let mut b = Board::default();
        b.change(new("mine-1", ""), 10).unwrap();
        b.made("mine-1", made("<p>1</p>"), false, 11).unwrap();
        assert!(!b.retract("mine-1", 12), "somebody drew over it");
        assert!(b.retract("mine-1", 11));
        assert!(b.own("mine-1").unwrap().versions.is_empty());
        assert!(!b.retract("mine-1", 11), "nothing is left");
        b.made("mine-1", made("<p>2</p>"), false, 13).unwrap();
        let show = Change::Show {
            id: "mine-1".into(),
            board: MINE.into(),
        };
        b.change(show, 14).unwrap();
        assert!(!b.retract("mine-1", 13), "it is on the board");
        assert_eq!(b.own("mine-1").unwrap().versions.len(), 1);
    }

    #[test]
    fn the_board_keeps_its_version_until_a_new_one_is_sent_there() {
        let mut b = Board::default();
        b.change(new("mine-1", ""), 10).unwrap();
        b.made("mine-1", made("<p>1</p>"), false, 11).unwrap();
        b.change(
            Change::Show {
                id: "mine-1".into(),
                board: MINE.into(),
            },
            12,
        )
        .unwrap();
        b.made("mine-1", made("<p>2</p>"), false, 13).unwrap();
        assert_eq!(b.page("mine-1", None), Some("<p>1</p>"));
        assert_eq!(b.page("mine-1", Some(1)), Some("<p>2</p>"));
        b.change(
            Change::Show {
                id: "mine-1".into(),
                board: MINE.into(),
            },
            14,
        )
        .unwrap();
        assert_eq!(b.page("mine-1", None), Some("<p>2</p>"));
        assert_eq!(b.places[MINE].len(), 8);
        assert_eq!(b.own[0].name, "Fail map");
    }

    #[test]
    fn the_name_follows_what_the_conversation_turned_to() {
        let mut b = Board::default();
        b.change(new("mine-1", ""), 10).unwrap();
        b.made("mine-1", made("<p>1</p>"), false, 11).unwrap();
        let other = Made {
            name: "자주 한 부탁".into(),
            lang: "KO-kr".into(),
            ..made("<script>p.asks</script>")
        };
        b.made("mine-1", other.clone(), false, 12).unwrap();
        let v = &b.view(&Facts::default()).own[0];
        assert_eq!(v.name, "자주 한 부탁");
        assert_eq!(
            (v.versions[0].lang.as_str(), v.versions[0].quotes),
            ("en", false)
        );
        assert_eq!(
            (v.versions[1].lang.as_str(), v.versions[1].quotes),
            ("ko", true)
        );
        // A repair changes the page and nothing the person can see change.
        b.own[0].versions[1].full = true;
        let repair = Made {
            name: "Repaired".into(),
            lang: String::new(),
            ..made("<style>.full p{}</style>")
        };
        b.made("mine-1", repair, true, 13).unwrap();
        assert_eq!(b.own("mine-1").unwrap().name, "자주 한 부탁");
        assert_eq!(b.own("mine-1").unwrap().versions[1].lang, "ko");
        assert!(b.own("mine-1").unwrap().versions[1].full);
        b.made("mine-1", made("<p>4</p>"), true, 13).unwrap();
        assert!(!b.own("mine-1").unwrap().versions[1].full);
        b.change(
            Change::Pick {
                id: "mine-1".into(),
                version: 0,
            },
            14,
        )
        .unwrap();
        assert_eq!(b.own("mine-1").unwrap().name, "Fail map");
    }

    #[test]
    fn a_changed_copy_takes_the_place_of_what_it_came_from() {
        let mut b = Board::default();
        b.change(new("hours-my", "hours"), 10).unwrap();
        assert!(b.page("hours-my", Some(0)).is_none());
        b.made("hours-my", made("<p>x</p>"), false, 11).unwrap();
        b.change(
            Change::Show {
                id: "hours-my".into(),
                board: MINE.into(),
            },
            12,
        )
        .unwrap();
        assert_eq!(b.places[MINE][2].plugin, "hours-my");
        assert_eq!(b.places[MINE].len(), 7);
        // A repair replaces the version it repairs.
        b.made("hours-my", made("<p>y</p>"), true, 13).unwrap();
        assert_eq!(b.own[0].versions.len(), 2);
        assert_eq!(b.page("hours-my", None), Some("<p>y</p>"));
    }

    #[test]
    fn arranges_a_board_all_at_once() {
        let mut b = Board::default();
        b.change(new("mine-1", ""), 1).unwrap();
        b.made("mine-1", made("<p>1</p>"), false, 2).unwrap();
        let before: Vec<String> = b.places[MINE].iter().map(|t| t.plugin.clone()).collect();
        let arrange = |tiles: &[(&str, u8)], off: &[&str]| Change::Arrange {
            board: MINE.into(),
            tiles: tiles.iter().map(|(id, n)| (id.to_string(), *n)).collect(),
            off: off.iter().map(|x| x.to_string()).collect(),
        };
        let kept = serde_json::json!({"a": 1});
        let (data, away) = (kept.clone(), None);
        let (board, plugin) = (MINE.into(), "chat".into());
        b.change(
            Change::Read {
                board,
                plugin,
                data,
                away,
            },
            3,
        )
        .unwrap();
        // One named twice counts once, and one nobody knows is passed over.
        let first = &before[0];
        b.change(
            arrange(
                &[("chat", 1), ("mine-1", 2), ("chat", 2), ("nobody", 1)],
                &[first],
            ),
            4,
        )
        .unwrap();
        let now: Vec<&str> = b.places[MINE].iter().map(|t| t.plugin.as_str()).collect();
        assert_eq!(now[..2], ["chat", "mine-1"]);
        assert_eq!(now.len(), before.len());
        assert!(!now.contains(&first.as_str()));
        // What a tile read stays with it when it moves or gets wider.
        assert_eq!(b.places[MINE][0].data, Some(kept));
        assert_eq!((b.places[MINE][0].span, b.places[MINE][1].span), (1, 2));
        // The look put on a board stays the one there, and its width is the
        // one its next look comes with.
        b.made("mine-1", made("<p>2</p>"), false, 5).unwrap();
        b.change(arrange(&[("mine-1", 2)], &[]), 6).unwrap();
        assert_eq!(b.page("mine-1", None), Some("<p>1</p>"));
        assert_eq!(b.own[0].span, 2);
        // Off every board, it comes back with its latest look.
        b.change(arrange(&[], &["mine-1"]), 7).unwrap();
        assert!(b.places[MINE].iter().all(|t| t.plugin != "mine-1"));
        b.change(arrange(&[("mine-1", 1)], &[]), 8).unwrap();
        assert_eq!(b.page("mine-1", None), Some("<p>2</p>"));
        b.change(arrange(&[("chat", 3)], &[]), 9).unwrap();
        assert_eq!(b.places[MINE][0].span, 3);
        assert!(b.change(arrange(&[("chat", 4)], &[]), 9).is_err());
        assert!(b.change(arrange(&[("../x", 1)], &[]), 9).is_err());
    }

    #[test]
    fn a_picture_in_dots_comes_in_its_own_colours() {
        const PAGE: &str = "<canvas></canvas><script data-dots>dots(() => ({}))</script>";
        let quotes = |html: &str| {
            Version {
                html: html.into(),
                ..Version::default()
            }
            .quotes()
        };
        assert!(quotes("p.asks[0]") && quotes("{asks}") && !quotes("3 tasks left"));
        let mut b = Board::default();
        let put = |plugin: &str, page: &str, raw| Change::Put {
            board: MINE.into(),
            plugin: plugin.into(),
            span: 1,
            scope: "all".into(),
            fresh: "open".into(),
            page: Some(page.to_owned()).filter(|p| !p.is_empty()),
            raw,
        };
        let show = |id: &str| Change::Show {
            id: id.into(),
            board: MINE.into(),
        };
        let own = |b: &Board, id: &str| {
            let tile = b.places[MINE].iter().find(|t| t.plugin == id);
            tile.map(|t| t.raw).unwrap()
        };
        b.change(put("city", PAGE, None), 1).unwrap();
        b.change(put("pet", "<p>1</p>", None), 1).unwrap();
        b.change(put("hours", "", None), 1).unwrap();
        assert_eq!(
            ["city", "pet", "hours"].map(|id| own(&b, id)),
            [true, false, false]
        );
        // What the person chose stays, also for the copy that takes its place.
        b.change(put("city", PAGE, Some(false)), 2).unwrap();
        b.change(put("city", PAGE, None), 3).unwrap();
        assert!(!own(&b, "city"));
        b.change(new("mine-1", "city"), 4).unwrap();
        // It draws a full view, also when the tool did not say so.
        b.made(
            "mine-1",
            Made {
                full: false,
                ..made(PAGE)
            },
            false,
            5,
        )
        .unwrap();
        assert!(b.own("mine-1").unwrap().versions.last().unwrap().full);
        b.change(show("mine-1"), 6).unwrap();
        assert!(!own(&b, "mine-1"));
        // Off the board and on it again it is as new, whichever way it comes.
        let arrange = |tiles: &[(&str, u8)], off: &[&str]| Change::Arrange {
            board: MINE.into(),
            tiles: tiles.iter().map(|(id, n)| ((*id).into(), *n)).collect(),
            off: off.iter().map(|id| (*id).into()).collect(),
        };
        b.change(arrange(&[], &["mine-1"]), 7).unwrap();
        b.change(arrange(&[("mine-1", 1)], &[]), 8).unwrap();
        assert!(own(&b, "mine-1"));
        b.change(arrange(&[], &["mine-1"]), 9).unwrap();
        b.change(show("mine-1"), 10).unwrap();
        assert!(own(&b, "mine-1"));
        // One that was drawn otherwise so far has its own once it is in dots.
        b.change(new("mine-2", "hours"), 11).unwrap();
        b.made("mine-2", made("<p>2</p>"), false, 12).unwrap();
        b.change(show("mine-2"), 13).unwrap();
        assert!(!own(&b, "mine-2"));
        b.made("mine-2", made(PAGE), false, 14).unwrap();
        b.change(show("mine-2"), 15).unwrap();
        assert!(own(&b, "mine-2"));
        // A team's board as a colleague laid it out.
        let spot = |id: &str| Spot {
            plugin: id.into(),
            span: 1,
            fresh: "open".into(),
        };
        b.lay("t-1", &[spot("rocket"), spot("hours")]);
        let raws: Vec<bool> = b.places["t-1"].iter().map(|t| t.raw).collect();
        assert_eq!(raws, [true, false]);
    }

    #[test]
    fn a_team_board_has_two_sizes_and_mine_three() {
        let mut b = Board::default();
        let put = |board: &str, span, raw| Change::Put {
            board: board.into(),
            plugin: "hours".into(),
            span,
            scope: "all".into(),
            fresh: "open".into(),
            page: None,
            raw,
        };
        assert!(b.change(put("t-1", 3, None), 1).is_err());
        assert!(b.change(put(MINE, 4, None), 1).is_err());
        b.change(put(MINE, 3, Some(true)), 1).unwrap();
        // What is not said stays as it is.
        b.change(put(MINE, 2, None), 2).unwrap();
        let tile = |b: &Board, name: &str| {
            b.places[name]
                .iter()
                .find(|t| t.plugin == "hours")
                .cloned()
                .unwrap()
        };
        assert_eq!((tile(&b, MINE).span, tile(&b, MINE).raw), (2, true));
        b.change(put(MINE, 2, Some(false)), 3).unwrap();
        assert!(!tile(&b, MINE).raw);
        // A copy made here takes the place, the size and the colours over, and
        // comes to a team's board no larger than a team's board has.
        b.change(put(MINE, 2, Some(true)), 4).unwrap();
        b.change(new("mine-1", "hours"), 5).unwrap();
        b.made("mine-1", made("<p>1</p>"), false, 6).unwrap();
        b.at("mine-1").unwrap().span = 3;
        let show = |board: &str| Change::Show {
            id: "mine-1".into(),
            board: board.into(),
        };
        b.change(show(MINE), 7).unwrap();
        b.change(show("t-1"), 8).unwrap();
        let mine = b.places[MINE]
            .iter()
            .find(|t| t.plugin == "mine-1")
            .unwrap();
        assert_eq!((mine.span, mine.raw), (3, true));
        assert_eq!(b.places["t-1"][0].span, 2);
    }

    #[test]
    fn a_board_from_before_gets_its_large_boxes_once() {
        let tile = |plugin: &str, span| Tile {
            plugin: plugin.into(),
            span,
            ..Tile::default()
        };
        let sizes = |b: &Board| b.places[MINE].iter().map(|t| t.span).collect::<Vec<_>>();
        let of = |ids: &[&str]| Board {
            places: BTreeMap::from([(MINE.to_owned(), ids.iter().map(|x| tile(x, 1)).collect())]),
            ..Board::default()
        };
        let mut few = of(&["wait", "hours", "post"]);
        few.box_sizes();
        assert_eq!(sizes(&few), [1, 1, 1]);
        let mut some = of(&["wait", "hours", "post", "chat"]);
        some.box_sizes();
        assert_eq!(sizes(&some), [3, 1, 1, 1]);
        let mut many = of(&[
            "wait", "pet", "post", "chat", "limit", "tell", "king", "run", "cal",
        ]);
        many.own
            .push(Own::of_market("king", String::new(), "all", 1));
        many.box_sizes();
        assert_eq!(sizes(&many), [3, 1, 1, 1, 1, 1, 3, 1, 1]);
        assert_eq!(many.own[0].span, 3);
        // One the person made small again stays small.
        many.places.get_mut(MINE).unwrap()[0].span = 1;
        many.box_sizes();
        assert_eq!(sizes(&many)[0], 1);
    }

    #[test]
    fn changes_and_removes_tiles() {
        let mut b = Board::default();
        b.change(
            Change::Arrange {
                board: MINE.into(),
                tiles: vec![("chat".into(), 1)],
                off: Vec::new(),
            },
            1,
        )
        .unwrap();
        assert_eq!(b.places[MINE][0].plugin, "chat");
        let put = |scope: &str| Change::Put {
            board: MINE.into(),
            plugin: "chat".into(),
            span: 2,
            scope: scope.into(),
            fresh: "week".into(),
            page: None,
            raw: None,
        };
        b.change(
            Change::Read {
                board: MINE.into(),
                plugin: "chat".into(),
                data: serde_json::json!({"a": 1}),
                away: None,
            },
            2,
        )
        .unwrap();
        b.change(put("all"), 3).unwrap();
        assert!(b.places[MINE][0].data.is_some());
        // A reading of one project never stands in for another.
        b.change(put("4"), 3).unwrap();
        assert!(b.places[MINE][0].data.is_none());
        assert!(b.change(put("../x"), 3).is_err());
        b.forget(4);
        assert_eq!(b.places[MINE][0].scope, "all");
        b.change(
            Change::Off {
                board: MINE.into(),
                plugin: "chat".into(),
            },
            4,
        )
        .unwrap();
        assert_eq!(b.places[MINE].len(), 6);
    }

    #[test]
    fn a_page_of_the_market_keeps_things_under_its_own_id() {
        const PAGE: &str = "<script>if('full')pastDays</script>";
        let mut b = Board::default();
        let put = |page: Option<&str>, fresh: &str| Change::Put {
            board: MINE.into(),
            plugin: "pet".into(),
            span: 1,
            scope: "all".into(),
            fresh: fresh.into(),
            page: page.map(Into::into),
            raw: None,
        };
        b.change(put(Some(PAGE), "open"), 5).unwrap();
        let pet = b.own("pet").unwrap();
        assert!(pet.shelf && pet.versions[0].full && pet.fresh == "open");
        assert!(b.looks_back() && b.away("pet").is_some());
        b.keep("pet", None, serde_json::json!({"name": "Bean"}))
            .unwrap();
        // Changed on the board, it is the same record.
        b.change(put(Some("<p>other</p>"), "night"), 6).unwrap();
        assert_eq!((b.own.len(), b.own[0].fresh.as_str()), (1, "night"));
        assert_eq!(b.own[0].versions[0].html, PAGE);
        // Off the board it keeps what the person typed, but no more days.
        let off = |b: &mut Board| {
            b.change(
                Change::Off {
                    board: MINE.into(),
                    plugin: "pet".into(),
                },
                7,
            )
        };
        off(&mut b).unwrap();
        assert!(!b.looks_back() && b.away("pet").is_none());
        b.change(put(Some(PAGE), "open"), 8).unwrap();
        assert_eq!(b.own[0].kept.as_ref().unwrap()["name"], "Bean");
        // Nobody talks about the market's own page, only about a copy of it,
        // and the copy starts with what was typed.
        let say = |id: &str| Change::Say {
            id: id.into(),
            text: "Bigger".into(),
        };
        assert!(b.change(say("pet"), 9).is_err());
        assert!(b.made("pet", made(PAGE), false, 9).is_err());
        b.change(new("pet-1", "pet"), 9).unwrap();
        b.change(say("pet-1"), 9).unwrap();
        assert_eq!(b.own("pet-1").unwrap().kept, b.own("pet").unwrap().kept);
        assert!(!b.own("pet-1").unwrap().shelf);
        // A newer version of the app brings a newer page.
        let newer = |id: &str| (id == "pet").then(|| "<p>new</p>".to_owned());
        assert!(b.stock(newer, 20) && !b.stock(newer, 30));
        let pet = b.own("pet").unwrap();
        assert_eq!((pet.versions[0].at, pet.versions[0].full), (20, false));
        assert_eq!(pet.kept.as_ref().unwrap()["name"], "Bean");
        // Another one of the person's own is left as it is.
        assert!(b.own("pet-1").unwrap().versions[0].html.is_empty());
    }

    #[test]
    fn a_plugin_has_one_rhythm_wherever_it_is_shown() {
        /// 2026-12-18 14:00 in Seoul.
        const NOW: i64 = 1_797_570_000;
        let mut b = Board::default();
        b.change(new("mine-1", ""), 1).unwrap();
        // What the person asked for comes with the drawing.
        let asked = |again: &str| Made {
            again: Some(again.into()),
            full: true,
            ..made("<p>1</p>")
        };
        b.made("mine-1", asked("night@0800"), false, 2).unwrap();
        for board in [MINE, "t-1"] {
            let (id, board) = ("mine-1".into(), board.into());
            b.change(Change::Show { id, board }, 3).unwrap()
        }
        let fresh = |b: &Board| -> Vec<String> {
            let tiles = b.places.values().flatten();
            let mine = tiles.filter(|t| t.plugin == "mine-1");
            mine.map(|t| t.fresh.clone()).collect()
        };
        assert_eq!(fresh(&b), ["night@0800", "night@0800"]);
        // A repair says nothing about it, and neither does a wrong word.
        b.made("mine-1", asked("now"), true, 4).unwrap();
        assert!(b.pace("mine-1", "night@9900").is_err());
        assert_eq!(b.own("mine-1").unwrap().fresh, "night@0800");
        // The team's service knows only "night", so the hour stays here.
        let spot = Spot {
            plugin: "mine-1".into(),
            span: 1,
            fresh: "night".into(),
        };
        b.lay("t-1", &[spot]);
        assert_eq!(fresh(&b)[1], "night@0800");

        // Read at eight, it is due again at eight the next day.
        let read = |data: serde_json::Value| Change::Read {
            board: MINE.into(),
            plugin: "mine-1".into(),
            data,
            away: Some(serde_json::json!({"for": "1"})),
        };
        let due = |b: &Board, now| b.due(&b.places[MINE][0], now, 540);
        assert!(due(&b, NOW));
        let whole = serde_json::json!({"today": "2026-12-18"});
        b.change(read(whole.clone()), NOW).unwrap();
        assert!(!due(&b, NOW) && !due(&b, NOW + 18 * 3_600 - 1));
        assert!(due(&b, NOW + 18 * 3_600));
        // One from before the full view shared it is read again.
        b.change(read(serde_json::json!({"totalMinutes": 1})), NOW)
            .unwrap();
        assert!(due(&b, NOW));
        b.change(read(whole), NOW).unwrap();
        b.pace("mine-1", "open").unwrap();
        assert!(!due(&b, NOW + 90 * 86_400));
        b.clear_readings();
        assert!(b.places[MINE][0].away.is_none());
    }

    #[test]
    fn refuses_names_and_pages_it_should_not_keep() {
        let mut b = Board::default();
        assert!(b.change(new("../up", ""), 1).is_err());
        b.change(new("mine-1", ""), 1).unwrap();
        assert!(b.change(new("mine-1", ""), 1).is_err());
        assert!(b
            .made("mine-1", made(&"x".repeat(PAGE + 1)), false, 2)
            .is_err());
        assert!(b.made("gone", made("x"), false, 2).is_err());
    }
    #[test]
    fn a_plugin_keeps_its_own_things_and_no_more_than_fits() {
        let mut b = Board::default();
        b.change(new("mine-1", ""), 1).unwrap();
        let kept = serde_json::json!({"tasks": ["a", "b"]});
        assert_eq!(b.keep("mine-1", None, kept.clone()), Ok(Kept::New));
        assert_eq!(b.keep("mine-1", None, kept.clone()), Ok(Kept::Same));
        assert!(b
            .keep("mine-1", None, serde_json::json!({"x": "y".repeat(KEPT)}))
            .is_err());
        assert!(b.keep("gone", None, kept.clone()).is_err());
        // Drawing it again leaves what it keeps alone.
        b.made("mine-1", made("<p>1</p>"), false, 2).unwrap();
        assert_eq!(b.view(&Facts::default()).own[0].kept, Some(kept));
        let text = serde_json::to_string(&b).unwrap();
        assert_eq!(serde_json::from_str::<Board>(&text).unwrap(), b);
    }

    #[test]
    fn what_is_done_on_the_phone_and_here_is_put_together_once() {
        use serde_json::json;
        let mut b = Board::default();
        b.change(new("mine-1", ""), 1).unwrap();
        let start = json!({"done": ["a"], "note": ""});
        b.keep("mine-1", None, start.clone()).unwrap();
        let kept = |b: &Board| b.own("mine-1").unwrap().kept.clone().unwrap();
        let stroke = |rev, base: &serde_json::Value, kept| Stroke {
            app: "mine-1".into(),
            rev,
            base: base.clone(),
            kept,
        };
        // Ticked on the phone while a note was typed here.
        b.keep("mine-1", Some(&start), json!({"done": ["a"], "note": "hi"}))
            .unwrap();
        let first = stroke(4, &start, json!({"done": ["a", "b", "c"], "note": ""}));
        assert!(b.take(std::slice::from_ref(&first)));
        assert_eq!(kept(&b), json!({"done": ["a", "b", "c"], "note": "hi"}));
        // Seen again before the service let go of it: nothing twice.
        b.keep("mine-1", None, json!({"done": ["a"], "note": "hi"}))
            .unwrap();
        assert!(!b.take(std::slice::from_ref(&first)));
        assert_eq!(kept(&b), json!({"done": ["a"], "note": "hi"}));
        // The phone went on with the same change and took one tick back.
        b.keep(
            "mine-1",
            None,
            json!({"done": ["a", "b", "c"], "note": "hi"}),
        )
        .unwrap();
        assert!(b.take(&[stroke(6, &start, json!({"done": ["a", "b"], "note": ""}))]));
        assert_eq!(kept(&b), json!({"done": ["a", "b"], "note": "hi"}));
        // Nothing waits any more, and the next change starts from what both had.
        assert!(!b.take(&[]));
        assert_eq!(b.own("mine-1").unwrap().took, None);
        let now = kept(&b);
        assert!(b.take(&[stroke(
            9,
            &now,
            json!({"done": ["a", "b"], "note": "hi there"})
        )]));
        assert_eq!(kept(&b)["note"], "hi there");
        // A page here that had not been told yet does not undo it.
        let old = json!({"done": ["a", "b"], "note": "hi"});
        let page = json!({"done": ["b"], "note": "hi"});
        assert_eq!(b.keep("mine-1", Some(&old), page), Ok(Kept::Joined));
        assert_eq!(kept(&b), json!({"done": ["b"], "note": "hi there"}));
    }
    #[test]
    fn only_a_big_screen_on_my_board_opens_on_the_phone() {
        let mut b = Board::default();
        b.change(new("mine-1", ""), 1).unwrap();
        let page = |html: &str| Made {
            full: true,
            ..made(html)
        };
        let show = || Change::Show {
            id: "mine-1".into(),
            board: MINE.into(),
        };
        b.made("mine-1", page("<p class=\"full\">1</p>"), false, 2)
            .unwrap();
        assert!(b.away("mine-1").is_none(), "not on the board yet");
        b.change(show(), 3).unwrap();
        assert!(b.away("mine-1").is_some());
        let phone = |on| Change::Phone {
            id: "mine-1".into(),
            on,
        };
        b.change(phone(false), 4).unwrap();
        assert!(b.away("mine-1").is_none());
        b.change(phone(true), 5).unwrap();
        let fit = |at, fits| Change::Fit {
            id: "mine-1".into(),
            at,
            fits,
        };
        b.change(fit(2, false), 5).unwrap();
        b.change(fit(99, true), 5).unwrap();
        assert_eq!(b.away("mine-1").unwrap().1.fit, -1);
        // What the person typed to a tool stays here, picture or page.
        b.made("mine-1", page("<p class=\"full\">asks</p>"), false, 6)
            .unwrap();
        b.change(show(), 7).unwrap();
        assert!(b.away("mine-1").is_none());
    }

    #[test]
    fn alerts_come_with_a_drawing_and_wait_for_a_yes() {
        let mut b = Board::default();
        b.change(new("mine-1", ""), 1).unwrap();
        let alert = Alert {
            id: "full".into(),
            title: "Too many".into(),
            kind: crate::alerts::Kind::When,
            key: "count".into(),
            value: 2.0,
            text: "{count} now".into(),
            asked: true,
            ..Alert::default()
        };
        let with = Made {
            alerts_changed: true,
            alerts: vec![alert],
            ..made("<p>1</p>")
        };
        b.made("mine-1", with, false, 2).unwrap();
        b.keep("mine-1", None, serde_json::json!({"count": 5}))
            .unwrap();
        let noon = Facts {
            now: 1_798_254_000,
            offset: 540,
            ..Facts::default()
        };
        assert!(b.ring(&noon).is_empty());
        let allow = Change::Allow {
            id: "mine-1".into(),
            on: true,
        };
        b.change(allow, 3).unwrap();
        assert_eq!(b.ring(&noon)[0].text, "5 now");
        // A later change that says nothing about alerts keeps them.
        b.made("mine-1", made("<p>2</p>"), false, 4).unwrap();
        assert_eq!(b.view(&noon).own[0].alerts.len(), 1);
        assert_eq!(b.sample("mine-1", "full", &noon).unwrap().text, "5 now");
        assert!(b.sample("mine-1", "other", &noon).is_none());
    }

    #[test]
    fn handed_over_work_is_followed_to_its_end_once() {
        let mut b = Board::default();
        b.change(new("mine-1", ""), 1).unwrap();
        let errand = Errand {
            id: "t1".into(),
            text: "Fix it".into(),
            state: "sent".into(),
            ..Errand::default()
        };
        b.hand("mine-1", errand).unwrap();
        let facts = Facts {
            now: 50,
            ..Facts::default()
        };
        b.went("mine-1", "t1", "working", "", &facts);
        assert_eq!(b.own[0].errands[0].state, "working");
        b.went("mine-1", "t1", "done", "", &facts);
        assert_eq!(
            (b.own[0].errands[0].ended, b.own[0].errands[0].open()),
            (50, false)
        );
        // What ended stays ended.
        b.went("mine-1", "t1", "working", "", &facts);
        assert_eq!(b.own[0].errands[0].state, "done");
    }

    #[test]
    fn many_large_looks_make_room_without_losing_the_board() {
        let mut b = Board::default();
        b.change(new("mine-1", ""), 1).unwrap();
        for i in 0..14 {
            let page = format!("<p>{i}</p>{}", "x".repeat(200 * 1024));
            b.made("mine-1", made(&page), false, 2 + i).unwrap();
            if i == 1 {
                let show = Change::Show {
                    id: "mine-1".into(),
                    board: MINE.into(),
                };
                b.change(show, 3).unwrap();
            }
        }
        let own = b.own("mine-1").unwrap();
        assert!(own.versions.len() < 12 && own.cur == own.versions.len() - 1);
        assert!(own.versions[0].html.starts_with("<p>0<"));
        assert!(b.page("mine-1", None).unwrap().starts_with("<p>1<"));
    }
}
