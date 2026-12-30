//! Reads this machine's own session history and prints counts and timings.
//! Session text is never printed unless `--show` is given. `--report <file>`
//! writes what the screens would receive to a file you choose, for a private
//! look at real data. Keep that file out of the checkout and delete it after.
use buddy::{history::Roots, state, Store};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let pick: usize = args.first().and_then(|a| a.parse().ok()).unwrap_or(4);
    let show = args.iter().any(|a| a == "--show");
    let report_to = args
        .iter()
        .position(|a| a == "--report")
        .and_then(|i| args.get(i + 1))
        .cloned();
    let home = std::env::var("HOME").expect("HOME");
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    let roots = Roots::discover(std::path::Path::new(&home), |k| std::env::var(k).ok());
    println!(
        "roots claude={} codex={}",
        roots.claude.len(),
        roots.codex.len()
    );
    let mut store = Store::default();
    let started = Instant::now();
    store.absorb(now, state::scan(&store.plan(now), &roots));
    println!(
        "discovered folders={} in {:?}",
        store.found.len(),
        started.elapsed()
    );
    let paths: Vec<String> = store
        .found
        .iter()
        .take(pick)
        .map(|f| f.path.clone())
        .collect();
    for path in &paths {
        store.add(path, &home);
    }
    let started = Instant::now();
    let scanned = state::scan(&store.plan(now), &roots);
    let (files, bytes) = scanned
        .read
        .iter()
        .fold((0, 0u64), |(n, b), (_, k)| (n + 1, b + k.size));
    store.absorb(now, scanned);
    println!(
        "read files={files} bytes={bytes} in {:?}",
        started.elapsed()
    );
    let again = Instant::now();
    let second = state::scan(&store.plan(now), &roots);
    println!(
        "second pass read={} in {:?}",
        second.read.len(),
        again.elapsed()
    );
    let saved = serde_json::to_string(&store).unwrap();
    let sessions: Vec<_> = store
        .kept
        .values()
        .filter_map(|k| k.session.as_ref())
        .collect();
    let texts = serde_json::to_string(&sessions).unwrap();
    let user = std::path::Path::new(&home)
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    println!(
        "stored bytes={} sessions={} session_text_has_home={} session_text_has_user_folder={}",
        saved.len(),
        sessions.len(),
        texts.contains(&home),
        texts.contains(&format!("/{user}/"))
    );
    store.setup = state::DONE;
    let report = store.report(now, 540, &home, state::Live::default());
    let text = serde_json::to_string(&report).unwrap();
    println!(
        "report bytes={} leaks_home={}",
        text.len(),
        text.contains(&home)
    );
    if let Some(path) = report_to {
        std::fs::write(&path, &text).expect("write report");
        println!("report written");
    }
    for p in &report.projects {
        println!(
            "project sessions={} events={} state={} found={:?} drafts=[{},{}] chars",
            p.count,
            p.events.len(),
            p.state,
            p.found,
            p.drafts[0].text.chars().count(),
            p.drafts[1].text.chars().count()
        );
        if show {
            println!(
                "  name: {}\n  title: {}\n  확인: {}\n  미확인: {}\n  다음: {}",
                p.name, p.title, p.summary, p.unknown, p.next
            );
            println!("  draft(threads):\n{}", p.drafts[1].text);
        }
    }
}
