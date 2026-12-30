//! The real storage/permission/repaint path with temporary keys and synthetic
//! accounts. No credentials, personal settings, remote API or global key store.
use crew_core::{
    experiments::{Issue, StudyAction},
    *,
};
use crew_platform::{Map, Packet};
use crew_providers::cli::Probe;
use crew_storage::Vault;
use std::{
    path::{Path, PathBuf},
    time::Instant,
};
use vibemon_desktop::{tray::Line, workspace::*};
fn store(root: &Path, work: bool) -> PathBuf {
    root.join(if work { "work" } else { "personal" })
        .join("synthetic-vault")
}
fn open(root: &Path, work: bool) -> Runtime {
    let v = Vault::fixture(&store(root, work), [if work { 41 } else { 28 }; 32]).unwrap();
    let mut s = Runtime::default();
    s.restore(v, root.join("transport"), work).unwrap();
    s
}
fn account(name: &str) -> Probe {
    Probe {
        tool: Provider::Codex,
        version: Some("0.177.4".into()),
        location: Some("synthetic".into()),
        installed: true,
        supported: true,
        signed_in: true,
        state: "connected".into(),
        account: Some(digest(name)),
    }
}
fn project(s: &mut Runtime, root: &Path) -> String {
    s.tool_status(account("A"), true).unwrap();
    let dir = root.join("허용된 코드 Example");
    std::fs::create_dir_all(&dir).unwrap();
    s.new_project(
        &dir,
        "Space shuttle".into(),
        Consent {
            tools: [Provider::Codex].into(),
            hooks: true,
            usage: true,
            git: true,
            ..Default::default()
        },
        Brand {
            name: "Fixture".into(),
            public: true,
            ..Default::default()
        },
    )
    .unwrap();
    let project = s.data.desk.projects.keys().next().unwrap().clone();
    let (n, o) = clock();
    let mut next = s.data.clone();
    next.listening.insert(Provider::Codex);
    s.commit(next, n, o, true).unwrap();
    project
}
fn event(id: &str, map: &Map, i: u32) -> Packet {
    let raw = serde_json::json!({"session_id":format!("sample-{}",i%6),"hook_event_name":"PostModelRequest","turn_id":"turn",
  "event_id":format!("raw-marker-{i}"),"usage":{"input_tokens":70,"output_tokens":14},"prompt":"private-data-do-not-store","command":"private-data-do-not-store"});
    let signal = from_hook(id, Provider::Codex, &raw, clock().0).unwrap();
    Packet {
        epoch: map.epoch.clone(),
        signal,
    }
}
#[test]
fn account_switch_lock_replay_erasure_and_profile_separation() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let mut app = open(root, false);
    let id = project(&mut app, root);
    let path = app.directory.clone().unwrap();
    let map = Map::read(&path).unwrap();
    assert_eq!(map.grants.len(), 1);
    let packet = event(&id, &map, 0);
    crew_platform::queue::push(&path, &packet).unwrap();
    assert_eq!(app.drain(), 1);
    assert_eq!(app.diagnostics.recovered, 1);
    assert!(app.accept(packet.clone(), false));
    assert_eq!(app.diagnostics.replays, 1);
    let session = app.report(clock().0).view.sessions[0].session.id.clone();
    app.act(Action::Pin {
        session: session.clone(),
    })
    .unwrap();
    app.act(Action::Select {
        session: session.clone(),
    })
    .unwrap();
    let mut h = app.data.desk.handoff(&session, clock().0).unwrap();
    h.next = "Fixture follow-up canary".into();
    app.act(Action::Handoff { note: h }).unwrap();
    let private = store(root, false);
    for name in ["crew.sqlite3", "crew.sqlite3-wal", "crew.sqlite3-shm"] {
        let data = std::fs::read(private.join(name)).unwrap_or_default();
        for word in [
            "private-data-do-not-store",
            "Fixture follow-up canary",
            "raw-marker",
            "Space shuttle",
            "허용된 코드 Example",
        ] {
            assert!(!data
                .windows(word.len())
                .any(|window| window == word.as_bytes()));
        }
    }
    assert!(app.tool_status(account("B"), true).is_err());
    assert!(app.mode == Mode::Welcome);
    assert!(app.data.desk.ledger.0.is_empty());
    assert!(Map::read(&path).unwrap().grants.is_empty());
    let mut other = open(root, true);
    other.tool_status(account("B"), true).unwrap();
    assert!(other.report(clock().0).work);
    assert!(other.accept(packet.clone(), false));
    assert_eq!(other.diagnostics.rejected, 1);
    assert!(other.data.desk.projects.is_empty());
    assert!(other.data.desk.handoffs.is_empty());
    other.lock().unwrap();
    assert!(Vault::fixture(&private, [41; 32]).is_err());
    let mut restored = open(root, false);
    assert!(restored.checked.is_empty());
    assert!(restored.map().grants.is_empty());
    assert_eq!(restored.data.desk.pins[0], session);
    assert_eq!(restored.data.desk.selected.as_ref(), Some(&session));
    assert_eq!(
        restored.data.desk.handoffs[&session].next.as_deref(),
        Some("Fixture follow-up canary")
    );
    restored.tool_status(account("A"), true).unwrap();
    restored
        .act(Action::Study {
            action: StudyAction::Safety {
                issue: Issue::NoApproval,
            },
        })
        .unwrap();
    assert!(restored.data.outgoing().is_err());
    assert!(Map::read(&path).unwrap().grants.is_empty());
    assert!(restored.accept(packet, false));
    assert_eq!(restored.diagnostics.rejected, 1);
    restored
        .act(Action::Erase {
            confirmation: "DELETE".into(),
        })
        .unwrap();
    assert!(!private.join("crew.sqlite3").exists());
    let mut other = open(root, true);
    assert_eq!(other.data.selected_accounts[&Provider::Codex], digest("B"));
    other.lock().unwrap();
}
#[test]
fn batch_to_encrypted_state_and_both_tray_buffers() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let mut app = open(root, false);
    let id = project(&mut app, root);
    let map = app.map();
    let measured = std::env::var_os("CREW_BENCH").is_some();
    let groups = if measured { 50 } else { 3 };
    let mut durations = vec![];
    for part in 0..groups {
        let slice = (0..20)
            .map(|i| event(&id, &map, i + part * 20))
            .collect::<Vec<_>>();
        let start = Instant::now();
        if measured {
            std::thread::sleep(std::time::Duration::from_millis(38))
        }
        assert!(app.accept_batch(&slice, false));
        let report = app.report(clock().0);
        let encoded = serde_json::to_vec(&report).unwrap();
        assert!(!encoded.windows(10).any(|b| b == b"raw-marker"));
        for win in [false, true] {
            let tray = Line::from(&report.view, win, false);
            let pixels = tray.render(win, part as usize);
            assert!(!pixels.rgba().is_empty());
        }
        let elapsed = start.elapsed().as_micros();
        durations.extend([elapsed; 20]);
    }
    let n = durations.len();
    durations.sort_unstable();
    let p95 = durations[(n * 95).div_ceil(100) - 1];
    drop(app);
    let mut app = open(root, false);
    assert_eq!(app.data.desk.ledger.0.len(), n);
    let view = app.report(clock().0).view;
    assert_eq!(view.sessions.len(), 6);
    assert_eq!(
        view.sessions
            .iter()
            .map(|s| s.session.meter.total().unwrap())
            .sum::<u64>(),
        n as u64 * 84
    );
    app.lock().unwrap();
    println!(
        "STATE n={n} batch=20 wait_ms={} unit=us median={} p95={} max={} persisted={n} sessions=6",
        if measured { 38 } else { 0 },
        durations[n / 2],
        p95,
        durations[n - 1]
    );
    if measured {
        assert!(p95 < 1_000_000);
    }
}

fn fixture_git(root: &Path, args: &[&str]) -> String {
    let output = std::process::Command::new("git")
        .current_dir(root)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env(
            "GIT_CONFIG_GLOBAL",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
        )
        .args([
            "-c",
            "core.hooksPath=",
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.invalid",
            "-c",
            "commit.gpgSign=false",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success());
    String::from_utf8(output.stdout).unwrap().trim().to_string()
}
fn preview_change(root: &Path) -> String {
    assert!(!root.join(".git").exists());
    let git = |args: &[&str]| fixture_git(root, args);
    git(&["init", "-q"]);
    std::fs::write(root.join("a"), "private-data-do-not-store").unwrap();
    git(&["add", "a"]);
    git(&[
        "commit",
        "-qm",
        "Improve image preview with PRIVATE_FILE_CANARY",
    ]);
    git(&["rev-parse", "HEAD"])
}
#[tokio::test]
async fn local_change_report_replay_withdraw_and_confirm() {
    use vibemon_desktop::sources::checked;
    let sandbox = tempfile::tempdir().unwrap();
    let mut app = open(sandbox.path(), false);
    let id = project(&mut app, sandbox.path());
    let root = app.revision_scope(&id).unwrap();
    let sha = preview_change(&root);
    let file = root.join("benchmark.json");
    let input = serde_json::to_vec(
        &serde_json::json!({"schema":1,"commit":sha,"result":Proof::Timing{before:1400,after:276}}),
    )
    .unwrap();
    std::fs::write(&file, &input).unwrap();
    let map = app.map();
    let p = event(&id, &map, 1);
    let session = p.signal.session_key();
    assert!(app.accept(p, false));
    let read = || checked(&id, root.clone(), Some(file.clone()));
    app.update_evidence(read().await.unwrap(), Some(&session))
        .unwrap();
    let before = app.report(clock().0);
    assert_eq!(before.view.drafts.len(), 1);
    assert!(!serde_json::to_string(&before)
        .unwrap()
        .contains("PRIVATE_FILE_CANARY"));
    let draft = before.view.drafts[0].draft.clone();
    assert!(draft.copy.x.contains("276 ms"));
    app.act(Action::Edit {
        id: draft.id.clone(),
        revision: draft.revision,
        channel: Channel::X,
        body: "I want to retest the preview on a laptop.".into(),
        caret: 9,
    })
    .unwrap();
    app.act(Action::Card {
        id: draft.id.clone(),
        revision: draft.revision + 1,
        attach: true,
    })
    .unwrap();
    let rev = draft.revision + 2;
    app.act(Action::PlanReview {
        id: draft.id.clone(),
        revision: rev,
        channel: Channel::X,
        due: Some(clock().0 + 3_600_000),
    })
    .unwrap();
    assert_eq!(app.data.desk.reviews.len(), 1);
    app.lock().unwrap();
    let mut app = open(sandbox.path(), false);
    app.tool_status(account("A"), true).unwrap();
    assert_eq!(app.data.desk.drafts[&draft.id].revision, rev);
    assert_eq!(app.data.desk.caret(&draft.id, Channel::X), 9);
    std::fs::remove_file(&file).unwrap();
    app.update_evidence(checked(&id, root.clone(), None).await.unwrap(), None)
        .unwrap();
    assert!(app.report(clock().0).view.drafts.is_empty());
    assert!(app.data.desk.reviews.is_empty());
    assert!(app.data.desk.drafts[&draft.id].copy.threads.is_empty());
    assert!(app.data.desk.drafts[&draft.id].attachment.is_none());
    std::fs::write(&file, &input).unwrap();
    app.update_evidence(read().await.unwrap(), Some(&session))
        .unwrap();
    let after = app.report(clock().0).view;
    assert_eq!(after.drafts.len(), 1);
    let restored = &after.drafts[0].draft;
    assert!(restored.revision > rev);
    assert_eq!(restored.copy.x, "I want to retest the preview on a laptop.");
    assert!(restored.copy.threads.contains("276 ms"));
    assert!(restored.attachment.is_none() && after.reviews.is_empty());
    std::fs::rename(root.join(".git"), root.join("dormant")).unwrap();
    assert!(read().await.is_err());
    app.withdraw_missing(&id, &root).unwrap();
    assert!(app.report(clock().0).view.drafts.is_empty());
    println!("PROOF sessions=1 drafts=1 restart=ok cursor=9 missing_withdrawn=2 manual_reconfirm=1 edits_retained=1 approvals_restored=0 raw_markers=0");
}
#[test]
fn a_new_collector_and_unverified_tool_cannot_get_live_data() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = open(tmp.path(), false);
    let id = project(&mut app, tmp.path());
    let dir = app.revision_scope(&id).unwrap();
    let map = app.map();
    assert_eq!(map.grants.len(), 1);
    let mut p = app.data.desk.projects[&id].clone();
    p.consent.tools.insert(Provider::Claude);
    assert!(app
        .act(Action::Project {
            id: id.clone(),
            alias: p.alias,
            consent: p.consent,
            brand: p.brand,
            paused: false
        })
        .is_err());
    let path = dir.join(".codex");
    std::fs::create_dir_all(&path).unwrap();
    std::fs::write(path.join("config.toml"), "[hooks]\n# vibemon/notify.py\n").unwrap();
    assert!(app.map().grants.is_empty());
    assert!(app.accept(event(&id, &map, 1), false));
    assert_eq!(app.diagnostics.rejected, 1);
    assert!(app.data.desk.ledger.0.is_empty());
}

use crew_providers::history::{Bound, Capture, Cursor, Selection};
use vibemon_desktop::sources::CompletedRead;

fn project_access(app: &mut Runtime, id: &str, history: bool) {
    let mut p = app.data.desk.projects[id].clone();
    p.consent.history = history;
    app.act(Action::Project {
        id: p.id,
        alias: p.alias,
        consent: p.consent,
        brand: p.brand,
        paused: false,
    })
    .unwrap();
}
fn choose(app: &mut Runtime, id: &str, tool: Provider, raw: &str, on: bool) -> Bound {
    let token = key(&["pick", raw]);
    let row = Selection {
        id: raw.into(),
        session: token.clone(),
        last: clock().0,
        archived: false,
    };
    app.picks = Some((id.into(), tool, vec![row]));
    app.selection(id, tool, &if on { vec![token] } else { vec![] })
        .unwrap();
    app.prepare(id, tool).unwrap()
}
fn packet_from_reader(scope: Bound, raw: &str, capture: Capture) -> CompletedRead {
    let mut after = scope.clone();
    after.seen.insert(
        raw.into(),
        Cursor {
            last: capture.signal.at,
            present: true,
            offset: capture.fresh,
            ..Default::default()
        },
    );
    CompletedRead {
        scope,
        after,
        records: vec![capture],
    }
}
fn fixture_read(scope: Bound, raw: &str) -> CompletedRead {
    let session = key(&[&scope.project, scope.tool.name(), raw]);
    let source_id = key(&[&session, "test"]);
    let signal = Signal {
        id: key(&["history", &source_id]),
        project: scope.project.clone(),
        source: scope.tool,
        session,
        turn: source_id.clone(),
        at: clock().0,
        kind: EventKind::Imported,
        usage: None,
        request: None,
        correlation: None,
    };
    packet_from_reader(
        scope,
        raw,
        Capture {
            signal,
            topic: Topic::Preview,
            source_id,
            fresh: 1,
            boundary: false,
        },
    )
}

#[test]
fn deselect_stop_and_forget_withdraw_only_imported_context() {
    let tool = Provider::Codex;
    let raw = "a5de0f49-039c-407a-a5cc-620b379e2111";
    for revoke in ["deselect", "disable", "forget"] {
        let root = tempfile::tempdir().unwrap();
        let mut app = open(root.path(), false);
        let id = project(&mut app, root.path());
        project_access(&mut app, &id, true);
        let scope = choose(&mut app, &id, tool, raw, true);
        let read = fixture_read(scope, raw);
        let session = read.records[0].signal.session_key();
        app.finish_history(read).unwrap();
        let mut hook = event(&id, &app.map(), 0);
        hook.signal.session = key(&[&id, tool.name(), raw]);
        assert!(app.accept(hook, false));
        app.act(Action::Pin {
            session: session.clone(),
        })
        .unwrap();
        let mut handoff = app.data.desk.handoff(&session, clock().0).unwrap();
        assert!(handoff.source.is_some());
        let stale_note = handoff.clone();
        handoff.next = "My separate handoff".into();
        app.act(Action::Handoff { note: handoff }).unwrap();
        assert_eq!(app.data.desk.ledger.0.len(), 2);
        assert_eq!(app.data.desk.evidence.len(), 1);
        let stale = fixture_read(app.prepare(&id, tool).unwrap(), raw);
        match revoke {
            "deselect" => {
                let b = choose(&mut app, &id, tool, raw, false);
                assert!(b.selected.is_empty() && b.seen.is_empty());
            }
            "disable" => project_access(&mut app, &id, false),
            _ => app.act(Action::ForgetTool { tool }).unwrap(),
        }
        assert!(app.finish_history(stale).is_err());
        let refreshed = app.data.desk.handoff(&session, clock().0).unwrap();
        assert!(
            refreshed.source.is_none(),
            "a withdrawn source is still attached for {revoke}"
        );
        assert_eq!(refreshed.result, "No outcome confirmed.");
        assert_eq!(refreshed.goal, "Continue work on the current task.");
        assert_eq!(refreshed.next, "My separate handoff");
        assert!(app.act(Action::Handoff { note: stale_note }).is_err());
        app.lock().unwrap();
        let app = open(root.path(), false);
        assert!(
            app.data.desk.evidence.is_empty(),
            "stale proof after {revoke}"
        );
        assert_eq!(
            app.data.desk.ledger.0.len(),
            1,
            "independent hook lost after {revoke}"
        );
        assert_eq!(app.data.desk.pins, std::slice::from_ref(&session));
        assert_eq!(
            app.data.desk.handoff(&session, clock().0).unwrap().next,
            "My separate handoff"
        );
    }
}
#[test]
fn import_rejects_foreign_results_and_cursors_atomically() {
    let root = tempfile::tempdir().unwrap();
    let mut app = open(root.path(), false);
    let id = project(&mut app, root.path());
    let raw = "a5de0f49-039c-407a-a5cc-620b379e2111";
    let foreign = "1b09fe25-da98-438e-a7a1-9f599429a104";
    let tool = Provider::Codex;
    project_access(&mut app, &id, true);
    let scope = choose(&mut app, &id, tool, raw, true);
    for corruption in [
        "tool",
        "account",
        "root",
        "project",
        "cursor",
        "selection",
        "event",
        "id",
        "source",
        "signal",
        "other",
    ] {
        let mut read = fixture_read(scope.clone(), raw);
        let sig = &mut read.records[0].signal;
        match corruption {
            "tool" => read.after.tool = Provider::Claude,
            "account" => read.after.account = digest("other"),
            "root" => read.after.path.push("other"),
            "project" => read.after.project = digest("other"),
            "cursor" => {
                read.after.seen.insert(foreign.into(), Cursor::default());
            }
            "selection" => {
                read.after.selected.insert(foreign.into());
            }
            "event" => sig.kind = EventKind::Prompt,
            "id" => sig.id = digest("other"),
            "source" => read.records[0].source_id = digest("other"),
            "signal" => sig.project = digest("other"),
            _ => read
                .records
                .extend(fixture_read(scope.clone(), foreign).records),
        }
        assert!(app.finish_history(read).is_err(), "accepted {corruption}");
        assert!(app.data.desk.ledger.0.is_empty());
        assert!(app.data.desk.evidence.is_empty());
        assert!(app.prepare(&id, tool).unwrap().seen.is_empty());
    }
    app.finish_history(fixture_read(scope, raw)).unwrap();
    assert_eq!(app.diagnostics.history_records, 1);
}

/// Run only in the sandboxed home supplied by test-real-readers.mjs. Use
/// the real, minimized outputs of both readers with a fixture login. There
/// is deliberately no way for the shipped executable to accept these files.
#[cfg(target_os = "macos")]
#[tokio::test]
#[ignore = "Requires the offline reader fixtures from scripts/test-real-readers.mjs"]
async fn imports_to_drafts() {
    use vibemon_desktop::sources::checked;
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Sample {
        pick: Selection,
        cursor: Cursor,
        signal: Signal,
        topic: Topic,
        source: String,
        fresh: usize,
        boundary: bool,
    }
    let home = crew_providers::cli::home().unwrap();
    assert!(home.parent() == Some(Path::new("/private/tmp")));
    assert!(home
        .file_name()
        .unwrap()
        .to_str()
        .unwrap()
        .starts_with("crew-reader-"));
    let text = |name: &str| std::fs::read_to_string(home.join(name)).unwrap();
    assert_eq!(text(".synthetic-crew-test"), "offline");
    let raw = text("allowed-id");
    let source = text("reader-signals.json");
    let denied = text("denied-id");
    let forbidden = [
        "SECRET_",
        "EXCLUDED",
        "PRIVATE_FILE_CANARY",
        "private-data-do-not-store",
        "Improve the image preview",
        "Look for the embedded preview first.",
        &denied,
    ];
    for marker in forbidden {
        assert!(!source.contains(marker));
    }
    let samples: [Sample; 2] = serde_json::from_str(&source).unwrap();
    let root = home.join("project with spaces");
    let sha = preview_change(&root);
    assert_eq!(sha.len(), 40);
    let id = key(&["id"]);
    let tools = [Provider::Codex, Provider::Claude];
    let selected = |sample: &Sample, scope: Bound| {
        let mut after = scope.clone();
        after
            .seen
            .insert(sample.pick.id.clone(), sample.cursor.clone());
        CompletedRead {
            scope,
            after,
            records: vec![Capture {
                signal: sample.signal.clone(),
                topic: sample.topic,
                source_id: sample.source.clone(),
                fresh: sample.fresh,
                boundary: sample.boundary,
            }],
        }
    };
    let read = || checked(&id, root.clone(), None);
    for case in [
        "codex",
        "claude",
        "ambiguous",
        "revoked",
        "revokedAfter",
        "offline",
        "private",
        "gitOff",
        "stale",
        "mismatch",
        "missing",
    ] {
        let tmp = tempfile::tempdir_in(&home).unwrap();
        let mut app = open(tmp.path(), false);
        let mut next = app.data.clone();
        next.project(Project {
            id: id.clone(),
            alias: "Camera".into(),
            consent: Consent {
                tools: tools.into(),
                history: true,
                git: case != "gitOff",
                ..Default::default()
            },
            brand: Brand {
                name: "Lumen".into(),
                public: case != "private",
                ..Default::default()
            },
            paused: false,
            since: clock().0,
        })
        .unwrap();
        next.directories.insert(id.clone(), root.clone());
        app.commit(next, clock().0, clock().1, true).unwrap();
        let include = if case == "ambiguous" {
            vec![0, 1]
        } else if case == "claude" {
            vec![1]
        } else {
            vec![0]
        };
        for i in include {
            let s = &samples[i];
            let tool = tools[i];
            assert_eq!(s.signal.source, tool);
            assert_eq!(s.pick.id, raw);
            let mut fixture = account("synthetic");
            fixture.tool = tool;
            fixture.account = Some(key(&["synthetic"]));
            app.tool_status(fixture, true).unwrap();
            let select = |app: &mut Runtime, keys: &[String]| {
                app.picks = Some((id.clone(), tool, vec![s.pick.clone()]));
                app.selection(&id, tool, keys).unwrap();
            };
            select(&mut app, std::slice::from_ref(&s.pick.session));
            let scope = app.prepare(&id, tool).unwrap();
            let mut capture = selected(s, scope.clone());
            if case == "stale" {
                capture.records[0].signal.at -= 3_700_000;
            } else if case == "mismatch" {
                capture.records[0].topic = Topic::General;
            }
            app.finish_history(capture).unwrap();
            assert!(
                app.finish_history(selected(s, scope)).is_err(),
                "racing read accepted"
            );
            assert!(
                app.data.desk.drafts.is_empty(),
                "a conversation alone created a draft"
            );
            if case == "revoked" {
                select(&mut app, &[]);
                assert!(app.data.desk.evidence.is_empty());
                assert!(app.data.desk.ledger.0.is_empty());
            } else if case == "missing" {
                let scope = app.prepare(&id, tool).unwrap();
                let mut after = scope.clone();
                after.seen.get_mut(&raw).unwrap().present = false;
                app.finish_history(CompletedRead {
                    scope,
                    after,
                    records: vec![],
                })
                .unwrap();
                assert_eq!(app.data.desk.ledger.0.len(), 1);
            } else if case == "offline" {
                app.lock().unwrap();
                app = open(tmp.path(), false);
                assert!(app.checked.is_empty());
            }
        }
        let check = app.revalidate(read().await.unwrap());
        assert_eq!(check.is_err(), case == "gitOff", "review gate in {case}");
        assert!(
            app.data.desk.drafts.is_empty(),
            "validation created a new draft in {case}"
        );
        let evidence = read().await.unwrap();
        if case == "gitOff" {
            assert!(app.revision_scope(&id).is_err());
            assert!(app.update_evidence(evidence, None).is_err());
        } else {
            app.update_evidence(evidence, None).unwrap();
        }
        if matches!(
            case,
            "revoked" | "offline" | "private" | "gitOff" | "stale" | "mismatch" | "missing"
        ) {
            assert!(
                app.data.desk.drafts.is_empty(),
                "unexpected draft in {case}"
            );
            continue;
        }
        if case == "ambiguous" {
            assert_eq!(app.data.desk.ledger.sessions(clock().0).len(), 2);
            assert!(app.data.desk.drafts.is_empty());
            let chosen = samples[1].signal.session_key();
            app.update_evidence(read().await.unwrap(), Some(&chosen))
                .unwrap();
            let git = app
                .data
                .desk
                .evidence
                .values()
                .find(|e| e.commit.as_deref() == Some(sha.as_str()))
                .unwrap();
            assert_eq!(git.sessions, [chosen].into());
        }
        for _ in 0..2 {
            app.update_evidence(read().await.unwrap(), None).unwrap();
        }
        assert_eq!(app.data.desk.drafts.len(), 1, "{case}");
        assert!(app.data.desk.posts.is_empty());
        let view = app.report(clock().0);
        let json = serde_json::to_string(&view).unwrap();
        for marker in forbidden {
            assert!(!json.contains(marker));
        }
        assert!(!json.contains(&raw));
        assert_eq!(view.view.drafts.len(), 1);
        let draft = &view.view.drafts[0].draft;
        assert!(
            draft.copy.x.contains("file previews") && draft.copy.threads.contains("file previews")
        );
        if case == "codex" {
            println!(
                "PIPELINE_COPY {}",
                serde_json::json!({"x":draft.copy.x,"threads":draft.copy.threads})
            );
        }
        if case == "revokedAfter" {
            app.act(Action::PlanReview {
                id: draft.id.clone(),
                revision: draft.revision,
                channel: Channel::X,
                due: Some(clock().0 + 3_600_000),
            })
            .unwrap();
            assert_eq!(app.data.desk.reviews.len(), 1);
            let s = &samples[0];
            let t = s.signal.source;
            app.picks = Some((id.clone(), t, vec![s.pick.clone()]));
            app.selection(&id, t, &[]).unwrap();
            assert!(app.data.desk.reviews.is_empty() && app.data.watches.is_empty());
            assert!(app.report(clock().0).view.drafts.is_empty());
            assert!(app.data.desk.drafts[&draft.id].copy.x.is_empty());
            app.picks = Some((id.clone(), t, vec![s.pick.clone()]));
            app.selection(&id, t, std::slice::from_ref(&s.pick.session))
                .unwrap();
            app.finish_history(selected(s, app.prepare(&id, t).unwrap()))
                .unwrap();
            app.update_evidence(read().await.unwrap(), None).unwrap();
            assert!(
                app.report(clock().0).view.drafts.is_empty(),
                "silent reapproval"
            );
            app.update_evidence(read().await.unwrap(), Some(&s.signal.session_key()))
                .unwrap();
            assert_eq!(app.report(clock().0).view.drafts.len(), 1);
            assert!(app.data.desk.reviews.is_empty() && app.data.desk.posts.is_empty());
        }
    }
    println!("PIPELINE codex_drafts=1 claude_drafts=1 conversation_only=0 ambiguous=0 explicit=1 duplicates=0 revoked=0 offline=0 private=0 git_off=0 stale=0 mismatch=0 missing=0 recheck_only=0 restored_approvals=0 raw_markers=0 posted=0");
}

#[tokio::test]
async fn weekly_recap_holds_disjoint_revisions_but_never_resumes_approvals() {
    use vibemon_desktop::sources::checked;
    let sandbox = tempfile::tempdir().unwrap();
    let mut app = open(sandbox.path(), false);
    let id = project(&mut app, sandbox.path());
    let root = app.revision_scope(&id).unwrap();
    let first = preview_change(&root);
    let git = |args: &[&str]| fixture_git(&root, args);
    let packet = event(&id, &app.map(), 0);
    let session = packet.signal.session_key();
    assert!(app.accept(packet, false));
    let read = || checked(&id, root.clone(), None);
    app.update_evidence(read().await.unwrap(), Some(&session))
        .unwrap();
    let input = app.report(clock().0).view.drafts[0].draft.clone();
    app.act(Action::PlanReview {
        id: input.id.clone(),
        revision: input.revision,
        channel: Channel::X,
        due: Some(clock().0 + 3_600_000),
    })
    .unwrap();
    let other = "second-private-canary.txt";
    std::fs::write(root.join(other), "unrelated private text").unwrap();
    git(&["add", other]);
    git(&["commit", "-qm", "Improve search PRIVATE_TITLE_CANARY"]);
    let advanced = read()
        .await
        .unwrap()
        .with_recap(&app.recap_revisions(&id))
        .await
        .unwrap();
    app.update_evidence(advanced, Some(&session)).unwrap();
    assert!(app.data.desk.reviews.is_empty());
    assert!(app.data.visible(&input.id, input.revision).is_err());
    let snapshot = app.report(clock().0).view;
    assert_eq!(snapshot.drafts.len(), 1);
    assert_eq!(
        snapshot.roundups.len(),
        1,
        "the previous independent commit should be in the recap"
    );
    let recap = &snapshot.roundups[0];
    assert_eq!(recap.evidence.len(), 2);
    assert!(recap.copy.contains("file previews") && recap.copy.contains("search"));
    assert!(![
        &first[..],
        other,
        "PRIVATE_TITLE_CANARY",
        "unrelated private text"
    ]
    .iter()
    .any(|s| recap.copy.contains(s)));
    assert_eq!(app.recap_scope(&recap.evidence).unwrap().0, id);
    assert!(app
        .recap_scope(&[digest("unrelated"), recap.evidence[0].clone()])
        .is_err());
    app.lock().unwrap();
    let mut app = open(sandbox.path(), false);
    app.tool_status(account("A"), true).unwrap();
    let check = read()
        .await
        .unwrap()
        .with_recap(&app.recap_revisions(&id))
        .await
        .unwrap();
    app.revalidate(check).unwrap();
    assert_eq!(app.report(clock().0).view.roundups[0], *recap);
    app.act(Action::Pause { paused: true }).unwrap();
    assert!(app.recap_scope(&recap.evidence).is_err());
    assert!(app.report(clock().0).view.roundups.is_empty());
    app.act(Action::Pause { paused: false }).unwrap();
    git(&["revert", "--no-edit", &first]);
    let revert = read()
        .await
        .unwrap()
        .with_recap(&app.recap_revisions(&id))
        .await
        .unwrap();
    app.revalidate(revert).unwrap();
    assert!(app.recap_scope(&recap.evidence).is_err());
    assert!(app.report(clock().0).view.roundups.is_empty());
    assert!(app.data.desk.posts.is_empty() && app.data.desk.reviews.is_empty());
    assert!(!app.data.recap_watches.contains_key(&input.evidence));
    println!("WEEKLY linked=2 active_drafts=1 recap=1 restored=1 after_revert=0 paused=0 old_approvals=0 raw_markers=0");
}

#[cfg(target_os = "macos")]
#[path = "local/installed.rs"]
mod installed;

#[test]
fn interrupted_batch_requires_both_accounts_and_clears_on_lock_or_switch() {
    for branch in ["resume", "lock", "change"] {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let mut app = open(root, false);
        let id = project(&mut app, root);
        let claude = |name: &str| Probe {
            tool: Provider::Claude,
            version: Some("2.1.351".into()),
            ..account(name)
        };
        app.tool_status(claude("B"), true).unwrap();
        let mut next = app.data.clone();
        next.desk
            .projects
            .get_mut(&id)
            .unwrap()
            .consent
            .tools
            .insert(Provider::Claude);
        next.listening.insert(Provider::Claude);
        let (n, o) = clock();
        app.commit(next, n, o, true).unwrap();
        let path = app.directory.clone().unwrap();
        let map = Map::read(&path).unwrap();
        assert_eq!(map.grants.len(), 2);
        crew_platform::queue::push(&path, &event(&id, &map, 3)).unwrap();
        drop(app);
        let mut app = open(root, false);
        app.tool_status(claude("B"), true).unwrap();
        assert_eq!(app.drain(), 0);
        assert_eq!(app.drain(), 0);
        assert_eq!(app.diagnostics.rejected, 0);
        assert!(app.data.desk.ledger.0.is_empty());
        match branch {
            "resume" => {
                app.tool_status(account("A"), true).unwrap();
                assert_eq!(app.drain(), 1);
                assert_eq!(app.diagnostics.recovered, 1);
            }
            "lock" => app.lock().unwrap(),
            _ => assert!(app.tool_status(account("C"), true).is_err()),
        }
        assert_eq!(crew_platform::queue::drain(&path, |_| true).unwrap(), 0);
        if branch != "resume" {
            assert!(Map::read(&path).unwrap().grants.is_empty());
            assert!(app.data.desk.ledger.0.is_empty());
        }
    }
}

#[test]
fn encrypted_legacy_notes_migrate_once_and_wrong_scope_is_never_overwritten() {
    use serde_json::{json, Value};
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let mut app = open(root, false);
    let id = project(&mut app, root);
    let packet = event(&id, &app.map(), 1);
    assert!(app.accept(packet, false));
    let row = app.report(clock().0).view.sessions[0].clone();
    let sid = &row.session.id;
    let mut note = json!(row.handoff);
    note.as_object_mut().unwrap().remove("revision");
    note["source"] = json!(digest("removed-measurement"));
    note["goal"] = json!("Continue work on file previews.");
    note["result"] = json!("Local benchmark · 1200 ms → 380 ms");
    note["next"] = json!("Recheck the work after lunch");
    note["edited"] = json!(true);
    app.lock().unwrap();
    let vault = || Vault::fixture(&store(root, false), [28; 32]).unwrap();
    let mut old: Value = vault().load().unwrap();
    old["desk"]["handoffs"][sid] = note;
    vault().save(&old).unwrap();
    for _ in 0..2 {
        let mut restored = open(root, false);
        let fresh = restored.data.desk.handoff(sid, clock().0).unwrap();
        assert_eq!(fresh.result, "No outcome confirmed.");
        assert_eq!(fresh.goal, "Continue work on the current task.");
        assert!(fresh.source.is_none());
        assert_eq!(fresh.next, "Recheck the work after lunch");
        restored.lock().unwrap();
        let raw: Value = vault().load().unwrap();
        assert_eq!(
            raw["desk"]["handoffs"][sid],
            json!({"next":"Recheck the work after lunch"})
        );
    }
    let bytes = std::fs::read(store(root, false).join("crew.sqlite3")).unwrap();
    let text = String::from_utf8_lossy(&bytes);
    assert!(!text.contains("Recheck the work after lunch") && !text.contains("Local benchmark"));
    old["desk"]["handoffs"][sid]["session"] = json!(digest("wrong session"));
    vault().save(&old).unwrap();
    let mut refused = Runtime::default();
    assert!(refused
        .restore(vault(), root.join("transport"), false)
        .is_err());
    assert!(refused.data.desk.handoffs.is_empty());
    assert_eq!(vault().load::<Value>().unwrap(), old);
    println!("HANDOFF_VAULT reopen=2 manual_fields=1 retired_claims=0 wrong_scope_denied=1 original_preserved=1 plaintext_markers=0")
}

#[tokio::test]
async fn draft_survives_forced_exit_and_migrates_last_channel() {
    use serde_json::{json, Value};
    use std::{fs, process::Command, thread, time::Duration};
    use vibemon_desktop::sources::checked;
    const CHILD: &str = "CREW_TEST_EXIT_FIXTURE";
    const X: &str = "First 💻 preview checked.";
    const THREADS: &str = "Checked this preview on another laptop.";
    if let Some(dir) = std::env::var_os(CHILD) {
        let sandbox = PathBuf::from(dir);
        let root = sandbox.as_path();
        assert_eq!(
            fs::read(root.join("synthetic-only")).unwrap(),
            b"exit fixture"
        );
        assert!(!store(root, false).exists());
        let mut app = open(root, false);
        let id = project(&mut app, root);
        let tree = app.revision_scope(&id).unwrap();
        let sha = preview_change(&tree);
        let file = tree.join("benchmark.json");
        fs::write(
            &file,
            serde_json::to_vec(&json!({"schema":1, "commit":sha,
            "result":Proof::Timing{before:1400,after:276}}))
            .unwrap(),
        )
        .unwrap();
        let packet = event(&id, &app.map(), 1);
        let other = event(&id, &app.map(), 2);
        let source = packet.signal.session_key();
        let selected = other.signal.session_key();
        assert!(app.accept(packet, false));
        assert!(app.accept(other, false));
        app.update_evidence(checked(&id, tree, Some(file)).await.unwrap(), Some(&source))
            .unwrap();
        let draft = app.report(clock().0).view.drafts[0].draft.clone();
        let id = draft.id;
        let edit = |n, channel, body: &str, caret| Action::Edit {
            id: id.clone(),
            revision: draft.revision + n,
            channel,
            body: body.into(),
            caret,
        };
        app.act(Action::Channel {
            channel: Channel::X,
        })
        .unwrap();
        app.act(edit(0, Channel::X, X, 8)).unwrap();
        app.act(Action::Channel {
            channel: Channel::Threads,
        })
        .unwrap();
        app.act(edit(1, Channel::Threads, THREADS, 3)).unwrap();
        app.act(Action::Card {
            id: id.clone(),
            revision: draft.revision + 2,
            attach: true,
        })
        .unwrap();
        let revision = draft.revision + 3;
        app.act(Action::PlanReview {
            id: id.clone(),
            revision,
            channel: Channel::Threads,
            due: Some(clock().0 + 3_600_000),
        })
        .unwrap();
        app.act(edit(3, Channel::Threads, THREADS, 17)).unwrap();
        app.act(Action::Select {
            session: selected.clone(),
        })
        .unwrap();
        assert!(app.act(edit(2, Channel::X, "Stale draft", 1)).is_err());
        assert!(app
            .act(edit(3, Channel::X, "See https://sample.invalid/fixture", 1))
            .is_err());
        assert_eq!(app.data.desk.reviews[&id].revision, revision);
        // The parent watches the filename. Publish it only after the entire
        // fixture receipt is written, so SIGKILL cannot cut the JSON in half.
        let pending = root.join("receipt.partial");
        fs::write(
            &pending,
            serde_json::to_vec(&(selected, id, revision)).unwrap(),
        )
        .unwrap();
        fs::rename(pending, root.join("committed")).unwrap();
        // The parent kills this process here, before checkpoint, lock or Drop.
        thread::sleep(Duration::from_secs(20));
        panic!("Parent did not stop the fixture");
    }
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    fs::write(root.join("synthetic-only"), "exit fixture").unwrap();
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "draft_survives_forced_exit_and_migrates_last_channel",
            "--quiet",
        ])
        .env(CHILD, root)
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let until = Instant::now() + Duration::from_secs(16);
    while !root.join("committed").exists() && Instant::now() < until {
        assert!(
            child.try_wait().unwrap().is_none(),
            "Fixture stopped before save"
        );
        thread::sleep(Duration::from_millis(20));
    }
    child.kill().unwrap();
    let stopped = child.wait().unwrap();
    assert!(!stopped.success());
    #[cfg(unix)]
    assert_eq!(
        std::os::unix::process::ExitStatusExt::signal(&stopped),
        Some(9)
    );
    let (session, id, revision): (String, String, u64) =
        serde_json::from_slice(&fs::read(root.join("committed")).unwrap()).unwrap();
    for entry in fs::read_dir(store(root, false))
        .unwrap()
        .flatten()
        .filter(|e| e.path().is_file())
    {
        let bytes = fs::read(entry.path()).unwrap();
        for marker in [X, THREADS, "Stale draft", "https://sample.invalid/fixture"] {
            assert!(!bytes
                .windows(marker.len())
                .any(|piece| piece == marker.as_bytes()));
        }
    }
    let mut restored = open(root, false);
    restored.tool_status(account("A"), true).unwrap();
    let before = restored.report(clock().0).view;
    assert_eq!(before.selected, Some(session));
    assert_eq!(before.selected_draft, Some(id.clone()));
    assert_eq!(before.channel, Channel::Threads);
    assert_eq!(before.cursors[&id], 17);
    assert_eq!(before.drafts[0].draft.copy.x, X);
    assert_eq!(before.drafts[0].draft.copy.threads, THREADS);
    assert_eq!(before.drafts[0].draft.revision, revision);
    assert_eq!(before.reviews.len(), 1);
    assert_eq!(before.reviews[0].channel, Channel::Threads);
    assert_eq!(before.reviews[0].revision, revision);
    assert!(before.posts.is_empty());
    assert!(restored
        .asset(&id, revision)
        .unwrap()
        .starts_with("data:image/png;base64,"));
    restored
        .act(Action::Channel {
            channel: Channel::X,
        })
        .unwrap();
    let x = restored.report(clock().0).view;
    assert_eq!(x.cursors[&id], 8);
    assert_eq!(x.reviews[0].channel, Channel::Threads);
    restored.lock().unwrap();

    // Model an older encrypted vault with no channel information.
    let vault = || Vault::fixture(&store(root, false), [28; 32]).unwrap();
    let mut old: Value = vault().load().unwrap();
    old["desk"]
        .as_object_mut()
        .unwrap()
        .remove("channelCursors");
    old["desk"]["cursors"] = json!({&id: 6, "orphan": 9});
    vault().save(&old).unwrap();
    for _ in 0..2 {
        let mut old_app = open(root, false);
        let d = &old_app.data.desk;
        assert_eq!(d.caret(&id, Channel::X), 6);
        assert_eq!(d.caret(&id, Channel::Threads), 0);
        assert_eq!(d.channel_cursors.len(), 1);
        assert!(d.legacy_cursors.is_empty());
        old_app.lock().unwrap();
        let persisted: Value = vault().load().unwrap();
        assert!(persisted["desk"].get("cursors").is_none());
    }
    println!("DRAFT_RESTORE forced_exit=1 channels=2 x_caret=8 threads_caret=17 image=1 review=1 protected=2 old_reopens=2 plaintext_markers=0 posts=0");
}

// The external test harness provisions and releases a small disposable image.
// This test never allocates filler files and never touches the real home.
#[cfg(target_os = "macos")]
#[test]
#[ignore = "requires a disposable mounted volume and a pressure controller"]
fn full_volume_preserves_saved_work_and_existing_relay_packets() {
    use std::io::{self, Write};
    use std::os::unix::fs::MetadataExt;
    let root = PathBuf::from(std::env::var_os("CREW_VOLUME_FIXTURE").unwrap());
    assert!(root.is_absolute());
    assert_eq!(root.file_name().unwrap(), "scenario");
    assert_ne!(
        root.metadata().unwrap().dev(),
        root.parent()
            .unwrap()
            .parent()
            .unwrap()
            .metadata()
            .unwrap()
            .dev()
    );
    assert_eq!(std::fs::read_dir(&root).unwrap().count(), 0);
    let home = root.join("synthetic-home");
    let base = home.join("Library/Application Support/com.vibemon.crew");
    let folder = home.join("work");
    std::fs::create_dir_all(&folder).unwrap();
    let map = Map::build(vec![crew_platform::Grant {
        folder: crew_platform::path_tag(&folder).unwrap(),
        project: digest("pressure"),
        tool: Provider::Codex,
        usage: false,
        since: 0,
    }]);
    map.write(&base).unwrap();
    let mut app = open(&root, false);
    let revoke = app.directory.clone().unwrap();
    map.write(&revoke).unwrap();
    let mut lock_app = open(&root.join("lock-vault"), true);
    let locked_base = root.join("lock-home/Library/Application Support/com.vibemon.crew");
    crew_platform::ensure_private(&locked_base).unwrap();
    // Old workspace, or emergency allocation already consumed by a relay.
    std::fs::copy(
        base.join("capture-v1.json"),
        locked_base.join("capture-v1.json"),
    )
    .unwrap();
    lock_app.directory = Some(locked_base.clone());
    let (now, offset) = clock();
    let mut seed = app.data.clone();
    seed.desk = demo::sample(now, offset);
    seed.desk.channel = Channel::X;
    app.commit(seed, now, offset, true).unwrap();
    let id = app.data.desk.selected_draft.clone().unwrap();
    let edit = |rev, text: &str| Action::Edit {
        id: id.clone(),
        revision: rev,
        channel: Channel::X,
        body: text.into(),
        caret: 7,
    };
    let original = "Saved before the interruption.";
    let after = "Reviewed again after the interruption.";
    app.act(edit(app.data.desk.drafts[&id].revision, original))
        .unwrap();
    let version = app.data.desk.drafts[&id].revision;
    app.vault.as_ref().unwrap().checkpoint().unwrap();
    let phase = |step: &str| {
        println!("VOLUME_WAIT {step}");
        io::stdout().flush().unwrap();
        let mut reply = String::new();
        io::stdin().read_line(&mut reply).unwrap();
        assert_eq!(reply.trim(), step);
    };
    phase("offline");
    let queued = || {
        let mut events = Vec::new();
        crew_platform::queue::drain(&base, |p| {
            events.push(p.signal.id);
            false
        })
        .unwrap();
        events
    };
    let before = queued();
    assert_eq!(before.len(), 1);
    phase("full");
    let full = std::fs::write(root.join("allocation-test"), [1; 4096]).unwrap_err();
    assert_eq!(full.raw_os_error(), Some(28));
    assert!(crew_platform::atomic(&root.join("probe"), &[1; 4096]).is_err());
    assert!(!root.join("probe").exists());
    assert_eq!(queued(), before);
    assert!(app
        .act(edit(version, after))
        .unwrap_err()
        .contains("Could not save"));
    assert_eq!(app.data.desk.drafts[&id].copy.x, original);
    assert_eq!(app.data.desk.drafts[&id].revision, version);
    phase("incoming");
    let buffered = queued();
    let received_full = buffered.len() == 2 && buffered.contains(&before[0]);
    phase("locked");
    let capture_off = |p: &Path| {
        Map::read(p).is_ok_and(|m| m.grants.is_empty())
            || !p.join("capture-v1.json").try_exists().unwrap()
    };
    let locked =
        lock_app.lock().is_ok() && lock_app.mode == Mode::Welcome && capture_off(&locked_base);
    let disabled = app.disable_capture().is_ok() && capture_off(&revoke);
    phase("free");
    println!(
        "VOLUME_PROBE buffered={} disabled={}",
        u8::from(received_full),
        u8::from(disabled)
    );
    assert!(received_full && disabled && locked);
    assert_eq!(
        crew_platform::queue::drain(&locked_base, |_| true).unwrap(),
        0
    );
    assert_eq!(queued().len(), 3);
    assert_eq!(Map::read(&base).unwrap().epoch, map.epoch);
    let stored: Private = app.vault.as_ref().unwrap().load().unwrap();
    assert_eq!(stored.desk.drafts[&id].copy.x, original);
    assert_eq!(stored.desk.drafts[&id].revision, version);
    let final_packets = queued();
    assert_eq!(final_packets.len(), 3);
    assert!(buffered.iter().all(|id| final_packets.contains(id)));
    assert!(final_packets.contains(&before[0]));
    assert_ne!(final_packets[0], final_packets[1]);
    assert_eq!(crew_platform::queue::drain(&base, |_| true).unwrap(), 3);
    app.act(edit(version, after)).unwrap();
    drop(app);
    let reopened = open(&root, false);
    assert_eq!(reopened.data.desk.drafts[&id].copy.x, after);
    assert_eq!(reopened.data.desk.drafts[&id].revision, version + 1);
    assert!(reopened.data.desk.posts.is_empty());
    println!("VOLUME_SAVED rejected=1 original=1 delivered_before=1 retained=1 buffered=1 disabled=1 lock_without_reserve=1 blocked_after_lock=1 replay_sent=0 retry=1 reopened=1 posts=0");
}

#[test]
fn a_locked_workspace_cannot_leak_drop_counts_into_another_profile() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let mut app = open(root, false);
    let id = project(&mut app, root);
    let dir = app.directory.clone().unwrap();
    let p = event(&id, &app.map(), 3);
    crew_platform::queue::push(&dir, &p).unwrap();
    let count = dir.join("pending/discard-count");
    crew_platform::atomic(&count, b"13").unwrap();
    assert_eq!(crew_platform::queue::discarded(&dir, &p.epoch), 0);
    crew_platform::atomic(&count, format!("{}:13", p.epoch).as_bytes()).unwrap();
    assert_eq!(
        crew_platform::queue::discarded(&dir, &digest("wrong profile")),
        0
    );
    app.failed_buffer(&p);
    assert_eq!(app.diagnostics.buffer_failures, 1);
    assert_eq!(app.drain(), 1);
    assert_eq!(app.diagnostics.dropped, 13);
    app.lock().unwrap();
    let mut next = open(root, true);
    next.tool_status(account("A"), true).unwrap();
    assert_eq!(next.drain(), 0);
    println!("DROP_PROBE personal=13 work={}", next.diagnostics.dropped);
    assert_eq!(next.diagnostics.dropped, 0);
    next.failed_buffer(&p);
    assert_eq!(next.diagnostics.buffer_failures, 0);
    assert!(!count.exists());
}

#[test]
fn rediscovery_preserves_verified_scope_and_new_path_revokes() {
    use vibemon_desktop::journal::{Outcome, Step};
    let root = tempfile::tempdir().unwrap();
    let mut app = open(root.path(), false);
    let id = project(&mut app, root.path());
    let t = Provider::Codex;
    let saved = app.map();
    assert_eq!(saved.grants.len(), 1);
    let next = event(&id, &saved, 12);
    crew_platform::queue::push(app.directory.as_ref().unwrap(), &next).unwrap();
    let mut detected = app.probes.get(&t).unwrap().clone();
    detected.account = None;
    detected.version = None;
    detected.state = "detected".into();
    detected.signed_in = false;
    detected.supported = false;
    app.tool_status(detected.clone(), false).unwrap();
    assert!(app.checked.contains(&t) && app.probes[&t].signed_in);
    assert_eq!(app.map().epoch, saved.epoch);
    app.tool_status(app.probes[&t].clone(), true).unwrap();
    assert_eq!(app.drain(), 1);
    assert_eq!(app.diagnostics.recovered, 1);
    detected.location = Some("different-executable".into());
    app.tool_status(detected, false).unwrap();
    assert!(app.map().grants.is_empty() && !app.checked.contains(&t) && !app.probes[&t].signed_in);
    let stamp = app.attempt(Step::Discover, Some(t));
    app.record_probe(stamp);
    assert_eq!(app.journal.entries[0].outcome, Outcome::Detected);
    println!("REDISCOVER same_path=1 verified=1 queued_restored=1 new_path_grants=0");
}

#[test]
fn execution_log_persists_encrypted_private_and_work_checks_only() {
    use vibemon_desktop::journal::{Journal, Outcome, Step};
    let root = tempfile::tempdir().unwrap();
    let open_private = || open(root.path(), false);
    let mut app = open_private();
    let t = Provider::Codex;
    let mut probe = account("TRACE_ACCOUNT_CANARY");
    probe.account = Some("TRACE_ACCOUNT_CANARY".into());
    probe.location = Some("TRACE_PATH_CANARY".into());
    probe.version = Some("0.177.4".into());
    let stamp = app.attempt(Step::CheckLogin, Some(t));
    app.tool_status(probe.clone(), true).unwrap();
    app.record_probe(stamp);
    assert!(!app.journal.pending);
    assert_eq!(app.journal.entries[0].version, Some([0, 177, 4]));
    assert_eq!(app.journal.entries[0].outcome, Outcome::Verified);
    probe.version = Some("TRACE_VERSION_CANARY".into());
    probe.state = "TRACE_ERROR_CANARY".into();
    app.probes.insert(t, probe);
    let late = app.attempt(Step::CheckLogin, Some(t));
    app.record_probe(late);
    assert_eq!(app.journal.entries[0].version, None);
    assert_eq!(app.journal.entries[0].outcome, Outcome::Failed);
    let raw = serde_json::to_string(&app.journal).unwrap();
    assert!(!raw.contains("CANARY"));
    assert!(!raw.contains("account") && !raw.contains("location"));
    assert!(
        serde_json::from_str::<Journal>(&raw.replace("\"failed\"", "\"TRACE_ERROR_CANARY\""))
            .is_err()
    );
    assert!(serde_json::from_str::<Journal>(
        &raw.replace("\"entries\":", "\"path\":\"trace\",\"entries\":")
    )
    .is_err());
    for name in ["crew.sqlite3", "crew.sqlite3-wal", "crew.sqlite3-shm"] {
        let data = std::fs::read(store(root.path(), false).join(name)).unwrap_or_default();
        for needle in ["CANARY", "checkLogin", "verified", "version", "outcome"] {
            assert!(!data.windows(needle.len()).any(|w| w == needle.as_bytes()));
        }
    }
    app.lock().unwrap();
    assert!(app.report(clock().0).journal.entries.is_empty());
    app.record(late, Outcome::Failed);
    assert!(app.journal.entries.is_empty());
    let mut other = open(root.path(), true);
    assert!(other.journal.entries.is_empty());
    other.lock().unwrap();
    let mut app = open_private();
    assert_eq!(app.journal.entries.len(), 2);
    for _ in 0..85 {
        let attempt = app.attempt(Step::Recheck, Some(t));
        app.record(attempt, Outcome::LoginTimeout);
    }
    assert_eq!(app.journal.entries.len(), 80);
    let other = app.attempt(Step::Discover, Some(Provider::Claude));
    app.record(other, Outcome::Missing);
    app.act(Action::ForgetTool { tool: t }).unwrap();
    assert_eq!(app.journal.entries.len(), 1);
    assert_eq!(app.journal.entries[0].tool, Some(Provider::Claude));
    let stale = app.attempt(Step::CheckLogin, Some(t));
    app.act(Action::ClearLog {}).unwrap();
    app.record(stale, Outcome::Done);
    assert!(app.journal.entries.is_empty());
    let stamp = app.attempt(Step::Discover, Some(t));
    app.record(stamp, Outcome::Missing);
    app.act(Action::SetLogging { enabled: false }).unwrap();
    app.lock().unwrap();
    let mut app = open_private();
    assert!(app.journal.disabled);
    let stamp = app.attempt(Step::Discover, Some(t));
    app.record(stamp, Outcome::Detected);
    assert!(app.journal.entries.is_empty());
    app.act(Action::SetLogging { enabled: true }).unwrap();
    app.record(stamp, Outcome::Done);
    assert!(app.journal.entries.is_empty());
    let current = app.attempt(Step::Discover, Some(t));
    app.record(current, Outcome::Detected);
    assert_eq!(app.journal.entries.len(), 1);
    println!(
        "TOOL_LOG reopened=2 work=0 plaintext=0 canaries=0 max=80 stale=0 disabled=0 resumed=1"
    );
}
#[path = "local/pairing.rs"]
mod pairing;
