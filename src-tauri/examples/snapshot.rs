//! Prints the summary the invented sample projects would hand to the sync
//! service, with sync turned on for every project. With `now` as its
//! argument it prints what the sample's open sessions would hand over
//! instead, with sync left off for one project. The output is used to check
//! the service's own input rules against what this code really produces.
use buddy::{
    snapshot::{open, snapshot},
    Action, Live,
};
use vibemon_desktop::{
    live,
    sample::{self, HOME},
};

/// 2026-12-18 05:00 UTC.
const NOW: i64 = 1_797_570_000;

fn main() {
    let board = std::env::args().nth(1).as_deref() == Some("now");
    let mut store = sample::store(NOW);
    let ids: Vec<u64> = store.folders.iter().map(|f| f.id).collect();
    // For the open sessions the last project stays unsynced, so its session
    // is only counted.
    let synced = ids.len() - usize::from(board);
    for id in ids.into_iter().take(synced) {
        let on = Action::Mark {
            id,
            key: "sync".into(),
            on: true,
        };
        store.act(on, NOW, HOME).expect("sync on");
    }
    let text = if board {
        let board = live::board(&store, &sample::seats(NOW), HOME, NOW);
        let (open, _) = open(&board, &store.folders, HOME, true, NOW);
        serde_json::to_string_pretty(&open).expect("json")
    } else {
        let report = store.report(NOW, 9 * 60, HOME, Live::default());
        serde_json::to_string_pretty(&snapshot(&report)).expect("json")
    };
    assert!(!text.contains(HOME), "home folder in the summary");
    println!("{text}");
}
