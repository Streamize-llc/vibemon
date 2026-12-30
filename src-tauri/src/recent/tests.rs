//! End-to-end storage and authorization using disposable directories and keys.
//! No real tool command is launched by these tests.
use super::*;
use crate::workspace::{Action, Mode};
use crew_storage::Vault;
use std::fs;
use Provider::{Claude, Codex};

fn open(root: &Path) -> Runtime {
    let vault = Vault::fixture(&root.join("state/synthetic-vault"), [41; 32]).unwrap();
    let mut r = Runtime::default();
    r.restore(vault, root.join("transport"), false).unwrap();
    r
}

fn probe(tool: Provider, name: &str) -> cli::Probe {
    cli::Probe {
        tool,
        location: Some("synthetic-only".into()),
        version: Some("1.2.3".into()),
        installed: true,
        supported: true,
        signed_in: true,
        state: "connected".into(),
        account: Some(digest(name)),
    }
}

fn ready(root: &Path) -> Runtime {
    let mut r = open(root);
    for t in [Codex, Claude] {
        r.tool_status(probe(t, "A"), true).unwrap()
    }
    r
}

fn item(path: &Path, age: i64) -> RecentSession {
    fs::create_dir_all(path).unwrap();
    RecentSession {
        cwd: os::canonical(path).unwrap(),
        id: uuid::Uuid::new_v4().to_string(),
        last: clock().0 - age,
    }
}

fn inject(r: &mut Runtime, job: Job, incoming: Vec<RecentSession>) -> List {
    let rows = job.scope.candidates(incoming, clock().0);
    assert!(r.found_recent(job, Results(Ok(rows))));
    r.recent_list(clock().0).unwrap()
}
fn choose(r: &mut Runtime, t: Provider, row: &RecentSession) -> List {
    let job = r.find_recent([t].into(), None).unwrap().pop().unwrap();
    inject(r, job, vec![row.clone()])
}
fn capture(job: &ApprovalJob) -> Capture {
    let source_id = key(&[&job.project, &job.session.id, "cursor"]);
    let tool = job.source.tool;
    Capture {
        signal: Signal {
            id: key(&["history", &source_id]),
            project: job.project.clone(),
            source: tool,
            session: key(&[&job.project, tool.name(), &job.session.id]),
            turn: source_id.clone(),
            request: None,
            correlation: None,
            at: job.session.last,
            kind: EventKind::Imported,
            usage: None,
        },
        topic: Topic::Auth,
        source_id,
        fresh: 7,
        boundary: false,
    }
}
fn add(r: &mut Runtime, t: Provider, row: &RecentSession) -> String {
    let list = choose(r, t, row);
    let job = r.begin_recent(&list.id, &list.rows[0].key, true).unwrap();
    let id = job.project.clone();
    let c = capture(&job);
    r.finish_recent(job, Ok(Some(c))).unwrap();
    id
}

#[test]
fn imported_topic_survives_reopen_without_sync_and_can_be_removed() {
    for tool in [Codex, Claude] {
        let tmp = tempfile::tempdir().unwrap();
        let mut r = ready(tmp.path());
        let row = item(&tmp.path().join("atlas"), 110_000);
        let project = add(&mut r, tool, &row);
        assert!(r.data.bindings.is_empty() && r.data.listening.is_empty() && r.recent.is_none());
        let p = &r.data.desk.projects[&project];
        assert_eq!(p.alias, "atlas");
        assert!(
            p.consent
                == Consent {
                    tools: [tool].into(),
                    ..Default::default()
                }
        );
        assert!(!p.brand.public);
        assert_eq!(r.diagnostics.history_records, 7);
        assert_eq!(r.data.desk.ledger.0.len(), 1);
        assert!(!serde_json::to_string(&r.data).unwrap().contains(&row.id));
        let report = serde_json::to_value(r.report(clock().0)).unwrap();
        assert_eq!(
            report["sessions"][0]["handoff"]["goal"],
            "Continue work on sign-in."
        );
        assert!(report["sessions"][0]["handoff"]["next"]
            .as_str()
            .unwrap()
            .contains("first step"));
        assert_eq!(
            report["oneTime"][&project]["session"],
            report["sessions"][0]["id"]
        );
        assert!(report["recent"].is_null());
        assert!(!report.to_string().contains(&row.id));
        drop(r);
        let mut reopened = open(tmp.path());
        assert!(reopened.recent.is_none() && reopened.data.bindings.is_empty());
        assert_eq!(reopened.data.one_time.len(), 1);
        assert_eq!(reopened.data.desk.ledger.0.len(), 1);
        reopened
            .act(Action::RemoveImport {
                project: project.clone(),
            })
            .unwrap();
        assert!(reopened.act(Action::RemoveImport { project }).is_err());
        drop(reopened);
        let recovered = open(tmp.path());
        assert!(recovered.data.desk.ledger.0.is_empty());
        assert!(recovered.data.one_time.is_empty() && recovered.data.desk.selected.is_none());
        assert_eq!(recovered.data.desk.projects.len(), 1);
    }
    println!("RECENT_VAULT sources=2 reopened=2 one_time=2 retract=2 remaining_projects=2 raw_ids=0 auto_sync=0");
}

#[tokio::test]
async fn folder_only_needs_no_reader_and_same_names_stay_separate() {
    let tmp = tempfile::tempdir().unwrap();
    let mut r = ready(tmp.path());
    let a = item(&tmp.path().join("client/web"), 2000);
    let b = item(&tmp.path().join("server/web"), 1000);
    let list = choose(&mut r, Claude, &a);
    let mut job = r.begin_recent(&list.id, &list.rows[0].key, false).unwrap();
    let got = job.read().await;
    assert!(matches!(&got, Ok(None)));
    r.finish_recent(job, got).unwrap();
    assert!(r.data.desk.ledger.0.is_empty() && r.data.one_time.is_empty());
    let job = r.find_recent([Codex].into(), None).unwrap().pop().unwrap();
    let next = inject(&mut r, job, vec![a.clone(), a, b.clone()]);
    assert_eq!(next.saved, 1);
    assert_eq!(next.rows.len(), 1);
    assert!(next.rows[0].folder.contains("server"));
    let consent = Consent {
        tools: [Codex].into(),
        ..Default::default()
    };
    r.new_project(&b.cwd, String::new(), consent.clone(), Brand::default())
        .unwrap();
    assert!(r
        .data
        .desk
        .projects
        .values()
        .any(|p| p.alias == "web · server"));
    assert!(r
        .new_project(&b.cwd, String::new(), consent, Brand::default())
        .is_err());
    assert_eq!(r.data.directories.len(), 2);
}

#[test]
fn search_filters_and_deduplicates_without_retaining_paths_or_ids() {
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path();
    let mut r = ready(base);
    let primary = item(&base.join("alpha"), 20000);
    let old = item(&primary.cwd, 30000);
    let nested = item(&base.join("alpha/another"), 1000);
    let mut missing = item(&base.join("removed"), 1000);
    missing.cwd.push("missing");
    let mut malformed = primary.clone();
    malformed.id = "broken".into();
    let secret = item(&base.join("private@example.invalid"), 4000);
    let job = r.find_recent([Codex].into(), None).unwrap().pop().unwrap();
    let list = inject(
        &mut r,
        job,
        vec![
            old,
            primary.clone(),
            nested,
            secret,
            missing,
            malformed,
            item(&base.join("old"), WEEK + 1000),
            item(&base.join("later"), -90_000),
            item(&base.join(".GIT/cache"), 3000),
            item(&base.join(".ssh/key"), 3000),
            item(&base.join(".claude/agent"), 3000),
            item(&base.join("transport/private"), 3000),
        ],
    );
    assert_eq!(list.rows.len(), 3);
    assert_eq!(list.rows[0].name, "another");
    assert!(list.rows[1].name.starts_with("Project "));
    assert_eq!(list.rows[2].last, primary.last);
    assert!(!serde_json::to_string(&list).unwrap().contains("@example"));
    assert!(!serde_json::to_string(&list).unwrap().contains(&primary.id));
    for value in [
        serde_json::to_string(&r.data).unwrap(),
        serde_json::to_string(&r.journal).unwrap(),
    ] {
        assert!(
            !value.contains("alpha") && !value.contains(&list.id) && !value.contains(&primary.id)
        );
    }
    r.discard_recent(Some(&list.id));
    assert!(r.recent.is_none() && r.data.directories.is_empty());
}

#[test]
fn later_provider_never_retargets_a_choice_and_earlier_jobs_cannot_repopulate() {
    let tmp = tempfile::tempdir().unwrap();
    let mut r = ready(tmp.path());
    let a = item(&tmp.path().join("web"), 70_000);
    let b = item(&a.cwd, 10_000);
    let previous = r.find_recent([Claude].into(), None).unwrap().pop().unwrap();
    let mut jobs = r.find_recent([Codex, Claude].into(), None).unwrap();
    assert!(!r.found_recent(previous, Results(Err(Issue::Timeout))));
    let first = jobs.remove(jobs.iter().position(|j| j.source.tool == Codex).unwrap());
    let list = inject(&mut r, first, vec![a]);
    assert_eq!(list.waiting, vec![Claude]);
    let initial = &list.rows[0].key;
    let next = inject(&mut r, jobs.pop().unwrap(), vec![b]);
    assert_eq!(next.rows.len(), 1);
    assert_eq!(next.rows[0].tools.len(), 2);
    assert_eq!(next.rows[0].latest, Claude);
    assert_ne!(initial, &next.rows[0].key);
    assert!(r.begin_recent(&next.id, initial, true).is_err());
    assert!(r.begin_recent("other", &next.rows[0].key, true).is_err());
    let job = r.begin_recent(&next.id, &next.rows[0].key, true).unwrap();
    assert!(r.begin_recent(&next.id, &next.rows[0].key, false).is_err());
    let c = capture(&job);
    r.finish_recent(job, Ok(Some(c))).unwrap();
    assert!(r.begin_recent(&next.id, &next.rows[0].key, true).is_err());
    assert_eq!(r.data.desk.projects.len(), 1);
}

#[tokio::test]
async fn cancellation_expiry_pause_and_account_switch_interrupt_approval() {
    let tmp = tempfile::tempdir().unwrap();
    let mut r = open(tmp.path());
    let a = item(&tmp.path().join("project"), 12_000);
    assert!(r.find_recent([Codex].into(), None).is_err());
    r.tool_status(probe(Codex, "A"), true).unwrap();
    assert!(r.find_recent([Codex, Claude].into(), None).is_err());
    let list = choose(&mut r, Codex, &a);
    let mut approved = r.begin_recent(&list.id, &list.rows[0].key, true).unwrap();
    let c = capture(&approved);
    r.discard_recent(Some("wrong"));
    assert!(r.recent.is_some());
    r.discard_recent(Some(&list.id));
    assert!(approved.read().await.is_err());
    assert!(r.finish_recent(approved, Ok(Some(c))).is_err());
    let list = choose(&mut r, Codex, &a);
    assert!(r.recent_list(list.expires).is_none());
    r.recent.as_mut().unwrap().expires = clock().0 - 1;
    assert!(r.begin_recent(&list.id, &list.rows[0].key, true).is_err());
    let list = choose(&mut r, Codex, &a);
    r.act(Action::Pause { paused: true }).unwrap();
    assert!(r.begin_recent(&list.id, &list.rows[0].key, true).is_err());
    assert!(r.find_recent([Codex].into(), None).is_err());
    r.act(Action::Pause { paused: false }).unwrap();
    let list = choose(&mut r, Codex, &a);
    let job = r.begin_recent(&list.id, &list.rows[0].key, true).unwrap();
    let c = capture(&job);
    assert!(r.tool_status(probe(Codex, "B"), true).is_err());
    assert!(r.mode == Mode::Welcome && r.recent.is_none());
    assert!(r.finish_recent(job, Ok(Some(c))).is_err());
    let r = open(tmp.path());
    assert!(r.data.directories.is_empty() && r.data.desk.ledger.0.is_empty());
}

#[test]
fn failed_reads_mismatched_signal_and_replaced_folder_leave_no_partial_registration() {
    let tmp = tempfile::tempdir().unwrap();
    let mut r = ready(tmp.path());
    let a = item(&tmp.path().join("before"), 1800);
    let list = choose(&mut r, Codex, &a);
    let start = |r: &mut Runtime| r.begin_recent(&list.id, &list.rows[0].key, true).unwrap();
    let job = start(&mut r);
    assert!(r
        .finish_recent(job, Err("synthetic read failure".into()))
        .is_err());
    let job = start(&mut r);
    let mut wrong = capture(&job);
    wrong.signal.session = digest("other");
    assert!(r.finish_recent(job, Ok(Some(wrong))).is_err());
    let job = start(&mut r);
    let c = capture(&job);
    fs::rename(&a.cwd, tmp.path().join("moved")).unwrap();
    fs::create_dir(&a.cwd).unwrap();
    assert!(r.finish_recent(job, Ok(Some(c))).is_err());
    assert!(r.begin_recent(&list.id, &list.rows[0].key, false).is_err());
    assert!(r.data.directories.is_empty() && r.data.desk.ledger.0.is_empty());
    drop(r);
    let r = open(tmp.path());
    assert!(r.data.directories.is_empty() && r.data.desk.projects.is_empty());
    println!("RECENT_GUARDS failed_read=1 mismatch=1 replaced=1 partial=0");
}

#[test]
fn tool_revocation_and_deletion_retract_only_their_own_one_time_context() {
    let tmp = tempfile::tempdir().unwrap();
    let mut r = ready(tmp.path());
    let a = add(&mut r, Codex, &item(&tmp.path().join("alpha"), 120_000));
    let b = add(&mut r, Claude, &item(&tmp.path().join("beta"), 180_000));
    assert_eq!(r.data.one_time.len(), 2);
    r.act(Action::ForgetTool { tool: Codex }).unwrap();
    assert!(r.data.desk.projects[&a].paused);
    assert!(!r.data.one_time.contains_key(&a));
    assert_eq!(r.data.desk.ledger.0.len(), 1);
    assert!(r.data.one_time.contains_key(&b));
    r.act(Action::Remove { project: b }).unwrap();
    assert!(r.data.one_time.is_empty() && r.data.desk.ledger.0.is_empty());
}
