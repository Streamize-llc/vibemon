//! The summary a signed-in computer would hand to the sync service. It is
//! built from the same masked report the screens receive, and only from
//! projects whose sync switch is on. This module shapes data; it sends nothing.
use crate::{
    mask,
    now::{Board, Source, Status, Visit, NOTICE},
    state::{Folder, Report},
};
use serde::Serialize;

pub const MAX_PROJECTS: usize = 50;
pub const MAX_EVENTS: usize = 30;
const BYTE_BUDGET: usize = 512 * 1024;
const NAME: usize = 80;
const TITLE: usize = 120;
const STATE: usize = 24;
const SUMMARY: usize = 600;
const SHORT: usize = 300;
const BRANCH: usize = 120;
const EVENT_TITLE: usize = 160;
const EVENT_BODY: usize = 900;
const DRAFT: usize = 1500;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Snapshot {
    pub projects: Vec<Project>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Project {
    pub local_id: String,
    pub name: String,
    pub title: String,
    pub state: String,
    pub tone: String,
    pub summary: String,
    pub unknown: String,
    pub next: String,
    pub branch: String,
    pub ver: u32,
    pub session_count: u32,
    pub week_count: u32,
    /// Seconds since 1970, or nothing when no session was read yet.
    pub last_at: Option<i64>,
    pub events: Vec<Event>,
    pub drafts: Vec<Draft>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Event {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub eligible: Option<bool>,
    pub id: String,
    pub at: i64,
    pub tool: String,
    pub title: String,
    pub body: String,
    pub tested: bool,
    pub committed: bool,
    pub deployed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub handoff: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tests: Option<crate::history::Tests>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub next: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub unknown: String,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Draft {
    /// 0 is X, 1 is Threads.
    pub channel: u8,
    pub text: String,
    pub rev: u32,
}

/// Cuts at a character boundary so the text fits a limit counted the way the
/// service counts it (UTF-16 units, which is never fewer than characters).
pub(crate) fn fit(text: &str, max: usize) -> String {
    let mut used = 0;
    let mut out = String::new();
    for c in text.chars() {
        used += c.len_utf16();
        if used > max {
            break;
        }
        out.push(c);
    }
    out
}
/// Session text is masked when it is read. This masks again whatever a person
/// typed afterwards, so a pasted key or home folder never leaves in a summary.
pub(crate) fn safe(text: &str, max: usize) -> String {
    if mask::clean(text) {
        fit(text, max)
    } else {
        fit(&mask::mask(text, ""), max)
    }
}

pub fn snapshot(report: &Report) -> Snapshot {
    build(report, false, false)
}

/// Opt in only after the authenticated service advertises records version 2.
pub fn linked_snapshot(report: &Report) -> Snapshot {
    build(report, true, false)
}

/// No new source text. Older servers keep their exact v1/v2 schema.
pub fn studio_snapshot(report: &Report) -> Snapshot {
    build(report, true, true)
}
fn build(report: &Report, linked: bool, studio: bool) -> Snapshot {
    let projects = report
        .projects
        .iter()
        .filter(|p| p.sync)
        .take(MAX_PROJECTS)
        .map(|p| Project {
            // Folder numbers start over when local data is erased, so the
            // service is given a name that stays the same for the same folder.
            local_id: crate::key(&["project", &p.path]),
            name: safe(&p.name, NAME),
            title: safe(&p.title, TITLE),
            state: fit(p.state, STATE),
            tone: p.tone.to_owned(),
            summary: safe(&p.summary, SUMMARY),
            unknown: safe(&p.unknown, SHORT),
            next: safe(&p.next, SHORT),
            branch: safe(&p.branch, BRANCH),
            ver: p.ver,
            session_count: p.count,
            week_count: p.counts[0],
            // The sync contract uses last session activity. The local
            // handoff has a separate timestamp for the request it describes.
            last_at: p
                .sessions
                .iter()
                .find(|s| !s.auto)
                .or(p.sessions.first())
                .map(|s| s.ended)
                .filter(|ended| *ended > 0),
            events: {
                let mut seen = std::collections::BTreeSet::new();
                let mut records: Vec<_> = p
                    .events
                    .iter()
                    .filter(|e| seen.insert(&e.id))
                    .take(MAX_EVENTS)
                    .collect();
                // A completed record may precede many in-flight requests.
                if !records.iter().any(|e| e.id == p.source) {
                    if let Some(source) = p.events.iter().find(|e| e.id == p.source) {
                        if records.len() == MAX_EVENTS {
                            records.pop();
                        }
                        records.push(source);
                    }
                }
                records
                    .into_iter()
                    .map(|e| Event {
                        eligible: studio.then_some(
                            e.eligible
                                && !e.handoff
                                && !p.corrections.contains_key(&e.id)
                                && safe(&e.title, EVENT_TITLE) == e.asked.trim()
                                && safe(&e.body, EVENT_BODY) == e.body,
                        ),
                        id: fit(&e.id, 64),
                        at: e.at,
                        tool: serde_json::to_value(e.tool)
                            .ok()
                            .and_then(|v| v.as_str().map(str::to_owned))
                            .unwrap_or_default(),
                        title: if !linked && e.handoff {
                            if e.asked.starts_with('$') {
                                "$vibemon handoff".into()
                            } else {
                                "/vibemon handoff".into()
                            }
                        } else if !linked && e.id == p.source {
                            safe(&p.title, TITLE)
                        } else {
                            safe(&e.title, EVENT_TITLE)
                        },
                        body: if !linked && e.id == p.source {
                            safe(&p.summary, SUMMARY)
                        } else {
                            safe(&e.body, EVENT_BODY)
                        },
                        tested: !matches!(e.tests, crate::history::Tests::None),
                        source: linked.then_some(e.id == p.source),
                        handoff: linked.then_some(e.handoff),
                        tests: linked.then_some(e.tests),
                        next: if linked {
                            safe(&e.next, SHORT)
                        } else {
                            String::new()
                        },
                        unknown: if linked {
                            safe(&e.unknown, SHORT)
                        } else {
                            String::new()
                        },
                        committed: e.committed,
                        deployed: e.deployed,
                    })
                    .collect()
            },
            // A draft a person edited is theirs. If it holds something that
            // looks like a key or a home folder it stays on this computer.
            drafts: p
                .drafts
                .iter()
                .enumerate()
                .filter(|(_, d)| !d.text.trim().is_empty() && mask::clean(&d.text))
                .map(|(channel, d)| Draft {
                    channel: channel as u8,
                    text: fit(&d.text, DRAFT),
                    rev: d.rev,
                })
                .collect(),
        })
        .collect();
    let mut snapshot = Snapshot { projects };
    trim_history(&mut snapshot);
    snapshot
}

/// Trim the oldest optional evidence first. Never drop projects or drafts:
/// the service treats an absent project as a deletion.
fn trim_history(snap: &mut Snapshot) {
    let Ok(bytes) = serde_json::to_vec(&snap) else {
        return;
    };
    let mut total = bytes.len();
    if total <= BYTE_BUDGET {
        return;
    }
    while total > BYTE_BUDGET {
        let candidate = snap
            .projects
            .iter()
            .enumerate()
            .filter_map(|(i, p)| {
                if p.events.len() <= 1 {
                    return None;
                }
                let j = p.events.iter().rposition(|e| e.source != Some(true))?;
                Some((p.events[j].at, i, j))
            })
            .min();
        let Some((_, i, j)) = candidate else { break };
        let removed = snap.projects[i].events.remove(j);
        total = total.saturating_sub(serde_json::to_vec(&removed).unwrap_or_default().len() + 1);
    }
}

/// The most open sessions one upload names.
pub const MAX_OPEN: usize = 40;
const COUNT: u32 = 999;
/// How long until the next upload at the latest, in seconds: with sessions
/// open, and with none.
pub const BEAT: [u32; 2] = [120, 300];

/// What is open now, as the phone is told: the sessions of synced projects
/// by title, state and time, and only a count of every other one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Open {
    /// False while the app is paused: it looks at nothing, so it says nothing.
    pub watching: bool,
    pub beat: u32,
    pub sessions: Vec<OpenSession>,
    pub others: Others,
    pub rested: u32,
    /// How the look for content stands, see `Store::finding`. Left out for a
    /// service that does not know the word.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub finding: Option<&'static str>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct OpenSession {
    pub id: String,
    pub local_id: String,
    pub tool: String,
    pub title: String,
    pub status: &'static str,
    /// Seconds since 1970, or nothing when the tool does not say.
    pub since: Option<i64>,
    pub seen: &'static str,
    pub visited: &'static str,
    pub auto: bool,
    pub waits: bool,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Others {
    pub waiting: u32,
    pub working: u32,
}

/// Shapes the board for the sync service. A session in a folder whose sync
/// switch is off is counted and not named, the same as one in a folder the
/// person never chose. With no folder set to sync nothing is said at all,
/// not even a count: the answer is the same "not looking" as while paused.
/// The second value is how many waits are old enough for the person to be
/// told: when it changes, the summary is due again.
pub fn open(
    board: &Board,
    folders: &[Folder],
    home: &str,
    watching: bool,
    at: i64,
) -> (Open, usize) {
    if !watching || !folders.iter().any(|f| f.on && f.sync) {
        return (
            Open {
                watching: false,
                beat: BEAT[1],
                sessions: Vec::new(),
                others: Others::default(),
                rested: 0,
                finding: None,
            },
            0,
        );
    }
    let mut sessions = Vec::new();
    let mut others = Others {
        waiting: board.elsewhere[0],
        working: board.elsewhere[1],
    };
    let mut ripe = 0;
    for row in &board.rows {
        let folder = folders
            .iter()
            .find(|f| f.id == row.project && f.on && f.sync)
            .filter(|_| sessions.len() < MAX_OPEN);
        let Some(folder) = folder else {
            if row.waits {
                others.waiting += 1
            } else if row.counted && row.status == Status::Working {
                others.working += 1
            }
            continue;
        };
        // What only the record says never counts as waiting.
        let waits = row.waits && row.source == Source::Direct;
        if waits && row.status.blocked() && row.since > 0 && at - row.since >= NOTICE {
            ripe += 1
        }
        sessions.push(OpenSession {
            id: row.id.clone(),
            // The same name the sync summary gives the project.
            local_id: crate::key(&["project", &mask::mask(&folder.path, home)]),
            tool: serde_json::to_value(row.tool)
                .ok()
                .and_then(|v| v.as_str().map(str::to_owned))
                .unwrap_or_default(),
            title: safe(&row.title, TITLE),
            status: match row.status {
                Status::Working => "working",
                Status::Approval => "approval",
                Status::Question => "question",
                Status::Waiting => "waiting",
                Status::Background => "background",
                Status::Done => "done",
                Status::Unknown => "unknown",
            },
            since: (row.since > 0).then_some(row.since),
            seen: match row.source {
                Source::Direct => "direct",
                Source::Record => "record",
            },
            visited: match row.visit {
                Visit::Yes => "yes",
                Visit::No => "no",
                Visit::Unknown => "unknown",
            },
            auto: row.auto,
            waits,
        })
    }
    others.waiting = others.waiting.min(COUNT);
    others.working = others.working.min(COUNT);
    let open = Open {
        watching: true,
        beat: BEAT[usize::from(sessions.is_empty())],
        sessions,
        others,
        rested: board.rested.min(COUNT),
        finding: None,
    };
    (open, ripe)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::{Session, Tool, Turn};
    use crate::state::{Action, Found, Kept, Live, Scanned, Store};
    use std::collections::BTreeSet;

    const HOME: &str = "/Users/example";
    const NOW: i64 = 1_800_000_000;

    fn store(sync: bool) -> (Store, u64) {
        let path = format!("{HOME}/work/app");
        let mut store = Store {
            found: vec![Found {
                path: path.clone(),
                ..Found::default()
            }],
            ..Store::default()
        };
        let id = crate::key(&["found", &path]);
        store.act(Action::Pick { id, on: true }, NOW, HOME).unwrap();
        let session = Session {
            id: "s1".into(),
            tool: Tool::Claude,
            branch: "perf/render".into(),
            title: "렌더링 시간 단축".into(),
            model: "sample".into(),
            started: NOW - 1000,
            ended: NOW - 100,
            requests: 1,
            edits: 2,
            commands: 4,
            turns: vec![Turn {
                at: NOW - 160,
                asked: "렌더링이 느린 이유를 찾아줘".into(),
                report: "영상 한 편이 100초에서 57초로 줄었어요. 긴 영상은 아직 확인하지 못했어요."
                    .into(),
                edits: 2,
                commands: 4,
                tested: true,
                tests: crate::history::Tests::Passed,
                ..Turn::default()
            }],
            ..Session::default()
        };
        store.absorb(
            NOW,
            Scanned {
                found: vec![Found {
                    path: path.clone(),
                    sessions: 1,
                    last: NOW - 100,
                    claude: 1,
                    codex: 0,
                }],
                read: vec![(
                    "k1".into(),
                    Kept {
                        root: path,
                        size: 10,
                        modified: NOW - 100,
                        session: Some(session),
                        ..Kept::default()
                    },
                )],
                listed: BTreeSet::new(),
                ..Scanned::default()
            },
        );
        let folder = store.folders[0].id;
        if sync {
            let on = Action::Mark {
                id: folder,
                key: "sync".into(),
                on: true,
            };
            store.act(on, NOW, HOME).unwrap();
        }
        (store, folder)
    }

    #[test]
    fn only_projects_with_sync_on_are_included() {
        let (off, _) = store(false);
        let none = snapshot(&off.report(NOW, 540, HOME, Live::default()));
        assert!(none.projects.is_empty());

        let (on, id) = store(true);
        let some = snapshot(&on.report(NOW, 540, HOME, Live::default()));
        assert_eq!(some.projects.len(), 1);
        let p = &some.projects[0];
        assert_eq!(p.local_id, crate::key(&["project", "~/work/app"]));
        assert!(id > 0 && p.local_id.len() == 24);
        assert!(p
            .local_id
            .chars()
            .all(|c| c.is_ascii_digit() || c.is_ascii_lowercase()));
        assert_eq!((p.name.as_str(), p.tone.as_str()), ("app", "green"));
        assert_eq!((p.ver, p.session_count, p.week_count), (1, 1, 1));
        assert_eq!(p.last_at, Some(NOW - 100));
        assert!(p.summary.contains("57초"));
        assert_eq!(p.events.len(), 1);
        assert_eq!(p.events[0].tool, "Claude Code");
        assert!(p.events[0].tested && !p.events[0].deployed);
        assert!(p.drafts.is_empty(), "a report is never sent as a draft");
    }

    #[test]
    fn nothing_private_is_put_in_a_snapshot() {
        let (mut on, id) = store(true);
        let typed = "배포 토큰은 token=abcdef123456 이고 /Users/example/work/app 에 있어요";
        let write = Action::Write {
            id,
            channel: 0,
            text: typed.into(),
        };
        // The app refuses such a draft; a snapshot must hold even if one got in.
        on.act(Action::Blank { id }, NOW, HOME).unwrap();
        let _ = on.act(write, NOW, HOME);
        let mut report = on.report(NOW, 540, HOME, Live::default());
        report.projects[0].drafts[1].text = typed.into();
        report.projects[0].title = "키는 sk-abcdefghijklmnop 입니다".into();
        let text = serde_json::to_string(&snapshot(&report)).unwrap();
        assert!(!text.contains("/Users/example"), "{text}");
        assert!(!text.contains("abcdef123456"), "{text}");
        assert!(!text.contains("sk-abcdefghijklmnop"), "{text}");
        assert!(text.contains(mask::hidden()));
    }

    #[test]
    fn linked_records_are_opt_in_and_carry_only_masked_facts() {
        let (on, _) = store(true);
        let mut report = on.report(NOW, 540, HOME, Live::default());
        let e = &mut report.projects[0].events[0];
        e.unknown = "Check /Users/example/secrets".into();
        e.next = "API_KEY=abcdef123456".into();
        e.handoff = true;
        let v1 = serde_json::to_value(snapshot(&report)).unwrap();
        assert_eq!(v1["projects"][0]["events"][0].as_object().unwrap().len(), 8);
        let v2 = linked_snapshot(&report);
        let event = &v2.projects[0].events[0];
        assert_eq!(
            (event.handoff, event.source, event.tests),
            (Some(true), Some(true), Some(crate::history::Tests::Passed))
        );
        assert!(!event.unknown.contains("/Users/example"));
        assert!(!event.next.contains("abcdef123456"));
        let mut many = Snapshot {
            projects: vec![v2.projects[0].clone(); MAX_PROJECTS],
        };
        for p in &mut many.projects {
            let mut old = event.clone();
            old.source = Some(false);
            old.body = "🟡".repeat(450);
            p.events.extend(vec![old; MAX_EVENTS - 1]);
        }
        trim_history(&mut many);
        assert_eq!(many.projects.len(), MAX_PROJECTS);
        assert!(many
            .projects
            .iter()
            .all(|p| p.events[0].source == Some(true)));
        assert!(serde_json::to_vec(&many).unwrap().len() <= BYTE_BUDGET);
    }

    #[test]
    fn text_is_cut_to_the_limits_the_service_checks() {
        let (on, _) = store(true);
        let mut report = on.report(NOW, 540, HOME, Live::default());
        report.projects[0].summary = "가".repeat(700);
        report.projects[0].next = "😀".repeat(200);
        let p = &snapshot(&report).projects[0];
        assert_eq!(p.summary.chars().count(), 600);
        assert_eq!(p.next.encode_utf16().count(), 300);
        assert_eq!(p.next.chars().count(), 150);
    }

    #[test]
    fn open_sessions_are_named_only_where_sync_is_on() {
        use crate::now::Now;
        let folder = |id: u64, name: &str, sync: bool| Folder {
            id,
            path: format!("{HOME}/work/{name}"),
            name: name.into(),
            on: true,
            sync,
            ..Folder::default()
        };
        let folders = [folder(1, "app", true), folder(2, "notes", false)];
        let row = |id: &str, project: u64, status: Status, since: i64, waits: bool| Now {
            id: id.into(),
            session: String::new(),
            can_resume: false,
            tool: Tool::Claude,
            project,
            name: String::new(),
            title: format!("{id} at {HOME}/work"),
            status,
            since,
            visit: if waits { Visit::No } else { Visit::Unknown },
            auto: false,
            source: Source::Direct,
            waits,
            counted: true,
        };
        let board = Board {
            rows: vec![
                row("a", 1, Status::Approval, NOW - 200, true),
                row("b", 1, Status::Question, NOW - 20, true),
                row("c", 1, Status::Done, NOW - 900, true),
                row("d", 1, Status::Working, NOW - 5, false),
                // Sync is off for these: counted, never named.
                row("e", 2, Status::Approval, NOW - 300, true),
                row("f", 2, Status::Working, NOW - 5, false),
                row("g", 2, Status::Done, 0, false),
            ],
            elsewhere: [1, 2],
            rested: 3,
        };
        let (open, ripe) = open(&board, &folders, HOME, true, NOW);
        assert!(open.watching);
        assert_eq!(open.beat, 120);
        let named: Vec<(&str, &str, bool)> = open
            .sessions
            .iter()
            .map(|s| (s.id.as_str(), s.status, s.waits))
            .collect();
        assert_eq!(
            named,
            [
                ("a", "approval", true),
                ("b", "question", true),
                ("c", "done", true),
                ("d", "working", false)
            ]
        );
        assert_eq!(
            open.others,
            Others {
                waiting: 2,
                working: 3
            }
        );
        assert_eq!(open.rested, 3);
        // Only the approval is over a minute old. A finished session is not
        // something to be told about.
        assert_eq!(ripe, 1);
        let first = &open.sessions[0];
        // The project is named the way the sync summary names it.
        let (synced, _) = store(true);
        let report = synced.report(NOW, 540, HOME, Live::default());
        assert_eq!(report.projects[0].path, mask::mask(&folders[0].path, HOME));
        assert_eq!(first.local_id, snapshot(&report).projects[0].local_id);
        assert_eq!(first.tool, "Claude Code");
        assert_eq!(
            (first.since, first.seen, first.visited),
            (Some(NOW - 200), "direct", "no")
        );
        let text = serde_json::to_string(&open).unwrap();
        assert!(!text.contains(HOME), "{text}");
        assert!(!text.contains("notes"), "{text}");
        // An older service refuses a word it does not know.
        assert!(!text.contains("finding"), "{text}");

        // What only the record says is listed and never waits.
        let mut read = board.clone();
        read.rows[0].source = Source::Record;
        let (open, ripe) = super::open(&read, &folders, HOME, true, NOW);
        assert_eq!(
            (open.sessions[0].seen, open.sessions[0].waits),
            ("record", false)
        );
        assert_eq!(ripe, 0);

        // With nothing open the next summary may come later.
        let (open, _) = super::open(&Board::default(), &folders, HOME, true, NOW);
        assert_eq!((open.beat, open.sessions.len()), (300, 0));

        // A paused app looks at nothing and says nothing.
        let (open, ripe) = super::open(&board, &folders, HOME, false, NOW);
        assert_eq!(
            (open.watching, open.sessions.len(), open.rested, ripe),
            (false, 0, 0, 0)
        );
        assert_eq!(open.others, Others::default());

        // With no project set to sync there is nothing the service may be
        // told, not even how many sessions are open.
        let unsynced = [folder(1, "app", false), folder(2, "notes", false)];
        let (open, ripe) = super::open(&board, &unsynced, HOME, true, NOW);
        assert_eq!(
            (open.watching, open.sessions.len(), open.rested, ripe),
            (false, 0, 0, 0)
        );
        assert_eq!(open.others, Others::default());
    }
    #[test]
    fn studio_consent_and_corrections_never_add_raw_requests_to_snapshots() {
        let (enabled, _) = store(true);
        let mut report = enabled.report(NOW, 540, HOME, Live::default());
        let p = &mut report.projects[0];
        let source = &mut p.events[0];
        source.eligible = true;
        source.handoff = false;
        source.asked = "We chose to start smaller.".to_owned();
        source.title = source.asked.clone();
        source.body = "Compared the options.".to_owned();
        assert_eq!(
            linked_snapshot(&report).projects[0].events[0].eligible,
            None
        );
        let ready = studio_snapshot(&report);
        assert_eq!(ready.projects[0].events[0].eligible, Some(true));
        assert_eq!(ready.projects[0].local_id, report.projects[0].identity);
        let p = &mut report.projects[0];
        p.events[0].asked.push_str(" Extra unpublished material");
        let withheld = studio_snapshot(&report);
        assert_eq!(withheld.projects[0].events[0].eligible, Some(false));
        assert!(!serde_json::to_string(&withheld)
            .unwrap()
            .contains("Extra unpublished"));
        let p = &mut report.projects[0];
        p.events[0].asked = p.events[0].title.clone();
        p.corrections.insert(p.events[0].id.clone(), vec![]);
        assert_eq!(
            studio_snapshot(&report).projects[0].events[0].eligible,
            Some(false)
        );
        report.projects[0].sync = false;
        assert!(studio_snapshot(&report).projects.is_empty());
    }
    #[test]
    fn deleting_a_project_invalidates_review_and_removes_its_edits() {
        let (mut state, id) = store(true);
        let record = serde_json::json!({"rev":1,"data":{"rules":{"projects":[id.to_string()]},"edits":{"a":{"project":id.to_string(),"text":"discard"},"b":{"project":"other","text":"keep"}}}});
        state.channels.insert("local".into(), record);
        assert!(!state.export().to_string().contains("discard"));
        state
            .act(crate::state::Action::Remove { id }, NOW, HOME)
            .unwrap();
        let saved = &state.channels["local"];
        assert_eq!(saved["rev"], 2);
        assert_eq!(saved["data"]["rules"]["projects"], serde_json::json!([]));
        assert!(saved["data"].get("previous").is_none());
        assert!(saved["data"]["edits"].get("a").is_none());
        assert_eq!(saved["data"]["edits"]["b"]["text"], "keep");
    }
}
