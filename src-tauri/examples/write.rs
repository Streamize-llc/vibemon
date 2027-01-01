//! Live check: rewrites the first invented sample project's drafts with the
//! coding tool named on the command line (`claude` or `codex`), using the
//! account that tool is signed in to on this computer. Prints the two drafts.
use buddy::Live;
use vibemon_desktop::{
    sample::{self, HOME},
    writer::{self, Writer},
};

const NOW: i64 = 1_797_570_000;

fn main() {
    let kind = match std::env::args().nth(1).as_deref() {
        Some("codex") => Writer::Codex,
        _ => Writer::Claude,
    };
    let home = std::env::var("HOME").expect("HOME");
    let path = std::env::var("PATH").ok();
    let program = writer::find(kind, std::path::Path::new(&home), path.as_deref())
        .unwrap_or_else(|| panic!("{} not found", kind.name()));
    let store = sample::store(NOW);
    let project = store.report(NOW, 540, HOME, Live::default()).projects[0].clone();
    let prompt = writer::prompt(
        &project,
        0,
        "",
        "",
        &std::env::var("VIBEMON_WISH").unwrap_or_default(),
    );
    let started = std::time::Instant::now();
    match writer::ask(
        kind,
        &program,
        None,
        &writer::job(),
        &prompt,
        writer::TIMEOUT,
    )
    .and_then(|answer| writer::posts(kind, &answer))
    .and_then(|t| writer::finish(t, HOME))
    {
        Ok([x, threads]) => {
            println!("WRITER {} ok in {:?}", kind.name(), started.elapsed());
            println!("--- x ({} chars)\n{x}", x.chars().count());
            println!("--- threads ({} chars)\n{threads}", threads.chars().count());
        }
        Err(e) => {
            println!(
                "WRITER {} failed in {:?}: {e}",
                kind.name(),
                started.elapsed()
            );
            std::process::exit(1)
        }
    }
}
