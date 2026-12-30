//! How much of each tool's allowance is left, as the tools wrote it down on
//! this computer. Codex keeps it in its session records. Claude Code keeps
//! the last answer it got in its settings file. Nothing is asked over the
//! network, and no account name or key is read.
use crate::history::{self, Roots, Tool};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{Read, Seek, SeekFrom},
    path::Path,
};

/// How many of the newest Codex records are looked at.
const RECENT: usize = 6;
/// How much of the end of each one is read.
const TAIL: u64 = 768 * 1024;
/// Claude Code's settings file can be large. More than this is not read.
const SETTINGS: u64 = 24 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Gauge {
    pub tool: Tool,
    /// Percent of the allowance that is left.
    pub left: u8,
    /// Hours the allowance covers. 168 is a week.
    pub window: u32,
    /// When it fills up again.
    pub resets: i64,
    /// When the tool wrote it down.
    pub read: i64,
}

/// Whether an account can be used.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Signed {
    #[default]
    Checking,
    In,
    Out,
}
/// A coding tool's account as the screens list it. The address is only shown
/// on this computer, so the person can tell two accounts apart.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub id: String,
    /// "claude" or "codex".
    pub tool: String,
    pub who: String,
    pub plan: String,
    pub state: Signed,
    /// Percent left of the allowance that runs out first, where it is known.
    pub left: Option<u8>,
    pub resets: i64,
}
impl Account {
    /// Whether it can draw something now.
    pub fn ready(&self) -> bool {
        self.state == Signed::In && self.left != Some(0)
    }
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct ClaudeSettings {
    #[serde(rename = "cachedUsageUtilization")]
    cached: Option<ClaudeUsage>,
}
#[derive(Default, Deserialize)]
#[serde(default)]
struct ClaudeUsage {
    #[serde(rename = "fetchedAtMs")]
    fetched: f64,
    utilization: ClaudeWindows,
}
#[derive(Default, Deserialize)]
#[serde(default)]
struct ClaudeWindows {
    five_hour: Option<ClaudeWindow>,
    seven_day: Option<ClaudeWindow>,
}
#[derive(Default, Deserialize)]
#[serde(default)]
struct ClaudeWindow {
    utilization: Option<f64>,
    resets_at: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct CodexRow {
    timestamp: String,
    payload: CodexPayload,
}
#[derive(Default, Deserialize)]
#[serde(default)]
struct CodexPayload {
    rate_limits: Option<CodexLimits>,
}
#[derive(Default, Deserialize)]
#[serde(default)]
struct CodexLimits {
    primary: Option<CodexWindow>,
    secondary: Option<CodexWindow>,
}
#[derive(Default, Deserialize)]
#[serde(default)]
struct CodexWindow {
    used_percent: Option<f64>,
    window_minutes: Option<f64>,
    resets_at: Option<f64>,
}

fn epoch(text: &str) -> Option<i64> {
    text.parse::<jiff::Timestamp>().ok().map(|t| t.as_second())
}
fn left(used: f64) -> Option<u8> {
    used.is_finite()
        .then(|| (100.0 - used.clamp(0.0, 100.0)).round() as u8)
}
/// The window with the least left is the one that will stop the person. One
/// that has already filled up again says nothing about now.
fn tightest(rows: impl Iterator<Item = Gauge>, now: i64) -> Option<Gauge> {
    rows.filter(|g| g.resets > now).min_by_key(|g| g.left)
}

/// What Claude Code last wrote about one account in its settings file.
pub fn claude(path: &Path, now: i64) -> Option<Gauge> {
    if fs::metadata(path).ok()?.len() > SETTINGS {
        return None;
    }
    let settings: ClaudeSettings = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
    let usage = settings.cached?;
    let read = (usage.fetched / 1_000.0) as i64;
    let row = |window: Option<ClaudeWindow>, hours: u32| {
        let w = window?;
        Some(Gauge {
            tool: Tool::Claude,
            left: left(w.utilization?)?,
            window: hours,
            resets: epoch(&w.resets_at?)?,
            read,
        })
    };
    tightest(
        [
            row(usage.utilization.five_hour, 5),
            row(usage.utilization.seven_day, 168),
        ]
        .into_iter()
        .flatten(),
        now,
    )
}

fn codex(path: &Path, now: i64) -> Option<Gauge> {
    let mut file = fs::File::open(path).ok()?;
    let size = file.metadata().ok()?.len();
    file.seek(SeekFrom::Start(size.saturating_sub(TAIL))).ok()?;
    let mut tail = Vec::new();
    file.take(TAIL).read_to_end(&mut tail).ok()?;
    let tail = String::from_utf8_lossy(&tail);
    let line = tail
        .lines()
        .rev()
        .find(|l| l.contains("\"rate_limits\":{"))?;
    let row: CodexRow = serde_json::from_str(line).ok()?;
    let read = epoch(&row.timestamp).unwrap_or(0);
    let limits = row.payload.rate_limits?;
    let gauge = |window: Option<CodexWindow>| {
        let w = window?;
        Some(Gauge {
            tool: Tool::Codex,
            left: left(w.used_percent?)?,
            window: (w.window_minutes.unwrap_or(0.0) / 60.0).round() as u32,
            resets: w.resets_at? as i64,
            read,
        })
    };
    tightest(
        [gauge(limits.primary), gauge(limits.secondary)]
            .into_iter()
            .flatten(),
        now,
    )
}

/// One row per tool, from the newest thing it wrote. A tool that wrote
/// nothing usable has no row.
pub fn read(roots: &Roots, now: i64) -> Vec<Gauge> {
    let mut out = Vec::new();
    let settings = roots
        .claude
        .iter()
        .map(|r| r.join(".claude.json"))
        .chain([roots.home.join(".claude.json")]);
    out.extend(
        settings
            .filter_map(|p| claude(&p, now))
            .max_by_key(|g| g.read),
    );
    let mut files: Vec<_> = history::index(
        &Roots {
            claude: Vec::new(),
            ..roots.clone()
        },
        now - 8 * 86_400,
    )
    .into_iter()
    .map(|e| e.file)
    .filter(|f| !f.packed())
    .collect();
    files.sort_by_key(|f| std::cmp::Reverse(f.modified));
    out.extend(
        files
            .iter()
            .take(RECENT)
            .filter_map(|f| codex(&f.path, now))
            .max_by_key(|g| g.read),
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_798_000_000;

    #[test]
    fn reads_what_both_tools_wrote_and_nothing_else() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        fs::create_dir_all(home.join(".claude/projects")).unwrap();
        fs::write(
            home.join(".claude.json"),
            r#"{"oauthAccount":{"emailAddress":"a@example.com"},"cachedUsageUtilization":{"fetchedAtMs":1797999000000,"utilization":{"five_hour":{"utilization":38.2,"resets_at":"2026-12-23T07:00:00+00:00"},"seven_day":{"utilization":20,"resets_at":"2026-12-28T00:00:00+00:00"}}}}"#,
        )
        .unwrap();
        let day = home.join(".codex/sessions/2026/12/22");
        fs::create_dir_all(&day).unwrap();
        let meta = r#"{"timestamp":"2026-12-22T00:00:00Z","type":"session_meta","payload":{"id":"x","cwd":"/tmp"}}"#;
        let row = r#"{"timestamp":"2026-12-22T01:00:00Z","type":"event_msg","payload":{"type":"token_count","rate_limits":{"primary":{"used_percent":77.0,"window_minutes":10080,"resets_at":1798342553},"secondary":null}}}"#;
        fs::write(
            day.join("rollout-2026-12-22T00-00-00-x.jsonl"),
            format!("{meta}\n{row}\n"),
        )
        .unwrap();
        let roots = Roots::discover(home, |_| None);
        let rows = read(&roots, 1_797_990_000);
        assert_eq!(rows.len(), 2);
        assert_eq!((rows[0].left, rows[0].window), (62, 5));
        assert_eq!((rows[1].left, rows[1].window), (23, 168));
        assert!(!serde_json::to_string(&rows).unwrap().contains("example"));
    }

    #[test]
    fn a_window_that_filled_up_again_says_nothing() {
        let rows = [Gauge {
            tool: Tool::Codex,
            left: 3,
            window: 5,
            resets: NOW - 1,
            read: NOW - 9,
        }];
        assert_eq!(tightest(rows.into_iter(), NOW), None);
    }
}
