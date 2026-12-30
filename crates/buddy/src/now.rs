//! What is open right now, as each tool reports it about its own sessions.
//!
//! A session's record says what happened. It cannot say what is happening:
//! a session that waits for an approval writes nothing while it waits. So
//! "now" is read from what the tools keep about their open sessions (Claude
//! Code's state file per process, the list a local Codex server answers),
//! and only falls back to the last rows of a record where a tool offers
//! neither. Those state formats are not a published contract: a value this
//! module does not know is shown as unknown, never guessed.
//!
//! This module reads text it is handed. Looking at processes and sockets is
//! the caller's part.
use crate::{history::Tool, mask};
use serde::Serialize;
use serde_json::Value;

/// What an open session is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    Working,
    /// Stopped until the person allows a command or an edit.
    Approval,
    /// Stopped until the person answers a question.
    Question,
    /// Stopped for the person. The tool does not say what for.
    Waiting,
    /// The turn ended and a command it started still runs.
    Background,
    /// The turn ended.
    Done,
    /// The tool reported a state this version does not know.
    Unknown,
}
impl Status {
    /// The session cannot go on until the person acts.
    pub fn blocked(self) -> bool {
        matches!(self, Status::Approval | Status::Question | Status::Waiting)
    }
}

/// How the app knows a session's state.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Source {
    /// The tool's own report about an open session.
    Direct,
    /// The last rows of the session's record.
    Record,
}

/// Whether the person has been at the session's terminal since its state
/// last changed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Visit {
    Yes,
    No,
    /// No terminal to ask, or the system does not say.
    #[default]
    Unknown,
}

/// One open session, as found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seat {
    pub tool: Tool,
    /// The tool's own name for the session.
    pub session: String,
    pub pid: Option<u32>,
    /// When the process started, as the tool wrote it down. Compared with
    /// what the system says, so a reused process number is not mistaken.
    pub proc_start: String,
    pub cwd: String,
    /// The project folder around `cwd`. Filled by the caller.
    pub root: String,
    /// The session's title, when the tool keeps one.
    pub name: String,
    pub status: Status,
    /// When the status last changed, in epoch seconds, or 0.
    pub since: i64,
    /// When the session was opened, or 0.
    pub opened: i64,
    /// Started by a script or another tool.
    pub auto: bool,
    pub source: Source,
    pub visit: Visit,
}

fn text(v: &Value, key: &str) -> String {
    v[key].as_str().unwrap_or_default().to_owned()
}
/// Milliseconds since 1970, as a number or digits, to seconds.
fn millis(v: &Value) -> i64 {
    let n = v
        .as_f64()
        .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
        .unwrap_or(0.0);
    // Seconds would be a ten-digit number. Thirteen digits are milliseconds.
    if n > 1e11 {
        (n / 1_000.0) as i64
    } else {
        n as i64
    }
}

/// Reads the file Claude Code keeps for one open process.
pub fn claude_state(json: &str) -> Option<Seat> {
    let v: Value = serde_json::from_str(json).ok()?;
    let session = text(&v, "sessionId");
    if !v.is_object() || session.is_empty() {
        return None;
    }
    let status = match v["status"].as_str() {
        Some("busy") => Status::Working,
        Some("idle") => Status::Done,
        Some("shell") => Status::Background,
        Some("waiting") => match v["waitingFor"].as_str() {
            Some("permission prompt") => Status::Approval,
            Some("input needed") => Status::Question,
            _ => Status::Waiting,
        },
        _ => Status::Unknown,
    };
    Some(Seat {
        tool: Tool::Claude,
        session,
        pid: v["pid"].as_u64().and_then(|p| u32::try_from(p).ok()),
        proc_start: match &v["procStart"] {
            Value::String(s) => s.split_whitespace().collect::<Vec<_>>().join(" "),
            _ => String::new(),
        },
        cwd: text(&v, "cwd"),
        root: String::new(),
        name: text(&v, "name"),
        status,
        since: millis(&v["statusUpdatedAt"]),
        opened: millis(&v["startedAt"]),
        auto: v["entrypoint"].as_str() == Some("sdk-cli"),
        source: Source::Direct,
        visit: Visit::Unknown,
    })
}

/// Reads the file Claude Code keeps for a session it runs in the background.
/// Only one that says it is stopped for the person is reported: these files
/// are left behind when a run ends badly, so "running" proves nothing.
pub fn claude_job(json: &str, changed: i64) -> Option<Seat> {
    let v: Value = serde_json::from_str(json).ok()?;
    if v["state"].as_str() != Some("blocked") {
        return None;
    }
    let session = text(&v, "sessionId");
    Some(Seat {
        tool: Tool::Claude,
        session: if session.is_empty() {
            text(&v, "resumeSessionId")
        } else {
            session
        },
        pid: None,
        proc_start: String::new(),
        cwd: text(&v, "cwd"),
        root: String::new(),
        name: text(&v, "name"),
        status: Status::Waiting,
        since: changed,
        opened: 0,
        auto: false,
        source: Source::Direct,
        visit: Visit::Unknown,
    })
    .filter(|s| !s.session.is_empty())
}

/// Reads the answer of a local Codex server to a request for its threads.
/// Threads that are not open anywhere are left out.
pub fn codex_threads(result: &Value) -> Vec<Seat> {
    let Some(list) = result["data"].as_array() else {
        return Vec::new();
    };
    list.iter()
        .filter_map(|t| {
            let kind = t["status"]["type"].as_str()?;
            let has = |flag: &str| {
                t["status"]["activeFlags"]
                    .as_array()
                    .is_some_and(|f| f.iter().any(|x| x.as_str() == Some(flag)))
            };
            let status = match kind {
                "notLoaded" => return None,
                "idle" => Status::Done,
                "active" if has("waitingOnApproval") => Status::Approval,
                "active" if has("waitingOnUserInput") => Status::Question,
                "active" => Status::Working,
                _ => Status::Unknown,
            };
            let session = text(t, "id");
            (!session.is_empty()).then(|| Seat {
                tool: Tool::Codex,
                session,
                pid: None,
                proc_start: String::new(),
                cwd: text(t, "cwd"),
                root: String::new(),
                name: text(t, "name"),
                status,
                since: millis(&t["updatedAt"]),
                opened: millis(&t["createdAt"]),
                // A run a script started, or a helper of another thread.
                auto: t["originator"].as_str() == Some("codex_exec")
                    || t["source"].is_object()
                    || t["threadSource"].as_str() == Some("subagent"),
                source: Source::Direct,
                visit: Visit::Unknown,
            })
        })
        .collect()
}

/// A turn that ended this long ago and was never visited is no longer news.
pub const FORGET: i64 = 86_400;
/// A status that changed within this long of opening is the session
/// starting up, not a turn ending.
const SETTLE: i64 = 5;
/// How long a session must have waited before the person is told.
pub const NOTICE: i64 = 60;

/// One open session in a folder the person chose, as the screens show it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Now {
    pub id: String,
    /// Local history key only. The separate live ID is used by sync.
    pub session: String,
    pub can_resume: bool,
    pub tool: Tool,
    /// The chosen folder it belongs to.
    pub project: u64,
    /// The folder's name.
    pub name: String,
    /// The session's title, when the tool keeps one.
    pub title: String,
    pub status: Status,
    /// When the status last changed, or 0 when the tool does not say.
    pub since: i64,
    pub visit: Visit,
    pub auto: bool,
    pub source: Source,
    /// Counts among what waits for the person: stopped for an approval or
    /// an answer, or finished and not visited since.
    pub waits: bool,
    /// Counted in the numbers: not a script's run, unless those are counted.
    #[serde(skip)]
    pub counted: bool,
}

/// What is open now.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Board {
    /// What waits first, the longest wait on top, then what works, then the
    /// rest.
    pub rows: Vec<Now>,
    /// Sessions that wait and that work in folders the person did not
    /// choose. Only how many: nothing about them is shown.
    pub elsewhere: [u32; 2],
    /// Open sessions in chosen folders whose last turn ended over a day ago.
    /// They are left out of the rows.
    pub rested: u32,
}
impl Board {
    /// How many sessions wait for the person.
    pub fn waiting(&self) -> usize {
        self.rows
            .iter()
            .filter(|r| r.waits && r.status.blocked())
            .count()
    }
    /// How many of the others work.
    pub fn working(&self) -> usize {
        self.rows
            .iter()
            .filter(|r| r.counted && !r.waits && r.status == Status::Working)
            .count()
    }
}

/// A folder the person chose.
pub struct Place<'a> {
    pub id: u64,
    pub path: &'a str,
    pub name: &'a str,
}

/// Only the canonical UUID form can become a copyable CLI argument.
pub fn resume_text(s: &Seat) -> Option<String> {
    if s.auto
        || s.session.len() != 36
        || !s.session.bytes().enumerate().all(|(i, c)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                c == b'-'
            } else {
                c.is_ascii_hexdigit()
            }
        })
    {
        return None;
    }
    let name = match s.tool {
        Tool::Claude => "claude --resume",
        Tool::Codex => "codex resume",
    };
    Some(format!("{name} {}", s.session))
}

/// Turns seats into the board. `scripted` also counts sessions a script
/// started; without it they are listed and never counted.
pub fn board(seats: &[Seat], places: &[Place], home: &str, now: i64, scripted: bool) -> Board {
    let mut board = Board::default();
    for s in seats {
        // The innermost chosen folder around where the session runs.
        let place = places
            .iter()
            .filter(|p| {
                !p.path.is_empty()
                    && (std::path::Path::new(&s.cwd).starts_with(p.path)
                        || (!s.root.is_empty()
                            && std::path::Path::new(&s.root).starts_with(p.path)))
            })
            .max_by_key(|p| p.path.len());
        let counted = scripted || !s.auto;
        let finished = s.status == Status::Done
            && s.visit == Visit::No
            && s.since > s.opened + SETTLE
            && now - s.since < FORGET;
        let waits = counted && (s.status.blocked() || finished);
        let Some(place) = place else {
            if waits && s.status.blocked() {
                board.elsewhere[0] += 1
            } else if counted && s.status == Status::Working {
                board.elsewhere[1] += 1
            }
            continue;
        };
        // A window left open for days is not news.
        if s.status == Status::Done && !waits && s.since > 0 && now - s.since >= FORGET {
            board.rested += 1;
            continue;
        }
        board.rows.push(Now {
            id: crate::key(&["now", &format!("{:?}", s.tool), &s.session]),
            session: crate::history::session_key(s.tool, &s.session),
            can_resume: resume_text(s).is_some(),
            tool: s.tool,
            project: place.id,
            name: place.name.to_owned(),
            title: mask::clip(&mask::mask(&s.name, home), 80),
            status: s.status,
            since: s.since,
            visit: s.visit,
            auto: s.auto,
            source: s.source,
            waits,
            counted,
        })
    }
    let rank = |r: &Now| match (r.waits, r.status) {
        (true, s) if s.blocked() => 0,
        (true, _) => 1,
        (_, Status::Working) => 2,
        (_, Status::Background) => 3,
        (_, Status::Done) => 4,
        _ => 5,
    };
    // The longest wait leads. Among what rests, the newest does.
    board.rows.sort_by(|a, b| {
        let (ra, rb) = (rank(a), rank(b));
        ra.cmp(&rb)
            .then(if ra >= 4 {
                b.since.cmp(&a.since)
            } else {
                a.since.cmp(&b.since)
            })
            .then_with(|| a.id.cmp(&b.id))
    });
    board
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn state(status: &str, extra: Value) -> Seat {
        let mut v = json!({"pid": 4242, "sessionId": "s-1", "cwd": "/Users/example/work/app",
            "name": "Fix the list order", "status": status, "statusUpdatedAt": 1_800_000_100_000i64,
            "startedAt": 1_800_000_000_000i64, "procStart": "Sat Dec  5 10:11:12 2026",
            "entrypoint": "cli", "kind": "interactive"});
        v.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        claude_state(&v.to_string()).unwrap()
    }

    #[test]
    fn resume_only_accepts_interactive_sessions_with_canonical_ids() {
        let mut s = state("waiting", json!({}));
        for bad in [
            "",
            "not-a-session",
            "--help",
            "00000000-0000-4000-8000-00000000000;",
            "000000000000000000000000000000000000",
        ] {
            s.session = bad.into();
            assert!(resume_text(&s).is_none());
        }
        let id = "00000000-0000-4000-8000-000000000001";
        s.session = id.into();
        assert_eq!(resume_text(&s), Some(format!("claude --resume {id}")));
        s.tool = Tool::Codex;
        assert_eq!(resume_text(&s), Some(format!("codex resume {id}")));
        s.auto = true;
        assert!(resume_text(&s).is_none());
    }

    #[test]
    fn reads_what_claude_code_says_about_an_open_session() {
        let s = state("busy", json!({}));
        assert_eq!(
            (s.status, s.pid, s.since, s.opened, s.auto),
            (
                Status::Working,
                Some(4242),
                1_800_000_100,
                1_800_000_000,
                false
            )
        );
        assert_eq!(s.proc_start, "Sat Dec 5 10:11:12 2026");
        assert_eq!(state("idle", json!({})).status, Status::Done);
        assert_eq!(state("shell", json!({})).status, Status::Background);
        let waiting = |what: &str| state("waiting", json!({ "waitingFor": what })).status;
        assert_eq!(waiting("permission prompt"), Status::Approval);
        assert_eq!(waiting("input needed"), Status::Question);
        assert_eq!(waiting("dialog open"), Status::Waiting);
        // A word a later version adds is unknown, not a guess.
        assert_eq!(state("thinking-hard", json!({})).status, Status::Unknown);
        assert!(state("busy", json!({"entrypoint": "sdk-cli"})).auto);
        assert_eq!(claude_state("not json"), None);
        assert_eq!(
            claude_state("{\"status\":\"busy\"}"),
            None,
            "no session named"
        );
    }

    #[test]
    fn a_background_session_counts_only_while_it_is_stopped_for_the_person() {
        let job = |state: &str| {
            claude_job(
                &json!({"state": state, "sessionId": "s-2", "cwd": "/Users/example/work/app", "name": "Nightly"})
                    .to_string(),
                1_800_000_000,
            )
        };
        let blocked = job("blocked").unwrap();
        assert_eq!(
            (blocked.status, blocked.since),
            (Status::Waiting, 1_800_000_000)
        );
        // A file that still says "running" months later is not proof.
        assert_eq!(job("running"), None);
        assert_eq!(job("done"), None);
    }

    #[test]
    fn reads_the_threads_a_codex_server_lists() {
        let thread = |id: &str, kind: &str, flags: Value, extra: Value| {
            let mut t = json!({"id": id, "cwd": "/Users/example/game", "name": "Balance",
                "status": {"type": kind, "activeFlags": flags}, "updatedAt": 1_800_000_050});
            t.as_object_mut()
                .unwrap()
                .extend(extra.as_object().unwrap().clone());
            t
        };
        let seats = codex_threads(&json!({"data": [
            thread("a", "notLoaded", json!([]), json!({})),
            thread("b", "idle", json!([]), json!({})),
            thread("c", "active", json!(["waitingOnApproval"]), json!({})),
            thread("d", "active", json!(["waitingOnUserInput"]), json!({})),
            thread("e", "active", json!([]), json!({"originator": "codex_exec"})),
            thread("f", "systemError", json!([]), json!({})),
        ]}));
        let got: Vec<(&str, Status, bool)> = seats
            .iter()
            .map(|s| (s.session.as_str(), s.status, s.auto))
            .collect();
        assert_eq!(
            got,
            [
                ("b", Status::Done, false),
                ("c", Status::Approval, false),
                ("d", Status::Question, false),
                ("e", Status::Working, true),
                ("f", Status::Unknown, false),
            ]
        );
        assert_eq!(seats[0].since, 1_800_000_050);
        assert!(codex_threads(&json!({"error": "no"})).is_empty());
    }

    #[test]
    fn what_waits_for_the_person_comes_first() {
        const NOW: i64 = 1_800_010_000;
        let seat = |session: &str, status: Status, ago: i64, visit: Visit| Seat {
            tool: Tool::Claude,
            session: session.into(),
            pid: Some(1),
            proc_start: String::new(),
            cwd: "/Users/example/work/app/src".into(),
            root: "/Users/example/work/app".into(),
            name: format!("{session} title"),
            status,
            since: NOW - ago,
            opened: NOW - 50_000,
            auto: false,
            source: Source::Direct,
            visit,
        };
        let mut seats = vec![
            seat("working", Status::Working, 30, Visit::Yes),
            seat("approval", Status::Approval, 200, Visit::No),
            seat("question", Status::Question, 900, Visit::No),
            seat("unseen", Status::Done, 3_000, Visit::No),
            seat("seen", Status::Done, 3_000, Visit::Yes),
            seat("no-terminal", Status::Done, 3_000, Visit::Unknown),
            seat("stale", Status::Done, FORGET + 1, Visit::No),
            seat("behind", Status::Background, 60, Visit::No),
        ];
        // A script's session, and one in a folder the person did not choose.
        let mut script = seat("script", Status::Approval, 500, Visit::No);
        script.auto = true;
        seats.push(script);
        let mut other = seat("other", Status::Working, 10, Visit::Yes);
        other.cwd = "/Users/example/secret-client".into();
        other.root = other.cwd.clone();
        seats.push(other);
        // A session that only just opened has not finished anything.
        let mut fresh = seat("fresh", Status::Done, 10, Visit::No);
        fresh.opened = fresh.since - 1;
        seats.push(fresh);

        let places = [Place {
            id: 7,
            path: "/Users/example/work/app",
            name: "app",
        }];
        let b = board(&seats, &places, "/Users/example", NOW, false);
        let waiting: Vec<&str> = b
            .rows
            .iter()
            .filter(|r| r.waits)
            .map(|r| r.title.as_str())
            .collect();
        assert_eq!(
            waiting,
            ["question title", "approval title", "unseen title"]
        );
        assert_eq!((b.waiting(), b.working()), (2, 1));
        assert_eq!(b.rows[0].session, crate::key(&["claude", "question"]));
        // The folder that was not chosen is counted and nothing else.
        assert_eq!(b.elsewhere, [0, 1]);
        assert!(!serde_json::to_string(&b).unwrap().contains("secret-client"));
        // A window whose last turn ended over a day ago is folded away.
        assert_eq!(b.rested, 1);
        assert!(b.rows.iter().all(|r| r.title != "stale title"));
        assert_eq!(b.rows.len(), seats.len() - 2);
        assert!(b.rows.iter().all(|r| r.project == 7 && r.name == "app"));
        // After what waits and what works, the newest rest comes first.
        let order: Vec<&str> = b.rows.iter().map(|r| r.title.as_str()).collect();
        assert_eq!(order[3..5], ["working title", "behind title"]);
        assert_eq!(order[5], "fresh title");
        // With scripts counted, the script's approval waits too.
        let all = board(&seats, &places, "/Users/example", NOW, true);
        assert_eq!(all.waiting(), 3);
        let ids: std::collections::BTreeSet<&str> = b.rows.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids.len(), b.rows.len());
    }
}
