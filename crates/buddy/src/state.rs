//! Everything the app remembers, the actions that change it and the view the
//! windows draw. The store is saved encrypted by the caller.
use crate::{
    alerts::Facts,
    asks::{self, Ask, Repeat},
    board::{self, Board},
    content,
    days::{self, Day},
    history::{self, Entry, Helper, Roots, Scope, Session, Tests, Tool},
    i18n::{self, tr, Lang},
    mask::{clean, clip, mask},
    persona::{self, Persona},
    picks::{self, Idea, Picks, Told},
    promo::{self, Promo},
    rules::{self, Event, Summary},
};
use serde::{Deserialize, Serialize};
use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet, HashMap},
    path::Path,
};

/// 2 added the step that offers to find the person's work type, so a setup
/// finished at 6 steps is finished at 7.
pub const SCHEMA: u32 = 5;
pub const PERIODS: [i64; 3] = [7, 30, 90];
pub const THEMES: [&str; 9] = [
    "butter", "poppy", "cobalt", "grove", "taffy", "iris", "stone", "volt", "lagoon",
];
pub const DONE: u8 = 7;
/// The setup step that offers to find the person's work type.
pub const PERSONA_STEP: u8 = 4;
pub(crate) const DAY: i64 = 86_400;
const MAX_SESSIONS: usize = 1_500;
const MAX_EVENTS: usize = 30;
/// How many repeated requests a screen gets.
const REPEATS: usize = 40;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Draft {
    pub text: String,
    pub rev: u32,
    pub media: bool,
    pub tone: u8,
    pub edited: bool,
    pub undo: Option<(String, u8)>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Correction {
    pub at: i64,
    pub body: String,
}

/// Exact, opt-in project integrations. Stored only in the encrypted workspace.
/// The front end receives neither executable paths nor the local binding IDs.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Connection {
    pub id: String,
    pub tool: u8,
    pub kind: u8,
    pub grants: Vec<u8>,
    pub hours: u16,
    pub expires: i64,
    pub executable: String,
    pub directory: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Folder {
    pub connections: Vec<Connection>,
    pub id: u64,
    pub path: String,
    pub name: String,
    pub on: bool,
    pub sync: bool,
    pub share: bool,
    pub star: bool,
    /// Local, stable event keys only. Never sent to another device.
    pub bookmarks: Vec<String>,
    pub mcp: bool,
    pub note: String,
    pub ver: u32,
    pub mark: String,
    pub summary: Summary,
    pub corrections: BTreeMap<String, Vec<Correction>>,
    /// The person chose to find posts in this project.
    pub posts: bool,
    /// What this product is and who it is for, as the person confirmed it.
    pub about: String,
    /// The product this repository is a part of, or 0.
    pub part_of: u64,
    /// Turned on only because it was added to a product.
    pub joined: bool,
    /// Posts worth writing, newest first, and the one on the editor.
    pub ideas: Vec<Idea>,
    pub idea: String,
    /// Stories already suggested, so none comes back.
    pub told: Vec<Told>,
    /// What its posts are for and what happened to them this week.
    pub promo: Promo,
    /// Proposals, the pieces made from them and how far they went.
    pub content: content::Book,
    /// Drafts of versions that copied a report into a post. Only read, to
    /// save what a person wrote into them.
    #[serde(rename = "story", skip_serializing)]
    pub old_story: Summary,
    #[serde(rename = "drafts", skip_serializing)]
    pub old_drafts: [Draft; 2],
    #[serde(rename = "later", skip_serializing)]
    pub old_later: bool,
}

/// A session file this machine has already read.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    /// The folder the session counts under.
    pub root: String,
    pub size: u64,
    pub modified: i64,
    pub session: Option<Session>,
    /// The reading rules it was read under.
    pub rule: u32,
    /// Read and set aside: it belongs to no folder that is turned on, so
    /// nothing of it is kept. Remembered so it is not read again.
    pub skipped: bool,
    /// The records of helpers this session started, by file.
    pub helpers: BTreeMap<String, HelperKept>,
}

/// A helper's record this machine has already read.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HelperKept {
    pub size: u64,
    pub modified: i64,
    pub found: Helper,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Found {
    pub path: String,
    pub sessions: u32,
    pub last: i64,
    pub claude: u32,
    pub codex: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Card {
    pub period: u8,
    pub style: u8,
    pub stats: bool,
    pub handle: bool,
    pub friday: bool,
}
impl Default for Card {
    fn default() -> Self {
        Self {
            period: 2,
            style: 0,
            stats: true,
            handle: false,
            friday: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Store {
    pub schema: u32,
    /// Owner fingerprint and private, revisioned channel notes. Like kept
    /// records these are encrypted locally, never part of an export or sync.
    pub owner: String,
    pub channels: BTreeMap<String, serde_json::Value>,
    pub setup: u8,
    pub theme: String,
    pub folders: Vec<Folder>,
    pub found: Vec<Found>,
    pub kept: BTreeMap<String, Kept>,
    pub sources: [bool; 3],
    pub period: u8,
    pub retention: u8,
    pub engine: u8,
    pub paused: bool,
    pub login: bool,
    pub notify: bool,
    pub quiet: bool,
    pub quiet_start: u16,
    pub quiet_end: u16,
    pub private_alerts: bool,
    pub reduced_motion: bool,
    pub personalize: bool,
    pub style: u8,
    pub voice: String,
    pub topics: [bool; 4],
    pub seen: Vec<String>,
    pub tools: [bool; 4],
    pub remote: bool,
    pub expiry: u8,
    pub card: Card,
    pub scanned: i64,
    pub uid: u64,
    /// Local day number of the last weekly reminder.
    pub nudged: i64,
    /// Check for updates on a schedule and download them in the background.
    pub auto_update: bool,
    /// 0 follows the system, 1 English, 2 Korean.
    pub language: u8,
    /// The language the tiles were last read in.
    pub spoken: String,
    /// Names the folders that were on when sessions were last placed.
    pub picked_for: String,
    /// Tell me when a session has waited for my approval or answer.
    pub waiting: bool,
    /// Count sessions a script started among the ones running now.
    pub scripted: bool,
    /// Ask GitHub and Vercel, through the person's own programs, for the
    /// pages that show checks, deploys and stars.
    pub outside: bool,
    /// The person's work type and what they said about it.
    pub persona: Persona,
    /// The boards they arranged and the plugins they made.
    pub board: Board,
    /// The daily look for something worth posting.
    pub picks: Picks,
    /// What the phone said that this computer took and the service still holds.
    pub marked: Vec<String>,
    /// The same for what was decided on the phone about content.
    pub decided: Vec<String>,
    /// Short days for the plugins that look back, kept while there is one.
    pub days: Vec<Day>,
    /// Making plugins from inside a coding tool.
    pub workshop: Workshop,
    /// The command that shows widgets in a terminal.
    pub terminal: Terminal,
    /// The system's language. The app sets it at start; it is not saved.
    #[serde(skip)]
    pub system: Lang,
    /// Minutes east of UTC, set by the app like the language.
    #[serde(skip)]
    pub offset: i32,
}
impl Default for Store {
    fn default() -> Self {
        Self {
            schema: SCHEMA,
            owner: String::new(),
            channels: BTreeMap::new(),
            setup: 0,
            theme: THEMES[0].into(),
            folders: Vec::new(),
            found: Vec::new(),
            kept: BTreeMap::new(),
            sources: [true, true, false],
            period: 1,
            retention: 1,
            engine: 0,
            paused: false,
            login: false,
            notify: true,
            quiet: false,
            quiet_start: 22 * 60,
            quiet_end: 9 * 60,
            private_alerts: false,
            reduced_motion: false,
            personalize: true,
            style: 0,
            voice: String::new(),
            topics: [true, true, false, true],
            seen: Vec::new(),
            tools: [true; 4],
            remote: false,
            expiry: 1,
            card: Card::default(),
            scanned: 0,
            uid: 1,
            nudged: 0,
            auto_update: true,
            language: 0,
            spoken: String::new(),
            picked_for: String::new(),
            waiting: true,
            scripted: false,
            outside: true,
            persona: Persona::default(),
            board: Board::default(),
            picks: Picks::default(),
            marked: Vec::new(),
            decided: Vec::new(),
            days: Vec::new(),
            workshop: Workshop::default(),
            terminal: Terminal::default(),
            system: Lang::En,
            offset: 0,
        }
    }
}

/// What one pass over the history folders should read.
#[derive(Clone, Debug)]
pub struct Plan {
    pub since: i64,
    pub folders: BTreeSet<String>,
    pub sources: [bool; 3],
    pub known: BTreeMap<String, (u64, i64)>,
    /// Helper records already read, by file.
    pub helpers: BTreeMap<String, (u64, i64)>,
    /// Sessions set aside: their helpers are not read either.
    pub skipped: BTreeSet<String>,
    /// Names the set of folders this plan was made for.
    pub mark: String,
}

#[derive(Debug, Default)]
pub struct Scanned {
    pub found: Vec<Found>,
    pub read: Vec<(String, Kept)>,
    /// Helper records read: the session's file, the helper's file, what it holds.
    pub helpers: Vec<(String, String, HelperKept)>,
    pub listed: BTreeSet<String>,
    pub mark: String,
}

/// Reads what changed. Holds no lock and touches nothing but the files.
pub fn scan(plan: &Plan, roots: &Roots) -> Scanned {
    let home = roots.home.to_string_lossy().into_owned();
    let titles = history::codex_titles(roots);
    let mut places = history::Places::new(&roots.home);
    let mut by_root: BTreeMap<String, Found> = BTreeMap::new();
    let mut out = Scanned {
        mark: plan.mark.clone(),
        ..Scanned::default()
    };
    let chosen = |path: &str| plan.folders.contains(path);
    for Entry { file, root } in history::index(roots, plan.since) {
        let slot = match file.tool {
            Tool::Claude => 0,
            Tool::Codex => 1,
        };
        if !plan.sources[slot] {
            continue;
        }
        let repository = root.join(".git").exists();
        let mut launch = root.to_string_lossy().into_owned();
        // A linked working tree is the same project checked out again. It
        // counts under its repository unless the person picked the tree.
        if repository && !chosen(&launch) {
            launch = history::main_repository(&root)
                .to_string_lossy()
                .into_owned()
        }
        let row = by_root.entry(launch.clone()).or_insert_with(|| Found {
            path: launch.clone(),
            ..Found::default()
        });
        row.sessions += 1;
        row.last = row.last.max(file.modified);
        if slot == 0 {
            row.claude += 1
        } else {
            row.codex += 1
        }
        // A session started in a folder above a picked project may have done
        // its work inside it.
        let above = !repository
            && plan
                .folders
                .iter()
                .any(|f| f != &launch && Path::new(f).starts_with(&root));
        if !chosen(&launch) && !above {
            continue;
        }
        let key = file.key();
        out.listed.insert(key.clone());
        let mut skipped = plan.skipped.contains(&key);
        if plan.known.get(&key) != Some(&(file.size, file.modified)) {
            let (session, main) = match history::read_placed(&file, &home, &titles, &mut places) {
                Some(read) => (Some(read.session), read.main),
                None => (None, None),
            };
            let main = main
                .map(|p| p.to_string_lossy().into_owned())
                .filter(|p| chosen(p));
            let root = match main {
                Some(main) => main,
                None => launch.clone(),
            };
            skipped = !chosen(&root);
            out.read.push((
                key.clone(),
                Kept {
                    root,
                    size: file.size,
                    modified: file.modified,
                    session: session.filter(|_| !skipped),
                    rule: history::RULES,
                    skipped,
                    helpers: BTreeMap::new(),
                },
            ));
        }
        if skipped || file.tool != Tool::Claude {
            continue;
        }
        for helper in history::helper_files(&file.path) {
            let name = helper.key();
            if plan.helpers.get(&name) != Some(&(helper.size, helper.modified)) {
                out.helpers.push((
                    key.clone(),
                    name,
                    HelperKept {
                        size: helper.size,
                        modified: helper.modified,
                        found: history::read_helper(&helper),
                    },
                ))
            }
        }
    }
    out.found = by_root.into_values().collect();
    out.found
        .sort_by(|a, b| b.last.cmp(&a.last).then_with(|| a.path.cmp(&b.path)));
    out
}

/// `today` is seconds worked and failed test runs since midnight.
fn facts(
    now: i64,
    offset: i32,
    quiet: bool,
    board: &crate::now::Board,
    limits: &[crate::limits::Gauge],
    today: [u32; 2],
) -> Facts {
    let waits = board.rows.iter().filter(|r| r.waits && r.status.blocked());
    let longest = waits
        .map(|r| now - r.since)
        .filter(|s| *s < now)
        .max()
        .unwrap_or(0);
    let mut app = BTreeMap::from([
        ("waiting", board.waiting() as f64),
        ("waitingMinutes", (longest / 60) as f64),
        ("working", board.working() as f64),
        ("minutesToday", f64::from(today[0] / 60)),
        ("failsToday", f64::from(today[1])),
    ]);
    if let Some(left) = limits.iter().map(|g| g.left).min() {
        app.insert("limitLeft", f64::from(left));
    }
    Facts {
        now,
        offset,
        app,
        quiet,
    }
}

/// Runtime facts that are not saved.
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Live {
    pub scanning: bool,
    pub error: String,
    pub claude: usize,
    pub codex: usize,
    pub protected: bool,
    /// True when the projects shown are the built-in invented sample.
    pub sample: bool,
    /// Whether Claude Code and Codex were found on this computer.
    pub writers: [bool; 2],
    /// The project a coding tool is writing for right now, or 0.
    pub writing: u64,
    /// A coding tool is reading the week for something worth posting.
    pub picking: bool,
    /// Where the app's own update stands. Filled by the native side.
    pub update: UpdateView,
    /// The sessions that are open right now, as the tools report them.
    pub now: crate::now::Board,
    /// How much of each tool's allowance is left, where the tool wrote it.
    pub limits: Vec<crate::limits::Gauge>,
    /// What is read only while a page asks for it.
    pub facts: crate::readings::Readings,
    /// The plugin a coding tool is making right now, or nothing.
    pub making: String,
    /// How that is going.
    pub draft: Drawing,
    /// The accounts plugins can be made with.
    pub accounts: Vec<crate::limits::Account>,
    /// The tool whose sign-in page is open, or nothing.
    pub signing: String,
    /// Whether the service rings the phone: 0 not known, 1 yes, -1 not yet.
    pub bells: i8,
    /// The command for making plugins is being put into the coding tools, or
    /// taken out of them.
    pub fitting: bool,
    /// Whether this computer can film and draw content, and whether an image
    /// model can be asked for a picture.
    pub able: [bool; 2],
}
/// What a coding tool said it understood, while it is still drawing.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Drawing {
    pub since: i64,
    pub account: String,
    pub shows: String,
    pub press: String,
    pub keeps: String,
    /// What was asked for and is done another way.
    pub instead: String,
    /// The app found something to put right in what was drawn.
    pub fixing: bool,
}

/// The app's own update, as the screens show it. This crate only carries it;
/// checking, downloading and installing happen in the native shell.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct UpdateView {
    /// This build was made with a signed update channel.
    pub channel: bool,
    /// off, idle, checking, latest, available, downloading, ready, installing or failed.
    pub phase: String,
    /// The version that is running.
    pub current: String,
    /// The version on offer, once one is found.
    pub version: String,
    /// Plain-text release notes for `version`.
    pub notes: String,
    /// Download progress in percent.
    pub progress: u8,
    /// When the update feed last answered, in epoch seconds, or 0.
    pub checked: i64,
    /// The running version is below the minimum the feed still supports.
    pub required: bool,
    /// That minimum, when the feed names one.
    pub minimum: String,
    /// Why the last step failed, for the person to read.
    pub error: String,
    /// The person asked to switch, and it happens as soon as it can.
    pub going: bool,
    /// The person put `version` off.
    pub later: bool,
    /// This is the first run of a newer version, not yet acknowledged.
    pub after: bool,
    /// A few short lines about `version` for each language of the app.
    pub words: BTreeMap<String, Vec<String>>,
}

/// The coding tools that were given the command for making plugins, so that
/// the same places can be put right after an update and cleared again.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Workshop {
    pub on: bool,
    /// It came switched on once, or the person has switched it. Either way it
    /// is not switched on by itself again.
    pub settled: bool,
    /// The program they start and the wording they got.
    pub given: String,
    pub spots: Vec<Spot>,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Spot {
    /// 0 Claude Code, 1 Codex.
    pub tool: u8,
    /// The settings folder, or nothing for the one the tool uses by itself.
    pub dir: String,
}
impl Workshop {
    /// Switched off, and to stay off.
    pub fn off() -> Self {
        Self {
            settled: true,
            ..Self::default()
        }
    }
    pub fn tools(&self) -> [bool; 2] {
        [0, 1].map(|t| self.on && self.spots.iter().any(|s| s.tool == t))
    }
}

/// The command for the terminal, so that it can be put right after an update
/// and taken away again.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Terminal {
    pub on: bool,
    /// As for the command that makes plugins.
    pub settled: bool,
    /// Where the command was put. Empty when it couldn't be.
    pub link: String,
    /// What the person has to add before terminals look there, and to which
    /// file. Empty when they look there already.
    pub line: String,
    pub file: String,
}
impl Terminal {
    /// Switched off, and to stay off.
    pub fn off() -> Self {
        Self {
            settled: true,
            ..Self::default()
        }
    }
    /// With the place written the short way. Off, it says nothing else.
    fn shown(&self, home: &str) -> Self {
        if !self.on {
            return Self::default();
        }
        let rest = self.link.strip_prefix(home).filter(|_| !home.is_empty());
        let rest = rest.filter(|r| r.starts_with('/'));
        Self {
            link: rest.map_or_else(|| self.link.clone(), |r| format!("~{r}")),
            ..self.clone()
        }
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Effect {
    pub rescan: bool,
    pub autostart: Option<bool>,
    /// Look for something worth posting as soon as the records are read.
    pub pick: bool,
    /// The language changed: native menus and notifications need new words.
    pub relabel: bool,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase", deny_unknown_fields)]
pub enum Action {
    Step {
        to: u8,
    },
    Finish {},
    Preferences {
        personalize: bool,
        tone: u8,
    },
    Bookmark {
        id: u64,
        event: String,
        on: bool,
    },
    QuietHours {
        start: u16,
        end: u16,
    },
    Restart {},
    Pick {
        id: String,
        on: bool,
    },
    Flag {
        key: String,
        on: bool,
    },
    Level {
        key: String,
        value: u8,
    },
    Slot {
        key: String,
        index: usize,
        on: bool,
    },
    Mark {
        id: u64,
        key: String,
        on: bool,
    },
    Theme {
        name: String,
    },
    Note {
        id: u64,
        text: String,
    },
    Voice {
        text: String,
    },
    /// Agrees to the daily reading or stops it. `join` counts repositories
    /// to a product at the same time.
    Picks {
        on: bool,
        #[serde(default)]
        join: Vec<(u64, String)>,
    },
    /// The projects posts are found in: these and no others.
    Products {
        ids: Vec<String>,
    },
    /// What the product is, in the person's own words.
    About {
        id: u64,
        text: String,
    },
    /// Counts a repository to a product, or lets it go again.
    Group {
        id: u64,
        folder: String,
        on: bool,
    },
    /// Puts one idea on the editor.
    Idea {
        id: u64,
        idea: String,
    },
    /// Opens an empty page to write on.
    Blank {
        id: u64,
    },
    /// The person says no to an idea.
    Pass {
        id: u64,
        idea: String,
    },
    /// What a product's posts are for, and what happened to them this week.
    Promo {
        id: u64,
        change: promo::Change,
    },
    /// This week's proposals, and what is made of them.
    Content {
        id: u64,
        change: content::Change,
    },
    Compare {
        id: u64,
        source: String,
        metric: String,
        on: bool,
    },
    SaveDraft {
        id: u64,
        channel: usize,
        text: String,
        source: String,
        rev: u32,
    },
    #[serde(skip_deserializing)]
    Write {
        id: u64,
        channel: usize,
        text: String,
    },
    /// Text a coding tool wrote on this computer. Unlike `Write` it keeps the
    /// earlier text so the person can go back to it.
    #[serde(skip_deserializing)]
    Generated {
        id: u64,
        channel: usize,
        text: String,
    },
    Media {
        id: u64,
        channel: usize,
    },
    Undo {
        id: u64,
        channel: usize,
    },
    Correct {
        id: u64,
        event: String,
        body: String,
    },
    Seen {
        ids: Vec<String>,
    },
    /// The person opened what was offered for this project.
    Opened {
        id: u64,
    },
    Remove {
        id: u64,
    },
    /// The person asked to find their work type. Nothing is worked out before.
    PersonaStart {},
    /// 0 not answered, 1 yes, 2 partly, 3 no.
    PersonaAnswer {
        axis: usize,
        answer: u8,
    },
    PersonaNote {
        axis: usize,
        text: String,
    },
    PersonaFocus {
        id: u64,
        on: bool,
    },
    PersonaIntro {
        text: String,
    },
    PersonaConfirm {},
    PersonaSeen {},
    /// The opening scene of the content tab is behind them.
    ContentMet {},
    /// The person read what moved and keeps their answers for now.
    PersonaKeep {},
    PersonaForget {},
    /// Arranges a board or a plugin the person makes.
    Board {
        change: board::Change,
    },
}

fn folder_name(path: &str, home: &str) -> String {
    if path == home {
        return tr("Home folder").into();
    }
    Path::new(path)
        .file_name()
        .map(|n| clip(&n.to_string_lossy(), 40))
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| tr("Project").into())
}
pub(crate) fn found_id(path: &str) -> String {
    crate::key(&["found", path])
}
fn ensure(ok: bool, message: &str) -> Result<(), String> {
    if ok {
        Ok(())
    } else {
        Err(message.into())
    }
}

/// Swaps every other language's mask markers for the current one's, so text
/// masked before a language change reads in the language now shown.
fn retoken(s: &mut Session) {
    let lang = i18n::lang();
    let swaps: Vec<(&str, &str)> = Lang::ALL
        .into_iter()
        .filter(|l| *l != lang)
        .flat_map(|l| {
            [
                (l.tr("[hidden]"), lang.tr("[hidden]")),
                (l.tr("[email]"), lang.tr("[email]")),
            ]
        })
        .filter(|(a, b)| a != b)
        .collect();
    let fix = |text: &mut String| {
        for (from, to) in &swaps {
            if text.contains(from) {
                *text = text.replace(from, to)
            }
        }
    };
    fix(&mut s.title);
    fix(&mut s.branch);
    fix(&mut s.recap);
    for t in &mut s.turns {
        fix(&mut t.asked);
        fix(&mut t.report);
    }
}

impl Store {
    /// The language the person chose, or the system's.
    pub fn lang(&self) -> Lang {
        match self.language {
            1 => Lang::En,
            2 => Lang::Ko,
            _ => self.system,
        }
    }

    /// Makes `lang()` the process language and rewrites what the app itself
    /// wrote in another one: folder names, mask markers and summaries. Posts
    /// stay in the language they were written in.
    pub fn apply_language(&mut self, now: i64, home: &str) {
        i18n::set(self.lang());
        let code = self.lang().code();
        if self.spoken != code {
            self.spoken = code.into();
            self.board.reread()
        }
        for f in &mut self.folders {
            f.name = folder_name(&f.path, home)
        }
        for k in self.kept.values_mut() {
            if let Some(s) = k.session.as_mut() {
                retoken(s)
            }
        }
        self.tidy(now)
    }

    /// Names the folders that are turned on.
    fn picked(&self) -> String {
        let on: Vec<&str> = self
            .folders
            .iter()
            .filter(|f| f.on)
            .map(|f| f.path.as_str())
            .collect();
        crate::key(&on)
    }

    pub fn plan(&self, now: i64) -> Plan {
        let folders: BTreeSet<String> = self
            .folders
            .iter()
            .filter(|f| f.on)
            .map(|f| f.path.clone())
            .collect();
        let mark = self.picked();
        // A session whose folder was worked out from where it edited is
        // placed again when the choice of folders changes.
        let same = mark == self.picked_for;
        let current = |k: &Kept| {
            k.rule == history::RULES
                && (same
                    || !(k.skipped
                        || k.session
                            .as_ref()
                            .is_some_and(|s| s.scope != history::Scope::Own)))
        };
        Plan {
            since: now - PERIODS[self.period.min(2) as usize] * DAY,
            sources: self.sources,
            known: self
                .kept
                .iter()
                .filter(|(_, v)| current(v))
                .map(|(k, v)| (k.clone(), (v.size, v.modified)))
                .collect(),
            helpers: self
                .kept
                .values()
                .flat_map(|v| v.helpers.iter())
                .map(|(k, h)| (k.clone(), (h.size, h.modified)))
                .collect(),
            skipped: self
                .kept
                .iter()
                .filter(|(_, v)| v.skipped && current(v))
                .map(|(k, _)| k.clone())
                .collect(),
            folders,
            mark,
        }
    }

    /// The projects and tools whose records may be opened, for what is read
    /// only on demand. Nothing while collection is paused or not set up.
    pub fn readable(&self) -> Option<crate::money::Plan> {
        if self.paused || self.setup != DONE {
            return None;
        }
        let on = self.folders.iter().filter(|f| f.on);
        let folders: Vec<_> = on.map(|f| (f.id, f.path.clone())).collect();
        // Only sessions started above the projects need to be told where they
        // belong. The others say it by the folder they were started in.
        let placed = self.kept.iter().filter_map(|(key, k)| {
            let above = k.session.as_ref()?.scope != history::Scope::Own;
            let id = folders.iter().find(|f| above && f.1 == k.root)?.0;
            Some((key.clone(), id))
        });
        Some(crate::money::Plan {
            sources: [self.sources[0], self.sources[1]],
            placed: placed.collect(),
            folders,
        })
    }

    /// A fork may repeat earlier messages verbatim. Attribute each identified
    /// edit once per project. Prefer a visible request over a rolled-off one.
    /// Always derive from the original counts so deleting a fork is reversible.
    pub(crate) fn sessions_of(&self, path: &str, now: i64) -> Vec<Cow<'_, Session>> {
        let mut rows: Vec<_> = self
            .kept
            .values()
            .filter(|k| k.root == path)
            .filter_map(|k| k.session.as_ref())
            .filter(|s| s.ended <= now)
            .collect();
        rows.sort_by_key(|s| (s.auto, s.started, &s.id));
        let mut owner = HashMap::new();
        for s in &rows {
            for id in s.turns.iter().flat_map(|t| &t.edit_keys) {
                owner.entry(id).or_insert(&s.id);
            }
        }
        for s in &rows {
            for id in &s.edit_keys {
                owner.entry(id).or_insert(&s.id);
            }
        }
        rows.into_iter()
            .map(|s| {
                let repeated = |keys: &[String]| {
                    keys.iter()
                        .filter(|key| owner.get(key).is_some_and(|id| **id != s.id))
                        .count() as u32
                };
                let duplicates = repeated(&s.edit_keys);
                if duplicates == 0 {
                    return Cow::Borrowed(s);
                }
                let mut row = s.clone();
                row.edits = row.edits.saturating_sub(duplicates);
                for t in &mut row.turns {
                    t.edits = t.edits.saturating_sub(repeated(&t.edit_keys));
                }
                Cow::Owned(row)
            })
            .collect()
    }

    /// Merges one scan, drops what is past retention and rebuilds summaries.
    pub fn absorb(&mut self, now: i64, scanned: Scanned) {
        self.found = scanned.found;
        let mut touched = BTreeSet::new();
        for (key, mut kept) in scanned.read {
            // A scan that ran across a language change masked in the old one.
            if let Some(s) = kept.session.as_mut() {
                retoken(s)
            }
            if let Some(old) = self.kept.remove(&key) {
                kept.helpers = old.helpers
            }
            touched.insert(key.clone());
            self.kept.insert(key, kept);
        }
        for (key, name, helper) in scanned.helpers {
            if let Some(kept) = self.kept.get_mut(&key) {
                kept.helpers.insert(name, helper);
                touched.insert(key);
            }
        }
        for key in touched {
            if let Some(Kept {
                session: Some(session),
                helpers,
                ..
            }) = self.kept.get_mut(&key)
            {
                session.with_helpers(helpers.values().map(|h| &h.found))
            }
        }
        self.picked_for = scanned.mark;
        self.scanned = now;
        self.tidy(now);
    }

    /// Applies retention and folder choices to what is already stored.
    pub fn tidy(&mut self, now: i64) {
        let oldest = now - PERIODS[self.retention.min(2) as usize] * DAY;
        for tile in self.board.places.values_mut().flatten() {
            if tile.read < oldest {
                (tile.data, tile.away) = (None, None)
            }
        }
        // Counted before the oldest records go.
        self.days = if self.board.looks_back() {
            self.past(now, self.offset)
        } else {
            Vec::new()
        };
        let on: BTreeSet<&str> = self
            .folders
            .iter()
            .filter(|f| f.on)
            .map(|f| f.path.as_str())
            .collect();
        let sources = self.sources;
        self.kept.retain(|_, k| {
            // A copied log may have today's mtime but contain only old work.
            // Keep its fingerprint so an unchanged file is not read on every pass.
            if let Some(s) = k.session.as_mut() {
                if s.ended < oldest {
                    k.session = None;
                    k.helpers.clear();
                } else {
                    s.turns.retain(|t| t.at >= oldest);
                    history::fade(&mut s.turns, now);
                    s.hours
                        .retain(|(hour, _)| hour.saturating_add(3600) > oldest);
                    if s.recap_at < oldest {
                        s.recap.clear();
                        s.recap_at = 0;
                    }
                }
            }
            (k.skipped || on.contains(k.root.as_str()))
                && k.modified >= oldest
                && k.session.as_ref().is_none_or(|s| {
                    sources[match s.tool {
                        Tool::Claude => 0,
                        Tool::Codex => 1,
                    }]
                })
        });
        if self.kept.len() > MAX_SESSIONS {
            let mut ages: Vec<(i64, String)> = self
                .kept
                .iter()
                .map(|(k, v)| (v.modified, k.clone()))
                .collect();
            ages.sort();
            for (_, key) in ages.into_iter().take(self.kept.len() - MAX_SESSIONS) {
                self.kept.remove(&key);
            }
        }
        let chosen: BTreeSet<u64> = self.folders.iter().filter(|f| f.on).map(|f| f.id).collect();
        self.persona.focus.retain(|id| chosen.contains(id));
        // A product that is no longer read lets its parts go.
        for f in &mut self.folders {
            if f.part_of != 0 && !chosen.contains(&f.part_of) {
                f.part_of = 0;
                if std::mem::take(&mut f.joined) {
                    f.on = false
                }
            }
        }
        let offset = self.offset;
        let paths: Vec<String> = self.folders.iter().map(|f| f.path.clone()).collect();
        for (i, path) in paths.iter().enumerate() {
            let local = self.sessions_of(path, now);
            let sessions: Vec<_> = local.iter().map(Cow::as_ref).collect();
            let summary = rules::summarize(&sessions, now);
            let previous = &self.folders[i];
            let mut moved = Vec::new();
            if !previous.corrections.is_empty() {
                for s in &sessions {
                    for (index, t) in s.turns.iter().enumerate() {
                        let old = crate::key(&[&s.id, &index.to_string(), &t.at.to_string()]);
                        if previous.corrections.contains_key(&old) {
                            moved.push((old, rules::event_key(s, t)));
                        }
                    }
                }
            }
            let folder = &mut self.folders[i];
            for (from, to) in moved {
                if let Some(notes) = folder.corrections.remove(&from) {
                    folder.corrections.entry(to).or_default().extend(notes);
                }
            }
            folder.fade(now, oldest, offset);
            let mark = summary.mark();
            folder.summary = summary;
            if mark != folder.mark {
                folder.mark = mark;
                folder.ver += 1;
            }
        }
    }

    fn folder(&mut self, id: u64) -> Result<&mut Folder, String> {
        self.folders
            .iter_mut()
            .find(|f| f.id == id && f.on)
            .ok_or_else(|| tr("Couldn't find that project.").into())
    }
    fn draft(&mut self, id: u64, channel: usize) -> Result<&mut Draft, String> {
        ensure(channel < 2, tr("Choose X or Threads."))?;
        let idea = self
            .folder(id)?
            .at_hand_mut()
            .ok_or(tr("There's no draft here yet."))?;
        Ok(&mut idea.drafts[channel])
    }

    /// Adds a folder the person chose by hand.
    pub fn add(&mut self, path: &str, home: &str) -> u64 {
        if let Some(f) = self.folders.iter_mut().find(|f| f.path == path) {
            f.on = true;
            return f.id;
        }
        let id = self.uid;
        self.uid += 1;
        self.folders.push(Folder {
            id,
            path: path.to_owned(),
            name: folder_name(path, home),
            on: true,
            ..Folder::default()
        });
        id
    }

    /// The writer runs asynchronously. Check the complete pair, and that the
    /// idea is still the same one, before touching either channel.
    pub fn save_rewrite(
        &mut self,
        project: &ProjectView,
        evidence: &str,
        texts: [String; 2],
        now: i64,
        home: &str,
    ) -> Result<(), String> {
        let id = project.id;
        let f = self.folder(id)?;
        let idea = f
            .at_hand()
            .filter(|i| {
                i.id == project.idea
                    && i.drafts
                        .iter()
                        .zip(&project.drafts)
                        .all(|(d, old)| d.rev == old.rev)
            })
            .ok_or(tr("The draft changed. Review it again."))?;
        let deployed = idea.basis.iter().any(|b| b.deployed);
        ensure(
            texts.iter().enumerate().all(|(channel, text)| {
                !text.trim().is_empty()
                    && rules::post_units(text, channel) <= rules::limit(channel)
                    && !crate::story::private(text)
                    && picks::grounded(text, evidence, deployed)
            }),
            tr("The rewrite added a number or result outside this request. The original was kept."),
        )?;
        for (channel, text) in texts.into_iter().enumerate() {
            self.act(Action::Generated { id, channel, text }, now, home)?;
        }
        Ok(())
    }

    pub fn act(&mut self, action: Action, now: i64, home: &str) -> Result<Effect, String> {
        let mut effect = Effect::default();
        match action {
            Action::Step { to } => {
                ensure(
                    to < DONE && self.setup < DONE,
                    tr("That setup step doesn't exist."),
                )?;
                effect.rescan = to == 3 && self.setup != 3;
                self.setup = to
            }
            Action::Finish {} => self.setup = DONE,
            Action::Preferences { personalize, tone } => {
                ensure(
                    (tone as usize) < rules::TONES,
                    tr("Choose a tone from the list."),
                )?;
                self.personalize = personalize;
                self.style = tone;
            }
            Action::QuietHours { start, end } => {
                ensure(
                    start < 1440 && end < 1440 && start != end,
                    tr("Choose two different times."),
                )?;
                self.quiet_start = start;
                self.quiet_end = end;
            }
            Action::Bookmark { id, event, on } => {
                if on {
                    let path = self.folder(id)?.path.clone();
                    let chosen = self.sessions_of(&path, now);
                    ensure(
                        chosen.iter().any(|s| {
                            !s.auto && s.turns.iter().any(|t| rules::event_key(s, t) == event)
                        }),
                        tr("This record is no longer available."),
                    )?;
                }
                let keys = &mut self.folder(id)?.bookmarks;
                keys.retain(|k| k != &event);
                if on {
                    if keys.len() >= 200 {
                        keys.remove(0);
                    }
                    keys.push(event);
                }
            }
            Action::Restart {} => self.setup = 0,
            Action::Pick { id, on } => {
                let path = self
                    .found
                    .iter()
                    .find(|f| found_id(&f.path) == id)
                    .map(|f| f.path.clone())
                    .or_else(|| {
                        self.folders
                            .iter()
                            .find(|f| found_id(&f.path) == id)
                            .map(|f| f.path.clone())
                    })
                    .ok_or(tr("Couldn't find that folder. Refresh the list."))?;
                if on {
                    let id = self.add(&path, home);
                    // Chosen by itself now, whatever it was a part of.
                    if let Some(f) = self.folders.iter_mut().find(|f| f.id == id) {
                        f.joined = false
                    }
                    effect.rescan = self.setup == DONE;
                } else if let Some(f) = self.folders.iter_mut().find(|f| f.path == path) {
                    f.on = false;
                    f.posts = false;
                    f.part_of = 0;
                    f.joined = false;
                    let id = f.id;
                    self.board.forget(id);
                    self.board.clear_readings();
                    self.tidy(now)
                }
            }
            Action::Flag { key, on } => match key.as_str() {
                "paused" => {
                    self.paused = on;
                    effect.rescan = !on
                }
                "login" => {
                    self.login = on;
                    effect.autostart = Some(on)
                }
                "notify" => self.notify = on,
                "quiet" => self.quiet = on,
                "privateAlerts" => self.private_alerts = on,
                "reducedMotion" => self.reduced_motion = on,
                "personalize" => self.personalize = on,
                "waiting" => self.waiting = on,
                "scripted" => self.scripted = on,
                "outside" => self.outside = on,
                "autoUpdate" => self.auto_update = on,
                "cardStats" => self.card.stats = on,
                "cardHandle" => self.card.handle = on,
                "cardFriday" => self.card.friday = on,
                "personaShift" => self.persona.quiet = !on,
                "remote" => {
                    ensure(
                        !on,
                        tr("Remote reading can be turned on after you connect an account."),
                    )?;
                    self.remote = false
                }
                _ => return Err(tr("Unknown setting.").into()),
            },
            Action::Level { key, value } => match key.as_str() {
                "period" => {
                    ensure(value < 3, tr("Choose a period from the list."))?;
                    self.period = value;
                    // Reading further back than is kept would be discarded at once.
                    self.retention = self.retention.max(value);
                    effect.rescan = true
                }
                "retention" => {
                    ensure(value < 3, tr("Choose how long to keep summaries."))?;
                    self.retention = value;
                    self.period = self.period.min(value);
                    self.tidy(now)
                }
                "engine" => {
                    // 0 rules, 1 Claude Code, 2 Codex. The app checks that the
                    // chosen program is on this computer before it sends this.
                    ensure(value < 3, tr("Choose how drafts are written."))?;
                    self.engine = value
                }
                "style" => {
                    ensure(
                        (value as usize) < rules::TONES,
                        tr("Choose a tone from the list."),
                    )?;
                    self.style = value
                }
                "expiry" => {
                    ensure(value < 3, tr("Choose an expiry from the list."))?;
                    self.expiry = value
                }
                "cardPeriod" => {
                    ensure(value < 3, tr("Choose a period from the list."))?;
                    self.card.period = value
                }
                "language" => {
                    ensure(value < 3, tr("Choose a language from the list."))?;
                    self.language = value;
                    self.apply_language(now, home);
                    effect.relabel = true
                }
                "cardStyle" => {
                    ensure(value < 3, tr("Choose a card style from the list."))?;
                    self.card.style = value
                }
                _ => return Err(tr("Unknown setting.").into()),
            },
            Action::Slot { key, index, on } => {
                let (list, max): (&mut [bool], usize) = match key.as_str() {
                    "sources" => (&mut self.sources, 2),
                    "topics" => (&mut self.topics, 4),
                    "tools" => (&mut self.tools, 4),
                    _ => return Err(tr("Unknown setting.").into()),
                };
                ensure(index < max, tr("That option isn't available yet."))?;
                list[index] = on;
                if key == "sources" {
                    self.tidy(now);
                    effect.rescan = on
                }
            }
            Action::Mark { id, key, on } => {
                let f = self.folder(id)?;
                match key.as_str() {
                    "star" => f.star = on,
                    "later" => {
                        let idea = f.at_hand_mut().ok_or(tr("There's no draft here yet."))?;
                        idea.later = on;
                        let id = idea.id.clone();
                        // Put off, it makes room for the next one.
                        f.idea = if on { String::new() } else { id }
                    }
                    "mcp" => f.mcp = on,
                    "sync" => {
                        f.sync = on;
                        if !on {
                            f.share = false
                        }
                    }
                    "share" => {
                        ensure(!on || f.sync, tr("Turn on sync first."))?;
                        f.share = on
                    }
                    _ => return Err(tr("Unknown setting.").into()),
                }
            }
            Action::Theme { name } => {
                ensure(
                    THEMES.contains(&name.as_str()),
                    tr("Choose a color from the list."),
                )?;
                self.theme = name
            }
            Action::Note { id, text } => {
                ensure(
                    text.chars().count() <= 600,
                    tr("Notes can be up to 600 characters."),
                )?;
                self.folder(id)?.note = text.trim().to_owned()
            }
            Action::Voice { text } => {
                ensure(
                    text.chars().count() <= 600,
                    tr("Writing samples can be up to 600 characters."),
                )?;
                self.voice = text
            }
            Action::Picks { on, join } => {
                if on {
                    ensure(self.engine > 0, tr("Connect Claude Code or Codex first."))?;
                    ensure(
                        self.folders.iter().any(Folder::told_about),
                        tr("Say what your product is first."),
                    )?;
                    for (id, folder) in join.into_iter().take(24) {
                        effect.rescan |= self.group(id, &folder, true, home)?
                    }
                    if !self.picks.on || self.picks.old() {
                        self.picks.agreed = now;
                        self.picks.terms = picks::TERMS
                    }
                    // Asked for again, it starts over.
                    self.picks.tries = 0;
                    self.picks.error.clear();
                }
                self.picks.on = on;
                effect.pick = on
            }
            Action::Products { ids } => {
                ensure(ids.len() <= 24, tr("Choose up to 24 projects."))?;
                let known: BTreeSet<&str> = self
                    .found
                    .iter()
                    .map(|f| f.path.as_str())
                    .chain(self.folders.iter().map(|f| f.path.as_str()))
                    .collect();
                let paths = ids
                    .iter()
                    .map(|id| {
                        known
                            .iter()
                            .find(|p| found_id(p) == *id)
                            .map(|p| (*p).to_owned())
                            .ok_or(tr("Couldn't find that folder. Refresh the list."))
                    })
                    .collect::<Result<BTreeSet<String>, _>>()?;
                for path in &paths {
                    let was = self.folders.iter().any(|f| f.path == *path && f.on);
                    effect.rescan |= !was && self.setup == DONE;
                    self.add(path, home);
                }
                for f in &mut self.folders {
                    f.posts = paths.contains(&f.path);
                    if f.posts {
                        // Chosen by itself now, whatever it was a part of.
                        f.part_of = 0;
                        f.joined = false
                    }
                }
                self.tidy(now)
            }
            Action::About { id, text } => {
                let text = text.trim().to_owned();
                ensure(
                    text.chars().count() <= picks::ABOUT && clean(&text),
                    tr("Keep it under 600 characters, without private details."),
                )?;
                self.folder(id)?.about = text
            }
            Action::Group { id, folder, on } => {
                effect.rescan = self.group(id, &folder, on, home)?;
                self.tidy(now)
            }
            Action::Idea { id, idea } => {
                let f = self.folder(id)?;
                ensure(
                    f.ideas.iter().any(|i| i.id == idea),
                    tr("That idea is no longer here."),
                )?;
                f.idea = idea
            }
            Action::Blank { id } => {
                let usual = self.style;
                let f = self.folder(id)?;
                f.blank(now, f.promo.tone.unwrap_or(usual))
            }
            Action::Pass { id, idea } => {
                ensure(
                    self.folder(id)?.drop_idea(&idea),
                    tr("That idea is no longer here."),
                )?;
                self.tidy(now)
            }
            Action::Promo { id, change } => {
                let offset = self.offset;
                self.folder(id)?.promote(change, now, offset)?
            }
            Action::Content { id, change } => {
                let tone = self.style;
                let f = self.folder(id)?;
                let tone = f.promo.tone.unwrap_or(tone);
                f.content(change, now, tone)?
            }
            Action::Compare {
                id,
                source,
                metric,
                on,
            } => {
                let changed = tr("The draft changed. Review it again.");
                let i = self.folder(id)?.at_hand_mut().ok_or(changed)?;
                ensure(
                    i.story.source == source
                        && i.story.metric.as_ref().is_some_and(|m| m.id == metric),
                    changed,
                )?;
                i.approved_metric = if on { metric } else { String::new() };
                for d in &mut i.drafts {
                    if on {
                        d.media = true;
                    }
                    d.rev += 1;
                }
            }
            Action::SaveDraft {
                id,
                channel,
                text,
                source,
                rev,
            } => {
                let same = self.folder(id)?.at_hand().is_some_and(|i| {
                    i.story.source == source && i.drafts.get(channel).is_some_and(|d| d.rev == rev)
                });
                ensure(same, tr("The draft changed. Review it again."))?;
                return self.act(Action::Write { id, channel, text }, now, home);
            }
            Action::Write { id, channel, text } => {
                ensure(text.chars().count() <= 1_500, tr("The post is too long."))?;
                let d = self.draft(id, channel)?;
                if d.text != text {
                    d.text = text;
                    d.rev += 1;
                    d.edited = true
                }
            }
            Action::Generated { id, channel, text } => {
                ensure(channel < 2, tr("Choose X or Threads."))?;
                let text = text.trim().to_owned();
                ensure(
                    !text.is_empty() && text.chars().count() <= 1_500,
                    tr("The rewrite came back empty or too long."),
                )?;
                ensure(
                    clean(&text),
                    tr("The rewrite included something that must stay hidden, so it wasn't used."),
                )?;
                let d = self.draft(id, channel)?;
                if d.text != text {
                    d.undo = Some((std::mem::take(&mut d.text), d.tone));
                    d.text = text;
                    d.rev += 1;
                    d.edited = false
                }
            }
            Action::Media { id, channel } => {
                let d = self.draft(id, channel)?;
                d.media = !d.media;
                d.rev += 1
            }
            Action::Undo { id, channel } => {
                let d = self.draft(id, channel)?;
                let (text, tone) = d.undo.take().ok_or(tr("Nothing to undo."))?;
                d.text = text;
                d.tone = tone;
                d.edited = true;
                d.rev += 1
            }
            Action::Correct { id, event, body } => {
                let body = body.trim().to_owned();
                ensure(
                    !body.is_empty() && body.chars().count() <= 220 && clean(&body),
                    tr("Leave out private paths and sensitive details."),
                )?;
                ensure(event.len() <= 64, tr("Choose an entry from the list."))?;
                self.folder(id)?
                    .corrections
                    .entry(event)
                    .or_default()
                    .push(Correction { at: now, body })
            }
            Action::Seen { ids } => {
                for id in ids.into_iter().take(200) {
                    if id.len() <= 80 && !self.seen.contains(&id) {
                        self.seen.push(id)
                    }
                }
                if self.seen.len() > 400 {
                    self.seen.drain(..self.seen.len() - 400);
                }
            }
            Action::Opened { id } => {
                if let Some(i) = self.folder(id)?.at_hand_mut() {
                    i.seen = true
                }
            }
            Action::Remove { id } => {
                let before = self.folders.len();
                self.folders.retain(|f| f.id != id);
                ensure(
                    self.folders.len() < before,
                    tr("Couldn't find that project."),
                )?;
                self.board.forget(id);
                self.board.clear_readings();
                for doc in self.channels.values_mut() {
                    let key = id.to_string();
                    let mut changed = false;
                    for field in ["rules", "previous"] {
                        if let Some(projects) = doc["data"]
                            .get_mut(field)
                            .and_then(|r| r.get_mut("projects"))
                            .and_then(serde_json::Value::as_array_mut)
                        {
                            let n = projects.len();
                            projects.retain(|p| p.as_str() != Some(&key));
                            changed |= n != projects.len();
                        }
                    }
                    if let Some(edits) = doc["data"]["edits"].as_object_mut() {
                        let n = edits.len();
                        edits.retain(|_, edit| edit["project"].as_str().is_some_and(|p| p != key));
                        changed |= n != edits.len();
                    }
                    if changed {
                        doc["rev"] = serde_json::Value::from(
                            doc["rev"].as_u64().unwrap_or(0).saturating_add(1),
                        );
                    }
                }
                self.tidy(now)
            }
            Action::PersonaStart {} => {
                self.persona.asked = now;
                self.persona.seen = false;
                // Read what is new first. During setup the history was just read.
                effect.rescan = self.setup == DONE
            }
            Action::PersonaAnswer { axis, answer } => {
                ensure(
                    axis < 4 && answer < 4,
                    tr("Choose an answer from the list."),
                )?;
                ensure(self.persona.asked > 0, tr("Find your work type first."))?;
                // The answer belongs to the sentence shown now.
                let pole = self.persona(now, 0, false).axes[axis].pole;
                self.persona.answers[axis] = answer;
                self.persona.poles[axis] = pole;
                if answer < 2 {
                    self.persona.notes[axis].clear()
                }
            }
            Action::PersonaNote { axis, text } => {
                ensure(axis < 4, tr("Choose an answer from the list."))?;
                let text = text.trim().to_owned();
                ensure(
                    text.chars().count() <= 120 && clean(&text),
                    tr("Keep it under 120 characters, without private details."),
                )?;
                self.persona.notes[axis] = text
            }
            Action::PersonaFocus { id, on } => {
                ensure(
                    self.folders.iter().any(|f| f.id == id && f.on),
                    tr("Couldn't find that project."),
                )?;
                self.persona.focus.retain(|f| *f != id);
                if on {
                    ensure(
                        self.persona.focus.len() < persona::MAX_FOCUS,
                        tr("Choose up to three projects."),
                    )?;
                    self.persona.focus.push(id)
                }
            }
            Action::PersonaIntro { text } => {
                let text = text.trim().to_owned();
                ensure(
                    text.chars().count() <= 160 && clean(&text),
                    tr("Keep it under 160 characters, without private details."),
                )?;
                self.persona.intro = text
            }
            Action::PersonaConfirm {} => {
                ensure(self.persona.asked > 0, tr("Find your work type first."))?;
                self.persona.base = persona::snapshot(&self.persona(now, 0, false));
                self.persona.confirmed = now;
                self.persona.checked = now;
                self.persona.seen = true
            }
            Action::PersonaKeep {} => {
                ensure(self.persona.confirmed > 0, tr("Find your work type first."))?;
                // The person saw what moved. Compare with this from now on.
                self.persona.base = persona::snapshot(&self.persona(now, 0, false));
                self.persona.checked = now
            }
            Action::PersonaSeen {} => self.persona.seen = true,
            Action::ContentMet {} => self.picks.met = true,
            Action::PersonaForget {} => self.persona = Persona::default(),
            Action::Board { change } => self.board.change(change, now)?,
        }
        Ok(effect)
    }

    /// Which of the two commands is still to be switched on by itself: the one
    /// that makes plugins, and the one for the terminal. Both come switched on
    /// once the first setup is finished, and a switch-off is final. What is
    /// left of one that was cut short is cleared first.
    pub fn commands_due(&self) -> [bool; 2] {
        let (w, t) = (&self.workshop, &self.terminal);
        [
            !w.on && !w.settled && w.spots.is_empty(),
            !t.on && !t.settled && t.link.is_empty(),
        ]
        .map(|due| due && self.setup == DONE)
    }

    /// Brings a store saved by an older version up to this one.
    pub fn upgrade(&mut self) {
        if self.schema < 2 {
            // The work type step went in at 4. A finished setup stays finished.
            if self.setup >= PERSONA_STEP {
                self.setup += 1
            }
        }
        if self.schema < 3 {
            for f in &mut self.folders {
                f.rescue()
            }
        }
        if self.schema < 4 {
            self.board.live_posts()
        }
        self.board.offer_week();
        if self.schema < 5 {
            self.board.box_sizes()
        }
        self.schema = SCHEMA
    }

    pub fn resting(&self, hour: i8, minute: i8) -> bool {
        let t = hour as u16 * 60 + minute as u16;
        let (a, b) = (self.quiet_start, self.quiet_end);
        self.quiet
            && if a < b {
                t >= a && t < b
            } else {
                t >= a || t < b
            }
    }

    /// What an app a person made can be told about without opening it.
    pub fn facts(
        &self,
        now: i64,
        offset: i32,
        board: &crate::now::Board,
        limits: &[crate::limits::Gauge],
    ) -> Facts {
        let day = |at: i64| (at + i64::from(offset) * 60).div_euclid(DAY);
        let today = day(now);
        let mut sum = [0u32; 2];
        for f in self.folders.iter().filter(|f| f.on) {
            for s in self.sessions_of(&f.path, now).iter().filter(|s| !s.auto) {
                sum[0] += s
                    .hours
                    .iter()
                    .filter(|(at, _)| day(*at) == today)
                    .map(|(_, seconds)| seconds)
                    .sum::<u32>();
                sum[1] += s
                    .checks
                    .iter()
                    .filter(|(at, passed)| !passed && day(*at) == today)
                    .count() as u32
            }
        }
        let wall = (now + i64::from(offset) * 60).rem_euclid(DAY) / 60;
        let quiet = self.resting((wall / 60) as i8, (wall % 60) as i8);
        facts(now, offset, quiet, board, limits, sum)
    }

    /// The persona reads the same project-scoped, retained turns as the handoff.
    pub fn persona(&self, now: i64, offset: i32, scanning: bool) -> persona::View {
        let scoped = self
            .folders
            .iter()
            .filter(|f| f.on)
            .map(|f| (f, self.sessions_of(&f.path, now)))
            .collect::<Vec<_>>();
        let sources = scoped
            .iter()
            .map(|(f, sessions)| persona::Source {
                id: f.id,
                name: &f.name,
                sessions: sessions.iter().map(Cow::as_ref).collect(),
            })
            .collect::<Vec<_>>();
        persona::view(&self.persona, &sources, now, offset, scanning)
    }

    /// Summaries only. No path, note or session text.
    pub fn export(&self) -> serde_json::Value {
        serde_json::json!(self
            .folders
            .iter()
            .filter(|f| f.on)
            .map(|f| serde_json::json!({
                "name": f.name, "state": f.summary.state.label(), "summary": f.summary.confirmed,
                "observed": f.summary.observed, "unknown": f.summary.unknown,
                "next": f.summary.next, "version": f.ver,
            }))
            .collect::<Vec<_>>())
    }

    /// The days worked on, oldest first: as far as the records go, and further
    /// where a plugin keeps them. A project that is no longer read has none.
    fn past(&self, now: i64, offset: i32) -> Vec<Day> {
        let mut counted = BTreeMap::new();
        for f in self.folders.iter().filter(|f| f.on) {
            let sessions = self.sessions_of(&f.path, now);
            let list = sessions.iter().map(Cow::as_ref);
            days::count(&mut counted, f.id, &f.name, list, offset)
        }
        let on = |row: &days::Row| self.folders.iter().any(|f| f.on && f.id == row.project);
        let mut kept = self.days.clone();
        for d in &mut kept {
            d.rows.retain(on)
        }
        let today = (now + i64::from(offset) * 60).div_euclid(DAY);
        days::join(&kept, counted, today)
    }

    /// Files two open sessions of the same project both edited lately.
    fn overlaps(&self, now: i64, live: &Live) -> Vec<OverlapView> {
        const LATELY: i64 = 6 * 3_600;
        let session = |id: &str| {
            self.kept
                .values()
                .filter_map(|k| k.session.as_ref())
                .find(|s| s.id == id)
        };
        let open: Vec<_> = live
            .now
            .rows
            .iter()
            .filter(|r| r.project > 0)
            .filter_map(|r| Some((r, session(&r.session)?)))
            .collect();
        let mut out = Vec::new();
        for (i, (a, first)) in open.iter().enumerate() {
            for (b, second) in &open[i + 1..] {
                if a.project != b.project || a.session == b.session {
                    continue;
                }
                for t in first.touched.iter().filter(|t| now - t.at < LATELY) {
                    let other = second
                        .touched
                        .iter()
                        .find(|o| o.file == t.file && now - o.at < LATELY);
                    if let Some(other) = other {
                        out.push(OverlapView {
                            file: t.file.clone(),
                            project: a.project,
                            tools: [first.tool, second.tool],
                            titles: [first.title.clone(), second.title.clone()],
                            at: t.at.max(other.at),
                        })
                    }
                }
            }
        }
        out.sort_by_key(|o| std::cmp::Reverse(o.at));
        out.truncate(5);
        out
    }

    /// Short requests a person made over the last week, in one project or in
    /// all the chosen ones.
    fn asked(&self, only: Option<u64>, now: i64, offset: i32) -> Vec<Ask<'_>> {
        let day = |at: i64| (at + offset as i64 * 60).div_euclid(DAY);
        let today = day(now);
        let folders: HashMap<&str, u64> = self
            .folders
            .iter()
            .filter(|f| f.on && only.is_none_or(|id| id == f.id))
            .map(|f| (f.path.as_str(), f.id))
            .collect();
        self.kept
            .values()
            .filter_map(|k| {
                let project = *folders.get(k.root.as_str())?;
                Some((project, k.session.as_ref().filter(|s| !s.auto)?))
            })
            .flat_map(|(project, s)| {
                s.asks.iter().map(move |(at, text)| Ask {
                    project,
                    session: &s.id,
                    at: *at,
                    text,
                })
            })
            .filter(|a| (0..7).contains(&(today - day(a.at))))
            .collect()
    }
    pub fn report(&self, now: i64, offset: i32, home: &str, mut live: Live) -> Report {
        let offset_seconds = offset as i64 * 60;
        let day = |at: i64| (at + offset_seconds).div_euclid(DAY);
        let today = day(now);
        live.facts = match self.paused {
            true => Default::default(),
            false => std::mem::take(&mut live.facts).settled(
                today,
                |id| self.folders.iter().any(|f| f.on && f.id == id),
                self.outside,
            ),
        };
        let chosen: BTreeMap<&str, &Folder> =
            self.folders.iter().map(|f| (f.path.as_str(), f)).collect();
        let mut found: Vec<FoundView> = self
            .found
            .iter()
            .map(|f| FoundView {
                id: found_id(&f.path),
                name: folder_name(&f.path, home),
                path: mask(&f.path, home),
                sessions: f.sessions,
                last: f.last,
                claude: f.claude,
                codex: f.codex,
                on: chosen.get(f.path.as_str()).is_some_and(|c| c.on),
                posts: chosen.get(f.path.as_str()).is_some_and(|c| c.on && c.posts),
            })
            .collect();
        for f in self.folders.iter().filter(|f| f.on) {
            if !self.found.iter().any(|x| x.path == f.path) {
                found.push(FoundView {
                    id: found_id(&f.path),
                    name: f.name.clone(),
                    path: mask(&f.path, home),
                    sessions: 0,
                    last: 0,
                    claude: 0,
                    codex: 0,
                    on: true,
                    posts: f.posts,
                })
            }
        }
        let projects: Vec<ProjectView> =
            self.folders
                .iter()
                .filter(|f| f.on)
                .map(|f| {
                    let local = self.sessions_of(&f.path, now);
                    let sessions: Vec<_> = local.iter().map(Cow::as_ref).collect();
                    let mut rows: Vec<SessionView> = sessions
                        .iter()
                        .map(|s| {
                            // The newest test run among the turns still kept.
                            let tests = s
                                .turns
                                .iter()
                                .filter(|t| rules::tests_of(t) != Tests::None)
                                .max_by_key(|t| (t.checked, t.at))
                                .map_or(Tests::None, rules::tests_of);
                            SessionView {
                                id: s.id.clone(),
                                tool: s.tool,
                                title: s.title.clone(),
                                branch: s.branch.clone(),
                                model: s.model.clone(),
                                started: s.started,
                                ended: s.ended,
                                requests: s.requests,
                                edits: s.edits,
                                commands: s.commands,
                                auto: s.auto,
                                worked: s.worked,
                                week: s
                                    .hours
                                    .iter()
                                    .filter(|(hour, _)| (0..7).contains(&(today - day(*hour))))
                                    .map(|(_, seconds)| i64::from(*seconds))
                                    .sum(),
                                tests,
                                committed: s.turns.iter().any(|t| t.committed),
                                pushed: s.turns.iter().any(|t| t.pushed),
                                deployed: s.turns.iter().any(|t| t.deployed),
                                scope: s.scope,
                                packed: s.packed,
                                helpers: s.helpers,
                            }
                        })
                        .collect();
                    rows.sort_by(|a, b| b.ended.cmp(&a.ended).then_with(|| a.id.cmp(&b.id)));
                    // A project is counted by the sessions a person started. What
                    // scripts ran is counted beside them and folded away.
                    let mut days = [0u32; 7];
                    let mut counts = [0u32; 3];
                    let mut scripted = [0u32; 3];
                    let mut by_tool = [[0u32; 2]; 3];
                    let mut worked = [0i64; 3];
                    for s in &sessions {
                        let age = today - day(s.ended);
                        for (i, span) in PERIODS.iter().enumerate() {
                            if (0..*span).contains(&age) {
                                if s.auto {
                                    scripted[i] += 1
                                } else {
                                    counts[i] += 1;
                                    by_tool[i][(s.tool == Tool::Codex) as usize] += 1
                                }
                            }
                        }
                        if s.auto {
                            continue;
                        }
                        // Time is booked to the day a turn ended on.
                        for (hour, seconds) in &s.hours {
                            let age = today - day(*hour);
                            if (0..7).contains(&age) {
                                days[6 - age as usize] += seconds
                            }
                            for (i, span) in PERIODS.iter().enumerate() {
                                if (0..*span).contains(&age) {
                                    worked[i] += *seconds as i64
                                }
                            }
                        }
                    }
                    let mut fails = [0u32; 7];
                    let mut agreed = [0u32; 2];
                    let mut heat = vec![0u32; 168];
                    let mut loops = Vec::new();
                    for s in sessions.iter().filter(|s| !s.auto) {
                        for (at, passed) in &s.checks {
                            let age = today - day(*at);
                            if !passed && (0..7).contains(&age) {
                                fails[6 - age as usize] += 1
                            }
                        }
                        for at in &s.agreed {
                            if !(0..7).contains(&(today - day(*at))) {
                                continue;
                            }
                            agreed[0] += 1;
                            // The very next test run after agreeing failed.
                            if s.checks.iter().find(|(t, _)| t >= at).is_some_and(|c| !c.1) {
                                agreed[1] += 1
                            }
                        }
                        for (hour, seconds) in &s.hours {
                            if (0..7).contains(&(today - day(*hour))) {
                                let local = hour + offset_seconds;
                                // Day 0 of the epoch was a Thursday. 0 is Monday.
                                let weekday = (local.div_euclid(DAY) + 3).rem_euclid(7);
                                let clock = local.rem_euclid(DAY) / 3_600;
                                heat[(weekday * 24 + clock) as usize] += seconds
                            }
                        }
                        if (0..7).contains(&(today - day(s.ended))) {
                            loops.extend(s.touched.iter().filter(|t| t.rounds >= 3).map(|t| {
                                LoopView {
                                    file: t.file.clone(),
                                    rounds: t.rounds,
                                    edits: t.edits,
                                    at: t.at,
                                    session: s.id.clone(),
                                }
                            }))
                        }
                    }
                    loops.sort_by(|a, b| b.rounds.cmp(&a.rounds).then(b.at.cmp(&a.at)));
                    loops.truncate(5);
                    let asks = asks::repeats(self.asked(Some(f.id), now, offset), REPEATS);
                    let mut events = rules::events(&sessions, usize::MAX);
                    // Preserve an older chosen source and each active session's
                    // latest request even when the project has a long timeline.
                    let mut needed: BTreeSet<&str> = live
                        .now
                        .rows
                        .iter()
                        .filter(|r| r.project == f.id)
                        .map(|r| r.session.as_str())
                        .collect();
                    let mut index = 0;
                    events.retain(|event| {
                        let active = needed.remove(event.session.as_str());
                        index += 1;
                        index <= MAX_EVENTS
                            || active
                            || f.ideas.iter().any(|i| {
                                i.story.source == event.id
                                    || i.basis.iter().any(|b| b.event == event.id)
                            })
                            || f.bookmarks.contains(&event.id)
                            || event.id == f.summary.source
                    });
                    let people = rows.iter().filter(|s| !s.auto).count() as u32;
                    let hand = f.at_hand();
                    let blank = Draft {
                        tone: self.style,
                        ..Draft::default()
                    };
                    let near = if f.part_of == 0 {
                        self.near(f.id)
                    } else {
                        Vec::new()
                    };
                    ProjectView {
                        identity: crate::key(&["project", &mask(&f.path, home)]),
                        id: f.id,
                        name: f.name.clone(),
                        path: mask(&f.path, home),
                        title: f.summary.title.clone(),
                        state: f.summary.state.label(),
                        tone: f.summary.state.tone(),
                        summary: f.summary.confirmed.clone(),
                        observed: f.summary.observed.clone(),
                        unknown: f.summary.unknown.clone(),
                        next: f.summary.next.clone(),
                        found: f.summary.found,
                        at: if f.summary.at > 0 {
                            f.summary.at
                        } else {
                            rows.first().map_or(0, |s| s.ended)
                        },
                        branch: f.summary.branch.clone(),
                        ver: f.ver,
                        count: people,
                        scripted_count: rows.len() as u32 - people,
                        counts,
                        scripted,
                        by_tool,
                        days,
                        star: f.star,
                        bookmarks: f
                            .bookmarks
                            .iter()
                            .filter(|id| events.iter().any(|e| e.id == **id))
                            .cloned()
                            .collect(),
                        metric: f.summary.metric.clone(),
                        later: hand.is_some_and(|i| i.later),
                        sync: f.sync,
                        share: f.share,
                        mcp: f.mcp,
                        note: f.note.clone(),
                        events,
                        story: hand.map(IdeaView::story).unwrap_or_default(),
                        comparison: hand.is_some_and(|i| {
                            !i.approved_metric.is_empty()
                                && i.story
                                    .metric
                                    .as_ref()
                                    .is_some_and(|m| m.id == i.approved_metric)
                        }),
                        idea: hand.map(|i| i.id.clone()).unwrap_or_default(),
                        ideas: f
                            .ideas
                            .iter()
                            .filter(|i| {
                                i.posted == 0
                                    || hand.is_some_and(|h| h.id == i.id)
                                    || promo::week(i.posted, offset) == promo::week(now, offset)
                            })
                            .map(IdeaView::new)
                            .collect(),
                        posts: f.posts,
                        week: f.week(now, offset, self.picks.on),
                        content: f.content.view(now, offset),
                        about: f.about.clone(),
                        part_of: f.part_of,
                        near: near
                            .into_iter()
                            .map(|(path, on)| NearView {
                                id: found_id(&path),
                                name: folder_name(&path, home),
                                path: mask(&path, home),
                                inside: Path::new(&path).starts_with(&f.path),
                                on,
                            })
                            .collect(),
                        suggestion: f.summary.suggestion.clone(),
                        source: f.summary.source.clone(),
                        sessions: rows,
                        drafts: [0, 1].map(|channel| {
                            DraftView::new(hand.map_or(&blank, |i| &i.drafts[channel]), channel)
                        }),
                        worked,
                        corrections: f.corrections.clone(),
                        fails,
                        agreed,
                        heat,
                        loops,
                        asks,
                    }
                })
                .collect();
        let overlaps = self.overlaps(now, &live);
        let today = projects.iter().fold([0u32; 2], |sum, p| {
            [sum[0] + p.days[6], sum[1] + p.fails[6]]
        });
        let facts = facts(now, offset, false, &live.now, &live.limits, today);
        // Counted over every project, so a request made once in each still shows.
        let asks = asks::repeats(self.asked(None, now, offset), REPEATS);
        Report {
            asks,
            overlaps,
            picks: PicksView {
                on: self.picks.on,
                agreed: self.picks.agreed,
                old: self.picks.old(),
                ran: self.picks.ran,
                none: self.picks.none.clone(),
                held: self.picks.held,
                error: self.picks.error.clone(),
                others: self.others(now, offset),
                met: self.picks.met,
            },
            board: self.board.view(&facts),
            // Also with no such plugin on a board: the market shows how one
            // would look with this person's own days.
            past: self.past(now, offset),
            build: env!("CARGO_PKG_VERSION"),
            platform: std::env::consts::OS,
            now,
            offset,
            setup: self.setup,
            done: DONE,
            theme: self.theme.clone(),
            lang: i18n::lang(),
            persona: self.persona(now, offset, live.scanning),
            live,
            found,
            projects,
            settings: Settings {
                sources: self.sources,
                period: self.period,
                retention: self.retention,
                engine: self.engine,
                paused: self.paused,
                login: self.login,
                notify: self.notify,
                quiet: self.quiet,
                quiet_start: self.quiet_start,
                quiet_end: self.quiet_end,
                private_alerts: self.private_alerts,
                reduced_motion: self.reduced_motion,
                personalize: self.personalize,
                style: self.style,
                voice: self.voice.clone(),
                topics: self.topics,
                seen: self.seen.clone(),
                tools: self.tools,
                remote: self.remote,
                expiry: self.expiry,
                card: self.card.clone(),
                scanned: self.scanned,
                auto_update: self.auto_update,
                language: self.language,
                waiting: self.waiting,
                scripted: self.scripted,
                outside: self.outside,
                workshop: self.workshop.tools(),
                terminal: self.terminal.shown(home),
            },
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FoundView {
    pub id: String,
    pub name: String,
    pub path: String,
    pub sessions: u32,
    pub last: i64,
    pub claude: u32,
    pub codex: u32,
    pub on: bool,
    /// Posts are found in it.
    pub posts: bool,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionView {
    pub id: String,
    pub tool: Tool,
    pub title: String,
    pub branch: String,
    pub model: String,
    pub started: i64,
    pub ended: i64,
    pub requests: u32,
    pub edits: u32,
    pub commands: u32,
    /// Started by a script, not by a person. Shown folded.
    pub auto: bool,
    /// Seconds the tool worked, added up over its turns.
    pub worked: i64,
    /// Seconds of that in the last seven days, by the hour they ended in.
    pub week: i64,
    /// How the newest test run ended.
    pub tests: Tests,
    pub committed: bool,
    pub pushed: bool,
    pub deployed: bool,
    pub scope: Scope,
    /// Read from a record the tool had compressed.
    pub packed: bool,
    /// Commands and edits by helpers the session started.
    pub helpers: [u32; 2],
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftView {
    pub text: String,
    pub rev: u32,
    pub media: bool,
    pub tone: u8,
    pub edited: bool,
    pub undo: bool,
    pub limit: usize,
    pub problem: Option<&'static str>,
}
impl DraftView {
    fn new(d: &Draft, channel: usize) -> Self {
        Self {
            text: d.text.clone(),
            rev: d.rev,
            media: d.media,
            tone: d.tone,
            edited: d.edited,
            undo: d.undo.is_some(),
            limit: rules::limit(channel),
            problem: rules::problem(&d.text, channel),
        }
    }
}
/// One post worth writing, as a list shows it.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IdeaView {
    pub id: String,
    pub kind: picks::Kind,
    pub label: &'static str,
    pub title: String,
    pub why: String,
    pub picture: String,
    pub made: i64,
    pub seen: bool,
    pub later: bool,
    /// When it went out, or 0.
    pub posted: i64,
    pub texts: [String; 2],
    /// What was written for places with their own form, by place.
    pub pieces: BTreeMap<String, PieceView>,
    pub basis: Vec<BasisView>,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PieceView {
    pub title: String,
    pub body: String,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BasisView {
    pub event: String,
    pub at: i64,
    pub tool: Tool,
    pub asked: String,
    pub said: String,
}
impl IdeaView {
    fn new(i: &Idea) -> Self {
        Self {
            id: i.id.clone(),
            kind: i.kind,
            label: i.kind.label(),
            title: i.story.title.clone(),
            why: i.why.clone(),
            picture: i.picture.clone(),
            made: i.made,
            seen: i.seen,
            later: i.later,
            posted: i.posted,
            texts: i.drafts.each_ref().map(|d| d.text.clone()),
            pieces: i
                .pieces
                .iter()
                .map(|(place, p)| {
                    (
                        place.clone(),
                        PieceView {
                            title: p.title.clone(),
                            body: p.body.clone(),
                        },
                    )
                })
                .collect(),
            basis: i
                .basis
                .iter()
                .map(|b| BasisView {
                    event: b.event.clone(),
                    at: b.at,
                    tool: b.tool,
                    asked: b.asked.clone(),
                    said: b.said.clone(),
                })
                .collect(),
        }
    }
    fn story(i: &Idea) -> Summary {
        Summary {
            reason: i.kind.label().into(),
            ..i.story.clone()
        }
    }
}
/// A repository that may be a part of a product.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NearView {
    pub id: String,
    pub name: String,
    pub path: String,
    pub inside: bool,
    pub on: bool,
}
/// How the weekly look for content stands.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PicksView {
    pub on: bool,
    pub agreed: i64,
    /// What is passed on changed since: they are asked again.
    pub old: bool,
    pub ran: i64,
    pub none: String,
    pub held: u8,
    pub error: String,
    /// Others may still be asked for this week.
    pub others: bool,
    pub met: bool,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectView {
    pub identity: String,
    pub metric: Option<crate::story::Metric>,
    /// The first record behind the idea on the editor, with its title.
    pub story: Summary,
    pub comparison: bool,
    /// The idea on the editor, or nothing.
    pub idea: String,
    pub ideas: Vec<IdeaView>,
    /// The person chose to find posts in it.
    pub posts: bool,
    /// How it stands this week: the post, one answer and the replies.
    pub week: promo::View,
    /// This week's proposals and what was made.
    pub content: content::View,
    pub about: String,
    /// The product this repository counts to, or 0.
    pub part_of: u64,
    pub near: Vec<NearView>,
    pub source: String,
    pub suggestion: String,
    pub id: u64,
    pub name: String,
    pub path: String,
    pub title: String,
    pub state: &'static str,
    pub tone: &'static str,
    /// What the agent reported, in its own words.
    pub summary: String,
    /// What the record itself shows.
    pub observed: String,
    /// What the record does not hold.
    pub unknown: String,
    /// The next step the tool wrote down, or nothing.
    pub next: String,
    pub found: [bool; 3],
    pub at: i64,
    pub branch: String,
    pub ver: u32,
    /// Sessions a person started.
    pub count: u32,
    /// Sessions a script started.
    pub scripted_count: u32,
    pub counts: [u32; 3],
    pub scripted: [u32; 3],
    pub by_tool: [[u32; 2]; 3],
    /// Seconds the tools worked on each of the last seven days.
    pub days: [u32; 7],
    pub star: bool,
    /// Local, stable event keys only. Never sent to another device.
    pub bookmarks: Vec<String>,
    pub later: bool,
    pub sync: bool,
    pub share: bool,
    pub mcp: bool,
    pub note: String,
    pub events: Vec<Event>,
    pub sessions: Vec<SessionView>,
    pub drafts: [DraftView; 2],
    /// Seconds the tools worked in each period, added up over turns.
    pub worked: [i64; 3],
    pub corrections: BTreeMap<String, Vec<Correction>>,
    /// Failed test runs on each of the last seven days.
    pub fails: [u32; 7],
    /// How often the tools opened by agreeing this week, and how often the
    /// next test run after that failed.
    pub agreed: [u32; 2],
    /// Seconds worked this week by weekday and hour, Monday first.
    pub heat: Vec<u32>,
    /// Files that request after request came back to this week.
    pub loops: Vec<LoopView>,
    /// What the person asked for more than once this week, in their words.
    pub asks: Vec<Repeat>,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoopView {
    pub file: String,
    pub rounds: u32,
    pub edits: u32,
    pub at: i64,
    pub session: String,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OverlapView {
    pub file: String,
    pub project: u64,
    pub tools: [Tool; 2],
    pub titles: [String; 2],
    pub at: i64,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub sources: [bool; 3],
    pub period: u8,
    pub retention: u8,
    pub engine: u8,
    pub paused: bool,
    pub login: bool,
    pub notify: bool,
    pub quiet: bool,
    pub quiet_start: u16,
    pub quiet_end: u16,
    pub private_alerts: bool,
    pub reduced_motion: bool,
    pub personalize: bool,
    pub style: u8,
    pub voice: String,
    pub topics: [bool; 4],
    pub seen: Vec<String>,
    pub tools: [bool; 4],
    pub remote: bool,
    pub expiry: u8,
    pub card: Card,
    pub scanned: i64,
    pub auto_update: bool,
    pub language: u8,
    pub waiting: bool,
    pub scripted: bool,
    pub outside: bool,
    /// Whether plugins can be made from inside Claude Code and Codex.
    pub workshop: [bool; 2],
    pub terminal: Terminal,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    /// Requests made more than once this week over all the projects.
    pub asks: Vec<Repeat>,
    pub build: &'static str,
    pub platform: &'static str,
    pub now: i64,
    pub offset: i32,
    pub setup: u8,
    /// The setup step that means setup is finished.
    pub done: u8,
    pub theme: String,
    pub lang: Lang,
    pub persona: persona::View,
    pub live: Live,
    pub found: Vec<FoundView>,
    pub projects: Vec<ProjectView>,
    pub settings: Settings,
    pub board: board::View,
    /// Every day still known, when a plugin looks back.
    pub past: Vec<Day>,
    pub overlaps: Vec<OverlapView>,
    pub picks: PicksView,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::Turn;

    const HOME: &str = "/Users/example";
    const NOW: i64 = 1_800_000_000;

    fn session(id: &str, ended: i64, report: &str) -> Session {
        Session {
            id: id.into(),
            tool: Tool::Claude,
            branch: "perf/render".into(),
            title: "렌더링 시간 단축".into(),
            model: "sample".into(),
            started: ended - 900,
            ended,
            requests: 3,
            edits: 2,
            commands: 4,
            turns: vec![Turn {
                at: ended - 60,
                asked: "렌더링이 느린 이유를 찾아줘".into(),
                report: report.into(),
                edits: 2,
                commands: 4,
                tested: true,
                ..Turn::default()
            }],
            worked: 600,
            hours: vec![((ended - 60).div_euclid(3_600) * 3_600, 600)],
            ..Session::default()
        }
    }
    fn scanned(path: &str, key: &str, s: Session) -> Scanned {
        Scanned {
            found: vec![Found {
                path: path.into(),
                sessions: 1,
                last: s.ended,
                claude: 1,
                codex: 0,
            }],
            read: vec![(
                key.into(),
                Kept {
                    root: path.into(),
                    size: 10,
                    modified: s.ended,
                    session: Some(s),
                    ..Kept::default()
                },
            )],
            listed: BTreeSet::new(),
            ..Scanned::default()
        }
    }

    #[test]
    fn both_commands_come_switched_on_once_and_stay_off_when_switched_off() {
        let store = |setup, workshop: &str, terminal: &str| Store {
            setup,
            workshop: serde_json::from_str(workshop).unwrap(),
            terminal: serde_json::from_str(terminal).unwrap(),
            ..Store::default()
        };
        // Nothing before the first setup is finished, both right after it.
        let mut new = store(DONE - 1, "{}", "{}");
        assert_eq!(new.commands_due(), [false, false]);
        new.act(Action::Finish {}, NOW, HOME).unwrap();
        assert_eq!(new.commands_due(), [true, true]);
        // What 0.9.0 saved: never touched, and switched on by hand.
        let never = r#"{"on":false,"given":"","spots":[]}"#;
        let hand = r#"{"on":true,"given":"1 en /x","spots":[{"tool":0,"dir":""}]}"#;
        assert_eq!(store(DONE, never, "{}").commands_due(), [true, true]);
        assert_eq!(store(DONE, hand, "{}").commands_due(), [false, true]);
        // Switched off is final, also when the store was saved and read again,
        // and when the setup is gone through once more.
        let off = |w: Workshop, t: Terminal| {
            let text = |v| serde_json::to_string(&v).unwrap();
            store(DONE, &serde_json::to_string(&w).unwrap(), &text(t))
        };
        let mut gone = off(Workshop::off(), Terminal::off());
        assert_eq!(gone.commands_due(), [false, false]);
        gone.act(Action::Restart {}, NOW, HOME).unwrap();
        gone.act(Action::Finish {}, NOW, HOME).unwrap();
        assert_eq!(gone.commands_due(), [false, false]);
        // A switch-off that was cut short is finished first.
        let left = r#"{"on":false,"spots":[{"tool":1,"dir":""}]}"#;
        let link = r#"{"on":false,"link":"/x/vibemon"}"#;
        assert_eq!(store(DONE, left, link).commands_due(), [false, false]);
    }

    #[test]
    fn a_setup_finished_before_the_work_type_step_stays_finished() {
        let up = |schema, setup| {
            let mut s = Store {
                schema,
                setup,
                ..Store::default()
            };
            s.upgrade();
            assert_eq!(s.schema, SCHEMA);
            s.setup
        };
        assert_eq!(up(1, 6), DONE);
        assert_eq!(up(1, 5), 6, "the tone step moved one on");
        assert_eq!(up(1, 4), PERSONA_STEP + 1);
        assert_eq!(up(1, 3), 3);
        assert_eq!(
            up(SCHEMA, PERSONA_STEP),
            PERSONA_STEP,
            "a new store is left alone"
        );
    }

    #[test]
    fn the_work_type_waits_to_be_asked_and_keeps_only_valid_answers() {
        i18n::pin(Lang::En);
        let mut store = Store::default();
        let ids: Vec<u64> = ["a", "b", "c", "d"]
            .iter()
            .map(|n| store.add(&format!("/Users/example/{n}"), HOME))
            .collect();
        let act = |s: &mut Store, a| s.act(a, NOW, HOME);
        assert!(act(&mut store, Action::PersonaAnswer { axis: 0, answer: 1 }).is_err());
        assert_eq!(
            store.report(NOW, 0, HOME, Live::default()).persona.state,
            "idle"
        );

        let effect = act(&mut store, Action::PersonaStart {}).unwrap();
        assert!(!effect.rescan, "setup just read the history");
        assert_eq!(store.persona.asked, NOW);
        store.setup = DONE;
        assert!(act(&mut store, Action::PersonaStart {}).unwrap().rescan);

        assert!(act(&mut store, Action::PersonaAnswer { axis: 4, answer: 1 }).is_err());
        assert!(act(&mut store, Action::PersonaAnswer { axis: 1, answer: 4 }).is_err());
        act(&mut store, Action::PersonaAnswer { axis: 2, answer: 2 }).unwrap();
        act(
            &mut store,
            Action::PersonaNote {
                axis: 2,
                text: " tests before a deploy ".into(),
            },
        )
        .unwrap();
        assert_eq!(store.persona.notes[2], "tests before a deploy");
        act(&mut store, Action::PersonaAnswer { axis: 2, answer: 1 }).unwrap();
        assert!(store.persona.notes[2].is_empty(), "a yes needs no note");
        assert!(act(
            &mut store,
            Action::PersonaIntro {
                // Spelled in two parts so the repository scan does not take it for a real key.
                text: format!("key sk-ant-api03-{}", "a".repeat(40)),
            },
        )
        .is_err());
        assert!(act(
            &mut store,
            Action::PersonaIntro {
                text: "x".repeat(161)
            }
        )
        .is_err());

        for id in &ids[..3] {
            act(&mut store, Action::PersonaFocus { id: *id, on: true }).unwrap();
        }
        assert!(act(
            &mut store,
            Action::PersonaFocus {
                id: ids[3],
                on: true
            }
        )
        .is_err());
        assert!(act(&mut store, Action::PersonaFocus { id: 999, on: true }).is_err());
        assert!(
            act(&mut store, Action::PersonaKeep {}).is_err(),
            "nothing confirmed to keep"
        );
        act(&mut store, Action::PersonaConfirm {}).unwrap();
        assert_eq!(store.persona.confirmed, NOW);
        assert_eq!(store.persona.checked, NOW);
        assert_eq!(
            store.report(NOW, 0, HOME, Live::default()).persona.due,
            NOW + persona::RECHECK
        );
        act(&mut store, Action::PersonaKeep {}).unwrap();
        act(
            &mut store,
            Action::Flag {
                key: "personaShift".into(),
                on: false,
            },
        )
        .unwrap();
        assert!(store.persona.quiet);
        act(&mut store, Action::Remove { id: ids[0] }).unwrap();
        assert_eq!(
            store.persona.focus,
            ids[1..3].to_vec(),
            "a removed project leaves"
        );
        act(&mut store, Action::PersonaForget {}).unwrap();
        assert_eq!(store.persona, Persona::default());
    }

    #[test]
    fn changing_the_language_rewrites_what_the_app_wrote() {
        i18n::pin(Lang::Ko);
        let mut store = Store::default();
        let id = store.add("/Users/example/app", HOME);
        let mut s = session("s1", NOW - 600, "렌더링을 고쳤어요.");
        s.turns[0].tested = false;
        s.turns[0].asked = crate::mask::mask(&format!("API_KEY=sk-{}", "a".repeat(14)), HOME);
        store.absorb(NOW, scanned("/Users/example/app", "k1", s));
        let folder = |st: &Store| st.folders.iter().find(|f| f.id == id).unwrap().clone();
        let before = folder(&store);
        store.system = Lang::Ko;
        store.apply_language(NOW, HOME);
        let read = |st: &mut Store| {
            let tile = &mut st.board.places.get_mut("me").unwrap()[5];
            (tile.read, tile.data) = (NOW, Some(serde_json::json!({ "rows": [] })))
        };
        read(&mut store);
        store.apply_language(NOW, HOME);
        assert_eq!(store.board.places["me"][5].read, NOW);
        assert_eq!(
            before.summary.unknown,
            "기록에 없는 것: 테스트 실행, 커밋, 푸시, 배포 명령."
        );
        assert!(store.kept["k1"].session.as_ref().unwrap().turns[0]
            .asked
            .contains("[가림]"));

        let effect = store
            .act(
                Action::Level {
                    key: "language".into(),
                    value: 1,
                },
                NOW,
                HOME,
            )
            .unwrap();
        assert!(effect.relabel);
        // What a tile kept in the other language is read again.
        let tile = &store.board.places["me"][5];
        assert!(tile.read == 0 && tile.data.is_none());
        let after = folder(&store);
        assert_eq!(
            after.summary.unknown,
            "Not in the record: a test run, a commit, a push, a deploy command."
        );
        assert!(after.ver > before.ver);
        let asked = &store.kept["k1"].session.as_ref().unwrap().turns[0].asked;
        assert!(
            asked.contains("[hidden]") && !asked.contains("[가림]"),
            "{asked}"
        );
        assert_eq!(store.report(NOW, 0, HOME, Live::default()).lang, Lang::En);

        // 0 follows the system again.
        store.system = Lang::Ko;
        store
            .act(
                Action::Level {
                    key: "language".into(),
                    value: 0,
                },
                NOW,
                HOME,
            )
            .unwrap();
        assert_eq!(
            folder(&store).summary.unknown,
            "기록에 없는 것: 테스트 실행, 커밋, 푸시, 배포 명령."
        );
        assert!(store
            .act(
                Action::Level {
                    key: "language".into(),
                    value: 3
                },
                NOW,
                HOME
            )
            .is_err());
    }
    fn ready() -> (Store, u64) {
        let mut store = Store::default();
        let path = format!("{HOME}/work/app");
        store.found = vec![Found {
            path: path.clone(),
            ..Found::default()
        }];
        let id = found_id(&path);
        store.act(Action::Pick { id, on: true }, NOW, HOME).unwrap();
        store.absorb(
            NOW,
            scanned(
                &path,
                "k1",
                session(
                    "s1",
                    NOW - 100,
                    "영상 한 편이 100초에서 57초로 줄었어요. 긴 영상은 아직 확인하지 못했어요.",
                ),
            ),
        );
        let folder = store.folders[0].id;
        (store, folder)
    }

    /// One idea about the only record of `ready`, as a tool would send it.
    fn suggest(store: &mut Store) {
        store.folders[0].posts = true;
        store.folders[0].about = "영상을 빠르게 만들어 주는 도구예요.".into();
        let brief = store.brief(NOW, picks::Ask::Week);
        let reply = serde_json::from_value(serde_json::json!({"ideas": [{
            "product": 1, "kind": "number", "title": "영상 한 편 57초",
            "why": "기다리는 시간은 누구나 아까워해요.", "from": ["r1"],
            "x": "영상 한 편 만드는 데 100초 걸리던 게 57초가 됐어요.",
            "threads": "영상 만들 때 기다리는 시간이 제일 아까웠어요.\n\n한 편에 100초 걸리던 게 57초로 줄었어요.",
            "picture": "전후 비교 화면"}]}))
        .unwrap();
        assert_eq!(store.take_picks(&brief, reply, NOW, HOME), 1);
    }

    #[test]
    fn a_picked_folder_gets_a_summary_and_a_version_but_no_copied_draft() {
        // The expected text below is the Korean wording.
        crate::i18n::pin(crate::i18n::Lang::Ko);
        let (store, id) = ready();
        let report = store.report(NOW, 540, HOME, Live::default());
        assert_eq!(report.projects.len(), 1);
        let p = &report.projects[0];
        assert_eq!(
            (p.id, p.name.as_str(), p.path.as_str()),
            (id, "app", "~/work/app")
        );
        assert_eq!(
            (p.ver, p.count, p.state, p.branch.as_str()),
            (1, 1, "테스트 실행(결과 모름)", "perf/render")
        );
        assert_eq!((p.days[6], p.worked), (600, [600, 600, 600]));
        assert_eq!(p.counts, [1, 1, 1]);
        assert_eq!(p.by_tool[0], [1, 0]);
        assert!(p.summary.contains("57초") && p.summary.contains("아직"));
        assert_eq!(p.observed, "테스트 실행 · 수정 2회");
        assert_eq!(
            p.unknown,
            "기록에 없는 것: 테스트 결과, 커밋, 푸시, 배포 명령."
        );
        assert_eq!((p.next.as_str(), p.found), ("", [true, true, false]));
        // A report is never cut into a post.
        assert!(p.ideas.is_empty() && p.idea.is_empty() && p.story.source.is_empty());
        assert!(p.drafts.iter().all(|d| d.text.is_empty()));
        assert_eq!((p.drafts[0].limit, p.drafts[1].limit), (280, 500));
        assert_eq!(p.events.len(), 1);
        let json = serde_json::to_string(&report).unwrap();
        assert!(!json.contains("/Users/example"), "{json}");
        assert!(report.found[0].on);
    }

    #[test]
    fn what_is_read_on_demand_follows_the_projects_and_the_switches() {
        use crate::readings::{Deploys, Money, Readings, Shipped, Spent, Stand};
        let (mut store, id) = ready();
        let shown = |store: &Store| {
            let spent = |project| Spent {
                project,
                usd: 1.0,
                ..Spent::default()
            };
            let live = Live {
                facts: Readings {
                    money: Money {
                        state: Stand::Ok,
                        day: (NOW + 540 * 60).div_euclid(DAY),
                        rows: vec![spent(id), spent(id + 50)],
                        ..Money::default()
                    },
                    deploys: Deploys {
                        state: Stand::Ok,
                        rows: vec![Shipped {
                            project: id,
                            ..Shipped::default()
                        }],
                    },
                    ..Readings::default()
                },
                ..Live::default()
            };
            let facts = store.report(NOW, 540, HOME, live).live.facts;
            (facts.money.rows.len(), facts.deploys.state)
        };
        let flag = |store: &mut Store, key: &str, on| {
            let key = key.into();
            store
                .act(Action::Flag { key, on }, NOW, HOME)
                .map(|_| ())
                .unwrap()
        };
        store.setup = DONE;
        let plan = store.readable().unwrap();
        assert_eq!(plan.folders, [(id, "/Users/example/work/app".to_owned())]);
        assert_eq!((plan.sources, plan.placed.len()), ([true, true], 0));
        assert_eq!(shown(&store), (1, Stand::Ok));
        // Turned off, nobody outside is asked, and nothing old stays on screen.
        flag(&mut store, "outside", false);
        assert!(
            !store
                .report(NOW, 540, HOME, Live::default())
                .settings
                .outside
        );
        assert_eq!(shown(&store), (1, Stand::Off));
        flag(&mut store, "outside", true);
        // Paused, nothing is opened and nothing is shown.
        flag(&mut store, "paused", true);
        assert!(store.readable().is_none());
        assert_eq!(shown(&store), (0, Stand::Off));
        flag(&mut store, "paused", false);
        // A session from above the projects is told where it belongs.
        let kept = store.kept.values_mut().next().unwrap();
        kept.session.as_mut().unwrap().scope = history::Scope::Above;
        let placed = store.readable().unwrap().placed;
        assert_eq!(placed.values().collect::<Vec<_>>(), [&id]);
        store.setup = 0;
        assert!(store.readable().is_none());
    }

    #[test]
    fn a_session_says_how_long_it_worked_this_week() {
        let (mut store, _) = ready();
        let midnight = (NOW + 540 * 60).div_euclid(DAY) * DAY - 540 * 60;
        let session = store.kept.values_mut().next().unwrap().session.as_mut();
        session.unwrap().hours = vec![
            (midnight - 6 * DAY - 3_600, 1_000),
            (midnight - 6 * DAY, 200),
            (midnight, 30),
        ];
        let row = &store.report(NOW, 540, HOME, Live::default()).projects[0].sessions[0];
        assert_eq!((row.week, row.worked), (230, 600));
    }

    #[test]
    fn ideas_survive_new_sessions_and_a_tone_changes_no_text() {
        // The expected text below is the Korean wording.
        crate::i18n::pin(crate::i18n::Lang::Ko);
        let (mut store, id) = ready();
        let write = |text: &str| Action::Write {
            id,
            channel: 1,
            text: text.into(),
        };
        assert!(
            store.act(write("쓸 곳이 없어요"), NOW, HOME).is_err(),
            "there is no idea to write into"
        );
        suggest(&mut store);
        store.act(write("내가 고친 문장"), NOW, HOME).unwrap();
        let path = store.folders[0].path.clone();
        store.absorb(
            NOW + 10,
            scanned(
                &path,
                "k2",
                session("s2", NOW, "캐시를 다시 쓰도록 바꿨어요."),
            ),
        );
        let f = &store.folders[0];
        assert_eq!(f.ver, 2);
        assert!(f.summary.confirmed.contains("캐시"));
        let idea = f.at_hand().unwrap();
        assert_eq!(idea.drafts[1].text, "내가 고친 문장");
        assert!(idea.drafts[0].text.contains("57초") && idea.drafts[0].rev == 1);
        assert!(store
            .act(Action::Undo { id, channel: 1 }, NOW, HOME)
            .is_err());
        assert!(store.act(write(&"가".repeat(1_501)), NOW, HOME).is_err());
    }

    #[test]
    fn drafts_an_older_version_copied_are_dropped_and_written_ones_are_kept() {
        let old = |edited: bool| {
            let mut s: Store = serde_json::from_value(serde_json::json!({
                "schema": 2, "setup": DONE,
                "folders": [{
                    "id": 1, "path": "/Users/example/a", "name": "a", "on": true, "later": true,
                    "story": {"source": "e1", "title": "크롬에도 열어뒀어요", "at": NOW},
                    "drafts": [
                        {"text": "크롬에도 새 홈페이지를 열어뒀습니다.", "rev": 3},
                        {"text": "내가 쓴 글", "rev": 4, "edited": edited}
                    ],
                    "pitch": "finished", "pitched": 5, "offered": 6, "pin": "x"
                }],
                "board": {"places": {"me": [
                    {"plugin": "post", "span": 2, "scope": "all", "fresh": "night",
                     "read": 9, "data": {"text": "크롬에도 새 홈페이지를 열어뒀습니다."}},
                    {"plugin": "chat", "span": 1, "scope": "all", "fresh": "night",
                     "read": 9, "data": {"rows": []}}
                ]}}
            }))
            .unwrap();
            s.upgrade();
            s
        };
        assert!(old(false).folders[0].ideas.is_empty());
        let kept = old(true);
        let idea = &kept.folders[0].ideas[0];
        assert_eq!(idea.drafts[0].text, "");
        assert_eq!(idea.drafts[1].text, "내가 쓴 글");
        assert!(idea.later && idea.story.source == "e1");
        // Saved and opened again, nothing of the old form comes back.
        let text = serde_json::to_string(&kept).unwrap();
        assert!(!text.contains("홈페이지"), "{text}");
        let tiles = &kept.board.places["me"];
        // The week's tile comes first, once.
        assert_eq!(tiles[0].plugin, "tell");
        assert_eq!((tiles[1].fresh.as_str(), tiles[1].read), ("now", 0));
        assert!(tiles[2].read == 9 && tiles[2].data.is_some());
        let mut again: Store = serde_json::from_str(&text).unwrap();
        again.board.places.get_mut("me").unwrap().remove(0);
        again.upgrade();
        assert_eq!(again.folders[0].ideas.len(), 1);
        assert_eq!(again.board.places["me"].len(), 2, "taken off, it stays off");
    }

    #[test]
    fn stale_writes_and_partial_rewrites_do_not_replace_edited_work() {
        let (mut store, id) = ready();
        suggest(&mut store);
        let view = |s: &Store| s.report(NOW, 0, HOME, Live::default()).projects.remove(0);
        let drafts = |s: &Store| s.folders[0].at_hand().unwrap().drafts.clone();
        let p = view(&store);
        let old = drafts(&store);
        let about = picks::evidence("", &store.folders[0].at_hand().unwrap().basis);
        let pair = || {
            [
                "A shorter render.".to_owned(),
                "I shortened rendering.".to_owned(),
            ]
        };
        assert!(store
            .save_rewrite(
                &p,
                &about,
                [pair()[0].clone(), "Saved 912 minutes.".into()],
                NOW,
                HOME
            )
            .is_err());
        assert_eq!(drafts(&store), old);
        let write = |source: String| Action::SaveDraft {
            id,
            channel: 1,
            text: "My own wording".into(),
            source,
            rev: p.drafts[1].rev,
        };
        assert!(store.act(write("other".into()), NOW, HOME).is_err());
        store.act(write(p.story.source.clone()), NOW, HOME).unwrap();
        assert!(store.act(write(p.story.source.clone()), NOW, HOME).is_err());
        assert!(store.save_rewrite(&p, &about, pair(), NOW, HOME).is_err());
        assert_eq!(drafts(&store)[0], old[0]);
        assert_eq!(drafts(&store)[1].text, "My own wording");
        let current = view(&store);
        store
            .save_rewrite(&current, &about, pair(), NOW, HOME)
            .unwrap();
        assert_eq!(drafts(&store)[1].text, pair()[1]);
    }

    #[test]
    fn a_measurement_goes_on_the_card_only_for_its_own_idea() {
        let (mut store, id) = ready();
        suggest(&mut store);
        let story = store.folders[0].at_hand().unwrap().story.clone();
        let toggle = |metric: &str| Action::Compare {
            id,
            source: story.source.clone(),
            metric: metric.into(),
            on: true,
        };
        let shown = |s: &Store| s.report(NOW, 0, HOME, Live::default()).projects[0].comparison;
        assert!(store.act(toggle("other"), NOW, HOME).is_err());
        assert!(!shown(&store));
        store
            .act(toggle(&story.metric.as_ref().unwrap().id), NOW, HOME)
            .unwrap();
        assert!(shown(&store));
        store.act(Action::Blank { id }, NOW, HOME).unwrap();
        assert!(!shown(&store));
        assert!(store
            .act(toggle(&story.metric.as_ref().unwrap().id), NOW, HOME)
            .is_err());
    }

    #[test]
    fn an_edit_shared_across_two_branches_counts_once_even_after_a_rescan() {
        let (mut store, _) = ready();
        let path = store.folders[0].path.clone();
        let add_key = |s: &mut Session| {
            s.edit_keys = vec!["same-call".into()];
            s.turns[0].edit_keys = s.edit_keys.clone();
        };
        add_key(store.kept.get_mut("k1").unwrap().session.as_mut().unwrap());
        let mut fork = session("branch", NOW - 5, "Updated the icon.");
        add_key(&mut fork);
        store.absorb(NOW, scanned(&path, "k2", fork));
        for _ in 0..2 {
            store.tidy(NOW);
            let p = store
                .report(NOW, 0, HOME, Live::default())
                .projects
                .remove(0);
            assert_eq!(p.sessions.iter().map(|s| s.edits).sum::<u32>(), 3);
            assert_eq!(p.events.iter().map(|t| t.edits).sum::<u32>(), 3);
            assert_eq!(p.events[0].edits, 1);
            assert!(!serde_json::to_string(&p).unwrap().contains("same-call"));
        }
        store.kept.remove("k1");
        store.tidy(NOW);
        let p = store
            .report(NOW, 0, HOME, Live::default())
            .projects
            .remove(0);
        assert_eq!(p.events[0].edits, 2);
    }

    #[test]
    fn recently_copied_logs_and_future_sessions_do_not_create_fresh_work() {
        let (mut store, _) = ready();
        let path = store.folders[0].path.clone();
        let mut stale = scanned(&path, "old", session("old", NOW - 91 * DAY, "Old work."));
        stale.read[0].1.modified = NOW;
        store.absorb(NOW, stale);
        store.absorb(
            NOW,
            scanned(&path, "future", session("future", NOW + DAY, "Tomorrow.")),
        );
        let p = store
            .report(NOW, 0, HOME, Live::default())
            .projects
            .remove(0);
        assert_eq!(p.count, 1);
        assert_eq!(p.counts, [1; 3]);
        assert_eq!(p.events.len(), 1);
        assert_eq!(p.source, p.events[0].id);
        assert!(store.kept["old"].session.is_none());
    }

    #[test]
    fn a_plugin_that_looks_back_keeps_short_days_until_it_goes() {
        let (mut store, project) = ready();
        let later = NOW + 40 * DAY;
        // Nobody looks back: the days in the records show, and none is kept.
        assert_eq!(store.report(NOW, 0, HOME, Live::default()).past.len(), 1);
        store.tidy(NOW);
        assert!(store.days.is_empty());
        store.board.own.push(board::Own {
            id: "diary".into(),
            versions: vec![board::Version {
                html: "<script>payload.pastDays</script>".into(),
                ..Default::default()
            }],
            ..Default::default()
        });
        // The days the records still hold are there at once.
        let now = store.report(NOW, 0, HOME, Live::default()).past;
        assert_eq!((now.len(), now[0].rows[0].project), (1, project));
        assert_eq!(now[0].rows[0].seconds, 600);
        store.tidy(NOW);
        store.tidy(later);
        assert!(store.kept.is_empty());
        let saved = serde_json::to_string(&store).unwrap();
        let mut store: Store = serde_json::from_str(&saved).unwrap();
        assert_eq!(store.report(later, 0, HOME, Live::default()).past, now);
        // Told not to, it goes back only as far as the records do.
        let mut brief = store.clone();
        brief.board.own[0].brief = true;
        brief.tidy(later);
        assert!(brief
            .report(later, 0, HOME, Live::default())
            .past
            .is_empty());
        // A project that is no longer read leaves nothing behind.
        let mut gone = store.clone();
        gone.act(Action::Remove { id: project }, later, HOME)
            .unwrap();
        assert!(gone.report(later, 0, HOME, Live::default()).past.is_empty());
        gone.tidy(later);
        assert!(gone.days.is_empty());
        store.board.own.clear();
        store.tidy(later);
        assert!(store.days.is_empty());
    }

    #[test]
    fn retention_and_folder_choices_delete_stored_sessions() {
        let (mut store, id) = ready();
        assert_eq!(store.kept.len(), 1);
        store
            .act(
                Action::Level {
                    key: "retention".into(),
                    value: 0,
                },
                NOW + 8 * DAY,
                HOME,
            )
            .unwrap();
        assert!(store.kept.is_empty());
        assert_eq!(store.period, 0);
        let (mut store, _) = ready();
        let found = found_id(&store.folders[0].path);
        store
            .act(
                Action::Pick {
                    id: found,
                    on: false,
                },
                NOW,
                HOME,
            )
            .unwrap();
        assert!(store.kept.is_empty());
        assert!(store
            .report(NOW, 0, HOME, Live::default())
            .projects
            .is_empty());
        assert!(store
            .act(
                Action::Mark {
                    id,
                    key: "star".into(),
                    on: true
                },
                NOW,
                HOME
            )
            .is_err());
    }

    #[test]
    fn text_a_coding_tool_wrote_can_be_undone_and_is_checked() {
        let (mut store, id) = ready();
        suggest(&mut store);
        let before = store.report(NOW, 540, HOME, Live::default()).projects[0].drafts[0]
            .text
            .clone();
        let generated = |text: &str| Action::Generated {
            id,
            channel: 0,
            text: text.into(),
        };
        store
            .act(
                generated("  렌더링이 100초에서 57초로 줄었어요.  "),
                NOW,
                HOME,
            )
            .unwrap();
        let d = &store.report(NOW, 540, HOME, Live::default()).projects[0].drafts[0];
        assert_eq!(d.text, "렌더링이 100초에서 57초로 줄었어요.");
        assert!(d.undo && !d.edited);
        assert!(store
            .act(generated("키는 sk-abcdefghijklmnop"), NOW, HOME)
            .is_err());
        assert!(store.act(generated("   "), NOW, HOME).is_err());
        store
            .act(Action::Undo { id, channel: 0 }, NOW, HOME)
            .unwrap();
        let d = &store.report(NOW, 540, HOME, Live::default()).projects[0].drafts[0];
        assert_eq!(d.text, before);
    }

    #[test]
    fn gated_and_invalid_settings_are_refused() {
        let (mut store, id) = ready();
        let level = |key: &str, value| Action::Level {
            key: key.into(),
            value,
        };
        assert!(store.act(level("engine", 3), NOW, HOME).is_err());
        store.act(level("engine", 2), NOW, HOME).unwrap();
        assert_eq!(store.engine, 2);
        assert!(store
            .act(
                Action::Flag {
                    key: "remote".into(),
                    on: true
                },
                NOW,
                HOME
            )
            .is_err());
        assert!(store
            .act(
                Action::Slot {
                    key: "sources".into(),
                    index: 2,
                    on: true
                },
                NOW,
                HOME
            )
            .is_err());
        assert!(store
            .act(
                Action::Theme {
                    name: "neon".into()
                },
                NOW,
                HOME
            )
            .is_err());
        assert!(store
            .act(
                Action::Mark {
                    id,
                    key: "share".into(),
                    on: true
                },
                NOW,
                HOME
            )
            .is_err());
        let body = format!("경로는 {HOME}/secret 이에요");
        assert!(store
            .act(
                Action::Correct {
                    id,
                    event: "e".into(),
                    body
                },
                NOW,
                HOME
            )
            .is_err());
        store
            .act(
                Action::Correct {
                    id,
                    event: "e".into(),
                    body: "한 편만 잰 값이에요".into(),
                },
                NOW,
                HOME,
            )
            .unwrap();
        assert_eq!(store.folders[0].corrections["e"].len(), 1);
        let effect = store
            .act(
                Action::Flag {
                    key: "login".into(),
                    on: true,
                },
                NOW,
                HOME,
            )
            .unwrap();
        assert_eq!(effect.autostart, Some(true));
        assert!(store.act(level("period", 2), NOW, HOME).unwrap().rescan);
        assert_eq!(store.retention, 2);
        assert!(serde_json::from_str::<Action>(r#"{"op":"finish","extra":1}"#).is_err());
        let saved = serde_json::to_string(&store).unwrap();
        assert_eq!(serde_json::from_str::<Store>(&saved).unwrap(), store);
        assert_eq!(
            serde_json::from_str::<Store>("{}").unwrap(),
            Store::default()
        );
    }

    #[test]
    fn export_holds_summaries_only() {
        let (mut store, id) = ready();
        store
            .act(
                Action::Note {
                    id,
                    text: "비밀 메모".into(),
                },
                NOW,
                HOME,
            )
            .unwrap();
        let out = store.export().to_string();
        assert!(out.contains("57초") && !out.contains("비밀 메모") && !out.contains("work/app"));
    }
}
