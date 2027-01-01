//! Reads the session files Claude Code and Codex already keep on this machine.
//! The formats are not a published contract, so every field is optional and a
//! row that does not fit is skipped rather than failing the file.
//!
//! What a session is said to have done comes from the record's own fields
//! where it has them: who sent a request, how long a turn took, how a command
//! ended. Nothing is guessed from the wording of a reply.
use crate::{
    asks,
    cmd::{self, Kinds},
    i18n::tr,
    mask::{clip, mask, tidy},
};
use serde::{
    de::{IgnoredAny, MapAccess, SeqAccess, Visitor},
    Deserialize, Deserializer, Serialize,
};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fmt, fs,
    io::{BufRead, BufReader, Read},
    marker::PhantomData,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

/// Raised when the reading rules change, so files read under older rules are
/// read again.
pub const RULES: u32 = 6;

const ASKED: usize = 260;
const REPORT: usize = 900;
const RECAP: usize = 400;
/// How many requests every session keeps, and how many a long one may keep
/// while they are fresh. The weekly reading looks at the fresh ones: with only
/// the newest few, most of a long session's week was never read.
const KEEP: usize = 8;
const LONG: usize = 60;
const FRESH: i64 = 8 * 86_400;
/// How many files, test runs and agreements one session keeps.
const TOUCHED: usize = 24;
const CHECKS: usize = 240;
/// How many short requests one session keeps, newest kept first.
const ASKS: usize = 240;
const HEAD: u64 = 4 * 1024 * 1024;
/// A pause between two rows longer than this is the person being away, not
/// the tool working. Used only where a turn has no recorded duration.
const PAUSE: i64 = 300;
/// A queued request and the row written when it is taken up are one request
/// when they start alike and are this close.
const SAME_REQUEST: i64 = 900;
/// A session started outside any repository belongs to the one repository
/// that holds this share of its edits and commands.
const SHARE: f64 = 0.8;

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub enum Tool {
    #[default]
    #[serde(rename = "Claude Code")]
    Claude,
    Codex,
}

/// History folders found for this user. A tool keeps one per account profile.
#[derive(Clone, Debug, Default)]
pub struct Roots {
    pub home: PathBuf,
    pub claude: Vec<PathBuf>,
    pub codex: Vec<PathBuf>,
}
impl Roots {
    pub fn discover(home: &Path, env: impl Fn(&str) -> Option<String>) -> Self {
        let mut claude = BTreeSet::new();
        let mut codex = BTreeSet::new();
        if let Some(dir) = env("CLAUDE_CONFIG_DIR").filter(|v| !v.is_empty()) {
            claude.insert(PathBuf::from(dir));
        }
        if let Some(dir) = env("CODEX_HOME").filter(|v| !v.is_empty()) {
            codex.insert(PathBuf::from(dir));
        }
        claude.insert(home.join(".config").join("claude"));
        if let Ok(entries) = fs::read_dir(home) {
            for entry in entries.flatten() {
                let name = entry.file_name();
                let name = name.to_string_lossy();
                if name == ".claude" || name.starts_with(".claude-") {
                    claude.insert(entry.path());
                }
                if name == ".codex" || name.starts_with(".codex-") {
                    codex.insert(entry.path());
                }
            }
        }
        Self {
            home: home.to_path_buf(),
            claude: claude
                .into_iter()
                .filter(|p| p.join("projects").is_dir())
                .collect(),
            codex: codex
                .into_iter()
                .filter(|p| p.join("sessions").is_dir())
                .collect(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileRef {
    pub path: PathBuf,
    pub tool: Tool,
    pub size: u64,
    pub modified: i64,
}
impl FileRef {
    /// A name for the file that stays the same when the tool compresses it.
    pub fn key(&self) -> String {
        let path = self.path.to_string_lossy();
        crate::key(&[path.strip_suffix(".zst").unwrap_or(&path)])
    }
    /// True when the tool has compressed this record.
    pub fn packed(&self) -> bool {
        packed(&self.path)
    }
}
fn packed(path: &Path) -> bool {
    path.extension().is_some_and(|x| x == "zst")
}

/// A session file and the folder it was started in: the repository around
/// that folder when there is one.
#[derive(Clone, Debug)]
pub struct Entry {
    pub file: FileRef,
    pub root: PathBuf,
}

pub(crate) fn stat(path: &Path, tool: Tool, since: i64) -> Option<FileRef> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    let modified = meta
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_secs() as i64;
    (modified >= since).then(|| FileRef {
        path: path.to_path_buf(),
        tool,
        size: meta.len(),
        modified,
    })
}
pub(crate) fn jsonl(dir: &Path, also_packed: bool) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            let name = p.file_name().unwrap_or_default().to_string_lossy();
            name.ends_with(".jsonl") || (also_packed && name.ends_with(".jsonl.zst"))
        })
        .collect();
    out.sort();
    out
}
pub(crate) fn folders(dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| e.path())
        .collect();
    out.sort();
    out
}

/// The nearest folder that holds a repository, or nothing when there is none.
/// The search never leaves the home folder.
pub fn repository(cwd: &Path, home: &Path) -> Option<PathBuf> {
    let inside = cwd.starts_with(home);
    for at in cwd.ancestors() {
        if at == home || at.parent().is_none() || (inside && !at.starts_with(home)) {
            break;
        }
        if at.join(".git").exists() {
            return Some(at.to_path_buf());
        }
    }
    None
}

/// The nearest folder that holds a repository, or the folder itself.
pub fn project_root(cwd: &Path, home: &Path) -> PathBuf {
    repository(cwd, home).unwrap_or_else(|| cwd.to_path_buf())
}

/// The repository a linked working tree belongs to, or the folder itself.
/// A working tree is the same project checked out a second time.
pub fn main_repository(root: &Path) -> PathBuf {
    let own = || root.to_path_buf();
    let Ok(pointer) = fs::read_to_string(root.join(".git")) else {
        return own();
    };
    let Some(target) = pointer.trim().strip_prefix("gitdir:") else {
        return own();
    };
    let target = Path::new(target.trim());
    let target = if target.is_absolute() {
        target.to_path_buf()
    } else {
        root.join(target)
    };
    // <repository>/.git/worktrees/<name>
    let mut up = target.ancestors();
    match (up.nth(1), up.next(), up.next()) {
        (Some(trees), Some(git), Some(main))
            if trees.file_name().is_some_and(|n| n == "worktrees")
                && git.file_name().is_some_and(|n| n == ".git") =>
        {
            // Git writes C:/work/app on Windows. Projects are known by the
            // way Windows writes it, so the separators are put right.
            main.components().collect()
        }
        _ => own(),
    }
}

/// Lists session files changed since `since` with the folder each was started
/// in. Only the first rows of a file are read here.
pub fn index(roots: &Roots, since: i64) -> Vec<Entry> {
    let mut out = Vec::new();
    for root in &roots.claude {
        for dir in folders(&root.join("projects")) {
            let files: Vec<FileRef> = jsonl(&dir, false)
                .iter()
                .filter_map(|p| stat(p, Tool::Claude, since))
                .collect();
            let Some(newest) = files.iter().max_by_key(|f| f.modified) else {
                continue;
            };
            let Some(cwd) = launch_folder(newest) else {
                continue;
            };
            let project = project_root(Path::new(&cwd), &roots.home);
            out.extend(files.into_iter().map(|file| Entry {
                file,
                root: project.clone(),
            }));
        }
    }
    for root in &roots.codex {
        for year in folders(&root.join("sessions")) {
            for month in folders(&year) {
                for day in folders(&month) {
                    for path in jsonl(&day, true) {
                        let Some(file) = stat(&path, Tool::Codex, since) else {
                            continue;
                        };
                        if let Some(cwd) = launch_folder(&file) {
                            out.push(Entry {
                                root: project_root(Path::new(&cwd), &roots.home),
                                file,
                            });
                        }
                    }
                }
            }
        }
    }
    out
}

/// The record files of the helpers a Claude Code session started. They sit
/// in a folder named after the session.
pub fn helper_files(session: &Path) -> Vec<FileRef> {
    fn walk(dir: &Path, depth: u8, out: &mut Vec<FileRef>) {
        for path in jsonl(dir, false) {
            out.extend(stat(&path, Tool::Claude, 0))
        }
        if depth > 0 {
            for sub in folders(dir) {
                walk(&sub, depth - 1, out)
            }
        }
    }
    let mut out = Vec::new();
    if session.extension().is_some_and(|x| x == "jsonl") {
        walk(&session.with_extension("").join("subagents"), 4, &mut out)
    }
    out
}

/// Reads one compressed frame after another until the file ends.
struct Frames {
    current: Option<
        ruzstd::decoding::StreamingDecoder<BufReader<fs::File>, ruzstd::decoding::FrameDecoder>,
    >,
}
impl Read for Frames {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        loop {
            let Some(decoder) = self.current.as_mut() else {
                return Ok(0);
            };
            let n = decoder.read(buf)?;
            if n > 0 || buf.is_empty() {
                return Ok(n);
            }
            let mut source = self.current.take().expect("checked above").into_inner();
            if source.fill_buf()?.is_empty() {
                return Ok(0);
            }
            self.current = ruzstd::decoding::StreamingDecoder::new(source).ok();
        }
    }
}

pub(crate) fn lines(path: &Path, limit: Option<u64>) -> Option<impl Iterator<Item = String>> {
    let file = fs::File::open(path).ok()?;
    let plain: Box<dyn Read> = if packed(path) {
        let source = BufReader::with_capacity(1 << 16, file);
        Box::new(Frames {
            current: Some(ruzstd::decoding::StreamingDecoder::new(source).ok()?),
        })
    } else {
        Box::new(file)
    };
    let reader: Box<dyn Read> = match limit {
        Some(n) => Box::new(plain.take(n)),
        None => plain,
    };
    let mut reader = BufReader::with_capacity(1 << 16, reader);
    let mut buf = Vec::new();
    Some(std::iter::from_fn(move || loop {
        buf.clear();
        match reader.read_until(b'\n', &mut buf) {
            Ok(0) | Err(_) => return None,
            Ok(_) => {
                let line = String::from_utf8_lossy(&buf);
                let line = line.trim();
                if !line.is_empty() {
                    return Some(line.to_owned());
                }
            }
        }
    }))
}

pub(crate) fn launch_folder(file: &FileRef) -> Option<String> {
    for line in lines(&file.path, Some(HEAD))?.take(400) {
        let cwd = match file.tool {
            Tool::Claude => serde_json::from_str::<ClaudeRow>(&line)
                .ok()
                .and_then(|r| r.cwd.0),
            Tool::Codex => serde_json::from_str::<CodexRow>(&line)
                .ok()
                .and_then(|r| r.payload)
                .and_then(|p| p.cwd.0),
        };
        if let Some(cwd) = cwd.filter(|c| !c.is_empty()) {
            return Some(cwd);
        }
    }
    None
}

/// How the last test run of a turn ended, as far as the record shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Tests {
    /// No test command ran.
    #[default]
    None,
    Passed,
    Failed,
    /// A test command ran. The record does not show how it ended.
    Ran,
}
impl From<cmd::Outcome> for Tests {
    fn from(outcome: cmd::Outcome) -> Self {
        match outcome {
            cmd::Outcome::Pass => Tests::Passed,
            cmd::Outcome::Fail => Tests::Failed,
            cmd::Outcome::Unknown => Tests::Ran,
        }
    }
}

/// One request and what the tool reported back. Text is masked and clipped.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Turn {
    pub at: i64,
    pub asked: String,
    pub report: String,
    pub edits: u32,
    /// Digests, never the provider's IDs. Used only in the local store to
    /// recognize identical tool calls copied into a forked conversation.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub edit_keys: Vec<String>,
    pub commands: u32,
    /// A test command ran. `tests` says how it ended.
    pub tested: bool,
    pub committed: bool,
    /// A deploy command ran and its result was not an error.
    pub deployed: bool,
    /// `git push` ran and its result was not an error. A push is not a deploy.
    pub pushed: bool,
    pub tests: Tests,
    /// When the result behind `tests` was recorded.
    pub checked: i64,
    /// Seconds the tool worked on this request.
    pub took: u32,
    /// No end of the turn was recorded after its last row. It may still be
    /// running, so its last words are not a closing report yet.
    pub open: bool,
}
impl Turn {
    fn work(&self) -> bool {
        !self.report.is_empty()
            && (self.edits > 0 || self.commands > 0 || self.report.chars().count() > 200)
    }
}

/// Where a session's work happened, relative to the folder it counts under.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Scope {
    /// Started inside this project.
    #[default]
    Own,
    /// Started in a folder above, with most of its work in one project.
    Above,
    /// Started in a folder above, with work spread over several projects.
    Mixed,
    /// Started outside any project and changed nothing inside one.
    Outside,
}

/// A file a session edited, by its name alone.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Touch {
    pub file: String,
    /// How many requests came back to this file.
    pub rounds: u32,
    pub edits: u32,
    pub at: i64,
}

/// Join a live seat to its history without returning its raw provider identifier.
pub fn session_key(tool: Tool, id: &str) -> String {
    crate::key(&[
        match tool {
            Tool::Claude => "claude",
            Tool::Codex => "codex",
        },
        id,
    ])
}

/// The part of a session that stays on this machine after reading.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Session {
    pub id: String,
    pub tool: Tool,
    pub branch: String,
    pub title: String,
    pub model: String,
    pub started: i64,
    pub ended: i64,
    /// Requests a person sent that the tool took up.
    pub requests: u32,
    pub edits: u32,
    /// Digests, never the provider's IDs. Used only in the local store to
    /// recognize identical tool calls copied into a forked conversation.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub edit_keys: Vec<String>,
    pub commands: u32,
    pub turns: Vec<Turn>,
    /// Started by a script or another tool, not typed by a person.
    pub auto: bool,
    /// Seconds the tool worked, added up over its turns.
    pub worked: i64,
    /// Seconds worked by the hour the turn ended in: (hour start, seconds).
    pub hours: Vec<(i64, u32)>,
    /// What the tool wrote for the person coming back, when nothing was
    /// asked after it. Empty otherwise.
    pub recap: String,
    pub recap_at: i64,
    pub scope: Scope,
    /// Commands and edits made by helpers the session started.
    pub helpers: [u32; 2],
    /// Read from a record the tool had compressed.
    pub packed: bool,
    /// Files this session edited, most often returned to first.
    pub touched: Vec<Touch>,
    /// When a test run ended, and whether it passed.
    pub checks: Vec<(i64, bool)>,
    /// When the tool opened a reply by agreeing with the person.
    pub agreed: Vec<i64>,
    /// Short requests, masked, to count what is asked again and again. Kept
    /// on this computer only.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub asks: Vec<(i64, String)>,
}

/// What one helper's record adds to its session.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Helper {
    pub commands: u32,
    pub edits: u32,
    pub marks: Vec<Mark>,
}
/// A command a helper ran that matters to a summary.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Mark {
    pub at: i64,
    pub tests: Tests,
    pub committed: bool,
    pub pushed: bool,
    pub deployed: bool,
}

impl Session {
    /// Adds what helpers did. Applying the same helpers again changes nothing.
    pub fn with_helpers<'a>(&mut self, helpers: impl Iterator<Item = &'a Helper>) {
        self.helpers = [0, 0];
        for helper in helpers {
            self.helpers[0] += helper.commands;
            self.helpers[1] += helper.edits;
            for mark in &helper.marks {
                let Some(turn) = self.turns.iter_mut().rev().find(|t| t.at <= mark.at) else {
                    continue;
                };
                turn.committed |= mark.committed;
                turn.pushed |= mark.pushed;
                turn.deployed |= mark.deployed;
                if mark.tests != Tests::None && mark.at >= turn.checked {
                    turn.tested = true;
                    turn.tests = mark.tests;
                    turn.checked = mark.at
                }
            }
        }
    }
}

/// A command whose result is still to come.
struct Call {
    turn: usize,
    kinds: Kinds,
    at: i64,
}
/// What a command's result row says.
#[derive(Default)]
struct Outcome<'a> {
    error: bool,
    exit: Option<i64>,
    hidden_failure: bool,
    interrupted: bool,
    background: bool,
    tail: &'a str,
}
impl Outcome<'_> {
    fn tests(&self) -> Tests {
        cmd::outcome(&cmd::Result {
            exit: if self.error { Some(1) } else { self.exit },
            hidden_failure: self.hidden_failure,
            interrupted: self.interrupted,
            background: self.background,
            tail: self.tail,
        })
        .into()
    }
    /// The command ran to its end without an error.
    fn clean(&self) -> bool {
        !self.error
            && !self.interrupted
            && !self.background
            && !self.hidden_failure
            && self.exit.is_none_or(|code| code == 0)
    }
}

struct Draft {
    turn: Turn,
    /// Written as a request row, so it can turn out to be a request that was
    /// withdrawn before the tool answered.
    typed: bool,
    start: String,
}

#[derive(Default)]
struct Builder {
    id: Option<String>,
    branch: Option<String>,
    title: [Option<String>; 3],
    model: Option<String>,
    started: i64,
    ended: i64,
    turns: Vec<Draft>,
    open: bool,
    auto: Option<bool>,
    recap: Option<(String, i64)>,
    hours: BTreeMap<i64, u32>,
    /// Time accounting for the open turn.
    last: Option<i64>,
    gap: i64,
    timed: bool,
    calls: HashMap<String, Call>,
    /// The conversation tree: for each row, the request it sits under
    /// (1-based, 0 for none), and for each request, the one above it.
    under: HashMap<String, u32>,
    above: Vec<u32>,
    answered: Vec<bool>,
    /// Edits and commands by the folder they touched.
    work: BTreeMap<PathBuf, u32>,
    launch: Option<String>,
    /// Edited files by full path: the last request that touched them, the
    /// number of requests that did, the number of edits and when.
    touched: BTreeMap<PathBuf, (usize, u32, u32, i64)>,
    checks: Vec<(i64, bool)>,
    agreed: Vec<i64>,
}

/// Openings that hand the point to the person, in the languages the tools
/// answer in here. Only the first words of a reply are looked at.
const AGREEING: &[&str] = &[
    "you're right",
    "you are right",
    "you're absolutely right",
    "you are absolutely right",
    "good catch",
    // i18n-ok-start: these match what agents write, not what the app says.
    "맞습니다",
    "맞아요",
    "네, 맞",
    "네 말이 맞",
    "말씀이 맞",
    "말씀하신 대로",
    "말씀하신 게 맞",
    "지적이 맞",
    // i18n-ok-end
];
fn agrees(text: &str) -> bool {
    let start: String = text
        .chars()
        .take(60)
        .collect::<String>()
        .to_lowercase()
        .replace('\u{2019}', "'");
    AGREEING
        .iter()
        .any(|a| start.find(a).is_some_and(|at| at <= 24))
}

/// The first letters of a request with the spaces taken out.
fn start_of(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_whitespace())
        .take(20)
        .collect()
}

impl Builder {
    fn seen(&mut self, at: Option<i64>) {
        if let Some(at) = at {
            if self.started == 0 || at < self.started {
                self.started = at
            }
            self.ended = self.ended.max(at);
        }
    }
    /// Counts the time between two rows of an open turn as work, unless the
    /// gap is a pause.
    fn tick(&mut self, at: Option<i64>) {
        let Some(at) = at else { return };
        if let Some(prev) = self.last.filter(|_| self.open) {
            if (0..PAUSE).contains(&(at - prev)) {
                self.gap += at - prev
            }
        }
        self.last = Some(at);
    }
    /// Books seconds of work to the open turn and to the hour it ended in.
    fn spend(&mut self, at: Option<i64>, seconds: f64) {
        if !seconds.is_finite() || seconds <= 0.0 {
            return;
        }
        let seconds = seconds.min(7.0 * 86_400.0).round() as u32;
        if let Some(turn) = self.turn() {
            turn.took = turn.took.saturating_add(seconds)
        }
        let at = at.or(self.last).unwrap_or(self.ended);
        let hour = self.hours.entry(at.div_euclid(3_600) * 3_600).or_default();
        *hour = hour.saturating_add(seconds);
    }
    /// A recorded turn duration. Rows after it start counting again.
    fn timed(&mut self, at: Option<i64>, seconds: f64) {
        self.spend(at, seconds);
        self.timed = true;
        self.gap = 0;
    }
    fn close(&mut self) {
        if self.open && !self.timed && self.gap > 0 {
            self.spend(self.last, self.gap as f64)
        }
        self.gap = 0;
        self.timed = false;
    }
    /// True when this request is the queued or taken-up copy of one that is
    /// already a turn.
    fn repeats(&self, text: &str, at: Option<i64>, typed: bool) -> bool {
        let start = start_of(text);
        let at = at.unwrap_or(self.ended);
        self.turns
            .iter()
            .rev()
            .take(12)
            .any(|d| d.typed != typed && d.start == start && (at - d.turn.at).abs() < SAME_REQUEST)
    }
    /// Starts a turn and returns its 1-based number.
    fn ask(&mut self, text: &str, at: Option<i64>, home: &str, typed: bool) -> u32 {
        // The turn before ends at its last row, not when the person came back.
        self.close();
        if at.is_some() {
            self.last = at
        }
        // Anything written for a person coming back is about earlier work.
        self.recap = None;
        self.turns.push(Draft {
            turn: Turn {
                at: at.unwrap_or(self.ended),
                asked: clip(&mask(text, home), ASKED),
                ..Turn::default()
            },
            typed,
            start: start_of(text),
        });
        self.above.push(0);
        self.answered.push(false);
        self.open = true;
        self.turns.len() as u32
    }
    /// Records that the tool replied under request `under`, and so under
    /// every request above it.
    fn reply(&mut self, mut under: u32) {
        while under != 0 && !self.answered[under as usize - 1] {
            self.answered[under as usize - 1] = true;
            under = self.above[under as usize - 1]
        }
    }
    fn turn(&mut self) -> Option<&mut Turn> {
        if self.open {
            self.turns.last_mut().map(|d| &mut d.turn)
        } else {
            None
        }
    }
    fn say(&mut self, text: &str, home: &str) {
        let text = text.trim();
        if text.is_empty() || text.starts_with("API Error") {
            return;
        }
        if self.open && self.agreed.len() < CHECKS && agrees(text) {
            self.agreed.push(self.last.unwrap_or(self.ended))
        }
        if let Some(turn) = self.turn() {
            turn.report = tidy(&mask(text, home), REPORT);
        }
    }
    /// A command started. What it did is settled when its result arrives.
    fn run(&mut self, id: Option<String>, command: &str, at: Option<i64>, cwd: Option<&Path>) {
        if !self.open {
            return;
        }
        let index = self.turns.len() - 1;
        let at = at.unwrap_or(self.ended);
        let kinds = cmd::kinds(command);
        let turn = &mut self.turns[index].turn;
        turn.commands += 1;
        if kinds.test {
            // The newest run decides. Until its result is in, it is unknown.
            turn.tested = true;
            turn.tests = Tests::Ran;
            turn.checked = at
        }
        if let (true, Some(id)) = (kinds.any(), id) {
            self.calls.insert(
                id,
                Call {
                    turn: index,
                    kinds,
                    at,
                },
            );
        }
        if let Some(cwd) = cwd {
            *self.work.entry(cwd.to_path_buf()).or_default() += 1
        }
    }
    /// A command that came with its result.
    fn ran(&mut self, command: &str, at: Option<i64>, cwd: Option<&Path>, outcome: &Outcome) {
        let id = "\u{0}now".to_owned();
        self.run(Some(id.clone()), command, at, cwd);
        self.settle(&id, at, outcome)
    }
    fn settle(&mut self, id: &str, at: Option<i64>, outcome: &Outcome) {
        let Some(call) = self.calls.remove(id) else {
            return;
        };
        let at = at.unwrap_or(call.at).max(call.at);
        let turn = &mut self.turns[call.turn].turn;
        if call.kinds.test && at >= turn.checked {
            turn.tests = outcome.tests();
            turn.checked = at;
            let passed = match turn.tests {
                Tests::Passed => Some(true),
                Tests::Failed => Some(false),
                _ => None,
            };
            if let Some(passed) = passed.filter(|_| self.checks.len() < CHECKS) {
                self.checks.push((at, passed))
            }
        }
        let turn = &mut self.turns[call.turn].turn;
        if outcome.clean() {
            turn.committed |= call.kinds.commit;
            turn.pushed |= call.kinds.push;
            turn.deployed |= call.kinds.deploy
        }
    }
    fn edit(&mut self, files: u32, paths: &[&Path]) {
        let round = self.turns.len();
        let at = self.last.unwrap_or(self.ended);
        if let Some(turn) = self.turn() {
            turn.edits += files;
            for path in paths {
                let seen = self
                    .touched
                    .entry(path.to_path_buf())
                    .or_insert((0, 0, 0, at));
                if seen.0 != round {
                    seen.0 = round;
                    seen.1 += 1
                }
                seen.2 += 1;
                seen.3 = seen.3.max(at);
                if let Some(dir) = path.parent() {
                    *self.work.entry(dir.to_path_buf()).or_default() += 1
                }
            }
        }
    }
    fn finish(
        mut self,
        tool: Tool,
        fallback: &str,
        home: &str,
        places: &mut Places,
    ) -> Option<Placed> {
        if self.open && !self.timed {
            if let Some(d) = self.turns.last_mut() {
                d.turn.open = true
            }
        }
        self.close();
        if self.started == 0 {
            return None;
        }
        // A request row nothing was said under was withdrawn, usually edited
        // and sent again. The last one may still be running.
        let last = self.turns.iter().rposition(|d| d.typed);
        let answered = std::mem::take(&mut self.answered);
        let mut number = 0;
        self.turns.retain(|d| {
            number += 1;
            !d.typed || answered[number - 1] || Some(number - 1) == last
        });
        if self.turns.is_empty() {
            return None;
        }
        let requests = self.turns.len() as u32;
        let edits = self.turns.iter().map(|d| d.turn.edits).sum();
        let edit_keys = self
            .turns
            .iter()
            .flat_map(|d| d.turn.edit_keys.iter().cloned())
            .collect();
        let commands = self.turns.iter().map(|d| d.turn.commands).sum();
        let worked = self.hours.values().map(|s| *s as i64).sum();
        let first = self.turns[0].turn.asked.clone();
        let mut asks: Vec<(i64, String)> = self
            .turns
            .iter()
            .rev()
            .filter_map(|d| Some((d.turn.at, asks::plain(&d.turn.asked)?.to_owned())))
            .take(ASKS)
            .collect();
        asks.reverse();
        let mut turns: Vec<Turn> = self
            .turns
            .into_iter()
            .map(|d| d.turn)
            .filter(Turn::work)
            .collect();
        let newest = turns.last().map_or(0, |t| t.at);
        fade(&mut turns, newest);
        turns.drain(..turns.len().saturating_sub(LONG));
        let title = self
            .title
            .into_iter()
            .flatten()
            .map(|t| clip(&mask(&t, home), 60))
            .find(|t| !t.is_empty())
            .unwrap_or_else(|| clip(&first, 60));
        let mut touched: Vec<Touch> = self
            .touched
            .iter()
            .filter_map(|(path, (_, rounds, edits, at))| {
                let name = path.file_name()?.to_string_lossy();
                Some(Touch {
                    file: clip(&mask(&name, home), 60),
                    rounds: *rounds,
                    edits: *edits,
                    at: *at,
                })
            })
            .collect();
        touched.sort_by(|a, b| {
            b.rounds
                .cmp(&a.rounds)
                .then(b.at.cmp(&a.at))
                .then_with(|| a.file.cmp(&b.file))
        });
        touched.truncate(TOUCHED);
        let (scope, main) = places.scope(self.launch.as_deref(), &self.work);
        let (recap, recap_at) = self
            .recap
            .map(|(text, at)| (tidy(&mask(&text, home), RECAP), at))
            .unwrap_or_default();
        Some(Placed {
            session: Session {
                id: session_key(tool, self.id.as_deref().unwrap_or(fallback)),
                tool,
                branch: self
                    .branch
                    .map(|b| clip(&mask(&b, home), 80))
                    .unwrap_or_default(),
                title,
                model: self.model.map(|m| clip(&m, 40)).unwrap_or_default(),
                started: self.started,
                ended: self.ended,
                requests,
                edits,
                edit_keys,
                commands,
                turns,
                auto: self.auto.unwrap_or(false),
                worked,
                hours: self.hours.into_iter().collect(),
                recap,
                recap_at,
                scope,
                helpers: [0, 0],
                packed: false,
                touched,
                checks: self.checks,
                agreed: self.agreed,
                asks,
            },
            main,
        })
    }
}

/// Which repository a folder is in, remembered for one pass over the files.
pub struct Places {
    home: PathBuf,
    known: HashMap<PathBuf, Option<PathBuf>>,
}
impl Places {
    pub fn new(home: &Path) -> Self {
        Self {
            home: home.to_path_buf(),
            known: HashMap::new(),
        }
    }
    fn repository(&mut self, dir: &Path) -> Option<PathBuf> {
        if !dir.is_absolute() {
            return None;
        }
        if let Some(known) = self.known.get(dir) {
            return known.clone();
        }
        let found = repository(dir, &self.home).map(|root| main_repository(&root));
        self.known.insert(dir.to_path_buf(), found.clone());
        found
    }
    /// Where the work was, for a session started in `launch`.
    fn scope(
        &mut self,
        launch: Option<&str>,
        work: &BTreeMap<PathBuf, u32>,
    ) -> (Scope, Option<PathBuf>) {
        let Some(launch) = launch else {
            return (Scope::Own, None);
        };
        if self.repository(Path::new(launch)).is_some() {
            return (Scope::Own, None);
        }
        let mut by_project: BTreeMap<PathBuf, u32> = BTreeMap::new();
        for (dir, count) in work {
            if let Some(project) = self.repository(dir) {
                *by_project.entry(project).or_default() += count
            }
        }
        let total: u32 = by_project.values().sum();
        let Some((top, most)) = by_project.into_iter().max_by_key(|(_, n)| *n) else {
            return (Scope::Outside, None);
        };
        if most as f64 >= total as f64 * SHARE {
            (Scope::Above, Some(top))
        } else {
            (Scope::Mixed, None)
        }
    }
}

/// A session as read, and the repository that holds most of its work when
/// it was started in a folder above one.
pub struct Placed {
    pub session: Session,
    pub main: Option<PathBuf>,
}

/// Drops text the tool injected around what the person typed.
fn request(text: &str) -> String {
    let mut text = text.trim();
    while let Some(rest) = text.strip_prefix('<') {
        // Injected blocks look like <name>…</name>. Anything after is the request.
        let Some(name_end) = rest.find(['>', ' ', '\n']) else {
            return String::new();
        };
        let name = &rest[..name_end];
        if name.is_empty()
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        {
            break;
        }
        let close = format!("</{name}>");
        match text.find(&close) {
            Some(at) => text = text[at + close.len()..].trim(),
            None => return String::new(),
        }
    }
    if text.chars().count() < 4
        || text.starts_with("[Request interrupted")
        || text.starts_with("This session is being continued from a previous conversation")
        || text.starts_with("Caveat: The messages below")
    {
        return String::new();
    }
    text.to_owned()
}

/// Blocks the tool puts in front of what a person typed.
const LEAD: [&str; 8] = [
    "system-reminder",
    "artifact-content-authored-by-others",
    "local-command-caveat",
    "artifact-view-context",
    "ide_opened_file",
    "ide_selection",
    "ide_diagnostics",
    "user-prompt-submit-hook",
];
/// Rows that look like a request and are not one.
const NOISE: [&str; 9] = [
    "[Request interrupted",
    "This session is being continued",
    "Caveat: The messages below",
    "<local-command-stdout",
    "<bash-stdout",
    "<bash-stderr",
    "<task-notification",
    "<teammate-message",
    "<local-command-stderr",
];
/// Commands that change the tool itself. Typing one asks the agent nothing.
const BUILT_IN: &[&str] = &[
    "/clear",
    "/compact",
    "/model",
    "/config",
    "/status",
    "/login",
    "/logout",
    "/exit",
    "/quit",
    "/help",
    "/cost",
    "/usage",
    "/resume",
    "/rename",
    "/export",
    "/mcp",
    "/hooks",
    "/permissions",
    "/memory",
    "/fast",
    "/effort",
    "/context",
    "/tasks",
    "/agents",
    "/plugin",
    "/doctor",
    "/rewind",
    "/add-dir",
    "/vim",
    "/theme",
    "/terminal-setup",
    "/upgrade",
    "/bashes",
    "/todos",
    "/color",
    "/stats",
    "/bug",
    "/feedback",
    "/release-notes",
    "/ide",
    "/init",
    "/statusline",
    "/output-style",
    "/sandbox",
    "/workflows",
    "/copy",
    "/voice",
    "/remote-control",
    "/extra-usage",
    "/passes",
    "/chrome",
    "/fork",
    "/branch",
    "/goal",
    "/btw",
    "/skills",
    "/reload-plugins",
    "/keybindings",
    "/privacy-settings",
    "/install-github-app",
    "/mobile",
    "/desktop",
    "/teleport",
    "/background",
    "/bg",
    "/fg",
    "/stop",
];
const BUILT_IN_MORE: &[&str] = &["/tag", "/think", "/plan"];

/// Lets go of the requests that are no longer fresh, except the newest few.
pub fn fade(turns: &mut Vec<Turn>, now: i64) {
    let spare = turns.len().saturating_sub(KEEP);
    let old = turns[..spare].iter().take_while(|t| t.at <= now - FRESH);
    turns.drain(..old.count());
}

impl Session {
    /// The newest requests, as many as every session keeps.
    pub fn latest(&self) -> &[Turn] {
        &self.turns[self.turns.len().saturating_sub(KEEP)..]
    }
}

/// Removes the blocks the tool put in front and any pasted blocks. Returns
/// what is left and how many pasted blocks there were.
fn typed_part(text: &str) -> (String, usize) {
    let mut text = text.trim();
    while let Some(rest) = text.strip_prefix('<') {
        let end = rest
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
            .unwrap_or(rest.len());
        let name = &rest[..end];
        if name.is_empty() {
            break;
        }
        if let Some(after) = rest[end..].strip_prefix("/>") {
            text = after.trim();
            continue;
        }
        if !LEAD.contains(&name) {
            break;
        }
        let close = format!("</{name}>");
        match text.find(&close) {
            Some(at) => text = text[at + close.len()..].trim(),
            None => break,
        }
    }
    let mut out = String::with_capacity(text.len());
    let mut pasted = 0;
    let mut rest = text;
    while let Some(start) = rest.find("<pasted_content") {
        let Some(close) = rest[start..].find("</pasted_content") else {
            break;
        };
        let after = start + close;
        let Some(end) = rest[after..].find('>') else {
            break;
        };
        out.push_str(&rest[..start]);
        rest = &rest[after + end + 1..];
        pasted += 1
    }
    out.push_str(rest);
    (out.trim().to_owned(), pasted)
}

fn between<'a>(text: &'a str, open: &str, close: &str) -> Option<&'a str> {
    let start = text.find(open)? + open.len();
    let end = text[start..].find(close)? + start;
    Some(&text[start..end])
}

/// Who the record says sent a request row.
#[derive(Default)]
struct Sender {
    turn: Option<String>,
    origin: Option<String>,
    source: Option<String>,
}

/// What a person asked in a request row, or nothing when the row was written
/// by the tool, a helper, a notice or a command that asks the agent nothing.
fn typed(content: &Parts, sender: &Sender) -> Option<String> {
    let recorded = sender.turn.is_some() || sender.origin.is_some() || sender.source.is_some();
    if recorded {
        let human = match (&sender.turn, &sender.origin) {
            (Some(turn), _) => turn == "human",
            (None, origin) => origin.as_deref() == Some("human"),
        };
        let other = sender.source.as_deref() == Some("system")
            || matches!(sender.origin.as_deref(), Some("task-notification" | "peer"));
        if !human || other {
            return None;
        }
    }
    let (text, pasted) = typed_part(&content.text());
    if NOISE.iter().any(|n| text.starts_with(n)) {
        return None;
    }
    if let Some(name) = between(&text, "<command-name>", "</command-name>") {
        let name = name.trim();
        let name = if name.starts_with('/') {
            name.to_owned()
        } else {
            format!("/{name}")
        };
        if BUILT_IN.contains(&name.as_str()) || BUILT_IN_MORE.contains(&name.as_str()) {
            return None;
        }
        let args = between(&text, "<command-args>", "</command-args>").unwrap_or_default();
        return Some(format!("{name} {}", args.trim()).trim().to_owned());
    }
    // A shell line the person ran themselves is not a request to the agent.
    if text.starts_with("<bash-input>")
        || text.starts_with('!')
        || text.starts_with("<command-message>")
    {
        return None;
    }
    if text.is_empty() {
        return if pasted > 0 {
            Some(tr("[pasted text only]").into())
        } else if content.has("image") {
            Some(tr("[image]").into())
        } else {
            None
        };
    }
    if !recorded && text.starts_with('<') {
        let old = request(&text);
        return (!old.is_empty()).then_some(old);
    }
    Some(text)
}

fn seconds(stamp: &Option<String>) -> Option<i64> {
    stamp
        .as_deref()?
        .parse::<jiff::Timestamp>()
        .ok()
        .map(|t| t.as_second())
}

/// A string when the JSON value is one. Any other value is read and dropped.
#[derive(Default)]
struct Loose(Option<String>);
impl<'de> Deserialize<'de> for Loose {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = Loose;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("any value")
            }
            fn visit_str<E>(self, v: &str) -> Result<Loose, E> {
                Ok(Loose(Some(v.to_owned())))
            }
            fn visit_string<E>(self, v: String) -> Result<Loose, E> {
                Ok(Loose(Some(v)))
            }
            fn visit_bool<E>(self, _: bool) -> Result<Loose, E> {
                Ok(Loose(None))
            }
            fn visit_i64<E>(self, _: i64) -> Result<Loose, E> {
                Ok(Loose(None))
            }
            fn visit_u64<E>(self, _: u64) -> Result<Loose, E> {
                Ok(Loose(None))
            }
            fn visit_f64<E>(self, _: f64) -> Result<Loose, E> {
                Ok(Loose(None))
            }
            fn visit_unit<E>(self) -> Result<Loose, E> {
                Ok(Loose(None))
            }
            fn visit_none<E>(self) -> Result<Loose, E> {
                Ok(Loose(None))
            }
            fn visit_some<D: Deserializer<'de>>(self, d: D) -> Result<Loose, D::Error> {
                Loose::deserialize(d)
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut a: A) -> Result<Loose, A::Error> {
                while a.next_element::<IgnoredAny>()?.is_some() {}
                Ok(Loose(None))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut a: A) -> Result<Loose, A::Error> {
                while a.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                Ok(Loose(None))
            }
        }
        d.deserialize_any(V)
    }
}

/// A number, a yes or no, or how full a value is, read as one of each.
/// Anything a field can hold is accepted.
#[derive(Clone, Copy, Default)]
struct Scalar {
    number: Option<f64>,
    truthy: bool,
}
impl<'de> Deserialize<'de> for Scalar {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = Scalar;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("any value")
            }
            fn visit_str<E>(self, v: &str) -> Result<Scalar, E> {
                Ok(Scalar {
                    number: v.trim().parse().ok(),
                    truthy: !v.is_empty(),
                })
            }
            fn visit_bool<E>(self, v: bool) -> Result<Scalar, E> {
                Ok(Scalar {
                    number: None,
                    truthy: v,
                })
            }
            fn visit_i64<E>(self, v: i64) -> Result<Scalar, E> {
                Ok(Scalar {
                    number: Some(v as f64),
                    truthy: v != 0,
                })
            }
            fn visit_u64<E>(self, v: u64) -> Result<Scalar, E> {
                Ok(Scalar {
                    number: Some(v as f64),
                    truthy: v != 0,
                })
            }
            fn visit_f64<E>(self, v: f64) -> Result<Scalar, E> {
                Ok(Scalar {
                    number: Some(v),
                    truthy: v != 0.0,
                })
            }
            fn visit_unit<E>(self) -> Result<Scalar, E> {
                Ok(Scalar::default())
            }
            fn visit_none<E>(self) -> Result<Scalar, E> {
                Ok(Scalar::default())
            }
            fn visit_some<D: Deserializer<'de>>(self, d: D) -> Result<Scalar, D::Error> {
                Scalar::deserialize(d)
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut a: A) -> Result<Scalar, A::Error> {
                let mut any = false;
                while a.next_element::<IgnoredAny>()?.is_some() {
                    any = true
                }
                Ok(Scalar {
                    number: None,
                    truthy: any,
                })
            }
            fn visit_map<A: MapAccess<'de>>(self, mut a: A) -> Result<Scalar, A::Error> {
                while a.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                Ok(Scalar {
                    number: None,
                    truthy: true,
                })
            }
        }
        d.deserialize_any(V)
    }
}

/// An object when the JSON value is one. Any other value is read and dropped.
struct Obj<T>(Option<T>);
impl<T> Default for Obj<T> {
    fn default() -> Self {
        Obj(None)
    }
}
impl<'de, T: Deserialize<'de>> Deserialize<'de> for Obj<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V<T>(PhantomData<T>);
        impl<'de, T: Deserialize<'de>> Visitor<'de> for V<T> {
            type Value = Obj<T>;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("any value")
            }
            fn visit_map<A: MapAccess<'de>>(self, a: A) -> Result<Obj<T>, A::Error> {
                T::deserialize(serde::de::value::MapAccessDeserializer::new(a))
                    .map(|v| Obj(Some(v)))
            }
            fn visit_str<E>(self, _: &str) -> Result<Obj<T>, E> {
                Ok(Obj(None))
            }
            fn visit_bool<E>(self, _: bool) -> Result<Obj<T>, E> {
                Ok(Obj(None))
            }
            fn visit_i64<E>(self, _: i64) -> Result<Obj<T>, E> {
                Ok(Obj(None))
            }
            fn visit_u64<E>(self, _: u64) -> Result<Obj<T>, E> {
                Ok(Obj(None))
            }
            fn visit_f64<E>(self, _: f64) -> Result<Obj<T>, E> {
                Ok(Obj(None))
            }
            fn visit_unit<E>(self) -> Result<Obj<T>, E> {
                Ok(Obj(None))
            }
            fn visit_none<E>(self) -> Result<Obj<T>, E> {
                Ok(Obj(None))
            }
            fn visit_some<D: Deserializer<'de>>(self, d: D) -> Result<Obj<T>, D::Error> {
                Obj::deserialize(d)
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut a: A) -> Result<Obj<T>, A::Error> {
                while a.next_element::<IgnoredAny>()?.is_some() {}
                Ok(Obj(None))
            }
        }
        d.deserialize_any(V(PhantomData))
    }
}

const TAIL: usize = 1_500;
const START: usize = 48;

/// The first and last part of a command's output. The rest is never kept.
#[derive(Default)]
struct Ends {
    head: String,
    tail: String,
}
impl Ends {
    fn of(text: &str) -> Ends {
        let mut from = text.len().saturating_sub(TAIL);
        while !text.is_char_boundary(from) {
            from += 1
        }
        Ends {
            head: text.chars().take(START).collect(),
            tail: text[from..].to_owned(),
        }
    }
    fn add(&mut self, next: Ends) {
        if self.head.is_empty() {
            self.head = next.head
        }
        if !next.tail.is_empty() {
            self.tail = next.tail
        }
    }
    /// The exit code a failed command's result starts with.
    fn exit(&self) -> Option<i64> {
        let digits: String = self
            .head
            .strip_prefix("Exit code ")?
            .chars()
            .take_while(char::is_ascii_digit)
            .collect();
        digits.parse().ok()
    }
}
impl<'de> Deserialize<'de> for Ends {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Default, Deserialize)]
        #[serde(default)]
        struct Part {
            text: Ends,
        }
        struct One(Ends);
        impl<'de> Deserialize<'de> for One {
            fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                struct V;
                impl<'de> Visitor<'de> for V {
                    type Value = One;
                    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                        f.write_str("a part")
                    }
                    fn visit_str<E>(self, v: &str) -> Result<One, E> {
                        Ok(One(Ends::of(v)))
                    }
                    fn visit_map<A: MapAccess<'de>>(self, a: A) -> Result<One, A::Error> {
                        Part::deserialize(serde::de::value::MapAccessDeserializer::new(a))
                            .map(|p| One(p.text))
                    }
                    fn visit_seq<A: SeqAccess<'de>>(self, mut a: A) -> Result<One, A::Error> {
                        while a.next_element::<IgnoredAny>()?.is_some() {}
                        Ok(One(Ends::default()))
                    }
                    fn visit_bool<E>(self, _: bool) -> Result<One, E> {
                        Ok(One(Ends::default()))
                    }
                    fn visit_i64<E>(self, _: i64) -> Result<One, E> {
                        Ok(One(Ends::default()))
                    }
                    fn visit_u64<E>(self, _: u64) -> Result<One, E> {
                        Ok(One(Ends::default()))
                    }
                    fn visit_f64<E>(self, _: f64) -> Result<One, E> {
                        Ok(One(Ends::default()))
                    }
                    fn visit_unit<E>(self) -> Result<One, E> {
                        Ok(One(Ends::default()))
                    }
                }
                d.deserialize_any(V)
            }
        }
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = Ends;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("output text")
            }
            fn visit_str<E>(self, v: &str) -> Result<Ends, E> {
                Ok(Ends::of(v))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut a: A) -> Result<Ends, A::Error> {
                let mut out = Ends::default();
                while let Some(One(part)) = a.next_element()? {
                    out.add(part)
                }
                Ok(out)
            }
            fn visit_map<A: MapAccess<'de>>(self, mut a: A) -> Result<Ends, A::Error> {
                while a.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                Ok(Ends::default())
            }
            fn visit_bool<E>(self, _: bool) -> Result<Ends, E> {
                Ok(Ends::default())
            }
            fn visit_i64<E>(self, _: i64) -> Result<Ends, E> {
                Ok(Ends::default())
            }
            fn visit_u64<E>(self, _: u64) -> Result<Ends, E> {
                Ok(Ends::default())
            }
            fn visit_f64<E>(self, _: f64) -> Result<Ends, E> {
                Ok(Ends::default())
            }
            fn visit_unit<E>(self) -> Result<Ends, E> {
                Ok(Ends::default())
            }
            fn visit_none<E>(self) -> Result<Ends, E> {
                Ok(Ends::default())
            }
            fn visit_some<D: Deserializer<'de>>(self, d: D) -> Result<Ends, D::Error> {
                Ends::deserialize(d)
            }
        }
        d.deserialize_any(V)
    }
}

/// Text parts of a message. Accepts a bare string, a list of blocks or a list
/// of strings, and keeps the keys of a map.
#[derive(Default)]
struct Parts {
    blocks: Vec<Block>,
    keys: Vec<String>,
}
#[derive(Default, Deserialize)]
#[serde(default)]
struct Block {
    #[serde(rename = "type")]
    kind: Loose,
    text: Loose,
    name: Loose,
    id: Loose,
    input: Option<Input>,
    tool_use_id: Loose,
    is_error: Scalar,
    /// The output of a tool, inside a result block.
    content: Ends,
}
#[derive(Default, Deserialize)]
#[serde(default)]
struct Input {
    command: Loose,
    file_path: Loose,
    notebook_path: Loose,
}
impl<'de> Deserialize<'de> for Parts {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct One(Block);
        impl<'de> Deserialize<'de> for One {
            fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                struct V;
                impl<'de> Visitor<'de> for V {
                    type Value = One;
                    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                        f.write_str("a block")
                    }
                    fn visit_str<E>(self, v: &str) -> Result<One, E> {
                        Ok(One(Block {
                            kind: Loose(Some("text".into())),
                            text: Loose(Some(v.to_owned())),
                            ..Block::default()
                        }))
                    }
                    fn visit_map<A: MapAccess<'de>>(self, a: A) -> Result<One, A::Error> {
                        Block::deserialize(serde::de::value::MapAccessDeserializer::new(a)).map(One)
                    }
                    fn visit_seq<A: SeqAccess<'de>>(self, mut a: A) -> Result<One, A::Error> {
                        while a.next_element::<IgnoredAny>()?.is_some() {}
                        Ok(One(Block::default()))
                    }
                    fn visit_bool<E>(self, _: bool) -> Result<One, E> {
                        Ok(One(Block::default()))
                    }
                    fn visit_i64<E>(self, _: i64) -> Result<One, E> {
                        Ok(One(Block::default()))
                    }
                    fn visit_u64<E>(self, _: u64) -> Result<One, E> {
                        Ok(One(Block::default()))
                    }
                    fn visit_f64<E>(self, _: f64) -> Result<One, E> {
                        Ok(One(Block::default()))
                    }
                    fn visit_unit<E>(self) -> Result<One, E> {
                        Ok(One(Block::default()))
                    }
                }
                d.deserialize_any(V)
            }
        }
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = Parts;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("message content")
            }
            fn visit_str<E>(self, v: &str) -> Result<Parts, E> {
                Ok(Parts {
                    blocks: vec![Block {
                        kind: Loose(Some("text".into())),
                        text: Loose(Some(v.to_owned())),
                        ..Block::default()
                    }],
                    keys: Vec::new(),
                })
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut a: A) -> Result<Parts, A::Error> {
                let mut blocks = Vec::new();
                while let Some(One(block)) = a.next_element()? {
                    blocks.push(block)
                }
                Ok(Parts {
                    blocks,
                    keys: Vec::new(),
                })
            }
            fn visit_map<A: MapAccess<'de>>(self, mut a: A) -> Result<Parts, A::Error> {
                let mut keys = Vec::new();
                while let Some((key, _)) = a.next_entry::<String, IgnoredAny>()? {
                    keys.push(key)
                }
                Ok(Parts {
                    blocks: Vec::new(),
                    keys,
                })
            }
            fn visit_bool<E>(self, _: bool) -> Result<Parts, E> {
                Ok(Parts::default())
            }
            fn visit_i64<E>(self, _: i64) -> Result<Parts, E> {
                Ok(Parts::default())
            }
            fn visit_u64<E>(self, _: u64) -> Result<Parts, E> {
                Ok(Parts::default())
            }
            fn visit_f64<E>(self, _: f64) -> Result<Parts, E> {
                Ok(Parts::default())
            }
            fn visit_unit<E>(self) -> Result<Parts, E> {
                Ok(Parts::default())
            }
            fn visit_none<E>(self) -> Result<Parts, E> {
                Ok(Parts::default())
            }
            fn visit_some<D: Deserializer<'de>>(self, d: D) -> Result<Parts, D::Error> {
                Parts::deserialize(d)
            }
        }
        d.deserialize_any(V)
    }
}
impl Parts {
    fn text(&self) -> String {
        let mut out = String::new();
        for block in &self.blocks {
            if let Some(text) = &block.text.0 {
                if !out.is_empty() {
                    out.push('\n')
                }
                out.push_str(text)
            }
        }
        out
    }
    fn has(&self, kind: &str) -> bool {
        self.blocks
            .iter()
            .any(|b| b.kind.0.as_deref() == Some(kind))
    }
    fn strings(&self) -> Vec<&str> {
        self.blocks
            .iter()
            .filter_map(|b| b.text.0.as_deref())
            .collect()
    }
}

/// The shell line of a command given as a list: `["bash", "-lc", "…"]` runs
/// its last part.
fn shell_line(parts: &[&str]) -> String {
    match parts {
        [shell, flag, script, ..]
            if matches!(
                shell.rsplit('/').next().unwrap_or(shell),
                "bash" | "sh" | "zsh"
            ) && flag.starts_with('-')
                && flag.ends_with('c') =>
        {
            (*script).to_owned()
        }
        _ => parts.join(" "),
    }
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct ClaudeRow {
    #[serde(rename = "type")]
    kind: Loose,
    timestamp: Loose,
    cwd: Loose,
    #[serde(rename = "gitBranch")]
    branch: Loose,
    #[serde(rename = "sessionId")]
    session: Loose,
    #[serde(rename = "aiTitle")]
    ai_title: Loose,
    #[serde(rename = "customTitle")]
    custom_title: Loose,
    summary: Loose,
    #[serde(rename = "isSidechain")]
    side: Scalar,
    #[serde(rename = "isMeta")]
    meta: Scalar,
    #[serde(rename = "isCompactSummary")]
    compact: Scalar,
    message: Option<ClaudeMessage>,
    uuid: Loose,
    #[serde(rename = "parentUuid")]
    parent: Loose,
    #[serde(rename = "logicalParentUuid")]
    logical_parent: Loose,
    entrypoint: Loose,
    origin: Obj<Origin>,
    #[serde(rename = "turnOrigin")]
    turn_origin: Loose,
    #[serde(rename = "promptSource")]
    prompt_source: Loose,
    subtype: Loose,
    #[serde(rename = "durationMs")]
    duration: Scalar,
    /// The text of a row the tool wrote itself.
    content: Loose,
    attachment: Obj<Attachment>,
    #[serde(rename = "toolUseResult")]
    result: Obj<ToolResult>,
}
#[derive(Default, Deserialize)]
#[serde(default)]
struct ClaudeMessage {
    id: Loose,
    model: Loose,
    content: Parts,
}
#[derive(Default, Deserialize)]
#[serde(default)]
struct Origin {
    kind: Loose,
}
#[derive(Default, Deserialize)]
#[serde(default)]
struct Attachment {
    #[serde(rename = "type")]
    kind: Loose,
    prompt: Parts,
    origin: Obj<Origin>,
    #[serde(rename = "commandMode")]
    mode: Loose,
}
#[derive(Default, Deserialize)]
#[serde(default)]
struct ToolResult {
    stdout: Ends,
    interrupted: Scalar,
    #[serde(rename = "backgroundTaskId")]
    background: Scalar,
    #[serde(rename = "hiddenRunFailure")]
    hidden: Loose,
}

fn is_edit(name: Option<&str>) -> bool {
    matches!(name, Some("Edit" | "Write" | "MultiEdit" | "NotebookEdit"))
}

/// What a result row says about each command it answers.
fn results<'a>(
    blocks: &'a [Block],
    row: Option<&'a ToolResult>,
) -> impl Iterator<Item = (&'a str, Outcome<'a>)> {
    let answers = blocks
        .iter()
        .filter(|b| b.kind.0.as_deref() == Some("tool_result"))
        .count();
    // The row-level details describe the one command the row answers.
    let row = row.filter(|_| answers == 1);
    blocks
        .iter()
        .filter(|b| b.kind.0.as_deref() == Some("tool_result"))
        .filter_map(move |b| {
            let id = b.tool_use_id.0.as_deref()?;
            let tail = row
                .map(|r| r.stdout.tail.as_str())
                .filter(|t| !t.is_empty())
                .unwrap_or(&b.content.tail);
            Some((
                id,
                Outcome {
                    error: b.is_error.truthy,
                    exit: b.content.exit(),
                    hidden_failure: row.is_some_and(|r| r.hidden.0.as_deref() == Some("tests")),
                    interrupted: row.is_some_and(|r| r.interrupted.truthy),
                    background: row.is_some_and(|r| r.background.truthy),
                    tail,
                },
            ))
        })
}

/// Resuming can repeat the same tool block in a new JSON row. Different
/// invocations on the same file are distinct. Missing IDs prove nothing.
#[derive(Default)]
struct Calls(BTreeSet<(String, String)>);
impl Calls {
    fn repeated(&mut self, message: &Loose, call: &Loose) -> bool {
        match (message.0.as_ref(), call.0.as_ref()) {
            (Some(m), Some(c)) if !m.is_empty() && !c.is_empty() => {
                !self.0.insert((m.clone(), c.clone()))
            }
            _ => false,
        }
    }
}

fn read_claude(file: &FileRef, home: &str, places: &mut Places) -> Option<Placed> {
    let mut b = Builder::default();
    let mut calls = Calls::default();
    for line in lines(&file.path, None)? {
        let Ok(row) = serde_json::from_str::<ClaudeRow>(&line) else {
            continue;
        };
        let kind = row.kind.0.as_deref().unwrap_or_default();
        if let Some(title) = row.custom_title.0 {
            b.title[0] = Some(title)
        }
        if let Some(title) = row.ai_title.0 {
            b.title[1] = Some(title)
        }
        if kind == "summary" {
            if let Some(title) = row.summary.0 {
                b.title[2] = Some(title)
            }
            continue;
        }
        if row.side.truthy {
            continue;
        }
        let at = seconds(&row.timestamp.0);
        // Where this row sits in the conversation: under which request.
        let above = row
            .parent
            .0
            .as_ref()
            .or(row.logical_parent.0.as_ref())
            .and_then(|p| b.under.get(p).copied())
            .unwrap_or(0);
        let mut under = above;
        let mut ask = |b: &mut Builder, text: &str, is_typed: bool| {
            if b.repeats(text, at, is_typed) {
                b.tick(at)
            } else {
                under = b.ask(text, at, home, is_typed);
                b.above[under as usize - 1] = above
            }
        };
        match kind {
            "attachment" => {
                // A request typed while the tool was busy is handed over as an
                // attachment. Sometimes that is its only row.
                if let Some(a) = row.attachment.0 {
                    let origin = a.origin.0.and_then(|o| o.kind.0);
                    let human = origin.as_deref() == Some("human")
                        || (origin.is_none()
                            && matches!(a.mode.0.as_deref(), None | Some("prompt")));
                    if a.kind.0.as_deref() == Some("queued_command") && human {
                        let (text, pasted) = typed_part(&a.prompt.text());
                        if !text.is_empty() {
                            ask(&mut b, &text, false)
                        } else if pasted > 0 {
                            ask(&mut b, tr("[pasted text only]"), false)
                        }
                    }
                }
            }
            "system" => match row.subtype.0.as_deref() {
                Some("turn_duration") => {
                    if let Some(ms) = row.duration.number {
                        b.timed(at, ms / 1_000.0)
                    }
                }
                Some("away_summary") => {
                    if let Some(text) = row.content.0.filter(|t| !t.trim().is_empty()) {
                        b.recap = Some((text, at.unwrap_or(b.ended)))
                    }
                }
                _ => (),
            },
            "user" | "assistant" => {
                b.seen(at);
                if b.id.is_none() {
                    b.id = row.session.0
                }
                if b.auto.is_none() {
                    // A run started by a script names itself.
                    b.auto = row.entrypoint.0.map(|e| e == "sdk-cli")
                }
                if b.launch.is_none() {
                    b.launch = row.cwd.0.clone()
                }
                if let Some(branch) = row.branch.0.filter(|v| !v.is_empty() && v != "HEAD") {
                    b.branch = Some(branch)
                }
                if let Some(message) = row.message {
                    if kind == "user" {
                        if message.content.has("tool_result") {
                            b.tick(at);
                            for (id, outcome) in
                                results(&message.content.blocks, row.result.0.as_ref())
                            {
                                b.settle(id, at, &outcome)
                            }
                        } else if !row.meta.truthy && !row.compact.truthy {
                            let sender = Sender {
                                turn: row.turn_origin.0,
                                origin: row.origin.0.and_then(|o| o.kind.0),
                                source: row.prompt_source.0,
                            };
                            match typed(&message.content, &sender) {
                                Some(text) => ask(&mut b, &text, true),
                                None => b.tick(at),
                            }
                        } else {
                            b.tick(at)
                        }
                    } else {
                        b.tick(at);
                        b.reply(above);
                        if let Some(model) = message.model.0.filter(|m| !m.starts_with('<')) {
                            b.model = Some(model)
                        }
                        let cwd = row.cwd.0.as_deref().map(Path::new);
                        for block in message.content.blocks {
                            match block.kind.0.as_deref() {
                                Some("text") => {
                                    b.say(block.text.0.as_deref().unwrap_or_default(), home)
                                }
                                Some("tool_use") => {
                                    if calls.repeated(&message.id, &block.id) {
                                        continue;
                                    }
                                    let input = block.input.unwrap_or_default();
                                    let name = block.name.0.as_deref();
                                    if name == Some("Bash") {
                                        b.run(
                                            block.id.0,
                                            input.command.0.as_deref().unwrap_or_default(),
                                            at,
                                            cwd,
                                        )
                                    } else if is_edit(name) {
                                        if let Some(path) =
                                            input.file_path.0.or(input.notebook_path.0)
                                        {
                                            b.edit(1, &[Path::new(&path)]);
                                            if let (Some(turn), Some(m), Some(c)) = (
                                                b.turn(),
                                                message.id.0.as_deref(),
                                                block.id.0.as_deref(),
                                            ) {
                                                if !m.is_empty() && !c.is_empty() {
                                                    turn.edit_keys.push(crate::key(&[
                                                        "claude-edit",
                                                        m,
                                                        c,
                                                    ]));
                                                }
                                            }
                                        }
                                    }
                                }
                                _ => (),
                            }
                        }
                    }
                }
            }
            _ => (),
        }
        if let Some(uuid) = row.uuid.0 {
            b.under.insert(uuid, under);
        }
    }
    let stem = file.path.file_stem()?.to_string_lossy().into_owned();
    b.finish(Tool::Claude, &stem, home, places)
}

/// Reads a helper's record. Only the rows that hold a tool call or its
/// result are parsed, and nothing a helper wrote is kept.
pub fn read_helper(file: &FileRef) -> Helper {
    let mut out = Helper::default();
    let mut calls = Calls::default();
    let mut waiting: HashMap<String, (Kinds, i64)> = HashMap::new();
    let mut last = 0;
    for line in lines(&file.path, None).into_iter().flatten() {
        let call = line.contains("\"tool_use\"");
        if !call && (waiting.is_empty() || !line.contains("\"tool_result\"")) {
            continue;
        }
        let Ok(row) = serde_json::from_str::<ClaudeRow>(&line) else {
            continue;
        };
        let at = seconds(&row.timestamp.0).unwrap_or(last);
        last = at;
        let Some(message) = row.message else { continue };
        for block in &message.content.blocks {
            if block.kind.0.as_deref() != Some("tool_use") || calls.repeated(&message.id, &block.id)
            {
                continue;
            }
            let name = block.name.0.as_deref();
            if name == Some("Bash") {
                out.commands += 1;
                let command = block.input.as_ref().and_then(|i| i.command.0.as_deref());
                let kinds = cmd::kinds(command.unwrap_or_default());
                if let (true, Some(id)) = (kinds.any(), block.id.0.clone()) {
                    waiting.insert(id, (kinds, at));
                }
            } else if is_edit(name) {
                out.edits += 1
            }
        }
        for (id, outcome) in results(&message.content.blocks, row.result.0.as_ref()) {
            let Some((kinds, _)) = waiting.remove(id) else {
                continue;
            };
            let clean = outcome.clean();
            let mark = Mark {
                at,
                tests: if kinds.test {
                    outcome.tests()
                } else {
                    Tests::None
                },
                committed: kinds.commit && clean,
                pushed: kinds.push && clean,
                deployed: kinds.deploy && clean,
            };
            if mark.tests != Tests::None || mark.committed || mark.pushed || mark.deployed {
                out.marks.push(mark)
            }
        }
    }
    // A test run whose result never came still ran.
    for (kinds, at) in waiting.into_values() {
        if kinds.test {
            out.marks.push(Mark {
                at,
                tests: Tests::Ran,
                ..Mark::default()
            })
        }
    }
    out.marks.sort_by_key(|m| m.at);
    out
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct CodexRow {
    timestamp: Loose,
    #[serde(rename = "type")]
    kind: Loose,
    payload: Option<CodexPayload>,
}
#[derive(Default, Deserialize)]
#[serde(default)]
struct CodexPayload {
    #[serde(rename = "type")]
    kind: Loose,
    id: Loose,
    cwd: Loose,
    model: Loose,
    git: Option<CodexGit>,
    item: Option<CodexItem>,
    last_agent_message: Loose,
    role: Loose,
    content: Parts,
    name: Loose,
    input: Loose,
    arguments: Loose,
    originator: Loose,
    thread_source: Loose,
    parent_thread_id: Loose,
    duration_ms: Scalar,
}
#[derive(Default, Deserialize)]
#[serde(default)]
struct CodexGit {
    branch: Loose,
}
#[derive(Default, Deserialize)]
#[serde(default)]
struct CodexItem {
    id: Loose,
    #[serde(rename = "type")]
    kind: Loose,
    content: Parts,
    command: Parts,
    changes: Parts,
    cwd: Loose,
    exit_code: Scalar,
    status: Loose,
    aggregated_output: Ends,
}
/// The arguments of an older shell call, kept as JSON text in the record.
#[derive(Default, Deserialize)]
#[serde(default)]
struct CodexArguments {
    command: Parts,
    cmd: Loose,
}

fn read_codex(
    file: &FileRef,
    home: &str,
    titles: &BTreeMap<String, String>,
    places: &mut Places,
) -> Option<Placed> {
    // Newer files record finished items. Older ones only hold model messages.
    let mut items = Builder::default();
    let mut completed = BTreeSet::new();
    let mut raw = Builder::default();
    for line in lines(&file.path, None)? {
        let Ok(row) = serde_json::from_str::<CodexRow>(&line) else {
            continue;
        };
        let Some(p) = row.payload else { continue };
        let at = seconds(&row.timestamp.0);
        match (
            row.kind.0.as_deref().unwrap_or_default(),
            p.kind.0.as_deref().unwrap_or_default(),
        ) {
            ("session_meta", _) => {
                // A resumed thread repeats this row. The first one names it.
                if items.id.is_none() {
                    items.id = p.id.0;
                    items.branch = p.git.and_then(|g| g.branch.0);
                    items.launch = p.cwd.0;
                    // Started by a script, or by another thread as its helper.
                    items.auto = Some(
                        p.originator.0.as_deref() == Some("codex_exec")
                            || p.thread_source.0.as_deref() == Some("subagent")
                            || p.parent_thread_id.0.is_some(),
                    );
                }
                items.seen(at)
            }
            ("turn_context", _) => {
                if let Some(model) = p.model.0 {
                    items.model = Some(model)
                }
            }
            ("event_msg", "item_completed") => {
                let Some(item) = p.item else { continue };
                if let Some(id) = item.id.0.filter(|id| !id.is_empty()) {
                    if !completed.insert((item.kind.0.clone(), id)) {
                        continue;
                    }
                }
                if item.kind.0.as_deref() != Some("UserMessage") {
                    items.tick(at)
                }
                items.seen(at);
                match item.kind.0.as_deref().unwrap_or_default() {
                    "UserMessage" => {
                        let text = request(&item.content.text());
                        if !text.is_empty() {
                            items.ask(&text, at, home, false);
                        }
                    }
                    "AgentMessage" => items.say(&item.content.text(), home),
                    "CommandExecution" => {
                        let failed =
                            matches!(item.status.0.as_deref(), Some("failed" | "declined"));
                        let outcome = Outcome {
                            error: failed,
                            exit: item.exit_code.number.map(|n| n as i64),
                            tail: &item.aggregated_output.tail,
                            ..Outcome::default()
                        };
                        items.ran(
                            &shell_line(&item.command.strings()),
                            at,
                            item.cwd.0.as_deref().map(Path::new),
                            &outcome,
                        )
                    }
                    "FileChange" => {
                        let paths: Vec<&Path> = item.changes.keys.iter().map(Path::new).collect();
                        items.edit(paths.len().max(1) as u32, &paths)
                    }
                    _ => (),
                }
            }
            ("event_msg", "task_complete") => {
                items.tick(at);
                items.seen(at);
                items.say(p.last_agent_message.0.as_deref().unwrap_or_default(), home);
                if let Some(ms) = p.duration_ms.number {
                    items.timed(at, ms / 1_000.0)
                }
            }
            ("event_msg", "user_message") | ("event_msg", "agent_message") => (),
            ("response_item", "message") => {
                if p.role.0.as_deref() != Some("user") {
                    raw.tick(at)
                }
                raw.seen(at);
                match p.role.0.as_deref() {
                    Some("user") => {
                        let text = request(&p.content.text());
                        if !text.is_empty() {
                            raw.ask(&text, at, home, false);
                        }
                    }
                    Some("assistant") => raw.say(&p.content.text(), home),
                    _ => (),
                }
            }
            ("response_item", "custom_tool_call" | "function_call" | "local_shell_call") => {
                let body = p.input.0.or(p.arguments.0).unwrap_or_default();
                match p.name.0.as_deref() {
                    Some("apply_patch") => raw.edit(1, &[]),
                    Some("exec" | "shell" | "exec_command" | "local_shell") => {
                        // These rows hold the call and not how it ended.
                        let line = match serde_json::from_str::<CodexArguments>(&body) {
                            Ok(a) => a.cmd.0.unwrap_or_else(|| shell_line(&a.command.strings())),
                            Err(_) => body,
                        };
                        raw.run(None, &line, at, None)
                    }
                    _ => (),
                }
            }
            _ => (),
        }
    }
    let mut b = if items.turns.is_empty() {
        raw.id = items.id.take();
        raw.branch = items.branch.take();
        raw.model = items.model.take();
        raw.launch = items.launch.take();
        raw.auto = items.auto;
        raw
    } else {
        items
    };
    if let Some(title) = b.id.as_ref().and_then(|id| titles.get(id)) {
        b.title[0] = Some(title.clone())
    }
    let name = file.path.file_name()?.to_string_lossy();
    let stem = name
        .trim_end_matches(".zst")
        .trim_end_matches(".jsonl")
        .to_owned();
    b.finish(Tool::Codex, &stem, home, places)
}

/// Thread names Codex keeps beside its session folder.
pub fn codex_titles(roots: &Roots) -> BTreeMap<String, String> {
    #[derive(Default, Deserialize)]
    #[serde(default)]
    struct Row {
        id: Loose,
        thread_name: Loose,
    }
    let mut out = BTreeMap::new();
    for root in &roots.codex {
        for line in lines(&root.join("session_index.jsonl"), None)
            .into_iter()
            .flatten()
        {
            if let Ok(Row {
                id: Loose(Some(id)),
                thread_name: Loose(Some(name)),
            }) = serde_json::from_str(&line)
            {
                out.insert(id, name);
            }
        }
    }
    out
}

/// Reads one session file. `home` is replaced in every kept string.
pub fn read_placed(
    file: &FileRef,
    home: &str,
    titles: &BTreeMap<String, String>,
    places: &mut Places,
) -> Option<Placed> {
    let mut read = match file.tool {
        Tool::Claude => read_claude(file, home, places),
        Tool::Codex => read_codex(file, home, titles, places),
    }?;
    read.session.packed = file.packed();
    Some(read)
}

/// Reads one session file without asking where its work happened.
pub fn read(file: &FileRef, home: &str, titles: &BTreeMap<String, String>) -> Option<Session> {
    read_placed(file, home, titles, &mut Places::new(Path::new(home))).map(|r| r.session)
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::Write;

    fn write(path: &Path, rows: &[serde_json::Value]) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut f = fs::File::create(path).unwrap();
        for row in rows {
            writeln!(f, "{row}").unwrap();
        }
    }
    fn claude_rows(cwd: &str) -> Vec<serde_json::Value> {
        let token = format!("sk-{}", "b".repeat(16));
        vec![
            json!({"type":"user","timestamp":"2026-12-01T01:00:00.000Z","cwd":cwd,"gitBranch":"perf/render","sessionId":"s-1","message":{"role":"user","content":"<system-reminder>ignore</system-reminder>\n렌더링이 느린 이유를 찾아줘"}}),
            json!({"type":"assistant","timestamp":"2026-12-01T01:01:00.000Z","cwd":cwd,"message":{"model":"sample-model","content":[
                {"type":"thinking","thinking":"hidden"},
                {"type":"tool_use","name":"Bash","input":{"command":"npm run test -- render","description":"run"}},
                {"type":"tool_use","name":"Edit","input":{"file_path":format!("{cwd}/src/render.ts"),"old_string":"a","new_string":"b"}}]}}),
            json!({"type":"user","timestamp":"2026-12-01T01:01:30.000Z","message":{"role":"user","content":[{"type":"tool_result","content":[{"type":"text","text":"huge output"}]}]},"toolUseResult":{"stdout":"x"}}),
            json!({"type":"assistant","timestamp":"2026-12-01T01:02:00.000Z","message":{"content":[{"type":"text","text":format!("같은 프레임을 두 번 변환하던 부분을 고쳤어요. {cwd}/src/render.ts 에서 100초가 57초로 줄었어요. 키 {token} 는 그대로예요. 배포는 아직 하지 않았어요.")}]}}),
            json!({"type":"assistant","isSidechain":true,"timestamp":"2026-12-01T01:02:10.000Z","message":{"content":[{"type":"text","text":"subagent text"}]}}),
            json!({"type":"ai-title","aiTitle":"렌더링 시간 단축"}),
            json!("not an object"),
            json!({"type":"user","timestamp":"2026-12-01T01:05:00.000Z","isMeta":true,"message":{"content":"meta"}}),
        ]
    }

    #[test]
    fn reads_a_claude_session_without_keeping_private_text() {
        // The expected text below is the Korean wording.
        crate::i18n::pin(crate::i18n::Lang::Ko);
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("Users/example");
        let cwd = home.join("work/app");
        fs::create_dir_all(cwd.join(".git")).unwrap();
        let path = home.join(".claude-two/projects/-app/one.jsonl");
        write(&path, &claude_rows(&cwd.to_string_lossy()));
        let roots = Roots::discover(&home, |_| None);
        assert_eq!(roots.claude.len(), 1);
        let entries = index(&roots, 0);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].root, cwd);
        let s = read(&entries[0].file, &home.to_string_lossy(), &BTreeMap::new()).unwrap();
        assert_eq!(
            (
                s.title.as_str(),
                s.branch.as_str(),
                s.requests,
                s.edits,
                s.commands
            ),
            ("렌더링 시간 단축", "perf/render", 1, 1, 1)
        );
        assert_eq!(s.turns.len(), 1);
        let t = &s.turns[0];
        assert_eq!(t.asked, "렌더링이 느린 이유를 찾아줘");
        assert!(t.tested && !t.committed && !t.deployed);
        // The home folder becomes "~" and the rest keeps this system's separators.
        let rest = cwd
            .strip_prefix(&home)
            .unwrap()
            .to_string_lossy()
            .into_owned();
        let shown = format!("~{}{rest}/src/render.ts", std::path::MAIN_SEPARATOR);
        assert!(
            t.report.contains(&shown) && t.report.contains("[가림]"),
            "{}",
            t.report
        );
        let all = serde_json::to_string(&s).unwrap();
        assert!(!all.contains("Users/example") && !all.contains("sk-b") && !all.contains("hidden"));
        assert!(!all.contains("subagent") && !all.contains("huge output"));
        assert_eq!(s.ended - s.started, 300);
    }

    #[test]
    fn reads_codex_items_and_older_message_rows() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("Users/example");
        let cwd = home.join("game");
        fs::create_dir_all(&cwd).unwrap();
        let day = home.join(".codex/sessions/2026/12/02");
        let cwd_text = cwd.to_string_lossy().into_owned();
        write(
            &day.join("rollout-new.jsonl"),
            &[
                json!({"timestamp":"2026-12-02T03:00:00.000Z","type":"session_meta","payload":{"id":"c-1","cwd":cwd_text,"git":{"branch":"balance"}}}),
                json!({"timestamp":"2026-12-02T03:00:01.000Z","type":"turn_context","payload":{"model":"sample-codex","cwd":cwd_text}}),
                json!({"timestamp":"2026-12-02T03:00:02.000Z","type":"event_msg","payload":{"type":"item_completed","item":{"type":"UserMessage","content":[{"type":"text","text":"라운드 시간을 줄여줘"}]}}}),
                json!({"timestamp":"2026-12-02T03:00:09.000Z","type":"event_msg","payload":{"type":"item_completed","item":{"type":"CommandExecution","command":["bash","-lc","git commit -m balance"],"aggregated_output":"x".repeat(5000)}}}),
                json!({"timestamp":"2026-12-02T03:00:10.000Z","type":"event_msg","payload":{"type":"item_completed","item":{"type":"FileChange","changes":{"a.rs":{},"b.rs":{}}}}}),
                json!({"timestamp":"2026-12-02T03:00:20.000Z","type":"event_msg","payload":{"type":"task_complete","last_agent_message":"라운드 기본 시간을 90초에서 60초로 줄였어요."}}),
                json!({"timestamp":"2026-12-02T03:00:21.000Z","type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"<environment_context>x</environment_context>"}]}}),
            ],
        );
        write(
            &day.join("rollout-old.jsonl"),
            &[
                json!({"timestamp":"2026-12-02T04:00:00.000Z","type":"session_meta","payload":{"id":"c-2","cwd":cwd_text}}),
                json!({"timestamp":"2026-12-02T04:00:02.000Z","type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"테스트를 돌려줘"}]}}),
                json!({"timestamp":"2026-12-02T04:00:03.000Z","type":"response_item","payload":{"type":"function_call","name":"shell","arguments":"{\"command\":[\"cargo test\"]}"}}),
                json!({"timestamp":"2026-12-02T04:00:09.000Z","type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"테스트 4개가 통과했어요."}]}}),
            ],
        );
        write(
            &home.join(".codex/session_index.jsonl"),
            &[json!({"id":"c-1","thread_name":"전투 밸런스","updated_at":"2026-12-02"})],
        );
        let roots = Roots::discover(&home, |_| None);
        let titles = codex_titles(&roots);
        let entries = index(&roots, 0);
        assert_eq!(entries.len(), 2);
        let home_text = home.to_string_lossy();
        let new = read(&entries[0].file, &home_text, &titles).unwrap();
        assert_eq!(
            (
                new.title.as_str(),
                new.branch.as_str(),
                new.edits,
                new.commands,
                new.model.as_str()
            ),
            ("전투 밸런스", "balance", 2, 1, "sample-codex")
        );
        assert!(new.turns[0].committed && new.turns[0].report.contains("60초"));
        assert_eq!(new.requests, 1);
        let old = read(&entries[1].file, &home_text, &titles).unwrap();
        assert_eq!(old.title, "테스트를 돌려줘");
        assert!(old.turns[0].tested && old.turns[0].report.contains("통과"));
    }

    #[test]
    fn ignores_files_older_than_the_window_and_honors_configured_folders() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("Users/example");
        let other = dir.path().join("elsewhere/claude");
        write(
            &other.join("projects/-x/a.jsonl"),
            &claude_rows(&home.join("x").to_string_lossy()),
        );
        let roots = Roots::discover(&home, |k| {
            (k == "CLAUDE_CONFIG_DIR").then(|| other.to_string_lossy().into_owned())
        });
        assert_eq!(roots.claude, std::slice::from_ref(&other));
        assert_eq!(index(&roots, 0).len(), 1);
        assert!(index(&roots, i64::MAX).is_empty());
    }

    #[test]
    fn strips_injected_request_text() {
        assert_eq!(
            request("<a-b>x</a-b>\n<c>y</c> 진짜 요청이에요"),
            "진짜 요청이에요"
        );
        assert_eq!(
            request("<local-command-stdout>only</local-command-stdout>"),
            ""
        );
        assert_eq!(request("[Request interrupted by user]"), "");
        assert_eq!(request("x < y 인지 봐줘"), "x < y 인지 봐줘");
    }

    /// Rows of an invented Claude Code session, numbered into a chain: each
    /// row sits under the one before it unless it names a parent.
    struct Chain {
        rows: Vec<serde_json::Value>,
        second: i64,
    }
    impl Chain {
        fn new() -> Self {
            Chain {
                rows: Vec::new(),
                second: 0,
            }
        }
        fn at(&mut self, second: i64) -> &mut Self {
            self.second = second;
            self
        }
        fn push(&mut self, mut row: serde_json::Value) -> String {
            let id = format!("u{}", self.rows.len() + 1);
            let o = row.as_object_mut().unwrap();
            if !o.contains_key("parentUuid") {
                let parent = if self.rows.is_empty() {
                    serde_json::Value::Null
                } else {
                    json!(format!("u{}", self.rows.len()))
                };
                o.insert("parentUuid".into(), parent);
            }
            o.insert("uuid".into(), json!(id));
            let stamp = format!(
                "2026-12-01T{:02}:{:02}:{:02}.000Z",
                1 + self.second / 3600,
                self.second / 60 % 60,
                self.second % 60
            );
            o.insert("timestamp".into(), json!(stamp));
            self.rows.push(row);
            self.second += 1;
            id
        }
        fn person(&mut self, text: &str) -> String {
            self.push(json!({"type":"user","entrypoint":"cli","cwd":"/Users/example/work/app","sessionId":"s-9",
                "origin":{"kind":"human"},"turnOrigin":"human","promptSource":"typed",
                "message":{"role":"user","content":text}}))
        }
        fn says(&mut self, text: &str) -> String {
            self.push(json!({"type":"assistant","cwd":"/Users/example/work/app","message":{"content":[{"type":"text","text":text}]}}))
        }
        fn runs(&mut self, id: &str, command: &str) -> String {
            self.push(
                json!({"type":"assistant","cwd":"/Users/example/work/app","message":{"content":[
                {"type":"tool_use","id":id,"name":"Bash","input":{"command":command}}]}}),
            )
        }
        fn result(&mut self, id: &str, text: &str, error: bool) -> String {
            self.push(json!({"type":"user","message":{"role":"user","content":[
                {"type":"tool_result","tool_use_id":id,"is_error":error,"content":text}]},
                "toolUseResult":{"stdout":text,"stderr":"","interrupted":false}}))
        }
        fn read(&self, dir: &Path) -> Session {
            let path = dir.join("projects/-app/nine.jsonl");
            write(&path, &self.rows);
            let file = stat(&path, Tool::Claude, 0).unwrap();
            read(&file, "/Users/example", &BTreeMap::new()).unwrap()
        }
    }
    /// Long enough to count as work on its own.
    const REPORT: &str = concat!(
        "요청한 내용을 반영했고 관련 파일을 정리했어요. 자세한 내용은 아래에 적었어요. ",
        "화면의 목록과 버튼, 여백, 색을 하나씩 살펴보면서 필요한 부분만 고쳤고, ",
        "고친 뒤에는 화면이 예전과 같은 순서로 그려지는지 다시 한번 확인했어요. ",
        "이 문장은 지어낸 예시이고 실제 작업 기록이 아니에요. 길이를 채우기 위해 조금 더 적어 둘게요. ",
        "마지막으로 바뀐 부분을 처음부터 끝까지 다시 읽어 보았어요."
    );

    #[test]
    fn counts_what_a_person_asked_and_nothing_else() {
        let dir = tempfile::tempdir().unwrap();
        let mut c = Chain::new();
        c.person("목록 화면을 고쳐줘");
        c.runs("t1", "ls");
        c.result("t1", "a", false);
        c.says(REPORT);
        // A notice that a background task ended is not a request.
        c.push(json!({"type":"user","origin":{"kind":"task-notification"},"turnOrigin":"task_notification","promptSource":"system",
            "message":{"content":"<task-notification>done</task-notification>"}}));
        c.says(REPORT);
        // A command that changes the tool asks the agent nothing.
        c.push(json!({"type":"user","origin":{"kind":"human"},"turnOrigin":"human",
            "message":{"content":"<command-name>/model</command-name><command-args>fast</command-args>"}}));
        // The person ran a shell line themselves.
        c.push(json!({"type":"user","origin":{"kind":"human"},"turnOrigin":"human","message":{"content":"<bash-input>ls</bash-input>"}}));
        // A command the person wrote is a request, with its arguments.
        c.push(json!({"type":"user","origin":{"kind":"human"},"turnOrigin":"human",
            "message":{"content":"<command-name>/ship</command-name><command-args>to staging</command-args>"}}));
        c.says(REPORT);
        // Two letters typed by a person are a request.
        c.person("<system-reminder>context</system-reminder>\n응");
        c.says(REPORT);
        let s = c.read(dir.path());
        assert_eq!(s.requests, 3);
        assert!(!s.auto);
        let asked: Vec<&str> = s.turns.iter().map(|t| t.asked.as_str()).collect();
        assert_eq!(asked, ["목록 화면을 고쳐줘", "/ship to staging", "응"]);
        // Only words that could turn out to repeat are kept for counting.
        let kept: Vec<&str> = s.asks.iter().map(|(_, text)| text.as_str()).collect();
        assert_eq!(kept, ["목록 화면을 고쳐줘"]);
    }

    #[test]
    fn a_withdrawn_request_and_a_queued_copy_are_not_counted_twice() {
        let dir = tempfile::tempdir().unwrap();
        let mut c = Chain::new();
        let first = c.person("첫 번째 요청이에요");
        c.says(REPORT);
        // Sent, withdrawn before any answer, edited and sent again.
        let reply = format!("u{}", c.rows.len());
        c.push(
            json!({"type":"user","parentUuid":reply,"origin":{"kind":"human"},"turnOrigin":"human",
            "message":{"content":"버튼 색을 파랑으로 바꿔"}}),
        );
        c.push(
            json!({"type":"user","parentUuid":reply,"origin":{"kind":"human"},"turnOrigin":"human",
            "message":{"content":"버튼 색을 초록으로 바꿔줘"}}),
        );
        c.says(REPORT);
        // Typed while the tool was busy: handed over as an attachment, and
        // written again as a request row when it is taken up.
        c.push(json!({"type":"attachment","attachment":{"type":"queued_command","prompt":"그리고 여백도 넓혀줘","origin":{"kind":"human"},"commandMode":"prompt"}}));
        c.says(REPORT);
        c.person("그리고 여백도 넓혀줘");
        c.says(REPORT);
        // A notice the tool queued for itself.
        c.push(json!({"type":"attachment","attachment":{"type":"queued_command","prompt":"<task-notification>x</task-notification>","origin":{"kind":"task-notification"}}}));
        // The last request has no answer yet. It may still be running.
        c.person("마지막 요청은 아직 답이 없어요");
        let s = c.read(dir.path());
        assert_eq!(first, "u1");
        assert_eq!(s.requests, 4, "{:?}", s.turns);
        let asked: Vec<&str> = s.turns.iter().map(|t| t.asked.as_str()).collect();
        assert_eq!(
            asked,
            [
                "첫 번째 요청이에요",
                "버튼 색을 초록으로 바꿔줘",
                "그리고 여백도 넓혀줘"
            ]
        );
    }

    #[test]
    fn a_long_session_keeps_its_fresh_requests() {
        let day = 86_400;
        let made = |ages: &[i64]| -> Vec<Turn> {
            let turn = |ago: &i64| Turn {
                at: 100 * day - ago * day,
                ..Turn::default()
            };
            ages.iter().map(turn).collect()
        };
        let left = |ages: &[i64], now: i64| {
            let mut turns = made(ages);
            fade(&mut turns, now);
            turns.len()
        };
        let long: Vec<i64> = (0..40).rev().map(|n| n / 3).collect();
        assert_eq!(left(&long, 100 * day), 24, "three a day, eight days");
        // A month later only the newest few are left, as in any session.
        assert_eq!(left(&long, 130 * day), KEEP);
        assert_eq!(left(&[30, 20, 10], 100 * day), 3);
        assert_eq!(left(&[], 100 * day), 0);
        let s = Session {
            turns: made(&long),
            ..Session::default()
        };
        assert_eq!(s.latest().len(), KEEP);
        assert_eq!(s.latest().last().unwrap().at, 100 * day);
    }

    #[test]
    fn replayed_tool_blocks_count_once_but_distinct_edits_count_again() {
        let dir = tempfile::tempdir().unwrap();
        let mut c = Chain::new();
        c.person("Review");
        for (message, call) in [
            ("first", "a"),
            ("first", "a"),
            ("first", "b"),
            ("next", "a"),
            ("", ""),
            ("", ""),
        ] {
            c.push(json!({"type":"assistant","message":{"id":message,"content":[{"type":"tool_use","id":call,"name":"Edit","input":{"file_path":"/Users/example/work/app/a.ts"}}]}}));
        }
        c.says(REPORT);
        let s = c.read(dir.path());
        assert_eq!(s.edits, 5);
        assert_eq!(s.turns[0].edits, 5);
        assert_eq!(s.edit_keys.len(), 3);
        assert_eq!(s.edit_keys, s.turns[0].edit_keys);
    }

    #[test]
    fn successful_previews_and_background_tasks_make_no_commit_or_release() {
        let dir = tempfile::tempdir().unwrap();
        let mut c = Chain::new();
        c.person("Preview");
        for (id, line) in [
            ("one", "git commit --dry-run"),
            ("two", "git push --dry-run"),
            ("three", "node scripts/release.mjs version 1.0.0"),
            ("four", "git commit -m work"),
        ] {
            c.runs(id, line);
            c.result(id, "Exit code 0", false);
            if id == "four" {
                c.rows.last_mut().unwrap()["toolUseResult"]["backgroundTaskId"] = json!("pending");
            }
        }
        c.says(REPORT);
        let s = c.read(dir.path());
        let t = &s.turns[0];
        assert_eq!(t.commands, 4);
        assert!(!t.committed && !t.pushed && !t.deployed);
    }

    #[test]
    fn a_command_counts_by_what_it_ran_and_how_it_ended() {
        let dir = tempfile::tempdir().unwrap();
        let mut c = Chain::new();
        c.person("테스트하고 올려줘");
        c.runs("t1", "grep -rn \"git push\" docs && echo 'npm test'");
        c.result("t1", "docs/a.md: git push", false);
        c.runs("t2", "npm test");
        c.result(
            "t2",
            "Exit code 1\nTests: 2 failed, 10 passed, 12 total",
            true,
        );
        c.runs("t3", "git commit -m wip");
        c.result("t3", "Exit code 1\nnothing to commit", true);
        c.says(REPORT);
        c.person("고치고 다시 해줘");
        c.runs("t4", "npm test");
        c.result("t4", "Tests: 12 passed, 12 total", false);
        c.runs("t5", "git commit -m fix && git push origin main");
        c.result("t5", "[main 1a2b3c4] fix", false);
        c.says(REPORT);
        c.person("배포는 미리 보기만 해줘");
        c.runs("t6", "vercel deploy --dry-run");
        c.result("t6", "ok", false);
        c.runs("t7", "cargo test --workspace");
        c.says(REPORT);
        let s = c.read(dir.path());
        let t = &s.turns;
        assert_eq!(
            (t[0].commands, t[0].tests, t[0].tested),
            (3, Tests::Failed, true)
        );
        assert!(
            !t[0].committed && !t[0].pushed && !t[0].deployed,
            "a failed commit is not a commit"
        );
        assert_eq!(t[1].tests, Tests::Passed);
        assert!(
            t[1].committed && t[1].pushed && !t[1].deployed,
            "a push is not a deploy"
        );
        // A dry run deploys nothing, and a test run with no result is unknown.
        assert!(!t[2].deployed);
        assert_eq!(t[2].tests, Tests::Ran);
        let all = serde_json::to_string(&s).unwrap();
        assert!(!all.contains("nothing to commit") && !all.contains("12 total"));
    }

    #[test]
    fn work_time_is_what_the_turns_took() {
        let dir = tempfile::tempdir().unwrap();
        let mut c = Chain::new();
        c.person("첫 작업");
        c.at(40).says(REPORT);
        c.push(json!({"type":"system","subtype":"turn_duration","durationMs":95_000}));
        // The person was away for an hour. That is not work.
        c.at(3_700).person("둘째 작업");
        c.at(3_760).says(REPORT);
        c.at(3_820).says(REPORT);
        // No duration was recorded for this turn: rows close together count.
        c.at(7_300).person("셋째 작업");
        c.at(7_310).says(REPORT);
        c.push(json!({"type":"system","subtype":"turn_duration","durationMs":10_000}));
        c.push(json!({"type":"system","subtype":"away_summary","content":"셋째 작업까지 마쳤어요. 다음은 테스트를 돌리는 거예요."}));
        let s = c.read(dir.path());
        let took: Vec<u32> = s.turns.iter().map(|t| t.took).collect();
        assert_eq!(took, [95, 120, 10]);
        assert!(s.turns.iter().all(|t| !t.open), "every turn was ended");
        assert_eq!(s.worked, 225);
        assert_eq!(s.hours.iter().map(|(_, n)| n).sum::<u32>(), 225);
        assert_eq!(s.hours.len(), 3, "{:?}", s.hours);
        assert!(s.ended - s.started > 7_000, "the span is not the work time");
        assert!(s.recap.contains("다음은 테스트를") && s.recap_at > 0);

        // Anything asked after the note makes it old news.
        c.person("넷째 작업");
        c.says(REPORT);
        let s = c.read(dir.path());
        assert_eq!(s.recap, "");
        // Nothing says that last turn ended: it may still be running.
        let open: Vec<bool> = s.turns.iter().map(|t| t.open).collect();
        assert_eq!(open, [false, false, false, true]);
    }

    #[test]
    fn a_run_started_by_a_script_is_marked() {
        let dir = tempfile::tempdir().unwrap();
        let mut c = Chain::new();
        c.push(json!({"type":"user","entrypoint":"sdk-cli","cwd":"/Users/example/work/app","message":{"content":"Summarize the diff as JSON"}}));
        c.says(REPORT);
        let s = c.read(dir.path());
        assert!(s.auto);
        assert_eq!(s.requests, 1);

        let home = dir.path().join("Users/example");
        let day = home.join(".codex/sessions/2026/12/03");
        let rows = |originator: &str, extra: serde_json::Value| {
            let mut meta = json!({"id":format!("c-{originator}"),"cwd":home.join("game").to_string_lossy(),"originator":originator});
            meta.as_object_mut()
                .unwrap()
                .extend(extra.as_object().unwrap().clone());
            vec![
                json!({"timestamp":"2026-12-03T03:00:00.000Z","type":"session_meta","payload":meta}),
                json!({"timestamp":"2026-12-03T03:00:02.000Z","type":"event_msg","payload":{"type":"item_completed","item":{"type":"UserMessage","content":[{"type":"text","text":"라운드 시간을 줄여줘"}]}}}),
                json!({"timestamp":"2026-12-03T03:00:09.000Z","type":"event_msg","payload":{"type":"item_completed","item":{"type":"CommandExecution","command":["/bin/zsh","-lc","cargo test"],"exit_code":101,"status":"failed","aggregated_output":"test result: FAILED. 3 passed; 1 failed"}}}),
                json!({"timestamp":"2026-12-03T03:00:30.000Z","type":"event_msg","payload":{"type":"item_completed","item":{"type":"CommandExecution","command":["/bin/zsh","-lc","git commit -m x"],"exit_code":0,"status":"completed","aggregated_output":"[main 1] x"}}}),
                json!({"timestamp":"2026-12-03T03:01:00.000Z","type":"event_msg","payload":{"type":"task_complete","last_agent_message":REPORT,"duration_ms":58_000}}),
            ]
        };
        write(&day.join("rollout-a.jsonl"), &rows("codex_exec", json!({})));
        write(&day.join("rollout-b.jsonl"), &rows("codex-tui", json!({})));
        write(
            &day.join("rollout-c.jsonl"),
            &rows(
                "codex-tui",
                json!({"thread_source":"subagent","parent_thread_id":"c-codex-tui"}),
            ),
        );
        let roots = Roots::discover(&home, |_| None);
        let read_all: Vec<Session> = index(&roots, 0)
            .iter()
            .map(|e| read(&e.file, &home.to_string_lossy(), &BTreeMap::new()).unwrap())
            .collect();
        let auto: Vec<bool> = read_all.iter().map(|s| s.auto).collect();
        assert_eq!(auto, [true, false, true]);
        let t = &read_all[1].turns[0];
        assert_eq!((t.tests, t.committed, t.took), (Tests::Failed, true, 58));
        assert_eq!(read_all[1].worked, 58);
    }

    #[test]
    fn reads_a_record_the_tool_compressed() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("Users/example");
        // One component at a time: the key compares paths as text, and the
        // folder walk spells them with the system's separator.
        let day = [".codex", "sessions", "2026", "11", "02"]
            .iter()
            .fold(home.clone(), |p, c| p.join(c));
        let rows = [
            json!({"timestamp":"2026-11-02T03:00:00.000Z","type":"session_meta","payload":{"id":"c-old","cwd":home.join("game").to_string_lossy(),"originator":"codex-tui"}}),
            json!({"timestamp":"2026-11-02T03:00:02.000Z","type":"event_msg","payload":{"type":"item_completed","item":{"type":"UserMessage","content":[{"type":"text","text":"오래된 요청이에요"}]}}}),
            json!({"timestamp":"2026-11-02T03:01:00.000Z","type":"event_msg","payload":{"type":"task_complete","last_agent_message":REPORT,"duration_ms":30_000}}),
        ];
        let text: String = rows.iter().map(|r| format!("{r}\n")).collect();
        // Two frames, the way a file grows when it is written in parts.
        let (a, b) = text.as_bytes().split_at(text.len() / 2);
        let mut packed = Vec::new();
        for part in [a, b] {
            packed.extend(ruzstd::encoding::compress_to_vec(
                part,
                ruzstd::encoding::CompressionLevel::Fastest,
            ))
        }
        fs::create_dir_all(&day).unwrap();
        let plain = day.join("rollout-old.jsonl");
        fs::write(day.join("rollout-old.jsonl.zst"), packed).unwrap();
        let roots = Roots::discover(&home, |_| None);
        let entries = index(&roots, 0);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].root, home.join("game"));
        let s = read(&entries[0].file, &home.to_string_lossy(), &BTreeMap::new()).unwrap();
        assert!(s.packed);
        assert_eq!(
            (s.requests, s.worked, s.title.as_str()),
            (1, 30, "오래된 요청이에요")
        );
        // The session keeps its name when the tool compresses the file.
        write(&plain, &rows);
        let before = stat(&plain, Tool::Codex, 0).unwrap();
        assert_eq!(before.key(), entries[0].file.key());
        assert_eq!(
            read(&before, &home.to_string_lossy(), &BTreeMap::new())
                .unwrap()
                .id,
            s.id
        );
    }

    #[test]
    fn helpers_add_their_commands_to_the_turn_they_ran_in() {
        let dir = tempfile::tempdir().unwrap();
        let mut c = Chain::new();
        c.person("검증까지 해줘");
        c.at(10).says(REPORT);
        c.at(600).person("커밋해줘");
        c.at(610).says(REPORT);
        let mut s = c.read(dir.path());
        assert_eq!((s.turns[0].tests, s.helpers), (Tests::None, [0, 0]));

        let mut h = Chain::new();
        h.at(20).runs("h1", "npm test");
        h.result("h1", "Tests: 12 passed, 12 total", false);
        h.push(json!({"type":"assistant","message":{"content":[{"type":"tool_use","id":"h2","name":"Edit","input":{"file_path":"/Users/example/work/app/a.ts"}}]}}));
        h.at(620).runs("h3", "git commit -m done");
        h.result("h3", "[main 2] done", false);
        h.runs("h4", "ls");
        let folder = dir
            .path()
            .join("projects/-app/nine/subagents/workflows/wf-1");
        write(&folder.join("agent-a.jsonl"), &h.rows);
        let files = helper_files(&dir.path().join("projects/-app/nine.jsonl"));
        assert_eq!(files.len(), 1);
        let helper = read_helper(&files[0]);
        assert_eq!(
            (helper.commands, helper.edits, helper.marks.len()),
            (3, 1, 2)
        );
        for _ in 0..2 {
            s.with_helpers([&helper].into_iter());
            assert_eq!(s.helpers, [3, 1]);
            assert_eq!(
                (s.turns[0].tests, s.turns[0].committed),
                (Tests::Passed, false)
            );
            assert!(s.turns[1].committed);
        }
        assert!(!serde_json::to_string(&helper).unwrap().contains("npm"));
    }

    #[test]
    fn a_session_started_above_a_project_goes_where_its_work_was() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("Users/example");
        let top = home.join("work");
        for repo in ["app", "site"] {
            fs::create_dir_all(top.join(repo).join(".git")).unwrap()
        }
        // A second checkout of the app.
        let tree = top.join("trees/app-fix");
        fs::create_dir_all(top.join("app/.git/worktrees/app-fix")).unwrap();
        fs::create_dir_all(&tree).unwrap();
        fs::write(
            tree.join(".git"),
            format!(
                "gitdir: {}\n",
                top.join("app/.git/worktrees/app-fix").display()
            ),
        )
        .unwrap();
        assert_eq!(main_repository(&tree), top.join("app"));
        assert_eq!(main_repository(&top.join("site")), top.join("site"));

        let edit = |c: &mut Chain, path: PathBuf| {
            c.push(json!({"type":"assistant","cwd":top.to_string_lossy(),"message":{"content":[
                {"type":"tool_use","id":"e","name":"Edit","input":{"file_path":path.to_string_lossy()}}]}}));
        };
        let session = |edits: &[PathBuf]| {
            let mut c = Chain::new();
            c.push(json!({"type":"user","cwd":top.to_string_lossy(),"origin":{"kind":"human"},"message":{"content":"여러 곳을 고쳐줘"}}));
            for path in edits {
                edit(&mut c, path.clone())
            }
            c.says(REPORT);
            let path = dir.path().join("projects/-work/one.jsonl");
            write(&path, &c.rows);
            let file = stat(&path, Tool::Claude, 0).unwrap();
            let mut places = Places::new(&home);
            let read = read_placed(
                &file,
                &home.to_string_lossy(),
                &BTreeMap::new(),
                &mut places,
            )
            .unwrap();
            (read.session.scope, read.main)
        };
        let app = |n: &str| top.join("app/src").join(n);
        let mostly = [
            app("a.ts"),
            app("b.ts"),
            app("c.ts"),
            tree.join("d.ts"),
            top.join("site/x.ts"),
        ];
        assert_eq!(session(&mostly), (Scope::Above, Some(top.join("app"))));
        let spread = [app("a.ts"), top.join("site/x.ts"), top.join("site/y.ts")];
        assert_eq!(session(&spread), (Scope::Mixed, None));
        assert_eq!(session(&[top.join("notes.md")]), (Scope::Outside, None));
    }
}
