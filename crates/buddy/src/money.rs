//! What today's answers would cost at list price, and how much each open
//! session carries along. Both come from the numbers a tool writes next to
//! each answer. The words of a session are never looked at, nothing goes over
//! the network, and only records of the projects the person chose are opened.
//!
//! A day of records can be gigabytes. So the first look goes from the end of
//! a record back to where today begins, and every later look reads only what
//! was added since.
use crate::{
    history::{self, FileRef, Roots, Tool},
    readings::{Money, Spent, Stand},
};
use regex::bytes::Regex;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashMap},
    fs,
    io::{self, BufRead, BufReader, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::LazyLock,
    time::UNIX_EPOCH,
};

/// The day both price pages were read. The two tables below are those pages.
pub const PRICES: &str = "2026-12-31";
/// What one search on the web costs with either tool's maker.
const SEARCH: f64 = 0.01;
const HOUR: i64 = 3_600;

/// US dollars for a million tokens.
struct Rate {
    model: &'static str,
    input: f64,
    output: f64,
    /// Input that was read from the cache.
    cached: f64,
    /// Times `input` for tokens written to the cache, for the short and the
    /// long time it is kept.
    wrote: [f64; 2],
    /// Times everything in the fast and in the ultrafast mode, or 0 where the
    /// page names no price.
    fast: [f64; 2],
    /// A prompt of more tokens than the first number costs this many times
    /// more: what goes in, and what comes out.
    long: Option<(f64, f64, f64)>,
}
/// <https://platform.claude.com/docs/en/about-claude/pricing>
const fn claude(model: &'static str, input: f64, output: f64, cached: f64) -> Rate {
    Rate {
        model,
        input,
        output,
        cached,
        wrote: [1.25, 2.0],
        fast: [0.0; 2],
        long: None,
    }
}
const fn quick(rate: Rate) -> Rate {
    Rate {
        fast: [2.0, 0.0],
        ..rate
    }
}
/// <https://platform.openai.com/docs/pricing>
const fn gpt(model: &'static str, input: f64, output: f64, cached: f64, ultra: f64) -> Rate {
    Rate {
        model,
        input,
        output,
        cached,
        wrote: [1.25, 2.5],
        fast: [2.0, ultra],
        long: Some((272_000.0, 2.0, 1.5)),
    }
}
/// The models before those. Writing to their cache costs nothing extra.
const fn older(
    model: &'static str,
    input: f64,
    output: f64,
    cached: f64,
    fast: f64,
    long: bool,
) -> Rate {
    Rate {
        model,
        input,
        output,
        cached,
        wrote: [1.0, 1.0],
        fast: [fast, 0.0],
        long: if long {
            Some((272_000.0, 2.0, 1.5))
        } else {
            None
        },
    }
}
const RATES: [Rate; 40] = [
    quick(claude("claude-fable-5-2", 8.0, 40.0, 0.2)),
    quick(claude("claude-mythos-5-2", 8.0, 40.0, 0.2)),
    claude("claude-fable-5-1", 10.0, 50.0, 0.25),
    claude("claude-mythos-5-1", 10.0, 50.0, 0.25),
    claude("claude-fable-5", 10.0, 50.0, 1.0),
    claude("claude-mythos-5", 10.0, 50.0, 1.0),
    quick(claude("claude-opus-5-6", 4.0, 20.0, 0.2)),
    quick(claude("claude-opus-5-5", 4.0, 20.0, 0.2)),
    quick(claude("claude-opus-5", 5.0, 25.0, 0.5)),
    claude("claude-opus-4-8", 5.0, 25.0, 0.5),
    claude("claude-opus-4-7", 5.0, 25.0, 0.5),
    claude("claude-opus-4-6", 5.0, 25.0, 0.5),
    claude("claude-opus-4-5", 5.0, 25.0, 0.5),
    claude("claude-opus-4-1", 15.0, 75.0, 1.5),
    claude("claude-opus-4", 15.0, 75.0, 1.5),
    claude("claude-sonnet-5-6", 2.0, 10.0, 0.1),
    claude("claude-sonnet-5-5", 2.0, 10.0, 0.1),
    claude("claude-sonnet-5", 2.0, 10.0, 0.2),
    claude("claude-sonnet-4-6", 3.0, 15.0, 0.3),
    claude("claude-sonnet-4-5", 3.0, 15.0, 0.3),
    claude("claude-sonnet-4", 3.0, 15.0, 0.3),
    Rate {
        long: Some((100_000.0, 5.0, 5.0)),
        ..claude("claude-haiku-5-5", 0.1, 0.5, 0.01)
    },
    claude("claude-haiku-4-5", 1.0, 5.0, 0.1),
    gpt("gpt-6.3-astra", 8.0, 40.0, 0.4, 0.0),
    gpt("gpt-6.2-astra", 8.0, 40.0, 0.4, 3.0),
    gpt("gpt-6-astra", 10.0, 50.0, 1.0, 6.0),
    gpt("gpt-6.2-sol", 2.0, 10.0, 0.1, 3.0),
    gpt("gpt-6.1-sol", 2.0, 10.0, 0.1, 6.0),
    gpt("gpt-6-sol", 2.0, 10.0, 0.2, 0.0),
    gpt("gpt-6.1-terra", 1.0, 5.0, 0.05, 0.0),
    gpt("gpt-6-luna", 0.1, 0.5, 0.01, 0.0),
    gpt("gpt-5.6-sol", 5.0, 30.0, 0.5, 0.0),
    gpt("gpt-5.6-terra", 2.0, 12.0, 0.2, 0.0),
    gpt("gpt-5.6-luna", 0.2, 1.2, 0.02, 0.0),
    // Their fast mode has no price for a long prompt, so it has none here.
    older("gpt-5.5", 5.0, 30.0, 0.5, 0.0, true),
    older("gpt-5.4", 2.5, 15.0, 0.25, 0.0, true),
    older("gpt-5.4-mini", 0.75, 4.5, 0.075, 2.0, false),
    older("gpt-5.4-nano", 0.2, 1.25, 0.02, 0.0, false),
    older("gpt-5.2", 1.75, 14.0, 0.175, 2.0, false),
    older("gpt-5.1", 1.25, 10.0, 0.125, 2.0, false),
];

/// How fast an answer was asked for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Speed {
    #[default]
    Normal,
    Fast,
    Ultra,
    /// A mode this version knows no price of.
    Other,
}
impl Speed {
    fn of(word: Option<&str>) -> Self {
        match word.unwrap_or_default() {
            "" | "standard" | "default" | "auto" => Self::Normal,
            // The name fast mode had before 2026-07-30 is still in records.
            "fast" | "priority" => Self::Fast,
            "ultrafast" => Self::Ultra,
            _ => Self::Other,
        }
    }
}
/// The tokens of one request.
#[derive(Clone, Copy, Debug, Default)]
struct Tokens {
    /// Neither read from the cache nor written to it.
    fresh: f64,
    cached: f64,
    wrote: f64,
    /// Written to the cache for the longer time.
    held: f64,
    output: f64,
}
impl Tokens {
    fn prompt(&self) -> f64 {
        self.fresh + self.cached + self.wrote + self.held
    }
}
/// "claude-opus-5-6-20260101[1m]" and "claude-opus-5-6" are one model.
fn plain(model: &str) -> String {
    let model = model.trim().to_ascii_lowercase();
    let model = model.split('[').next().unwrap_or_default().trim_end();
    let dated = model
        .rsplit_once('-')
        .filter(|(_, day)| day.len() == 8 && day.bytes().all(|c| c.is_ascii_digit()));
    // A model's name is a word of its maker. One that a person made up for a
    // server of their own is not worth more than a line.
    crate::mask::clip(dated.map_or(model, |(name, _)| name), 60)
}
/// What one request costs, or nothing where the pages name no price for it.
fn price(model: &str, t: Tokens, speed: Speed) -> Option<f64> {
    let rate = RATES.iter().find(|r| r.model == model)?;
    let times = match speed {
        Speed::Normal => 1.0,
        Speed::Fast => rate.fast[0],
        Speed::Ultra => rate.fast[1],
        Speed::Other => 0.0,
    };
    if times == 0.0 {
        return None;
    }
    let (into, out) = match rate.long {
        Some((most, into, out)) if t.prompt() > most => (into, out),
        _ => (1.0, 1.0),
    };
    let input = t.fresh * rate.input
        + t.cached * rate.cached
        + (t.wrote * rate.wrote[0] + t.held * rate.wrote[1]) * rate.input;
    Some((input * into + t.output * rate.output * out) * times / 1e6)
}

// ---- rows ------------------------------------------------------------------

#[derive(Default, Deserialize)]
#[serde(default)]
struct ClaudeRow {
    #[serde(rename = "type")]
    kind: Option<String>,
    subtype: Option<String>,
    timestamp: Option<String>,
    cwd: Option<String>,
    uuid: Option<String>,
    #[serde(rename = "requestId")]
    request: Option<String>,
    #[serde(rename = "isSidechain")]
    helper: Option<bool>,
    message: Option<Message>,
}
#[derive(Default, Deserialize)]
#[serde(default)]
struct Message {
    id: Option<String>,
    model: Option<String>,
    usage: Option<Usage>,
}
#[derive(Default, Deserialize)]
#[serde(default)]
struct Usage {
    #[serde(rename = "type")]
    kind: Option<String>,
    model: Option<String>,
    input_tokens: Option<f64>,
    output_tokens: Option<f64>,
    cache_read_input_tokens: Option<f64>,
    cache_creation_input_tokens: Option<f64>,
    cache_creation: Option<Writes>,
    speed: Option<String>,
    inference_geo: Option<String>,
    server_tool_use: Option<Searches>,
    /// The requests behind one answer, when there was more than one.
    iterations: Option<Vec<Usage>>,
}
#[derive(Default, Deserialize)]
#[serde(default)]
struct Writes {
    ephemeral_1h_input_tokens: Option<f64>,
}
#[derive(Default, Deserialize)]
#[serde(default)]
struct Searches {
    web_search_requests: Option<f64>,
}
fn count(n: Option<f64>) -> f64 {
    n.unwrap_or(0.0).max(0.0)
}
impl Usage {
    fn tokens(&self) -> Tokens {
        let wrote = count(self.cache_creation_input_tokens);
        let held = self.cache_creation.as_ref();
        let held = count(held.and_then(|w| w.ephemeral_1h_input_tokens)).min(wrote);
        Tokens {
            fresh: count(self.input_tokens),
            cached: count(self.cache_read_input_tokens),
            wrote: wrote - held,
            held,
            output: count(self.output_tokens),
        }
    }
    /// The requests this answer took. The totals of an answer leave out what
    /// an advisor and a compaction used, so with more than one the parts are
    /// added up instead.
    fn parts(&self) -> &[Usage] {
        match &self.iterations {
            Some(parts) if parts.len() > 1 => parts,
            _ => std::slice::from_ref(self),
        }
    }
    fn cost(&self, model: &str) -> Option<f64> {
        let speed = Speed::of(self.speed.as_deref());
        let mut usd = 0.0;
        for part in self.parts() {
            let other = part.model.as_deref().map(plain);
            usd += price(other.as_deref().unwrap_or(model), part.tokens(), speed)?
        }
        if self.inference_geo.as_deref() == Some("us") {
            usd *= 1.1
        }
        let searches = self.server_tool_use.as_ref();
        Some(usd + count(searches.and_then(|s| s.web_search_requests)) * SEARCH)
    }
    /// What the last request of this answer handed to the model.
    fn carried(&self) -> f64 {
        let own = |u: &&Usage| u.kind.as_deref().is_none_or(|k| k == "message");
        let last = self.parts().iter().rfind(own).unwrap_or(self);
        last.tokens().prompt()
    }
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct CodexRow {
    #[serde(rename = "type")]
    kind: Option<String>,
    timestamp: Option<String>,
    payload: Option<CodexPayload>,
}
#[derive(Default, Deserialize)]
#[serde(default)]
struct CodexPayload {
    #[serde(rename = "type")]
    kind: Option<String>,
    model: Option<String>,
    response_id: Option<String>,
    usage: Option<CodexUsage>,
    thread_settings: Option<CodexSettings>,
}
#[derive(Default, Deserialize)]
#[serde(default)]
struct CodexSettings {
    model: Option<String>,
    service_tier: Option<String>,
}
#[derive(Default, Deserialize)]
#[serde(default)]
struct CodexUsage {
    /// All of what went in, also what was read from the cache or written.
    input_tokens: Option<f64>,
    cached_input_tokens: Option<f64>,
    cache_write_input_tokens: Option<f64>,
    output_tokens: Option<f64>,
}
impl CodexUsage {
    fn tokens(&self) -> Tokens {
        let all = count(self.input_tokens);
        let cached = count(self.cached_input_tokens).min(all);
        // The record does not say for how long, so it is the usual time.
        let wrote = count(self.cache_write_input_tokens).min(all - cached);
        Tokens {
            fresh: all - cached - wrote,
            cached,
            wrote,
            held: 0.0,
            output: count(self.output_tokens),
        }
    }
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Stamp {
    timestamp: Option<String>,
}
fn epoch(text: Option<&str>) -> Option<i64> {
    Some(text?.parse::<jiff::Timestamp>().ok()?.as_second())
}
/// Most rows are words and pictures. Only one that holds these is parsed.
static CLAUDE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#""usage""#).expect("a word"));
static CODEX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new("token_usage_record|turn_context|thread_settings_applied").expect("three words")
});

// ---- files -----------------------------------------------------------------

/// A longer row is a picture or a file someone pasted. It is stepped over.
const ROW: u64 = 64 << 20;
/// Hands every finished row from `from` on to `take`, and returns where the
/// last one ends. A row without its end is still being written.
fn each(file: &fs::File, from: u64, mut take: impl FnMut(&[u8]) -> bool) -> io::Result<u64> {
    let mut reader = BufReader::with_capacity(1 << 20, file);
    reader.seek(SeekFrom::Start(from))?;
    let mut at = from;
    let mut row = Vec::new();
    loop {
        if row.capacity() > 4 << 20 {
            row = Vec::new()
        }
        row.clear();
        let (mut size, mut whole) = (0, true);
        loop {
            let n = (&mut reader).take(ROW).read_until(b'\n', &mut row)? as u64;
            size += n;
            if n < ROW || row.last() == Some(&b'\n') {
                break;
            }
            whole = false;
            row.clear()
        }
        if row.last() != Some(&b'\n') {
            return Ok(at);
        }
        at += size;
        if whole && !take(&row) {
            return Ok(at);
        }
    }
}
/// Rows are written in the order they happened, give or take this long.
const JITTER: i64 = 600;
/// Where the rows since `from` begin in a record that only grows. It looks
/// further and further back from the end until a row is older.
fn start(file: &fs::File, size: u64, from: i64) -> io::Result<u64> {
    let mut back = 1 << 20;
    while back < size {
        // The probe lands inside a row, so the one it lands in is let go.
        let at = each(file, size - back, |_| false)?;
        let (mut left, mut found, mut length) = (60, None, 0);
        let end = each(file, at, |row| {
            let stamp = serde_json::from_slice::<Stamp>(row).ok();
            found = stamp.and_then(|s| epoch(s.timestamp.as_deref()));
            length = row.len() as u64;
            left -= 1;
            found.is_none() && left > 0
        })?;
        if found.is_some_and(|t| t < from - JITTER) {
            return Ok(end - length);
        }
        back *= 2
    }
    Ok(0)
}
/// The last bytes that were read. A file with other bytes there is not the
/// one that was read, however long it is.
fn seal(mut file: &fs::File, at: u64) -> io::Result<Vec<u8>> {
    let from = at.saturating_sub(48);
    let mut out = Vec::new();
    file.seek(SeekFrom::Start(from))?;
    file.take(at - from).read_to_end(&mut out)?;
    Ok(out)
}

/// How far one record was read.
#[derive(Default)]
struct Place {
    size: u64,
    /// In nanoseconds: a record can change twice within a second.
    modified: u128,
    at: u64,
    seal: Vec<u8>,
    /// What Codex said last about the answers that follow.
    model: String,
    speed: Speed,
}
struct Answer {
    /// Nothing when its price is not known.
    usd: Option<f64>,
    at: i64,
    project: u64,
    model: usize,
}

/// Which records may be read, and what they count for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Plan {
    /// The projects the person chose: id and folder.
    pub folders: Vec<(u64, String)>,
    /// Claude Code and Codex.
    pub sources: [bool; 2],
    /// Sessions started in a folder above a project that did their work in
    /// it, by the key of their record.
    pub placed: BTreeMap<String, u64>,
}
/// The project a record counts for.
#[derive(Clone, Copy)]
enum Owner {
    One(u64),
    /// Started above several projects: each answer counts where it was given.
    Row,
}
impl Plan {
    /// Follows the rule the time of a session is counted by: see
    /// `state::scan`. `root` is the folder the session was started in.
    fn owner(&self, root: &Path) -> Option<Owner> {
        let chosen = |p: &Path| {
            let path = p.to_string_lossy();
            self.folders.iter().find(|f| f.1 == path).map(|f| f.0)
        };
        if let Some(id) = chosen(root) {
            return Some(Owner::One(id));
        }
        if root.join(".git").exists() {
            return chosen(&history::main_repository(root)).map(Owner::One);
        }
        let above = |f: &(u64, String)| Path::new(&f.1).starts_with(root);
        self.folders.iter().any(above).then_some(Owner::Row)
    }
    /// The innermost chosen folder around a place.
    fn around(&self, cwd: &str) -> Option<u64> {
        self.folders
            .iter()
            .filter(|f| Path::new(cwd).starts_with(&f.1))
            .max_by_key(|f| f.1.len())
            .map(|f| f.0)
    }
}

/// Every answer since local midnight, once.
#[derive(Default)]
pub struct Ledger {
    plan: Plan,
    /// Local midnight.
    today: i64,
    /// What is older is not looked at. Shortly after midnight the last hour
    /// began yesterday.
    from: i64,
    /// The folder the sessions of a Claude Code folder, or of one Codex
    /// record, were started in.
    launched: HashMap<PathBuf, PathBuf>,
    files: HashMap<PathBuf, Place>,
    /// By a digest of the answer's own name, never the name itself.
    answers: HashMap<[u8; 16], Answer>,
    models: Vec<String>,
}
impl Ledger {
    /// Reads what was written since the last look. `today` is local midnight.
    /// `go` is asked before each record: once it says no, nothing more is
    /// opened and the look counts as unfinished.
    pub fn look(
        &mut self,
        roots: &Roots,
        plan: &Plan,
        (today, now): (i64, i64),
        go: &dyn Fn() -> bool,
    ) -> bool {
        let from = today.min(now - HOUR);
        // Other projects, or a midnight that moved back with the time zone:
        // what was stepped over before counts now. A clock that is set right
        // by a moment is not that.
        if self.plan != *plan || from + 120 < self.from {
            *self = Self {
                plan: plan.clone(),
                launched: std::mem::take(&mut self.launched),
                ..Self::default()
            }
        }
        self.today = today;
        if from > self.from {
            self.answers.retain(|_, a| a.at >= from);
            let old = (from - 2 * 86_400).max(0) as u128 * 1_000_000_000;
            self.files.retain(|_, p| p.modified > old);
            self.from = from
        }
        for (file, owner) in self.records(roots) {
            if !go() {
                return false;
            }
            // One that cannot be read now is tried again at the next look.
            let _ = self.read(&file, owner);
        }
        true
    }

    fn launch(&mut self, key: &Path, file: &FileRef, home: &Path) -> Option<PathBuf> {
        if let Some(root) = self.launched.get(key) {
            return Some(root.clone());
        }
        let cwd = history::launch_folder(file)?;
        let root = history::project_root(Path::new(&cwd), home);
        self.launched.insert(key.to_path_buf(), root.clone());
        Some(root)
    }
    /// The records of chosen projects that changed today, those of the
    /// helpers a session started among them.
    fn records(&mut self, roots: &Roots) -> Vec<(FileRef, Owner)> {
        let mut out = Vec::new();
        let plan = self.plan.clone();
        let placed = |f: &FileRef, owner| match (owner, plan.placed.get(&f.key())) {
            (Owner::Row, Some(id)) => Owner::One(*id),
            _ => owner,
        };
        for root in roots.claude.iter().filter(|_| plan.sources[0]) {
            for dir in history::folders(&root.join("projects")) {
                let known = self.launched.get(&dir).cloned();
                let launched = known.or_else(|| {
                    let files = history::jsonl(&dir, false);
                    let files = files
                        .iter()
                        .filter_map(|p| history::stat(p, Tool::Claude, 0));
                    let newest = files.max_by_key(|f| f.modified)?;
                    self.launch(&dir, &newest, &roots.home)
                });
                let Some(owner) = launched.and_then(|root| plan.owner(&root)) else {
                    continue;
                };
                for path in history::jsonl(&dir, false) {
                    if let Some(file) = history::stat(&path, Tool::Claude, self.from) {
                        let owner = placed(&file, owner);
                        out.push((file, owner))
                    }
                }
                for session in history::folders(&dir) {
                    // The folder of a session has the name of its record.
                    let mut record = session.into_os_string();
                    record.push(".jsonl");
                    let record = PathBuf::from(record);
                    let of = FileRef {
                        path: record.clone(),
                        tool: Tool::Claude,
                        size: 0,
                        modified: 0,
                    };
                    let owner = placed(&of, owner);
                    let helpers = history::helper_files(&record);
                    let today = helpers.into_iter().filter(|f| f.modified >= self.from);
                    out.extend(today.map(|f| (f, owner)))
                }
            }
        }
        for root in roots.codex.iter().filter(|_| plan.sources[1]) {
            for day in days(root) {
                for path in history::jsonl(&day, true) {
                    let Some(file) = history::stat(&path, Tool::Codex, self.from) else {
                        continue;
                    };
                    let launched = self.launch(&path, &file, &roots.home);
                    if let Some(owner) = launched.and_then(|root| plan.owner(&root)) {
                        let owner = placed(&file, owner);
                        out.push((file, owner))
                    }
                }
            }
        }
        out
    }

    fn read(&mut self, record: &FileRef, owner: Owner) -> io::Result<()> {
        let file = fs::File::open(&record.path)?;
        let meta = file.metadata()?;
        let (size, modified) = (meta.len(), nanos(&meta));
        let known = self.files.get(&record.path);
        if known.is_some_and(|p| p.size == size && p.modified == modified) {
            return Ok(());
        }
        let mut place = self.files.remove(&record.path).unwrap_or_default();
        if record.packed() {
            // Compressed when it was finished, so there is no place to go on
            // from. What was read before that is known by its name.
            place = Place::default();
            for row in history::lines(&record.path, None).into_iter().flatten() {
                self.codex(row.as_bytes(), owner, &mut place)
            }
        } else {
            let grown = place.at > 0 && size >= place.at && seal(&file, place.at)? == place.seal;
            if !grown {
                // New, or another file under this name. An answer that was
                // counted already is known by its name.
                place = Place::default();
                if record.tool == Tool::Claude {
                    place.at = start(&file, size, self.from)?
                }
            }
            let from = place.at;
            place.at = match record.tool {
                Tool::Claude => each(&file, from, |row| {
                    self.claude(row, owner);
                    true
                })?,
                // Its model and its mode are named once, before the answers.
                Tool::Codex => each(&file, from, |row| {
                    self.codex(row, owner, &mut place);
                    true
                })?,
            };
            place.seal = seal(&file, place.at)?
        }
        (place.size, place.modified) = (size, modified);
        self.files.insert(record.path.clone(), place);
        Ok(())
    }

    fn claude(&mut self, row: &[u8], owner: Owner) {
        if !CLAUDE.is_match(row) {
            return;
        }
        let Ok(row) = serde_json::from_slice::<ClaudeRow>(row) else {
            return;
        };
        let Some(message) = row
            .message
            .filter(|_| row.kind.as_deref() == Some("assistant"))
        else {
            return;
        };
        let (Some(usage), Some(at)) = (message.usage, epoch(row.timestamp.as_deref())) else {
            return;
        };
        let model = plain(message.model.as_deref().unwrap_or_default());
        // What the tool itself says in an answer's place costs nothing.
        if model.is_empty() || model == "<synthetic>" {
            return;
        }
        let Some(id) = message.id.or(row.request).or(row.uuid) else {
            return;
        };
        let used = usage.parts().iter().map(Usage::tokens);
        let used: f64 = used.map(|t| t.prompt() + t.output).sum();
        let cwd = row.cwd.unwrap_or_default();
        if used > 0.0 {
            self.answer(["claude", &id], at, owner, &cwd, &model, usage.cost(&model))
        }
    }
    fn codex(&mut self, row: &[u8], owner: Owner, place: &mut Place) {
        if !CODEX.is_match(row) {
            return;
        }
        let Ok(CodexRow {
            kind,
            timestamp,
            payload: Some(said),
        }) = serde_json::from_slice(row)
        else {
            return;
        };
        match (kind.as_deref(), said.kind.as_deref()) {
            (Some("turn_context"), _) => {
                if let Some(model) = said.model {
                    place.model = plain(&model)
                }
            }
            (_, Some("thread_settings_applied")) => {
                let Some(set) = said.thread_settings else {
                    return;
                };
                if let Some(model) = set.model {
                    place.model = plain(&model)
                }
                place.speed = Speed::of(set.service_tier.as_deref())
            }
            (Some("token_usage_record"), _) => {
                let model = said
                    .model
                    .map_or_else(|| place.model.clone(), |m| plain(&m));
                let (Some(usage), Some(id), Some(at)) =
                    (said.usage, said.response_id, epoch(timestamp.as_deref()))
                else {
                    return;
                };
                let tokens = usage.tokens();
                if model.is_empty() || tokens.prompt() + tokens.output == 0.0 {
                    return;
                }
                let usd = price(&model, tokens, place.speed);
                self.answer(["codex", &id], at, owner, "", &model, usd)
            }
            _ => {}
        }
    }
    /// One answer is on several rows while it is written, and is copied when
    /// a session is taken up again. It counts once, at its highest reading,
    /// from when it began.
    fn answer(
        &mut self,
        id: [&str; 2],
        at: i64,
        owner: Owner,
        cwd: &str,
        model: &str,
        usd: Option<f64>,
    ) {
        if at < self.from {
            return;
        }
        let project = match owner {
            Owner::One(id) => id,
            Owner::Row => match self.plan.around(cwd) {
                Some(id) => id,
                None => return,
            },
        };
        let digest = Sha256::digest(format!("{}\n{}", id[0], id[1]));
        let id: [u8; 16] = std::array::from_fn(|i| digest[i]);
        let model = match self.models.iter().position(|m| m == model) {
            Some(n) => n,
            None => {
                self.models.push(model.to_owned());
                self.models.len() - 1
            }
        };
        let new = Answer {
            usd,
            at,
            project,
            model,
        };
        let held = self.answers.entry(id).or_insert(new);
        held.at = held.at.min(at);
        if usd.is_some_and(|n| held.usd.is_none_or(|old| n > old)) {
            held.usd = usd;
            held.model = model
        }
    }

    /// What was read, for local day `day`.
    pub fn money(&self, now: i64, day: i64) -> Money {
        let mut rows: BTreeMap<(u64, &str), Spent> = BTreeMap::new();
        for a in self.answers.values() {
            let model = &self.models[a.model];
            let row = rows
                .entry((a.project, model.as_str()))
                .or_insert_with(|| Spent {
                    project: a.project,
                    model: model.clone(),
                    ..Spent::default()
                });
            let today = a.at >= self.today;
            let Some(usd) = a.usd else {
                row.unpriced += u32::from(today);
                continue;
            };
            if today {
                row.usd += usd
            }
            if a.at > now - HOUR {
                row.hour += usd
            }
        }
        let round = |n: f64| (n * 1e4).round() / 1e4;
        Money {
            state: Stand::Ok,
            day,
            prices: PRICES,
            rows: rows
                .into_values()
                .map(|r| Spent {
                    usd: round(r.usd),
                    hour: round(r.hour),
                    ..r
                })
                .collect(),
        }
    }
}
fn nanos(meta: &fs::Metadata) -> u128 {
    let modified = meta.modified().ok();
    modified
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos())
}
/// The folders Codex keeps a day's records in, the newest day last.
fn days(root: &Path) -> Vec<PathBuf> {
    let years = history::folders(&root.join("sessions"));
    let months = years.iter().flat_map(|y| history::folders(y));
    months.flat_map(|m| history::folders(&m)).collect()
}

// ---- open sessions -----------------------------------------------------------

/// An open session of a chosen project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Open {
    pub tool: Tool,
    /// The tool's own name for it.
    pub session: String,
    pub cwd: String,
}
#[derive(Default)]
struct Weight {
    path: Option<PathBuf>,
    /// When its record was last looked for and not found.
    missed: i64,
    size: u64,
    modified: u128,
    tokens: u64,
}
/// How much each open session hands to the model with every answer.
#[derive(Default)]
pub struct Weights {
    known: HashMap<(Tool, String), Weight>,
}
/// How much of a record's end is read, a little at first.
const ENDS: [u64; 3] = [256 << 10, 4 << 20, 32 << 20];
/// A session whose record was not found is looked for again after this long.
const AGAIN: i64 = 60;
impl Weights {
    /// The tokens of the last answer of each session, by its key among the
    /// open ones. One that is not known has none.
    pub fn look(&mut self, roots: &Roots, open: &[Open], now: i64) -> BTreeMap<String, u64> {
        self.known
            .retain(|(tool, id), _| open.iter().any(|o| o.tool == *tool && o.session == *id));
        let mut out = BTreeMap::new();
        for o in open {
            let known = self.known.entry((o.tool, o.session.clone())).or_default();
            let gone = known.path.as_ref().is_none_or(|p| !p.is_file());
            if gone && !(0..AGAIN).contains(&(now - known.missed)) {
                known.path = record(roots, o);
                known.missed = if known.path.is_none() { now } else { 0 }
            }
            let Some(path) = &known.path else {
                continue;
            };
            let Ok(meta) = fs::metadata(path) else {
                continue;
            };
            let (size, modified) = (meta.len(), nanos(&meta));
            if (known.size, known.modified) != (size, modified) {
                if let Ok(tokens) = carried(path, o.tool, size) {
                    (known.size, known.modified, known.tokens) = (size, modified, tokens)
                }
            }
            if known.tokens > 0 {
                out.insert(history::session_key(o.tool, &o.session), known.tokens);
            }
        }
        out
    }
}
/// Where the record of a session is.
fn record(roots: &Roots, o: &Open) -> Option<PathBuf> {
    // It becomes part of a path.
    let fits = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    if o.session.is_empty() || !o.session.chars().all(fits) {
        return None;
    }
    match o.tool {
        Tool::Claude => {
            let name = format!("{}.jsonl", o.session);
            let plain = |c: char| if c.is_ascii_alphanumeric() { c } else { '-' };
            let usual: String = o.cwd.chars().map(plain).collect();
            let newest = |paths: Vec<PathBuf>| {
                let files = paths
                    .iter()
                    .filter_map(|p| history::stat(p, Tool::Claude, 0));
                files.max_by_key(|f| f.modified).map(|f| f.path)
            };
            let all = |root: &PathBuf| root.join("projects");
            let first = roots.claude.iter().map(|r| all(r).join(&usual).join(&name));
            newest(first.collect()).or_else(|| {
                let dirs = roots.claude.iter().flat_map(|r| history::folders(&all(r)));
                newest(dirs.map(|d| d.join(&name)).collect())
            })
        }
        Tool::Codex => {
            let end = format!("{}.jsonl", o.session);
            roots.codex.iter().find_map(|root| {
                let mut days = days(root);
                days.reverse();
                days.iter()
                    .flat_map(|d| history::jsonl(d, false))
                    .find(|p| p.to_string_lossy().ends_with(&end))
            })
        }
    }
}
/// What the last answer in a record was handed. Only its end is read.
fn carried(path: &Path, tool: Tool, size: u64) -> io::Result<u64> {
    let mut file = fs::File::open(path)?;
    for most in ENDS {
        let from = size.saturating_sub(most);
        let mut tail = Vec::new();
        file.seek(SeekFrom::Start(from))?;
        (&file).take(size - from).read_to_end(&mut tail)?;
        // The first row is cut off, unless this is the whole file.
        let rows = tail.split(|c| *c == b'\n').skip(usize::from(from > 0));
        let rows: Vec<&[u8]> = rows.collect();
        for row in rows.into_iter().rev() {
            let found = match tool {
                Tool::Claude => claude_carries(row),
                Tool::Codex => codex_carries(row),
            };
            if let Some(tokens) = found {
                return Ok(tokens as u64);
            }
        }
        if from == 0 {
            break;
        }
    }
    Ok(0)
}
static SHORTER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#""usage"|compact_boundary"#).expect("two words"));
fn claude_carries(row: &[u8]) -> Option<f64> {
    if !SHORTER.is_match(row) {
        return None;
    }
    let row: ClaudeRow = serde_json::from_slice(row).ok()?;
    if row.helper == Some(true) {
        return None;
    }
    // Everything before it was put into a few words. How much is carried now
    // is known with the next answer.
    if row.subtype.as_deref() == Some("compact_boundary") {
        return Some(0.0);
    }
    if row.kind.as_deref() != Some("assistant") {
        return None;
    }
    let carried = row.message?.usage?.carried();
    (carried > 0.0).then_some(carried)
}
fn codex_carries(row: &[u8]) -> Option<f64> {
    if !CODEX.is_match(row) {
        return None;
    }
    let row: CodexRow = serde_json::from_slice(row).ok()?;
    if row.kind.as_deref() != Some("token_usage_record") {
        return None;
    }
    let carried = row.payload?.usage?.tokens().prompt();
    (carried > 0.0).then_some(carried)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};
    use std::io::Write;

    /// Local midnight of the day the tests are about, and five in the
    /// afternoon of it.
    const TODAY: i64 = 1_797_519_600;
    const NOW: i64 = TODAY + 17 * HOUR;

    struct Place {
        _dir: tempfile::TempDir,
        home: PathBuf,
        roots: Roots,
    }
    impl Place {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let home = dir.path().to_path_buf();
            let roots = Roots {
                home: home.clone(),
                claude: vec![home.join(".claude")],
                codex: vec![home.join(".codex")],
            };
            Self {
                _dir: dir,
                home,
                roots,
            }
        }
        /// A place below the home folder, written as this system writes it.
        fn at(&self, name: &str) -> PathBuf {
            self.home.join(name).components().collect()
        }
        /// A project with a repository of its own.
        fn repo(&self, name: &str) -> String {
            let path = self.at(name);
            fs::create_dir_all(path.join(".git")).unwrap();
            path.to_string_lossy().into_owned()
        }
        fn claude(&self, name: &str) -> PathBuf {
            self.at(".claude/projects").join(name)
        }
        fn codex(&self, name: &str) -> PathBuf {
            self.at(".codex/sessions/2026/12/17").join(name)
        }
    }
    fn plan(folders: &[(u64, &str)]) -> Plan {
        Plan {
            folders: folders.iter().map(|(id, p)| (*id, p.to_string())).collect(),
            sources: [true, true],
            placed: BTreeMap::new(),
        }
    }
    fn stamp(at: i64) -> String {
        jiff::Timestamp::from_second(at).unwrap().to_string()
    }
    fn text(rows: &[Value]) -> String {
        rows.iter().map(|r| format!("{r}\n")).collect()
    }
    fn append(path: &Path, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut file = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .unwrap();
        file.write_all(text.as_bytes()).unwrap();
        // The day of the tests, not the day they run on.
        touch(path, NOW + fs::metadata(path).unwrap().len() as i64 % 1_000)
    }
    fn touch(path: &Path, at: i64) {
        let file = fs::OpenOptions::new().write(true).open(path).unwrap();
        file.set_modified(UNIX_EPOCH + std::time::Duration::from_secs(at as u64))
            .unwrap()
    }
    /// An answer of a million tokens out, so its price is the rate itself.
    fn said(id: &str, at: i64, cwd: &str, model: &str, usage: Value) -> Value {
        json!({"type": "assistant", "timestamp": stamp(at), "cwd": cwd, "uuid": format!("{id}-row"),
            "message": {"id": id, "model": model, "usage": usage, "content": [{"type": "text", "text": "words"}]}})
    }
    fn million(id: &str, at: i64, cwd: &str) -> Value {
        said(
            id,
            at,
            cwd,
            "claude-opus-5-6",
            json!({"input_tokens": 0, "output_tokens": 1_000_000}),
        )
    }
    fn used(id: &str, at: i64, model: Option<&str>, usage: Value) -> Value {
        let mut row = json!({"type": "token_usage_record", "timestamp": stamp(at),
            "payload": {"response_id": id, "usage": usage}});
        if let Some(model) = model {
            row["payload"]["model"] = json!(model)
        }
        row
    }
    fn look(ledger: &mut Ledger, place: &Place, plan: &Plan) -> Vec<Spent> {
        assert!(ledger.look(&place.roots, plan, (TODAY, NOW), &|| true));
        ledger.money(NOW, 1).rows
    }
    fn total(rows: &[Spent]) -> f64 {
        rows.iter().map(|r| r.usd).sum()
    }
    fn cost(model: &str, usage: Value) -> Option<f64> {
        let usage: Usage = serde_json::from_value(usage).unwrap();
        usage.cost(&plain(model)).map(|n| (n * 1e6).round() / 1e6)
    }

    #[test]
    fn an_answer_costs_what_the_price_page_says() {
        let all = json!({"input_tokens": 1_000_000, "output_tokens": 100_000,
            "cache_read_input_tokens": 1_000_000, "cache_creation_input_tokens": 300_000,
            "cache_creation": {"ephemeral_5m_input_tokens": 200_000, "ephemeral_1h_input_tokens": 100_000}});
        // 4 in, 2 out, 0.2 read, 0.2 M at 5 for five minutes, 0.1 M at 8.
        assert_eq!(cost("claude-opus-5-6", all.clone()), Some(8.0));
        // One model under every name a record gives it.
        for name in [
            "claude-opus-5-6[1m]",
            "claude-opus-5-6-20261101",
            "Claude-Opus-5-6-20261101[1m]",
        ] {
            assert_eq!(cost(name, all.clone()), Some(8.0), "{name}");
        }
        // Without the split it was kept for the usual five minutes.
        assert_eq!(
            cost(
                "claude-opus-5-6",
                json!({"cache_creation_input_tokens": 1_000_000})
            ),
            Some(5.0)
        );
        let mut fast = all.clone();
        fast["speed"] = json!("fast");
        assert_eq!(cost("claude-opus-5-6", fast.clone()), Some(16.0));
        // The page names no fast price for this one, so there is none here.
        assert_eq!(cost("claude-sonnet-5-6", fast), None);
        let mut home = all.clone();
        home["inference_geo"] = json!("us");
        home["server_tool_use"] = json!({"web_search_requests": 3});
        assert_eq!(cost("claude-opus-5-6", home), Some(8.83));
        // Close to a name that is known is not known.
        for name in [
            "claude-opus-9",
            "claude-opus-5-60",
            "claude-mythos-preview",
            "my-model",
            "",
        ] {
            assert_eq!(cost(name, all.clone()), None, "{name}");
        }
    }

    #[test]
    fn a_long_prompt_costs_more_where_the_page_says_so() {
        let haiku = |input: u32| {
            cost(
                "claude-haiku-5-5",
                json!({"input_tokens": input, "output_tokens": 100_000}),
            )
        };
        assert_eq!(haiku(100_000), Some(0.06));
        assert_eq!(haiku(200_000), Some(0.35));
        let gpt = |model: &str, usage: Value, speed| {
            let usage: CodexUsage = serde_json::from_value(usage).unwrap();
            price(model, usage.tokens(), speed).map(|n| (n * 1e6).round() / 1e6)
        };
        // Its input already holds what was cached and what was written.
        let short = json!({"input_tokens": 200_000, "cached_input_tokens": 100_000,
            "cache_write_input_tokens": 40_000, "output_tokens": 10_000});
        assert_eq!(
            gpt("gpt-6.3-astra", short.clone(), Speed::Normal),
            Some(1.32)
        );
        assert_eq!(gpt("gpt-6.3-astra", short.clone(), Speed::Fast), Some(2.64));
        assert_eq!(
            gpt("gpt-6.2-astra", short.clone(), Speed::Ultra),
            Some(3.96)
        );
        assert_eq!(gpt("gpt-6.3-astra", short.clone(), Speed::Ultra), None);
        assert_eq!(gpt("gpt-6.3-astra", short, Speed::of(Some("flex"))), None);
        let long = json!({"input_tokens": 300_000, "cached_input_tokens": 100_000, "output_tokens": 10_000});
        assert_eq!(gpt("gpt-6.3-astra", long, Speed::Normal), Some(3.88));
        // Numbers that do not add up never make a price below nothing.
        let odd = json!({"input_tokens": 10, "cached_input_tokens": 500, "output_tokens": -5});
        assert!(gpt("gpt-6.3-astra", odd, Speed::Normal).unwrap() >= 0.0);
    }

    #[test]
    fn the_parts_of_an_answer_are_priced_by_who_did_them() {
        let one = json!({"output_tokens": 1_000_000, "iterations": [{"type": "message", "output_tokens": 1_000_000}]});
        assert_eq!(cost("claude-sonnet-5-6", one), Some(10.0));
        let two = json!({"output_tokens": 1_000_000, "iterations": [
            {"type": "message", "output_tokens": 1_000_000},
            {"type": "advisor_message", "model": "claude-opus-5-6", "output_tokens": 1_000_000}]});
        assert_eq!(cost("claude-sonnet-5-6", two), Some(30.0));
    }

    #[test]
    fn an_answer_counts_once_at_its_highest_reading() {
        let place = Place::new();
        let app = place.repo("app");
        let plan = plan(&[(1, &app)]);
        let file = place.claude("app").join("one.jsonl");
        let part = |n: u32| {
            said(
                "a",
                NOW - 60,
                &app,
                "claude-opus-5-6",
                json!({"output_tokens": n}),
            )
        };
        append(&file, &text(&[part(1), part(500_000), part(100)]));
        let mut ledger = Ledger::default();
        assert_eq!(total(&look(&mut ledger, &place, &plan)), 10.0);
        // Taken up again, the session begins with a copy of what was said.
        append(
            &place.claude("app").join("two.jsonl"),
            &text(&[part(500_000), million("b", NOW - 30, &app)]),
        );
        let rows = look(&mut ledger, &place, &plan);
        assert_eq!((rows.len(), total(&rows), rows[0].hour), (1, 30.0, 30.0));
        assert_eq!(
            (rows[0].project, rows[0].model.as_str()),
            (1, "claude-opus-5-6")
        );
    }

    #[test]
    fn a_later_look_reads_only_what_was_added() {
        let place = Place::new();
        let app = place.repo("app");
        let plan = plan(&[(1, &app)]);
        let file = place.claude("app").join("one.jsonl");
        append(
            &file,
            &text(&[
                million("a", NOW - 7_200, &app),
                million("b", NOW - 60, &app),
            ]),
        );
        let mut ledger = Ledger::default();
        assert_eq!(total(&look(&mut ledger, &place, &plan)), 40.0);
        // If the start were read again, "c" in the place of "a" would count.
        let old = fs::read_to_string(&file).unwrap();
        fs::write(&file, old.replace("\"id\":\"a\"", "\"id\":\"c\"")).unwrap();
        append(&file, &text(&[million("d", NOW - 5, &app)]));
        let rows = look(&mut ledger, &place, &plan);
        assert_eq!((total(&rows), rows[0].hour), (60.0, 40.0));
        // A row that is still being written waits for its end.
        let row = text(&[million("e", NOW - 4, &app)]);
        append(&file, &row[..90]);
        assert_eq!(total(&look(&mut ledger, &place, &plan)), 60.0);
        append(&file, &row[90..]);
        assert_eq!(total(&look(&mut ledger, &place, &plan)), 80.0);
    }

    #[test]
    fn a_record_that_was_replaced_is_read_again() {
        let place = Place::new();
        let app = place.repo("app");
        let plan = plan(&[(1, &app)]);
        let file = place.claude("app").join("one.jsonl");
        append(
            &file,
            &text(&[million("a", NOW - 60, &app), million("b", NOW - 50, &app)]),
        );
        let mut ledger = Ledger::default();
        assert_eq!(total(&look(&mut ledger, &place, &plan)), 40.0);
        // Shorter than before: what was paid for stays, "c" is new.
        fs::write(&file, "").unwrap();
        append(&file, &text(&[million("c", NOW - 40, &app)]));
        assert_eq!(total(&look(&mut ledger, &place, &plan)), 60.0);
        // Longer than before, with other rows in it.
        fs::write(&file, "").unwrap();
        append(
            &file,
            &text(&[
                million("dddd", NOW - 40, &app),
                million("eeee", NOW - 40, &app),
                million("ffff", NOW - 40, &app),
            ]),
        );
        assert_eq!(total(&look(&mut ledger, &place, &plan)), 120.0);
        // Gone altogether.
        fs::remove_file(&file).unwrap();
        assert_eq!(total(&look(&mut ledger, &place, &plan)), 120.0);
    }

    #[test]
    fn the_first_look_steps_over_what_is_older() {
        let place = Place::new();
        let app = place.repo("app");
        let file = place.claude("app").join("one.jsonl");
        // Four megabytes of the day before, with a picture among them.
        let mut old: Vec<Value> = (0..400)
            .map(|n| {
                let mut row = million(&format!("old{n}"), TODAY - 40_000 + n, &app);
                row["message"]["content"][0]["text"] =
                    json!("x".repeat(if n == 200 { 1_500_000 } else { 8_000 }));
                row
            })
            .collect();
        old.push(json!({"type": "summary", "text": "a row without a time"}));
        old.push(million("late", TODAY - 1, &app));
        append(&file, &text(&old));
        let size = fs::metadata(&file).unwrap().len();
        append(&file, &text(&[million("new", TODAY, &app)]));
        let open = fs::File::open(&file).unwrap();
        let whole = open.metadata().unwrap().len();
        let from = start(&open, whole, TODAY).unwrap();
        assert!(from > size / 2 && from < size, "{from} of {size}");
        let mut ledger = Ledger::default();
        assert_eq!(total(&look(&mut ledger, &place, &plan(&[(1, &app)]))), 20.0);
        // A record of today from its first row is read from there.
        assert_eq!(start(&open, whole, TODAY - 90_000).unwrap(), 0);
        // One that has not changed today is not opened at all.
        touch(&file, TODAY - 5);
        assert!(look(&mut Ledger::default(), &place, &plan(&[(1, &app)])).is_empty());
    }

    #[test]
    fn midnight_and_a_clock_set_back() {
        let place = Place::new();
        let app = place.repo("app");
        let plan = plan(&[(1, &app)]);
        let file = place.claude("app").join("one.jsonl");
        append(
            &file,
            &text(&[
                million("a", TODAY + 60, &app),
                million("b", TODAY + 86_000, &app),
            ]),
        );
        let mut ledger = Ledger::default();
        let mut at = |today: i64, now: i64| {
            assert!(ledger.look(&place.roots, &plan, (today, now), &|| true));
            let rows = ledger.money(now, 0).rows;
            (total(&rows), rows.iter().map(|r| r.hour).sum::<f64>())
        };
        assert_eq!(at(TODAY, TODAY + 86_100), (40.0, 20.0));
        // A new day begins at nothing, and its first hour looks back.
        assert_eq!(at(TODAY + 86_400, TODAY + 86_500), (0.0, 20.0));
        assert_eq!(at(TODAY + 86_400, TODAY + 90_100), (0.0, 0.0));
        // The day before again: the clock was set back, or the traveller went
        // west. Nothing in the file has changed since it was read.
        assert_eq!(at(TODAY, TODAY + 86_100), (40.0, 20.0));
    }

    #[test]
    fn helpers_count_for_the_session_that_started_them() {
        let place = Place::new();
        let app = place.repo("app");
        let dir = place.claude("app");
        append(
            &dir.join("one.jsonl"),
            &text(&[million("a", TODAY - 60, &app)]),
        );
        touch(&dir.join("one.jsonl"), TODAY - 50);
        // They go on for longer than the record of the session itself.
        let mut helper = million("h", NOW - 60, "/somewhere/else");
        helper["isSidechain"] = json!(true);
        append(&dir.join("one/subagents/agent-1.jsonl"), &text(&[helper]));
        let rows = look(&mut Ledger::default(), &place, &plan(&[(1, &app)]));
        assert_eq!((rows.len(), total(&rows), rows[0].project), (1, 20.0, 1));
    }

    #[test]
    fn only_chosen_projects_and_sources_are_read() {
        let place = Place::new();
        let (app, other) = (place.repo("app"), place.repo("other"));
        append(
            &place.claude("app").join("one.jsonl"),
            &text(&[million("a", NOW - 60, &app)]),
        );
        append(
            &place.claude("other").join("two.jsonl"),
            &text(&[million("b", NOW - 60, &other)]),
        );
        let meta = json!({"type": "session_meta", "payload": {"id": "x", "cwd": app}});
        let row = used(
            "c",
            NOW - 60,
            Some("gpt-6.3-astra"),
            json!({"output_tokens": 100_000, "input_tokens": 0}),
        );
        append(&place.codex("rollout-x.jsonl"), &text(&[meta, row]));
        let mut ledger = Ledger::default();
        let mut only = plan(&[(1, &app)]);
        assert_eq!(total(&look(&mut ledger, &place, &only)), 24.0);
        // Whatever changes about the choice, it is all counted anew.
        only.sources = [true, false];
        assert_eq!(total(&look(&mut ledger, &place, &only)), 20.0);
        only.sources = [false, true];
        assert_eq!(total(&look(&mut ledger, &place, &only)), 4.0);
        let both = plan(&[(1, &app), (2, &other)]);
        assert_eq!(total(&look(&mut ledger, &place, &both)), 44.0);
        assert!(look(&mut ledger, &place, &plan(&[])).is_empty());
        // Told to stop, it opens nothing more.
        let mut ledger = Ledger::default();
        assert!(!ledger.look(&place.roots, &both, (TODAY, NOW), &|| false));
        assert!(ledger.money(NOW, 1).rows.is_empty());
    }

    #[test]
    fn a_session_above_the_projects_counts_where_it_worked() {
        let place = Place::new();
        let (app, other) = (place.repo("work/app"), place.repo("work/other"));
        let above = place.home.join("work").to_string_lossy().into_owned();
        let file = place.claude("work").join("one.jsonl");
        append(
            &file,
            &text(&[
                million("a", NOW - 90, &above),
                million("b", NOW - 80, &app),
                million("c", NOW - 70, &format!("{app}/src")),
                million("d", NOW - 60, &other),
            ]),
        );
        let mut only = plan(&[(1, &app)]);
        assert_eq!(total(&look(&mut Ledger::default(), &place, &only)), 40.0);
        // Once its time counts for a project, so do all its answers.
        let key = history::stat(&file, Tool::Claude, 0).unwrap().key();
        only.placed.insert(key, 1);
        assert_eq!(total(&look(&mut Ledger::default(), &place, &only)), 80.0);
    }

    #[test]
    fn a_working_tree_counts_for_its_repository() {
        let place = Place::new();
        let app = place.repo("app");
        let tree = place.home.join("tree");
        fs::create_dir_all(place.home.join("app/.git/worktrees/tree")).unwrap();
        fs::create_dir_all(&tree).unwrap();
        fs::write(
            tree.join(".git"),
            // As git writes it, on Windows too.
            format!("gitdir: {}/.git/worktrees/tree\n", app.replace('\\', "/")),
        )
        .unwrap();
        fs::write(
            place.home.join("app/.git/worktrees/tree/commondir"),
            "../..\n",
        )
        .unwrap();
        let cwd = tree.to_string_lossy().into_owned();
        append(
            &place.claude("tree").join("one.jsonl"),
            &text(&[million("a", NOW - 60, &cwd)]),
        );
        assert_eq!(
            total(&look(&mut Ledger::default(), &place, &plan(&[(1, &app)]))),
            20.0
        );
    }

    #[test]
    fn codex_names_its_model_and_mode_before_the_answers() {
        let place = Place::new();
        let app = place.repo("app");
        let meta = json!({"type": "session_meta", "payload": {"id": "x", "cwd": app}});
        let context = |model: &str| json!({"type": "turn_context", "payload": {"model": model}});
        let mode = |tier: Value| {
            json!({"type": "event_msg", "payload": {"type": "thread_settings_applied",
            "thread_settings": {"model": "gpt-6.3-astra", "service_tier": tier}}})
        };
        let out = json!({"input_tokens": 0, "output_tokens": 100_000});
        let file = place.codex("rollout-x.jsonl");
        append(
            &file,
            &text(&[
                meta,
                context("gpt-6.3-astra"),
                used("a", NOW - 9, None, out.clone()),
                mode(json!("priority")),
            ]),
        );
        let mut ledger = Ledger::default();
        let plan = plan(&[(1, &app)]);
        assert_eq!(total(&look(&mut ledger, &place, &plan)), 4.0);
        // What was said last still holds at the next look.
        append(&file, &text(&[used("b", NOW - 8, None, out.clone())]));
        assert_eq!(total(&look(&mut ledger, &place, &plan)), 12.0);
        append(
            &file,
            &text(&[
                mode(json!(null)),
                context("gpt-6-luna"),
                used("c", NOW - 7, None, out.clone()),
                used("d", NOW - 6, Some("gpt-9"), out),
            ]),
        );
        let rows = look(&mut ledger, &place, &plan);
        let by: Vec<_> = rows
            .iter()
            .map(|r| (r.model.as_str(), r.usd, r.unpriced))
            .collect();
        assert_eq!(
            by,
            [
                ("gpt-6-luna", 0.05, 0),
                ("gpt-6.3-astra", 12.0, 0),
                ("gpt-9", 0.0, 1)
            ]
        );
        // Compressed when it is finished, it holds nothing new.
        let packed = ruzstd::encoding::compress_to_vec(
            fs::read(&file).unwrap().as_slice(),
            ruzstd::encoding::CompressionLevel::Fastest,
        );
        fs::remove_file(&file).unwrap();
        let zipped = place.codex("rollout-x.jsonl.zst");
        fs::write(&zipped, packed).unwrap();
        touch(&zipped, NOW);
        assert_eq!(look(&mut ledger, &place, &plan), rows);
        assert_eq!(look(&mut Ledger::default(), &place, &plan), rows);
    }

    #[test]
    fn a_model_without_a_price_is_named_and_not_counted() {
        let place = Place::new();
        let app = place.repo("app");
        append(
            &place.claude("app").join("one.jsonl"),
            &text(&[
                million("a", NOW - 60, &app),
                said(
                    "b",
                    NOW - 50,
                    &app,
                    "claude-opus-9-20270101",
                    json!({"output_tokens": 5}),
                ),
                said(
                    "c",
                    NOW - 40,
                    &app,
                    "<synthetic>",
                    json!({"output_tokens": 5}),
                ),
                said(
                    "d",
                    NOW - 30,
                    &app,
                    "claude-opus-9",
                    json!({"output_tokens": 0}),
                ),
            ]),
        );
        let rows = look(&mut Ledger::default(), &place, &plan(&[(1, &app)]));
        let by: Vec<_> = rows
            .iter()
            .map(|r| (r.model.as_str(), r.usd, r.unpriced))
            .collect();
        assert_eq!(
            by,
            [("claude-opus-5-6", 20.0, 0), ("claude-opus-9", 0.0, 1)]
        );
    }

    fn weigh(weights: &mut Weights, place: &Place, open: &[Open], now: i64) -> Vec<u64> {
        weights
            .look(&place.roots, open, now)
            .into_values()
            .collect()
    }
    fn open(tool: Tool, session: &str, cwd: &str) -> Open {
        Open {
            tool,
            session: session.into(),
            cwd: cwd.into(),
        }
    }
    #[test]
    fn an_open_session_weighs_what_its_last_answer_was_handed() {
        let place = Place::new();
        let file = place.claude("-work-my-app").join("s-1.jsonl");
        let usage = |n: u32| json!({"input_tokens": 3, "cache_read_input_tokens": n, "cache_creation_input_tokens": 100, "output_tokens": 9_999});
        let row = |id, n| said(id, NOW, "/work/my.app", "claude-opus-5-6", usage(n));
        let mut helper = row("h", 7_000_000);
        helper["isSidechain"] = json!(true);
        append(&file, &text(&[row("a", 1_000), row("b", 150_000), helper]));
        // What came after it does not fit into the first piece from the end.
        let mut long =
            json!({"type": "user", "message": {"content": "\"usage\" compact_boundary"}});
        long["pasted"] = json!("x".repeat(600_000));
        append(&file, &text(&[long]));
        let sessions = [
            open(Tool::Claude, "s-1", "/work/my.app"),
            open(Tool::Claude, "none", "/work/my.app"),
        ];
        let mut weights = Weights::default();
        let got = weights.look(&place.roots, &sessions, NOW);
        let key = history::session_key(Tool::Claude, "s-1");
        assert_eq!(got, BTreeMap::from([(key, 150_103)]));
        append(&file, &text(&[row("c", 160_000)]));
        assert_eq!(weigh(&mut weights, &place, &sessions, NOW), [160_103]);
        // Put into a few words: unknown until the next answer.
        append(
            &file,
            &text(&[json!({"type": "system", "subtype": "compact_boundary"})]),
        );
        assert!(weigh(&mut weights, &place, &sessions, NOW).is_empty());
        append(&file, &text(&[row("d", 20_000)]));
        assert_eq!(weigh(&mut weights, &place, &sessions, NOW), [20_103]);
        // Closed, it is forgotten.
        assert!(weigh(&mut weights, &place, &[], NOW).is_empty());
        assert!(weights.known.is_empty());
    }

    #[test]
    fn a_record_in_another_folder_or_of_codex_is_found() {
        let place = Place::new();
        let mut weights = Weights::default();
        let sessions = [
            open(Tool::Claude, "s-2", "/moved"),
            open(Tool::Codex, "t-9", "/work"),
            open(Tool::Claude, "../s-2", "/moved"),
        ];
        assert!(weigh(&mut weights, &place, &sessions, NOW).is_empty());
        let row = said(
            "a",
            NOW,
            "/moved",
            "claude-opus-5-6",
            json!({"input_tokens": 50}),
        );
        append(&place.claude("elsewhere").join("s-2.jsonl"), &text(&[row]));
        append(
            &place.codex("rollout-2026-12-17-t-9.jsonl"),
            &text(&[
                used(
                    "a",
                    NOW,
                    None,
                    json!({"input_tokens": 900, "cached_input_tokens": 800, "output_tokens": 5}),
                ),
                used(
                    "b",
                    NOW,
                    None,
                    json!({"input_tokens": 950, "cached_input_tokens": 800, "output_tokens": 5}),
                ),
            ]),
        );
        // Its folder is not searched again at every look.
        assert!(weigh(&mut weights, &place, &sessions, NOW + 5).is_empty());
        let mut got = weigh(&mut weights, &place, &sessions, NOW + AGAIN);
        got.sort();
        assert_eq!(got, [50, 950]);
    }
}
