use super::*;
use buddy::state::Found;
use std::{fs, io::Cursor, path::PathBuf};
use tempfile::TempDir;

const START: i64 = 1_750_000_000;

struct Workspace {
    _temp: TempDir,
    home: PathBuf,
    root: PathBuf,
    binary: PathBuf,
    data: Store,
}

impl Workspace {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let home = os::canonical(temp.path()).unwrap();
        let root = home.join("project alpha");
        fs::create_dir(&root).unwrap();
        let binary = home.join("Vibemon Desktop").join(if cfg!(windows) {
            "vibemon.exe"
        } else {
            "vibemon"
        });
        let mut data = Store {
            setup: DONE,
            ..Store::default()
        };
        let path = root.to_str().unwrap().to_owned();
        assert_eq!(data.add(&path, home.to_str().unwrap()), 1);
        data.found.push(Found {
            path,
            claude: 1,
            codex: 1,
            ..Found::default()
        });
        let f = &mut data.folders[0];
        f.note = "never disclose note".into();
        f.about = "never disclose introduction".into();
        f.blank(1, 0);
        f.ideas[0].drafts[1].text = "unpublished marketing".into();
        f.summary.confirmed = "Completed the report for example@example.test.".into();
        f.summary.next = "Check rendering".into();
        f.summary.observed = "Tests passed".into();
        f.summary.unknown = "Devices pending".into();
        Self {
            _temp: temp,
            home,
            root,
            binary,
            data,
        }
    }
    fn plan(kind: u8, tools: &[u8], grants: &[u8]) -> Change {
        parse(
            &json!({"kind":kind,"grants":grants,"hours":24,
        "links":tools.iter().map(|tool|json!({"project":1,"tool":tool})).collect::<Vec<_>>()})
            .to_string(),
        )
        .unwrap()
    }
    fn install(&mut self, kind: u8, tools: &[u8], grants: &[u8]) -> Result<Vec<Binding>> {
        apply(
            &mut self.data,
            Self::plan(kind, tools, grants),
            START,
            &self.home,
            &self.binary,
            |_| Ok(()),
        )
    }
    fn query(&self, kind: u8, name: &str) -> Query {
        let folder = &self.data.folders[0];
        let connection = folder.connections.iter().find(|c| c.kind == kind).unwrap();
        Query {
            binding: connection.id.clone(),
            folder: os::path_tag(&self.root).unwrap(),
            name: name.into(),
        }
    }
    fn call(&self, q: &Query, now: i64) -> Option<Value> {
        match answer(&self.data, now, &serde_json::to_vec(q).unwrap())? {
            Answer::Data(d) => serde_json::from_slice(&d).ok(),
            Answer::Signal => Some(json!(true)),
        }
    }
}

#[test]
fn install_both_tools_is_explicit_idempotent_and_selective() {
    let mut w = Workspace::new();
    let result = w.install(COMMAND, &[0, 1], &[]).unwrap();
    assert_eq!(result.len(), 2);
    assert!(result.iter().all(|b| b.status == "linked"));
    let claude = w.root.join(".claude/skills/vibemon/SKILL.md");
    let codex = w.root.join(".agents/skills/vibemon/SKILL.md");
    let policy = w.root.join(".agents/skills/vibemon/agents/openai.yaml");
    assert!(fs::read_to_string(&claude)
        .unwrap()
        .contains("disable-model-invocation: true"));
    let original = fs::read_to_string(&codex).unwrap();
    assert!(original.contains("$vibemon handoff"));
    assert!(fs::read_to_string(&policy)
        .unwrap()
        .contains("allow_implicit_invocation: false"));
    w.install(COMMAND, &[1], &[]).unwrap();
    assert!(!claude.exists());
    assert_eq!(original, fs::read_to_string(&codex).unwrap());
    w.install(COMMAND, &[], &[]).unwrap();
    assert!(!codex.exists() && !policy.exists());
}

#[test]
fn preflight_and_save_failure_leave_earlier_files_alone() {
    let mut w = Workspace::new();
    let other = w.root.join(".codex/config.toml");
    fs::create_dir(w.root.join(".codex")).unwrap();
    fs::write(&other, "# user settings").unwrap();
    assert!(w.install(MCP, &[0, 1], &[1]).is_err());
    assert!(!w.root.join(".mcp.json").exists());
    assert_eq!(fs::read_to_string(other).unwrap(), "# user settings");
    let fail = apply(
        &mut w.data,
        Workspace::plan(COMMAND, &[0, 1], &[]),
        START,
        &w.home,
        &w.binary,
        |_| Err("no space".into()),
    );
    assert!(fail.is_err());
    assert!(!w.root.join(".agents/skills/vibemon/SKILL.md").exists());
    assert!(w.data.folders[0].connections.is_empty());
    w.install(MCP, &[0], &[1]).unwrap();
    let query = w.query(MCP, "get_progress");
    let restore = apply(
        &mut w.data,
        Workspace::plan(MCP, &[], &[]),
        START,
        &w.home,
        &w.binary,
        |_| Err("no space".into()),
    );
    assert!(restore.is_err());
    assert!(w.call(&query, START).is_some());
}

#[test]
fn broker_enforces_scope_expiry_and_revocation_on_every_call() {
    let mut w = Workspace::new();
    w.install(MCP, &[0, 1], &[1, 2]).unwrap();
    let config = fs::read_to_string(w.root.join(".mcp.json")).unwrap();
    let mcp: Value = serde_json::from_str(&config).unwrap();
    assert_eq!(mcp["mcpServers"]["vibemon"]["args"][0], "--vibemon-mcp");
    assert!(!config.contains("Tests passed"));
    assert!(fs::read_to_string(w.root.join(".codex/config.toml"))
        .unwrap()
        .contains("[mcp_servers.vibemon]"));
    let q = w.query(MCP, "get_progress");
    assert_eq!(
        w.call(&w.query(MCP, "tools/list"), START),
        Some(json!(["get_progress", "get_handoff"]))
    );
    assert_eq!(w.call(&q, START).unwrap()["observed"], "Tests passed");
    assert_eq!(
        w.call(&w.query(MCP, "get_handoff"), START).unwrap()["next"],
        "Check rendering"
    );
    assert_eq!(w.call(&w.query(MCP, "get_context"), START), None);
    assert_eq!(w.call(&w.query(MCP, "list_projects"), START), None);
    assert_eq!(w.call(&w.query(MCP, "refresh"), START), None);
    let mut wrong = w.query(MCP, "get_progress");
    wrong.folder = os::path_tag(&w.home).unwrap();
    assert_eq!(w.call(&wrong, START), None);
    assert_eq!(w.call(&q, START + 86400), None);
    assert_eq!(status(&w.data, START + 86400)[0].status, "expired");
    w.data.paused = true;
    assert_eq!(w.call(&q, START), None);
    w.data.paused = false;
    w.data.sources[0] = false;
    assert_eq!(w.call(&q, START), None);
    w.data.sources[0] = true;
    w.data.folders[0].on = false;
    assert_eq!(w.call(&q, START), None);
    w.data.folders[0].on = true;
    w.install(MCP, &[0], &[3]).unwrap();
    assert_eq!(w.call(&q, START), None);
    let context = w.query(MCP, "get_context");
    let result = w.call(&context, START).unwrap().to_string();
    assert!(result.contains("Completed"));
    for word in [
        "example@example",
        "note",
        "unpublished",
        "Check rendering",
        "Tests passed",
        w.home.to_str().unwrap(),
    ] {
        assert!(!result.contains(word), "{word} leaked")
    }
    w.install(MCP, &[], &[]).unwrap();
    assert_eq!(w.call(&context, START), None);
}

#[test]
fn conflict_or_directory_replacement_denies_reads_without_deleting_edits() {
    let mut w = Workspace::new();
    w.install(MCP, &[1], &[0]).unwrap();
    let config = w.root.join(".codex/config.toml");
    let query = w.query(MCP, "list_projects");
    assert!(w.call(&query, START).is_some());
    let old = w.home.join("previous");
    fs::rename(&w.root, &old).unwrap();
    fs::create_dir_all(w.root.join(".codex")).unwrap();
    fs::copy(old.join(".codex/config.toml"), &config).unwrap();
    assert_eq!(w.call(&query, START), None);
    fs::remove_dir_all(&w.root).unwrap();
    fs::rename(&old, &w.root).unwrap();
    fs::write(&config, "manually edited").unwrap();
    assert_eq!(w.call(&query, START), None);
    assert_eq!(status(&w.data, START)[0].status, "conflict");
    w.install(MCP, &[], &[]).unwrap();
    assert_eq!(fs::read_to_string(config).unwrap(), "manually edited");
}

#[cfg(unix)]
#[test]
fn symlink_or_nested_repo_can_never_redirect_a_write() {
    let mut w = Workspace::new();
    std::os::unix::fs::symlink(&w.home, w.root.join(".claude")).unwrap();
    assert!(w.install(COMMAND, &[0], &[]).is_err());
    assert!(!w.home.join("skills").exists());
    fs::create_dir_all(w.root.join(".agents/.git")).unwrap();
    assert!(w.install(COMMAND, &[1], &[]).is_err());
}

#[test]
fn stop_is_a_signal_only_and_the_older_collector_is_respected() {
    let mut w = Workspace::new();
    w.install(HOOK, &[0, 1], &[]).unwrap();
    for file in [".claude/settings.local.json", ".codex/hooks.json"] {
        let json: Value = serde_json::from_slice(&fs::read(w.root.join(file)).unwrap()).unwrap();
        assert!(json["hooks"]["Stop"][0]["hooks"][0]["command"]
            .as_str()
            .unwrap()
            .contains("--vibemon-signal"));
    }
    assert_eq!(w.call(&w.query(HOOK, "refresh"), START), Some(json!(true)));
    assert_eq!(w.call(&w.query(HOOK, "get_handoff"), START), None);
    w.install(HOOK, &[], &[]).unwrap();
    fs::create_dir(w.home.join(".vibemon")).unwrap();
    fs::write(w.home.join(".vibemon/notify.py"), "# Existing").unwrap();
    assert!(w.install(HOOK, &[0], &[]).is_err());
    assert!(!w.root.join(".claude/settings.local.json").exists());
}

#[test]
fn invalid_changes_are_not_authorized() {
    for body in [
        json!({"kind":1,"grants":[],"hours":24,"links":[{"project":1,"tool":0}]}),
        json!({"kind":1,"grants":[8],"hours":24,"links":[]}),
        json!({"kind":2,"grants":[],"hours":1,"links":[]}),
        json!({"kind":2,"grants":[],"hours":24,"links":[{"project":3,"tool":2}]}),
        json!({"kind":2,"grants":[],"hours":24,"links":[],"path":"/other"}),
    ] {
        assert!(parse(&body.to_string()).is_err())
    }
    let mut w = Workspace::new();
    w.data.sources[1] = false;
    assert!(w.install(COMMAND, &[1], &[]).is_err());
}

#[test]
fn mcp_handshake_notifications_tool_schema_and_read_only_calls() {
    let mut w = Workspace::new();
    w.install(MCP, &[1], &[2]).unwrap();
    let lines = [
        json!({"jsonrpc":"2.0","id":0,"method":"tools/list"}),
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}),
        json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"get_handoff","arguments":{}}}),
        json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"get_handoff","arguments":{"path":"not accepted"}}}),
        json!({"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"publish"}}),
        json!({"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"get_progress"}}),
    ];
    let mut input = lines
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("\n");
    input.push('\n');
    let mut bytes = Vec::new();
    rpc::run(Cursor::new(input), &mut bytes, |name| {
        w.call(&w.query(MCP, name), START)
    })
    .unwrap();
    let reply: Vec<Value> = std::str::from_utf8(&bytes)
        .unwrap()
        .lines()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect();
    assert_eq!(reply.len(), 7);
    assert_eq!(reply[0]["error"]["code"], -32002);
    assert_eq!(reply[1]["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(reply[2]["result"]["tools"][0]["name"], "get_handoff");
    assert!(reply[3].to_string().contains("Check rendering"));
    assert_eq!(reply[4]["error"]["code"], -32602);
    assert_eq!(reply[5]["error"]["code"], -32602);
    assert_eq!(reply[6]["result"]["isError"], true);
}

#[test]
fn preview_is_read_only_and_rechecked_at_install() {
    let mut w = Workspace::new();
    preview(
        &w.data,
        &Workspace::plan(MCP, &[0], &[2]),
        START,
        &w.home,
        &w.binary,
    )
    .unwrap();
    assert!(fs::read_dir(&w.root).unwrap().next().is_none());
    let p = w.root.join(".mcp.json");
    fs::write(&p, "{}").unwrap();
    assert!(w.install(MCP, &[0], &[2]).is_err());
    assert_eq!(fs::read_to_string(p).unwrap(), "{}");
}

#[test]
fn broker_transport_round_trip_over_private_endpoint() {
    use std::{sync::mpsc, thread, time::Duration};
    // Keep a Unix-domain address below macOS's 104 byte sun_path.
    #[cfg(unix)]
    let dir = tempfile::Builder::new()
        .prefix("vbm")
        .tempdir_in("/tmp")
        .unwrap();
    #[cfg(windows)]
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().to_owned();
    let mut w = Workspace::new();
    w.install(MCP, &[0], &[2]).unwrap();
    let message = serde_json::to_vec(&w.query(MCP, "get_handoff")).unwrap();
    let (tx, rx) = mpsc::channel();
    let client = path.clone();
    let data = w.data.clone();
    let handle = thread::spawn(move || {
        let _ = os::serve(&path, |raw| {
            let Answer::Data(data) = answer(&data, START, raw)? else {
                return None;
            };
            let _ = tx.send(());
            Some(data)
        });
    });
    let mut reply = None;
    for _ in 0..100 {
        if let Ok(data) = os::exchange(&client, &message) {
            reply = Some(data);
            break;
        }
        assert!(!handle.is_finished());
        thread::sleep(Duration::from_millis(10));
    }
    assert!(rx.recv_timeout(Duration::from_secs(1)).is_ok());
    let value: Value = serde_json::from_slice(&reply.unwrap()).unwrap();
    assert_eq!(value["next"], "Check rendering");
    assert!(os::exchange(&client, &vec![0; os::MAX_PACKET + 1]).is_err());
}
