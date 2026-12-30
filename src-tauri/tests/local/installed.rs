//! A real hook/relay exercise coordinated by scripts/test-installed.mjs.
//! This test is never linked into the application. All writes stay in a new
//! disposable home. No OS keys, user configuration or actual login is used.
use super::*;
use crew_providers::{cli, hooks, usage};
use std::io::{self, Write};
use vibemon_desktop::sources::checked;

fn fixture_home() -> PathBuf {
    let temp = std::env::current_dir().unwrap();
    assert_eq!(temp.parent(), Some(Path::new("/private/tmp")));
    assert!(temp
        .file_name()
        .unwrap()
        .to_str()
        .unwrap()
        .starts_with("vmh-"));
    assert_eq!(temp.canonicalize().unwrap(), temp);
    assert_eq!(temp, cli::home().unwrap());
    assert_eq!(
        std::fs::read(temp.join(".vibemon-isolated")).unwrap(),
        b"fixture"
    );
    for (tool, path) in [
        (Provider::Codex, ".codex/hooks.json"),
        (Provider::Claude, ".claude/settings.json"),
    ] {
        let f = hooks::settings(&temp, tool);
        assert_eq!(f, temp.join(path));
        assert!(!f.exists());
        assert_eq!(
            f.parent().unwrap().canonicalize().unwrap(),
            f.parent().unwrap()
        );
    }
    temp
}
fn stage(app: &Runtime, root: &Path, stage: &str) {
    let mut report = app.report(clock().0);
    for row in &mut report.tools {
        row.location = None;
    }
    let wire = serde_json::to_string(&report).unwrap();
    for tag in [
        "CLI_PRIVATE_PROMPT",
        "CLI_PRIVATE_REPLY",
        "req-loopback-fixture",
        "/private/tmp/",
        "trusted_hash",
    ] {
        assert!(!wire.contains(tag));
    }
    std::fs::write(root.join(format!("{stage}.json")), wire).unwrap();
    wait_for(stage);
}
async fn read_state(
    app: &mut Runtime,
    id: &str,
    relay: &Path,
    tool: Provider,
    state: hooks::Health,
) {
    let scope = app.inspect_scope(id, tool).unwrap();
    // These CLIs deliberately have no accounts. The production command must
    // refuse to treat the fixture identity as a logged-in vendor account.
    assert!(scope.status(relay).await.is_err());
    // Supply only the identity fixture at this boundary. Inspect the actual
    // installed CLI and its isolated settings, never a mocked trust reply.
    let summary = match tool {
        Provider::Codex => {
            let mut rpc = crew_providers::history::Codex::open(&scope.exe)
                .await
                .unwrap();
            let data = rpc.hook_status(&scope.root, relay).await.unwrap();
            rpc.close().await;
            data
        }
        Provider::Claude => {
            let file = hooks::settings(&cli::home().unwrap(), tool);
            hooks::claude_status(&scope.root, &file, relay).unwrap()
        }
    };
    assert_eq!(summary.state, state);
    app.show_inspection(&scope, Some(summary)).unwrap();
}
fn wait_for(stage: &str) {
    println!("DESKTOP_STAGE {stage}");
    io::stdout().flush().unwrap();
    let mut value = String::new();
    io::stdin().read_line(&mut value).unwrap();
    assert_eq!(value.trim(), stage);
}
fn open_test(root: &Path) -> Runtime {
    let mut rt = Runtime::default();
    let v = Vault::fixture(&store(&root.join("tmp"), false), [13; 32]).unwrap();
    let transport = crew_platform::root().unwrap();
    assert!(transport.starts_with(root));
    rt.restore(v, transport, false).unwrap();
    rt
}
fn apply(app: &mut Runtime, relay: &Path, tool: Provider, remove: bool, n: usize) {
    app.relay_preview(relay, tool, remove).unwrap();
    let before = app.preview.as_ref().unwrap();
    assert_eq!(before.events.len(), n);
    let plan = before.plan.clone();
    app.apply_relay(relay, &plan).unwrap();
    let after = app.preview.as_ref().unwrap();
    assert_eq!(after.state, if remove { "absent" } else { "installed" });
    assert!(after.events.is_empty());
}
#[tokio::test]
#[ignore = "Requires isolated CLI processes and a loopback responder"]
async fn hooks_to_handoff() {
    let root = fixture_home();
    let relay = root.join("앱 Tools/vibemon-relay");
    let project = root.join("한글 synthetic");
    let mut app = open_test(&root);
    let sources = [(Provider::Codex, 8), (Provider::Claude, 14)];
    assert_eq!(
        std::env::var("PATH").unwrap(),
        "/usr/bin:/bin:/usr/sbin:/sbin"
    );
    let mut discovery = Vec::new();
    for (tool, expected) in [
        (Provider::Codex, ".nvm/versions/node/v26.11.1/bin/codex"),
        (Provider::Claude, ".local/bin/claude"),
    ] {
        let result = cli::probe(tool, None, false).await;
        let path = root.join(expected);
        assert_eq!(result.location.as_deref(), path.to_str());
        assert_eq!(result.state, "detected");
        assert_eq!(
            path.read_link().unwrap(),
            root.join("앱 Tools").join(tool.name()).read_link().unwrap()
        );
        let checked = cli::probe(tool, None, true).await;
        discovery.push(checked.state.clone());
        assert!(
            checked.installed
                && checked.supported
                && !checked.signed_in
                && checked.account.is_none()
        );
    }
    println!(
        "CLI_DISCOVERY system_path=1 located=2 supported=2 unauthenticated=2 nvm_versions=2 newest=1"
    );
    println!("CLI_STATE codex={} claude={}", discovery[0], discovery[1]);
    let mut identities = vec![];
    for (tool, _) in sources {
        let path = root.join("앱 Tools").join(tool.name());
        let actual = cli::probe(tool, Some(&path), true).await;
        assert!(
            actual.installed && actual.supported && !actual.signed_in && actual.account.is_none()
        );
        app.tool_status(actual.clone(), true).unwrap();
        assert!(app.relay_preview(&relay, tool, false).is_err());
        // A synthetic identity lets the rest of the scope logic run. Never
        // infer login just because the command line tool can start a turn.
        let verified = Probe {
            signed_in: true,
            state: "connected".into(),
            account: Some(digest(tool.name())),
            ..actual
        };
        identities.push(verified.clone());
        app.tool_status(verified, true).unwrap();
    }
    app.new_project(
        &project,
        "Isolated".into(),
        Consent {
            tools: [Provider::Codex, Provider::Claude].into(),
            hooks: true,
            git: true,
            usage: true,
            otel: true,
            ..Default::default()
        },
        Brand {
            name: "Lumen".into(),
            public: true,
            ..Default::default()
        },
    )
    .unwrap();
    let pid = app.data.desk.projects.keys().next().unwrap().clone();
    assert!(app.map().grants.is_empty());
    for (tool, n) in sources {
        apply(&mut app, &relay, tool, false, n);
        apply(&mut app, &relay, tool, false, 0);
    }
    assert_eq!(app.map().grants.len(), 2);
    stage(&app, &root, "configured");
    read_state(
        &mut app,
        &pid,
        &relay,
        Provider::Codex,
        hooks::Health::NeedsReview,
    )
    .await;
    stage(&app, &root, "waiting");
    // Simulate a receiver crash, which leaves the last approved packets on
    // disk. Normal Lock or Quit intentionally revokes and clears that queue.
    drop(app);
    let mut app = open_test(&root);
    assert!(app.checked.is_empty());
    assert_eq!(app.drain(), 0);
    app.tool_status(identities.remove(0), true).unwrap();
    assert_eq!(app.map().grants.len(), 1);
    assert_eq!(
        app.drain(),
        0,
        "Do not consume the shared batch after just one login"
    );
    assert_eq!(app.diagnostics.received, 0);
    assert_eq!(app.diagnostics.rejected, 0);
    app.tool_status(identities.remove(0), true).unwrap();
    let recovered = app.drain();
    assert_eq!(recovered, 9);
    assert_eq!(app.diagnostics.received, 9);
    assert_eq!(app.diagnostics.recovered, 9);
    assert_eq!(app.diagnostics.rejected, 0);
    assert_eq!(app.drain(), 0);
    let (now, off) = clock();
    let signals = &app.data.desk.ledger.0;
    let rows = app.data.desk.ledger.sessions(now);
    assert_eq!(rows.len(), 2);
    for s in &rows {
        let mut kinds: Vec<_> = signals
            .values()
            .filter(|e| e.source == s.source)
            .map(|e| e.kind)
            .collect();
        kinds.sort();
        use EventKind::*;
        let mut expected = vec![Start, Prompt, Stop, End];
        if s.source == Provider::Codex {
            expected.push(Usage)
        }
        expected.sort();
        assert_eq!(kinds, expected);
        assert_eq!(s.phase, Phase::Ended);
        let find = |kind| {
            signals
                .values()
                .find(|e| e.source == s.source && e.kind == kind)
                .unwrap()
        };
        assert_eq!(find(Prompt).turn, find(Stop).turn);
        assert_ne!(find(Prompt).turn, find(Start).turn);
        if s.source == Provider::Codex {
            assert_eq!(
                (s.meter.total(), s.meter.cached, s.meter.measurements),
                (Some(62), 6, 1)
            );
        } else {
            assert_eq!(s.meter.total(), None)
        }
    }
    stage(&app, &root, "reopened");
    read_state(
        &mut app,
        &pid,
        &relay,
        Provider::Codex,
        hooks::Health::Reviewed,
    )
    .await;
    stage(&app, &root, "reviewed");
    read_state(
        &mut app,
        &pid,
        &relay,
        Provider::Claude,
        hooks::Health::Configured,
    )
    .await;
    for (tool, expected) in [(Provider::Codex, 5), (Provider::Claude, 4)] {
        let health = &app.diagnostics.sources[&Private::binding(&pid, tool)];
        assert_eq!((health.received, health.recovered), (expected, expected));
        assert!(health.last_at.is_some() && health.inspected_at.is_some());
    }
    stage(&app, &root, "received");
    let otel = crew_platform::read_file(&root.join("consented.json"), 2_097_152).unwrap();
    let mut data = app.data.clone();
    let mut denied = data.desk.clone();
    denied.projects.get_mut(&pid).unwrap().consent.otel = false;
    assert!(usage::import(&mut denied, &otel, now, &app.checked).is_err());
    assert_eq!(
        usage::import(&mut data.desk, &otel, now, &app.checked).unwrap(),
        1
    );
    assert_eq!(
        usage::import(&mut data.desk, &otel, now, &app.checked).unwrap(),
        0
    );
    app.commit(data, now, off, false).unwrap();
    let current = app.data.desk.ledger.sessions(now);
    for item in &current {
        assert_eq!(
            (
                item.meter.input,
                item.meter.output,
                item.meter.cached,
                item.meter.total()
            ),
            (53, 9, 6, Some(62))
        );
    }
    let session = &current
        .iter()
        .find(|v| v.source == Provider::Claude)
        .unwrap()
        .id;
    // Both tools used this project. Only an explicit selection authorizes
    // the link when there is no matching, separately selected history.
    preview_change(&project);
    let read = || checked(&pid, project.clone(), None);
    app.update_evidence(read().await.unwrap(), None).unwrap();
    assert!(app.data.desk.drafts.is_empty());
    app.update_evidence(read().await.unwrap(), Some(session))
        .unwrap();
    let mut handoff = app.data.desk.handoff(session, clock().0).unwrap();
    assert!(handoff.source.is_some());
    handoff.next = "Review the private handoff fixture.".into();
    app.act(Action::Handoff {
        note: handoff.clone(),
    })
    .unwrap();
    app.lock().unwrap();
    let mut app = open_test(&root);
    assert!(
        app.diagnostics.sources.is_empty() && app.inspect_scope(&pid, Provider::Claude).is_err()
    );
    let view = app.report(clock().0);
    assert_eq!(view.view.sessions.len(), 2);
    assert!(view
        .view
        .sessions
        .iter()
        .all(|s| s.session.meter.total() == Some(62)));
    assert_eq!(
        app.data.desk.handoffs[session].next.as_ref(),
        Some(&handoff.next)
    );
    assert_eq!(view.view.drafts.len(), 1);
    let text = serde_json::to_string(&view.view.drafts).unwrap();
    assert!(!text.contains(&handoff.next) && text.contains("Lumen"));
    let view = serde_json::to_string(&view).unwrap();
    for marker in [
        "CLI_PRIVATE_PROMPT",
        "CLI_PRIVATE_REPLY",
        "PRIVATE_FILE_CANARY",
        "req-loopback-fixture",
    ] {
        assert!(!view.contains(marker));
    }
    let mut p = app.data.desk.projects[&pid].clone();
    p.consent.otel = false;
    app.act(Action::Project {
        id: pid,
        alias: p.alias,
        consent: p.consent,
        brand: p.brand,
        paused: false,
    })
    .unwrap();
    for (tool, n) in sources {
        apply(&mut app, &relay, tool, true, n);
    }
    app.lock().unwrap();
    let mut app = open_test(&root);
    assert_eq!(
        app.data.desk.handoffs[session].next.as_ref(),
        Some(&handoff.next)
    );
    for s in app.data.desk.ledger.sessions(clock().0) {
        assert_eq!(s.meter.total(), (s.source == Provider::Codex).then_some(62));
    }
    assert!(app.data.listening.is_empty());
    assert!(app.data.desk.posts.is_empty());
    app.lock().unwrap();
    println!("INSTALLED_FLOW tools=2 signed_out_blocked=2 grants=2 restart=1 partial_checks_consumed=0 recovered={recovered} sessions=2 codex_tokens=62 claude_tokens=62 cache_read_each=6 otel_duplicates=0 otel_after_revoke=0 codex_after_revoke=62 handoffs_restored=1 manual_link=1 auto_link=0 drafts=1 removed=22 posted=0");
}
