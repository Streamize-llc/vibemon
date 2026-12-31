use crew_core::{digest, Ledger, Phase, Provider};
use crew_platform::{canonical, exact, inside, network_path, path_tag, queue, Grant, Map, Packet};
use serde_json::json;
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
    sync::mpsc,
    time::{Duration, Instant},
};
#[cfg(target_os = "macos")]
fn run(home: &Path, tool: &str, v: &[u8]) {
    let mut c = Command::new(env!("CARGO_BIN_EXE_vibemon-relay"));
    c.env("HOME", home)
        .env("USERPROFILE", home)
        .env("LOCALAPPDATA", home)
        .arg(tool)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut p = c.spawn().unwrap();
    let _ = p.stdin.take().unwrap().write_all(v);
    let o = p.wait_with_output().unwrap();
    assert!(o.status.success() && o.stdout.is_empty() && o.stderr.is_empty());
}
#[test]
fn path_matrix() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("허용 Space");
    fs::create_dir_all(root.join("src")).unwrap();
    let sibling = temp.path().join("허용 Space-old");
    fs::create_dir_all(&sibling).unwrap();
    let root = canonical(&root).unwrap();
    assert!(inside(&root, &root.join("src")));
    assert!(!inside(&root, &sibling));
    assert!(!inside(&root, &root.join("src/../src")));
    assert!(!exact(&root, &root.join("src")));
    fs::write(root.join("src/.git"), "test").unwrap();
    assert!(!inside(&root, &root.join("src")));
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&sibling, root.join("linked")).unwrap();
        assert!(!inside(&root, &root.join("linked")));
        assert!(canonical(&root.join("linked")).is_err());
    }
    for path in [
        r"\\wsl$\example\home",
        r"\\server\share",
        r"\\?\UNC\example",
        r"/mnt/c/demo",
        "file:///local",
    ] {
        assert!(network_path(path))
    }
}
// Windows Known Folders are not redirected by HOME. Exercise the same
// entrypoint in a separate test process with a disposable pipe root.
#[cfg(windows)]
fn run(home: &Path, tool: &str, v: &[u8]) {
    let mut p = Command::new(std::env::current_exe().unwrap())
        // --nocapture: the child's reason for dropping an event reaches the log.
        .args(["--exact", "windows_relay_child", "--nocapture"])
        .env("CREW_FIXTURE_BASE", home)
        .env("CREW_FIXTURE_TOOL", tool)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::inherit())
        .spawn()
        .unwrap();
    p.stdin.take().unwrap().write_all(v).unwrap();
    assert!(p.wait().unwrap().success());
}
#[cfg(windows)]
#[test]
fn windows_relay_child() {
    let Some(base) = std::env::var_os("CREW_FIXTURE_BASE") else {
        return;
    };
    let root = Path::new(&base).join("Library/Application Support/com.vibemon.crew");
    assert!(root.starts_with(std::env::temp_dir()));
    let tool = std::env::var("CREW_FIXTURE_TOOL").unwrap().parse().unwrap();
    // The relay drops what it cannot deliver; say why, so a failing count
    // above has a reason in the log.
    if let Err(e) = vibemon_relay::deliver(&root, tool, std::io::stdin()) {
        eprintln!("relay child ({tool:?}): {e}");
    }
}
#[cfg(any(target_os = "macos", windows))]
#[test]
fn actual_cli_relay_ipc_and_offline_queue() {
    #[cfg(windows)]
    let home = tempfile::tempdir().unwrap();
    #[cfg(target_os = "macos")]
    let home = tempfile::Builder::new()
        .prefix("vm")
        .rand_bytes(4)
        .tempdir_in("/private/tmp")
        .unwrap();
    let base = home
        .path()
        .join("Library/Application Support/com.vibemon.crew");
    let root = home.path().join("work 한글");
    fs::create_dir(&root).unwrap();
    let denied = home.path().join("elsewhere");
    fs::create_dir(&denied).unwrap();
    let grant = Grant {
        // The relay looks a folder up by its canonical path. A Windows temp
        // folder can be a short 8.3 name (RUNNER~1), so register that path.
        folder: path_tag(&canonical(&root).unwrap()).unwrap(),
        project: digest("offline-test"),
        tool: Provider::Codex,
        usage: true,
        since: 0,
    };
    let map = Map::build(vec![grant]);
    map.write(&base).unwrap();
    let make = |dir: &Path, kind: &str, n: usize| {
        json!({"cwd":dir,"session_id":"DO-NOT-STORE","prompt":"fake raw private mark", "turn_id":"local","request_id":format!("event-{n}"),"hook_event_name":kind,"token_usage":{"input_tokens":81,"output_tokens":7,"cached_input_tokens":21}}).to_string()
    };
    let run_one = |tool: &str, data: &str| run(home.path(), tool, data.as_bytes());
    run_one("codex", &make(&denied, "Stop", 0));
    run_one("codex", "{bad");
    run_one("codex", &make(&root, "Unknown", 0));
    run_one("claude", &make(&root, "PermissionRequest", 0));
    assert!(!base.join("pending").exists());
    run_one("codex", &make(&root, "PermissionRequest", 1));
    let mut events = Vec::new();
    assert_eq!(
        queue::drain(&base, |p| {
            events.push(p);
            true
        })
        .unwrap(),
        1
    );
    let bytes = serde_json::to_string(&events).unwrap();
    for mark in [
        "DO-NOT-STORE",
        "private mark",
        "event-1",
        "work 한글",
        "/tmp/",
    ] {
        assert!(!bytes.contains(mark));
    }
    let mut l = Ledger::default();
    let now = jiff::Timestamp::now().as_millisecond();
    l.ingest(events[0].signal.clone(), now, false).unwrap();
    assert_eq!(l.sessions(now)[0].phase, Phase::Review);
    let rxdir = base.clone();
    let (send, rx) = mpsc::channel::<Packet>();
    std::thread::spawn(move || {
        crew_platform::listen(&rxdir, |p| {
            let _ = send.send(p);
        })
        .unwrap();
    });
    #[cfg(windows)]
    std::thread::sleep(Duration::from_millis(150));
    #[cfg(target_os = "macos")]
    for _ in 0..100 {
        if base.join("crew.sock").exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(2))
    }
    let n = if std::env::var_os("CREW_BENCH").is_some() {
        1_000
    } else {
        10
    };
    let mut timings = vec![];
    let mut heard = std::collections::HashSet::new();
    for i in 0..n {
        let start = Instant::now();
        run_one("codex", &make(&root, "PostModelRequest", i));
        let packet = rx
            .recv_timeout(Duration::from_secs(2))
            .unwrap_or_else(|err| {
                panic!(
                    "{err:?} index={i} queue={:?}, socket={}",
                    queue::drain(&base, |_| true),
                    base.join("crew.sock").exists()
                )
            });
        let now = jiff::Timestamp::now().as_millisecond();
        assert!(map.allows(&packet, now));
        heard.insert(packet.signal.id.clone());
        l.ingest(packet.signal, now, false).unwrap();
        timings.push(start.elapsed().as_micros());
    }
    timings.sort();
    assert_eq!(l.sessions(now)[0].meter.total(), Some(n as u64 * 88));
    let p95 = timings[(n * 95).div_ceil(100) - 1];
    println!(
        "BENCH n={n} unit=us median={} p95={} max={} pending=0",
        timings[n / 2],
        p95,
        timings[n - 1]
    );
    if n >= 1000 {
        assert!(p95 <= 100_000);
    }
    // The relay waits only milliseconds for an answer, so that it never holds
    // a coding tool up, and keeps a copy when none came. On a busy computer a
    // packet can be both heard and kept: that is rare, and never counts twice.
    let mut kept = vec![];
    queue::drain(&base, |p| {
        kept.push(p);
        true
    })
    .unwrap();
    assert!(kept.len() <= (n / 100).max(1), "{} kept", kept.len());
    for p in kept {
        assert!(heard.contains(&p.signal.id), "kept but never heard");
        let _ = l.ingest(p.signal, now, false);
    }
    assert_eq!(l.sessions(now)[0].meter.total(), Some(n as u64 * 88));
    assert_eq!(queue::drain(&base, |_| true).unwrap(), 0);
    let old = events.remove(0);
    for n in 0..queue::LIMIT {
        let mut p = old.clone();
        p.signal.id = digest(n.to_string());
        queue::push(&base, &p).unwrap();
        queue::push(&base, &p).unwrap();
    }
    let count = base.join("pending/discard-count");
    assert!(!count.exists());
    assert!(queue::push(&base, &old).is_err());
    assert_eq!(queue::discarded(&base, &map.epoch), 1);
    assert_eq!(queue::discarded(&base, &digest("other-account")), 0);
    assert_eq!(queue::drain(&base, |_| true).unwrap(), queue::LIMIT);
    Map::build(vec![]).write(&base).unwrap();
    assert!(queue::push(&base, &old).is_err());
}

#[cfg(any(target_os = "macos", windows))]
#[test]
fn six_offline_terminals_keep_distinct_events() {
    const TERMINALS: usize = 6;
    const TURNS: usize = 4;
    #[cfg(windows)]
    let home = tempfile::tempdir().unwrap();
    #[cfg(target_os = "macos")]
    let home = tempfile::tempdir_in("/private/tmp").unwrap();
    let base = home
        .path()
        .join("Library/Application Support/com.vibemon.crew");
    let project = home.path().join("project one");
    fs::create_dir(&project).unwrap();
    let grant = |tool| Grant {
        folder: path_tag(&canonical(&project).unwrap()).unwrap(),
        project: digest("parallel"),
        tool,
        usage: false,
        since: 0,
    };
    let map = Map::build(vec![grant(Provider::Codex), grant(Provider::Claude)]);
    map.write(&base).unwrap();
    let gate = std::sync::Barrier::new(TERMINALS);
    let (home, project, gate) = (home.path(), &project, &gate);
    for n in 0..TURNS {
        std::thread::scope(|scope| {
            for i in 0..TERMINALS {
                scope.spawn(move || {
                    let tool = if i % 2 == 0 { "codex" } else { "claude" };
                    let event = json!({"cwd":project,"hook_event_name":"UserPromptSubmit",
                        "session_id":format!("terminal-{i}"), "turn_id":format!("request-{n}"),
                        "prompt_id":format!("request-{n}"), "prompt":"forbidden"});
                    gate.wait();
                    run(home, tool, event.to_string().as_bytes());
                });
            }
        });
    }
    let mut ids = std::collections::BTreeSet::new();
    let mut sessions = std::collections::BTreeMap::new();
    let received = queue::drain(&base, |p| {
        assert!(map.allows(&p, jiff::Timestamp::now().as_millisecond()));
        assert!(ids.insert(p.signal.id));
        *sessions.entry(p.signal.session).or_insert(0usize) += 1;
        true
    })
    .unwrap();
    assert_eq!(received, TERMINALS * TURNS);
    assert_eq!(sessions.len(), TERMINALS);
    assert!(sessions.values().all(|&count| count == TURNS));
    assert_eq!(queue::drain(&base, |_| true).unwrap(), 0);
    println!("OFFLINE terminals={TERMINALS} turns={TURNS} recovered={received} unique={} sessions={} pending=0",ids.len(),sessions.len());
}
