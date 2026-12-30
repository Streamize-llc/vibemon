//! The menu bar slime moves while a coding agent works in a project you chose.
//! On macOS there is one slime for every session at work, up to `CROWD`. A
//! Windows tray icon is one square, so there one slime stands for them all.
//! One working session walks slowly, two walk faster and three or more run,
//! the way a CPU meter speeds up a running cat. When a turn ends they hop
//! once. While a session waits for you (an approval, a question, or a
//! finished turn you have not been back to) they stand still and look up,
//! whatever else runs. With nothing open one slime sleeps. While drafts worth
//! posting wait they turn yellow, and they hop when one arrives.
//!
//! What is open comes from `live`, which asks the coding tools. This module
//! keeps the part that reads the last rows of a session's record: the kind
//! of the rows (who wrote it, whether a turn ended), not what they say.
use crate::sample::MARK;
use buddy::history::{self, Roots, Tool};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc,
    },
    time::{Duration, Instant, UNIX_EPOCH},
};

/// What the last rows of a session file say about the agent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    /// A request, a tool call or a tool result is open: the agent has the turn.
    Working,
    /// The agent finished a reply: the person has the turn.
    Ended,
    /// Interrupted, or only a local command ran. Nothing is waiting.
    Idle,
}

/// A session counts as working only while its file changed this recently, so
/// a tool that never returned does not keep the slime running.
pub const WORKING_FOR: i64 = 10 * 60;
/// A finished reply keeps the slime looking up for this long.
pub const WAITING_FOR: i64 = 30 * 60;
/// Files changed longer ago than this are not watched closely.
pub const HOT_FOR: i64 = 35 * 60;
const LOOK: Duration = Duration::from_millis(1000);
const LIST: Duration = Duration::from_secs(20);
const TAIL: [u64; 2] = [64 * 1024, 512 * 1024];

/// Reads the newest complete rows of `tail`. `whole` says the bytes start at
/// the top of the file, so the first line is complete too.
pub fn classify(tool: Tool, tail: &[u8], whole: bool) -> Option<Turn> {
    let text = String::from_utf8_lossy(tail);
    let mut lines = text.split('\n');
    if !whole {
        lines.next();
    }
    let lines: Vec<&str> = lines.collect();
    for line in lines.iter().rev() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Ok(row) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let turn = match tool {
            Tool::Claude => claude(&row),
            Tool::Codex => codex(&row),
        };
        if turn.is_some() {
            return turn;
        }
    }
    None
}

fn claude(row: &Value) -> Option<Turn> {
    match row["type"].as_str()? {
        "assistant" => Some(match row["message"]["stop_reason"].as_str() {
            Some("end_turn" | "stop_sequence" | "max_tokens" | "refusal") => Turn::Ended,
            _ => Turn::Working,
        }),
        "user" => {
            // Notes the tool adds for itself, such as the summary after a
            // compaction, are not a person asking.
            if ["isMeta", "isCompactSummary", "isVisibleInTranscriptOnly"]
                .iter()
                .any(|k| row[*k].as_bool() == Some(true))
            {
                return None;
            }
            let text = match &row["message"]["content"] {
                Value::String(s) => Some(s.as_str()),
                Value::Array(items) => {
                    if items.iter().any(|i| i["type"] == "tool_result") {
                        return Some(Turn::Working);
                    }
                    items
                        .iter()
                        .find(|i| i["type"] == "text")
                        .and_then(|i| i["text"].as_str())
                }
                _ => None,
            }?;
            let text = text.trim_start();
            Some(
                if text.starts_with("[Request interrupted")
                    || text.starts_with("<command-")
                    || text.starts_with("<local-command")
                {
                    Turn::Idle
                } else {
                    Turn::Working
                },
            )
        }
        "system" => match row["subtype"].as_str() {
            // A recap for someone who was away is written while the reply waits.
            Some("turn_duration" | "stop_hook_summary" | "away_summary") => Some(Turn::Ended),
            _ => None,
        },
        _ => None,
    }
}

fn codex(row: &Value) -> Option<Turn> {
    let payload = &row["payload"];
    match (row["type"].as_str()?, payload["type"].as_str()) {
        ("event_msg", Some("task_complete")) => Some(Turn::Ended),
        ("event_msg", Some("turn_aborted")) => Some(Turn::Idle),
        ("event_msg", Some("task_started" | "user_message")) => Some(Turn::Working),
        ("response_item", Some(_)) if payload["role"].as_str() != Some("developer") => {
            Some(Turn::Working)
        }
        _ => None,
    }
}

/// How many watched sessions are working and how many wait for the person.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    pub working: usize,
    pub waiting: usize,
    /// Sessions whose turn ended since the last look.
    pub ended: usize,
}

struct Seen {
    size: u64,
    modified: i64,
    turn: Turn,
}

/// The few hot session files and what their last rows said.
#[derive(Default)]
pub struct Watch {
    files: BTreeMap<PathBuf, Seen>,
}
impl Watch {
    /// Looks again at `hot` and returns, for each file that can be read, who
    /// has the turn and when the file last changed. `stat` gives size and
    /// change time, `read` the turn; a file is read again only when its size
    /// or time changed.
    pub fn turns(
        &mut self,
        hot: &[(PathBuf, Tool)],
        stat: impl Fn(&Path) -> Option<(u64, i64)>,
        read: impl Fn(&Path, Tool, u64) -> Option<Turn>,
    ) -> Vec<(PathBuf, Tool, Turn, i64)> {
        let mut out = Vec::new();
        let mut next = BTreeMap::new();
        for (path, tool) in hot {
            let Some((size, modified)) = stat(path) else {
                continue;
            };
            let turn = match self.files.remove(path) {
                Some(s) if s.size == size && s.modified == modified => s.turn,
                _ => read(path, *tool, size).unwrap_or(Turn::Idle),
            };
            out.push((path.clone(), *tool, turn, modified));
            next.insert(
                path.clone(),
                Seen {
                    size,
                    modified,
                    turn,
                },
            );
        }
        self.files = next;
        out
    }

    /// How many of `hot` work and how many ended a turn not long ago.
    pub fn tally(
        &mut self,
        hot: &[(PathBuf, Tool)],
        now: i64,
        stat: impl Fn(&Path) -> Option<(u64, i64)>,
        read: impl Fn(&Path, Tool, u64) -> Option<Turn>,
    ) -> Tally {
        let before: BTreeMap<PathBuf, Turn> = self
            .files
            .iter()
            .map(|(p, s)| (p.clone(), s.turn))
            .collect();
        let mut tally = Tally::default();
        for (path, _, turn, modified) in self.turns(hot, stat, read) {
            if turn == Turn::Ended && before.get(&path) == Some(&Turn::Working) {
                tally.ended += 1
            }
            match turn {
                Turn::Working if now - modified < WORKING_FOR => tally.working += 1,
                Turn::Ended if now - modified < WAITING_FOR => tally.waiting += 1,
                _ => {}
            }
        }
        tally
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pose {
    Rest,
    /// One unit shorter in the body and the legs: the crouch of a hop.
    Squash,
    /// The left leg lifted.
    StepLeft,
    StepRight,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Eyes {
    Front,
    /// Pupils to the side, on the work.
    Side,
    /// Pupils up, at the person.
    Up,
    Closed,
}
pub type Frame = (Pose, Eyes);

/// The grid of one frame, the same size as the still mark.
pub fn cells(pose: Pose, eyes: Eyes) -> Vec<Vec<u8>> {
    let mut grid: Vec<Vec<u8>> = MARK.iter().map(|r| r.as_bytes().to_vec()).collect();
    let (w, h) = (grid[0].len(), grid.len());
    match eyes {
        Eyes::Front => {}
        Eyes::Closed => {
            for (y, row) in grid.iter_mut().enumerate() {
                for c in row.iter_mut().filter(|c| matches!(**c, b'o' | b'p')) {
                    *c = if (22..24).contains(&y) { b'o' } else { b'#' }
                }
            }
        }
        Eyes::Side | Eyes::Up => {
            let (dx, dy): (isize, isize) = if eyes == Eyes::Side { (-2, 0) } else { (0, -3) };
            let pupils: Vec<(usize, usize)> = (0..h)
                .flat_map(|y| (0..w).map(move |x| (x, y)))
                .filter(|&(x, y)| grid[y][x] == b'p')
                .collect();
            for &(x, y) in &pupils {
                grid[y][x] = b'o'
            }
            for &(x, y) in &pupils {
                let (nx, ny) = (x as isize + dx, y as isize + dy);
                grid[ny as usize][nx as usize] = b'p'
            }
        }
    }
    match pose {
        Pose::Rest => {}
        Pose::Squash => {
            // Two full body rows and the lowest two leg rows go; the top fills
            // with empty rows so the feet stay on the line.
            for y in [39, 38, 29, 28] {
                grid.remove(y);
            }
            for _ in 0..4 {
                grid.insert(0, vec![b'.'; w]);
            }
        }
        Pose::StepLeft | Pose::StepRight => {
            let legs = if pose == Pose::StepLeft {
                8..16
            } else {
                30..38
            };
            for row in &mut grid[38..40] {
                for c in &mut row[legs.clone()] {
                    *c = b'.'
                }
            }
        }
    }
    grid
}

/// A plus-shaped spark in the empty corner left of the antenna. It marks a
/// lit slime where no number can show beside the icon (Windows), and keeps
/// clear of every pose.
const SPARK: [(usize, usize); 28] = [
    (3, 0),
    (4, 0),
    (3, 1),
    (4, 1),
    (3, 2),
    (4, 2),
    (0, 3),
    (1, 3),
    (2, 3),
    (3, 3),
    (4, 3),
    (5, 3),
    (6, 3),
    (7, 3),
    (0, 4),
    (1, 4),
    (2, 4),
    (3, 4),
    (4, 4),
    (5, 4),
    (6, 4),
    (7, 4),
    (3, 5),
    (4, 5),
    (3, 6),
    (4, 6),
    (3, 7),
    (4, 7),
];

/// Empty cells around every frame, so the outline of a lit slime fits and
/// the icon keeps one size.
pub const PAD: usize = 2;

/// RGBA pixels of one frame. Plain on macOS it is a template image, shape in
/// alpha only, drawn in the menu bar's own colour. Lit, while drafts worth
/// posting wait, it turns the brand yellow with a dark outline that reads on
/// a light or a dark menu bar, so it stands out among the white icons.
pub fn pixels((pose, eyes): Frame, lit: bool, template: bool) -> (Vec<u8>, u32, u32) {
    let mut grid = cells(pose, eyes);
    if lit && !template {
        for (x, y) in SPARK {
            grid[y][x] = b'#'
        }
    }
    let w = grid[0].len() + 2 * PAD;
    let mut padded = vec![vec![b'.'; w]; PAD];
    for row in grid {
        let mut line = vec![b'.'; PAD];
        line.extend(row);
        line.extend([b'.'; PAD]);
        padded.push(line)
    }
    padded.extend(vec![vec![b'.'; w]; PAD]);
    let grid = if lit { outline(padded) } else { padded };
    let shape = shape_only(lit, template);
    let h = grid.len();
    let mut rgba = Vec::with_capacity(w * h * 4);
    for cell in grid.iter().flatten() {
        rgba.extend_from_slice(&match (cell, shape) {
            (b'#' | b'p', true) => [0, 0, 0, 255],
            (b'#', false) => [0xFF, 0xDA, 0x61, 255],
            (b'p' | b'k', false) => [0x21, 0x1E, 0x19, 255],
            (b'o', false) => [255, 255, 255, 255],
            _ => [0, 0, 0, 0],
        });
    }
    (rgba, w as u32, h as u32)
}

/// Empty cells between two slimes, so the outlines of lit ones do not touch.
const GAP: usize = 2;

/// The frames side by side in one image, as `pixels` draws each of them.
pub fn row(frames: &[Frame], lit: bool, template: bool) -> (Vec<u8>, u32, u32) {
    let drawn: Vec<_> = frames.iter().map(|f| pixels(*f, lit, template)).collect();
    let (w, h) = drawn.first().map_or((0, 0), |d| (d.1, d.2));
    let line = w as usize * 4;
    let wide = drawn.len() * (w as usize + GAP) - GAP.min(drawn.len() * GAP);
    let mut rgba = Vec::with_capacity(wide * h as usize * 4);
    for y in 0..h as usize {
        for (i, (one, ..)) in drawn.iter().enumerate() {
            if i > 0 {
                rgba.extend([0; GAP * 4])
            }
            rgba.extend_from_slice(&one[y * line..(y + 1) * line])
        }
    }
    (rgba, wide as u32, h)
}

/// Whether `pixels` drew a template image: only plain on macOS.
pub fn shape_only(lit: bool, template: bool) -> bool {
    template && !lit
}

/// Marks the empty cells within `PAD` of the slime as its outline.
fn outline(grid: Vec<Vec<u8>>) -> Vec<Vec<u8>> {
    let (w, h) = (grid[0].len(), grid.len());
    let near = |x: usize, y: usize| {
        (y.saturating_sub(PAD)..=(y + PAD).min(h - 1))
            .any(|ny| (x.saturating_sub(PAD)..=(x + PAD).min(w - 1)).any(|nx| grid[ny][nx] != b'.'))
    };
    (0..h)
        .map(|y| {
            (0..w)
                .map(|x| match grid[y][x] {
                    b'.' if near(x, y) => b'k',
                    cell => cell,
                })
                .collect()
        })
        .collect()
}

/// What the slime should show now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mood {
    pub working: usize,
    pub waiting: usize,
    pub asleep: bool,
}

const HOP: [(Pose, u64); 4] = [
    (Pose::Squash, 110),
    (Pose::Rest, 170),
    (Pose::Squash, 110),
    (Pose::Rest, 260),
];
/// One bouncing step cycle for every pace, as a running cat keeps its frames
/// and only changes speed. A lifted leg alone is too small to see at menu
/// bar size; the crouch moves the whole body.
const STEP: [Pose; 4] = [Pose::StepLeft, Pose::Squash, Pose::StepRight, Pose::Squash];
/// Each frame costs the menu bar a layout and a redraw (about a hundredth of
/// a second of main-thread time on macOS 26), so even the run stays near
/// three frames a second.
const PACE: [u64; 3] = [600, 420, 300];
/// The longest a still frame waits before the next look.
const HOLD: Duration = Duration::from_millis(1000);

/// The most slimes in the menu bar. Each takes about 20 points, and macOS
/// hides an item that no longer fits beside the notch.
pub const CROWD: usize = 5;
/// A slime stays this long after its session stopped working, so the icons
/// beside it do not jump when the next request follows at once.
const STAY: Duration = Duration::from_secs(5);

/// How many slimes stand in the menu bar: one for each session at work, and
/// one when nothing works.
#[derive(Default)]
struct Crowd {
    size: usize,
    fewer: Option<Instant>,
}
impl Crowd {
    fn size(&mut self, mood: Mood, at: Instant) -> usize {
        let want = if mood.asleep {
            1
        } else {
            mood.working.clamp(1, CROWD)
        };
        let settled =
            want < self.size && at.saturating_duration_since(*self.fewer.get_or_insert(at)) >= STAY;
        if want >= self.size || mood.asleep || settled {
            self.size = want;
            self.fewer = None
        }
        self.size
    }
}

/// Turns moods into frames and how long each stays up.
#[derive(Default)]
pub struct Player {
    step: usize,
    walking: bool,
    hop: Option<usize>,
    /// The hop is for a new draft and wakes a sleeping slime for the jump.
    cheer: bool,
}
impl Player {
    /// One hop, played before anything else. Ignored while the slime sleeps.
    pub fn hop(&mut self) {
        self.hop = Some(0)
    }
    /// The same hop for a new draft worth posting, played even while the
    /// slime sleeps, so the yellow slime catches the eye when it lights up.
    pub fn cheer(&mut self) {
        self.hop = Some(0);
        self.cheer = true
    }
    /// The next frame. `still` is the system's reduce-motion setting.
    pub fn next(&mut self, mood: Mood, still: bool) -> (Frame, Duration) {
        self.walking = false;
        if mood.asleep && !self.cheer {
            self.hop = None;
            return ((Pose::Rest, Eyes::Closed), HOLD);
        }
        let eyes = if mood.waiting > 0 {
            Eyes::Up
        } else if mood.working > 0 {
            Eyes::Side
        } else {
            Eyes::Front
        };
        if let Some(i) = self.hop.take() {
            if !still && i < HOP.len() {
                self.hop = Some(i + 1);
                let (pose, ms) = HOP[i];
                return ((pose, Eyes::Up), Duration::from_millis(ms));
            }
        }
        self.cheer = false;
        if mood.asleep {
            return ((Pose::Rest, Eyes::Closed), HOLD);
        }
        // Something waits for the person: it stands and looks up.
        if still || mood.working == 0 || mood.waiting > 0 {
            return ((Pose::Rest, eyes), HOLD);
        }
        let ms = PACE[mood.working.min(3) - 1];
        self.step = (self.step + 1) % STEP.len();
        self.walking = true;
        ((STEP[self.step], eyes), Duration::from_millis(ms))
    }
    /// `first` and the others beside it. They walk one step apart, and do
    /// everything else together.
    fn beside(&self, first: Frame, size: usize) -> Vec<Frame> {
        (0..size)
            .map(|i| {
                if self.walking {
                    (STEP[(self.step + i) % STEP.len()], first.1)
                } else {
                    first
                }
            })
            .collect()
    }
}

/// What the full scan already decided the app may read.
pub struct Settings {
    pub paused: bool,
    pub roots: Roots,
    pub folders: BTreeSet<String>,
    /// Claude Code and Codex, in the order the store keeps them.
    pub sources: [bool; 2],
    /// Drafts worth posting that wait in selected projects.
    pub drafts: usize,
}

/// Session files of selected projects changed in the last half hour.
pub fn hot(settings: &Settings, now: i64) -> Vec<(PathBuf, Tool)> {
    history::index(&settings.roots, now - HOT_FOR)
        .into_iter()
        .filter(|e| {
            let slot = match e.file.tool {
                Tool::Claude => 0,
                Tool::Codex => 1,
            };
            settings.sources[slot] && settings.folders.contains(&*e.root.to_string_lossy())
        })
        .map(|e| (e.file.path, e.file.tool))
        .collect()
}

pub fn stat(path: &Path) -> Option<(u64, i64)> {
    let meta = fs::metadata(path).ok()?;
    let modified = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    Some((meta.len(), modified.as_secs() as i64))
}

/// Reads the end of the file, a little more when one row is too long.
pub fn read(path: &Path, tool: Tool, size: u64) -> Option<Turn> {
    let mut file = fs::File::open(path).ok()?;
    for limit in TAIL {
        let start = size.saturating_sub(limit);
        file.seek(SeekFrom::Start(start)).ok()?;
        let mut tail = Vec::with_capacity((size - start) as usize);
        file.by_ref().take(limit).read_to_end(&mut tail).ok()?;
        if let Some(turn) = classify(tool, &tail, start == 0) {
            return Some(turn);
        }
        if start == 0 {
            break;
        }
    }
    None
}

/// The system's Reduce Motion setting.
#[cfg(target_os = "macos")]
pub fn reduce_motion() -> bool {
    objc2_app_kit::NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}
#[cfg(not(target_os = "macos"))]
pub fn reduce_motion() -> bool {
    false
}

/// Lets the shell tell the moving slime that something changed: pause, a
/// new folder or source, or a still mark drawn over it.
#[derive(Clone, Default)]
pub struct Handle {
    kicked: Arc<AtomicBool>,
    size: Arc<AtomicUsize>,
}
impl Handle {
    pub fn kick(&self) {
        self.kicked.store(true, Ordering::Release)
    }
    /// How many slimes are up, so a still mark keeps the width.
    pub fn size(&self) -> usize {
        self.size.load(Ordering::Acquire).max(1)
    }
}

/// Starts the moving slime on its own thread. `settings` returns `None` once
/// the app may read nothing (for example while it must update); `look` says
/// how many open sessions work and wait and how many turns just ended;
/// `draw` puts a frame in the menu bar and says whether it is a template
/// image; `done` ends the thread.
pub fn spawn(
    template: bool,
    settings: impl Fn() -> Option<Settings> + Send + 'static,
    look: impl Fn() -> Tally + Send + 'static,
    draw: impl Fn(Vec<u8>, u32, u32, bool) + Send + 'static,
    done: impl Fn() -> bool + Send + 'static,
) -> Handle {
    let handle = Handle::default();
    let (kicked, size) = (handle.kicked.clone(), handle.size.clone());
    std::thread::spawn(move || {
        let mut player = Player::default();
        let mut mood = Mood {
            asleep: true,
            ..Mood::default()
        };
        let mut still = false;
        let mut shown: Option<(Vec<Frame>, bool)> = None;
        let mut crowd = Crowd::default();
        let mut drafts = 0;
        let mut listed: Option<Instant> = None;
        let mut looked: Option<Instant> = None;
        let mut paused = true;
        while !done() {
            if kicked.swap(false, Ordering::AcqRel) {
                listed = None;
                shown = None;
            }
            if listed.is_none_or(|t| t.elapsed() >= LIST) {
                let current = settings();
                paused = current.as_ref().is_none_or(|s| s.paused);
                let next = current.as_ref().map_or(0, |s| s.drafts);
                if next > drafts {
                    player.cheer()
                }
                drafts = next;
                still = reduce_motion();
                listed = Some(Instant::now());
                looked = None;
            }
            if looked.is_none_or(|t| t.elapsed() >= LOOK) {
                let tally = look();
                mood = Mood {
                    working: tally.working,
                    waiting: tally.waiting,
                    asleep: paused || tally.working + tally.waiting == 0,
                };
                if tally.ended > 0 {
                    player.hop()
                }
                looked = Some(Instant::now());
            }
            let (frame, wait) = player.next(mood, still);
            // Only a macOS menu bar item can grow wider.
            let many = if template {
                crowd.size(mood, Instant::now())
            } else {
                1
            };
            size.store(many, Ordering::Release);
            let now = Some((player.beside(frame, many), drafts > 0));
            if let (true, Some((frames, lit))) = (shown != now, &now) {
                let (rgba, w, h) = row(frames, *lit, template);
                draw(rgba, w, h, shape_only(*lit, template));
                shown = now;
            }
            std::thread::sleep(wait.min(LOOK));
        }
    });
    handle
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::SystemTime;

    fn now() -> i64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0)
    }

    fn turn(tool: Tool, rows: &[&str]) -> Option<Turn> {
        classify(tool, rows.join("\n").as_bytes(), true)
    }

    #[test]
    fn claude_rows_say_who_has_the_turn() {
        let tool_use = r#"{"type":"assistant","message":{"stop_reason":"tool_use","content":[{"type":"tool_use"}]}}"#;
        let result = r#"{"type":"user","message":{"content":[{"type":"tool_result"}]}}"#;
        let done = r#"{"type":"system","subtype":"turn_duration"}"#;
        let noise = [
            r#"{"type":"attachment"}"#,
            r#"{"type":"api-request"}"#,
            r#"{"type":"system","subtype":"informational"}"#,
            r#"{"type":"ai-title"}"#,
        ];
        assert_eq!(turn(Tool::Claude, &[tool_use]), Some(Turn::Working));
        assert_eq!(turn(Tool::Claude, &[tool_use, result]), Some(Turn::Working));
        let mut ended = vec![tool_use, result, done];
        ended.extend(noise);
        assert_eq!(turn(Tool::Claude, &ended), Some(Turn::Ended));
        let hook = r#"{"type":"system","subtype":"stop_hook_summary"}"#;
        assert_eq!(turn(Tool::Claude, &[result, hook]), Some(Turn::Ended));
        let reply = r#"{"type":"assistant","message":{"stop_reason":"end_turn","content":[{"type":"text","text":"Done"}]}}"#;
        assert_eq!(turn(Tool::Claude, &[reply]), Some(Turn::Ended));
        let asked = r#"{"type":"user","message":{"content":"Fix the list order"}}"#;
        assert_eq!(turn(Tool::Claude, &[done, asked]), Some(Turn::Working));
        let meta = r#"{"type":"user","isMeta":true,"message":{"content":"caveat"}}"#;
        assert_eq!(turn(Tool::Claude, &[done, meta]), Some(Turn::Ended));
        let stop = r#"{"type":"user","message":{"content":[{"type":"text","text":"[Request interrupted by user]"}]}}"#;
        assert_eq!(turn(Tool::Claude, &[tool_use, stop]), Some(Turn::Idle));
        let local =
            r#"{"type":"user","message":{"content":"<command-name>/model</command-name>"}}"#;
        assert_eq!(turn(Tool::Claude, &[done, local]), Some(Turn::Idle));
        assert_eq!(turn(Tool::Claude, &noise), None);
        let away = r#"{"type":"system","subtype":"away_summary"}"#;
        let compacted = r#"{"type":"user","isCompactSummary":true,"message":{"content":"Summary of the earlier talk"}}"#;
        let compact = r#"{"type":"system","subtype":"compact_boundary"}"#;
        let note = r#"{"type":"system","subtype":"informational"}"#;
        assert_eq!(
            turn(Tool::Claude, &[reply, done, away, compact, compacted, note]),
            Some(Turn::Ended)
        );
    }

    #[test]
    fn codex_rows_say_who_has_the_turn() {
        let started = r#"{"type":"event_msg","payload":{"type":"task_started"}}"#;
        let call = r#"{"type":"response_item","payload":{"type":"function_call"}}"#;
        let done = r#"{"type":"event_msg","payload":{"type":"task_complete"}}"#;
        let usage = r#"{"type":"token_usage_record"}"#;
        let count = r#"{"type":"event_msg","payload":{"type":"token_count"}}"#;
        let developer =
            r#"{"type":"response_item","payload":{"type":"message","role":"developer"}}"#;
        assert_eq!(turn(Tool::Codex, &[started, call]), Some(Turn::Working));
        assert_eq!(
            turn(Tool::Codex, &[started, call, usage, count, done, usage]),
            Some(Turn::Ended)
        );
        let aborted = r#"{"type":"event_msg","payload":{"type":"turn_aborted"}}"#;
        assert_eq!(turn(Tool::Codex, &[call, aborted]), Some(Turn::Idle));
        assert_eq!(
            turn(Tool::Codex, &[r#"{"type":"session_meta"}"#, developer]),
            None
        );
    }

    #[test]
    fn a_cut_first_line_is_skipped() {
        let done = r#"{"type":"system","subtype":"turn_duration"}"#;
        let tail = format!("_use\"}}]}}}}\n{done}\n");
        assert_eq!(
            classify(Tool::Claude, tail.as_bytes(), false),
            Some(Turn::Ended)
        );
        assert_eq!(classify(Tool::Claude, b"{\"type\":\"assis", false), None);
    }

    #[test]
    fn a_turn_that_ends_is_counted_once_and_old_files_rest() {
        let a = (PathBuf::from("/invented/a.jsonl"), Tool::Claude);
        let b = (PathBuf::from("/invented/b.jsonl"), Tool::Codex);
        let hot = [a.clone(), b.clone()];
        let now = 10_000;
        let mut watch = Watch::default();
        let first = watch.tally(
            &hot,
            now,
            |_| Some((10, now - 5)),
            |_, _, _| Some(Turn::Working),
        );
        assert_eq!((first.working, first.waiting, first.ended), (2, 0, 0));
        // a ends its turn, b is unchanged and is not read again.
        let second = watch.tally(
            &hot,
            now,
            |p| {
                Some(if p == a.0 {
                    (20, now - 1)
                } else {
                    (10, now - 5)
                })
            },
            |p, _, _| {
                assert_eq!(p, a.0);
                Some(Turn::Ended)
            },
        );
        assert_eq!((second.working, second.waiting, second.ended), (1, 1, 1));
        let third = watch.tally(
            &hot,
            now,
            |p| {
                Some(if p == a.0 {
                    (20, now - 1)
                } else {
                    (10, now - 5)
                })
            },
            |_, _, _| unreachable!(),
        );
        assert_eq!(third.ended, 0);
        // A tool that never returned stops counting as work after a while.
        let later = now + WORKING_FOR + 60;
        let stale = watch.tally(
            &hot,
            later,
            |p| {
                Some(if p == a.0 {
                    (20, now - 1)
                } else {
                    (10, now - 5)
                })
            },
            |_, _, _| unreachable!(),
        );
        assert_eq!((stale.working, stale.waiting), (0, 1));
    }

    #[test]
    fn frames_keep_one_size_and_the_rest_frame_is_the_mark() {
        let mark: Vec<Vec<u8>> = MARK.iter().map(|r| r.as_bytes().to_vec()).collect();
        assert_eq!(cells(Pose::Rest, Eyes::Front), mark);
        let size = (
            (MARK[0].len() + 2 * PAD) as u32,
            (MARK.len() + 2 * PAD) as u32,
        );
        for template in [true, false] {
            for lit in [false, true] {
                for pose in [Pose::Rest, Pose::Squash, Pose::StepLeft, Pose::StepRight] {
                    for eyes in [Eyes::Front, Eyes::Side, Eyes::Up, Eyes::Closed] {
                        let (rgba, w, h) = pixels((pose, eyes), lit, template);
                        assert_eq!((w, h), size);
                        assert_eq!(rgba.len(), (w * h * 4) as usize);
                        if shape_only(lit, template) {
                            assert!(rgba.chunks(4).all(|p| p[..3] == [0, 0, 0]));
                        }
                    }
                }
            }
        }
        assert!(shape_only(false, true));
        assert!(!shape_only(true, true));
        let closed = cells(Pose::Rest, Eyes::Closed);
        assert!(closed.iter().flatten().all(|c| *c != b'p'));
        let opaque = |e| {
            let (rgba, ..) = pixels((Pose::Rest, e), false, true);
            rgba.chunks(4).filter(|p| p[3] == 255).count()
        };
        assert!(opaque(Eyes::Closed) > opaque(Eyes::Front));
        let squash = cells(Pose::Squash, Eyes::Front);
        assert!(squash[..4].iter().all(|r| r.iter().all(|c| *c == b'.')));
        assert_eq!(squash[39], MARK[37].as_bytes());
        let side = cells(Pose::Rest, Eyes::Side);
        let up = cells(Pose::Rest, Eyes::Up);
        let count = |g: &Vec<Vec<u8>>| g.iter().flatten().filter(|c| **c == b'p').count();
        assert_eq!(count(&side), count(&cells(Pose::Rest, Eyes::Front)));
        assert_eq!(count(&up), count(&side));
        assert_ne!(side, up);
        // The spark lands on empty cells in every pose, two cells clear of the body.
        for pose in [Pose::Rest, Pose::Squash, Pose::StepLeft, Pose::StepRight] {
            let grid = cells(pose, Eyes::Front);
            let reach = |f: fn(&(usize, usize)) -> usize| SPARK.iter().map(f).max().unwrap() + 2;
            for row in &grid[..=reach(|c| c.1)] {
                assert!(
                    row[..=reach(|c| c.0)].iter().all(|c| *c == b'.'),
                    "{pose:?}"
                );
            }
            // Lit on macOS: the same body in yellow, a dark outline only on
            // cells that were empty, and no spark, since a number shows.
            let plain = pixels((pose, Eyes::Front), false, true).0;
            let lit = pixels((pose, Eyes::Front), true, true).0;
            let colour = pixels((pose, Eyes::Front), false, false).0;
            let dark = [0x21, 0x1E, 0x19, 255];
            let mut ring = 0;
            for ((p, l), c) in plain.chunks(4).zip(lit.chunks(4)).zip(colour.chunks(4)) {
                if p[3] > 0 || c[3] > 0 {
                    assert_eq!(l, c);
                } else if l[3] > 0 {
                    assert_eq!(l, dark);
                    ring += 1
                }
            }
            assert!(ring > 0);
            let w = MARK[0].len() + 2 * PAD;
            for (x, y) in SPARK {
                let i = ((y + PAD) * w + x + PAD) * 4;
                assert_eq!(lit[i + 3], 0, "{pose:?}");
            }
            // Where no number shows, the spark marks it.
            let windows = pixels((pose, Eyes::Front), true, false).0;
            for (x, y) in SPARK {
                let i = ((y + PAD) * w + x + PAD) * 4;
                assert_eq!(windows[i..i + 4], [0xFF, 0xDA, 0x61, 255]);
            }
        }
    }

    #[test]
    fn more_sessions_move_faster_and_a_hop_plays_once() {
        let mut player = Player::default();
        let asleep = Mood {
            asleep: true,
            ..Mood::default()
        };
        assert_eq!(
            player.next(asleep, false),
            ((Pose::Rest, Eyes::Closed), HOLD)
        );
        let speed = |n| {
            let mut p = Player::default();
            p.next(
                Mood {
                    working: n,
                    ..Mood::default()
                },
                false,
            )
            .1
        };
        assert!(speed(1) > speed(2) && speed(2) > speed(3));
        assert_eq!(speed(3), speed(7));
        let working = Mood {
            working: 1,
            ..Mood::default()
        };
        let poses: BTreeSet<_> = (0..8)
            .map(|_| format!("{:?}", player.next(working, false).0))
            .collect();
        assert!(poses.len() >= 3);
        // A hop, then it stands with eyes on the person: while something
        // waits for them the slime does not walk, whatever else works.
        let mixed = Mood {
            working: 1,
            waiting: 1,
            asleep: false,
        };
        player.hop();
        let hop: Vec<_> = (0..HOP.len())
            .map(|_| player.next(mixed, false).0)
            .collect();
        assert_eq!(hop[0], (Pose::Squash, Eyes::Up));
        assert!(hop.iter().all(|f| f.1 == Eyes::Up));
        assert_eq!(player.next(mixed, false), ((Pose::Rest, Eyes::Up), HOLD));
        // Reduce Motion: one still frame, no hop.
        player.hop();
        assert_eq!(player.next(mixed, true), ((Pose::Rest, Eyes::Up), HOLD));
        let waiting = Mood {
            waiting: 2,
            ..Mood::default()
        };
        assert_eq!(player.next(waiting, false), ((Pose::Rest, Eyes::Up), HOLD));
        // A turn's hop leaves a sleeping slime asleep; a new draft wakes it
        // for one hop, and it goes back to sleep.
        player.hop();
        assert_eq!(player.next(asleep, false).0, (Pose::Rest, Eyes::Closed));
        player.cheer();
        let cheer: Vec<_> = (0..HOP.len())
            .map(|_| player.next(asleep, false).0)
            .collect();
        assert_eq!(cheer[0], (Pose::Squash, Eyes::Up));
        assert_eq!(player.next(asleep, false).0, (Pose::Rest, Eyes::Closed));
        assert_eq!(player.next(asleep, false).0, (Pose::Rest, Eyes::Closed));
        player.cheer();
        assert_eq!(player.next(asleep, true).0, (Pose::Rest, Eyes::Closed));
    }

    #[test]
    fn one_slime_for_each_working_session() {
        let work = |working| Mood {
            working,
            ..Mood::default()
        };
        let start = Instant::now();
        let after = |ms| start + Duration::from_millis(ms);
        let mut crowd = Crowd::default();
        // A new session adds one at once, and only so many fit.
        for (n, size) in [(0, 1), (1, 1), (2, 2), (4, 4), (9, CROWD)] {
            assert_eq!(crowd.size(work(n), start), size);
        }
        // One that stops leaves a little later. Work that goes on in between
        // starts the wait again.
        assert_eq!(crowd.size(work(2), after(0)), CROWD);
        assert_eq!(crowd.size(work(2), after(4_900)), CROWD);
        assert_eq!(crowd.size(work(CROWD), after(4_950)), CROWD);
        assert_eq!(crowd.size(work(2), after(5_100)), CROWD);
        assert_eq!(crowd.size(work(2), after(10_200)), 2);
        // Paused or with nothing open, one sleeps right away.
        let asleep = Mood {
            asleep: true,
            ..work(3)
        };
        assert_eq!(crowd.size(work(3), after(10_300)), 3);
        assert_eq!(crowd.size(asleep, after(10_301)), 1);

        // Side by side they are the same pictures, each in its own place.
        let mut player = Player::default();
        let (first, _) = player.next(work(3), false);
        let frames = player.beside(first, 3);
        assert_eq!(frames[0], first);
        assert_ne!(frames[0].0, frames[1].0);
        for (lit, template) in [(false, true), (true, true), (true, false)] {
            let (all, w, h) = row(&frames, lit, template);
            let (_, one, height) = pixels(first, lit, template);
            assert_eq!((w, h), (one * 3 + 2 * GAP as u32, height));
            assert_eq!(all.len(), (w * h * 4) as usize);
            for (i, frame) in frames.iter().enumerate() {
                let alone = pixels(*frame, lit, template).0;
                for y in 0..h as usize {
                    let (a, b) = (y * w as usize + i * (one as usize + GAP), one as usize * 4);
                    let a = a * 4;
                    assert_eq!(all[a..a + b], alone[y * b..(y + 1) * b]);
                }
            }
        }
        // A session that waits stops all of them, eyes on the person.
        let (first, _) = player.next(
            Mood {
                waiting: 1,
                ..work(3)
            },
            false,
        );
        assert_eq!(player.beside(first, 3), [(Pose::Rest, Eyes::Up); 3]);
    }

    #[test]
    fn only_selected_projects_and_sources_are_watched() {
        let dir = std::env::temp_dir().join(format!("vibemon-motion-{}", std::process::id()));
        let project = dir.join("home/work/blog");
        let other = dir.join("home/work/secret");
        let claude = dir.join("home/.claude/projects");
        for (name, cwd) in [("blog", &project), ("secret", &other)] {
            let folder = claude.join(name);
            fs::create_dir_all(&folder).unwrap();
            fs::create_dir_all(cwd).unwrap();
            fs::write(
                folder.join("s.jsonl"),
                format!(
                    "{{\"type\":\"user\",\"cwd\":{:?},\"message\":{{\"content\":\"hi\"}}}}\n",
                    cwd.to_string_lossy()
                ),
            )
            .unwrap();
        }
        let roots = Roots::discover(&dir.join("home"), |_| None);
        let mut settings = Settings {
            paused: false,
            roots,
            folders: [project.to_string_lossy().into_owned()].into(),
            sources: [true, true],
            drafts: 0,
        };
        let found = hot(&settings, now());
        assert_eq!(found.len(), 1);
        assert!(found[0].0.starts_with(claude.join("blog")));
        settings.sources = [false, true];
        assert!(hot(&settings, now()).is_empty());
        let _ = fs::remove_dir_all(&dir);
    }
}
