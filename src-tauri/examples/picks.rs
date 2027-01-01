//! Live check of the weekly reading: `picks <claude|codex> <folder>
//! [part …]` reads this computer's session records of that folder and its
//! parts, has the tool draft the introduction from the project's notes, asks for
//! proposals and prints them. Nothing is stored. `VIBEMON_ABOUT` replaces the
//! drafted introduction, `VIBEMON_SITE` is where the product opens. `VIBEMON_REPLY` holds a post to answer, and
//! `VIBEMON_PLACES` names places, separated by commas, to tell the first idea for.
use buddy::{
    history::Roots,
    picks::{Ask, ABOUT},
    state, Action, Live, Store,
};
use std::{
    path::PathBuf,
    time::{Instant, SystemTime, UNIX_EPOCH},
};
use vibemon_desktop::{
    picks, pieces,
    writer::{self, Writer},
};

fn main() {
    let mut args = std::env::args().skip(1);
    let kind = match args.next().as_deref() {
        Some("codex") => Writer::Codex,
        _ => Writer::Claude,
    };
    // An account of its own folder, as the app finds them by itself.
    let account = std::env::var_os("VIBEMON_ACCOUNT").map(PathBuf::from);
    let folders: Vec<PathBuf> = args.map(PathBuf::from).collect();
    let home = std::env::var("HOME").expect("HOME");
    let path = std::env::var("PATH").ok();
    let program = writer::find(kind, std::path::Path::new(&home), path.as_deref())
        .unwrap_or_else(|| panic!("{} not found", kind.name()));
    buddy::i18n::set(vibemon_desktop::locale::system());
    if std::env::var("VIBEMON_LANG").as_deref() == Ok("ko") {
        buddy::i18n::set(buddy::i18n::Lang::Ko)
    }
    let mut store = Store {
        setup: state::DONE,
        engine: 1,
        ..Store::default()
    };
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_secs() as i64;
    let ids: Vec<u64> = folders
        .iter()
        .map(|p| store.add(&p.to_string_lossy(), &home))
        .collect();
    for f in store.folders.iter_mut().skip(1) {
        f.part_of = ids[0]
    }
    let started = Instant::now();
    let scanned = state::scan(
        &store.plan(now),
        &Roots::discover(std::path::Path::new(&home), |k| std::env::var(k).ok()),
    );
    store.absorb(now, scanned);
    println!("read in {:?}", started.elapsed());
    for (path, on) in store.near(ids[0]) {
        println!("near: {path} {on}")
    }
    store.folders[0].posts = true;
    let about = std::env::var("VIBEMON_ABOUT").unwrap_or_else(|_| {
        let started = Instant::now();
        let read = picks::documents(&folders, &home);
        println!("documents: {} characters", read.chars().count());
        let answer = writer::ask(
            kind,
            &program,
            account.as_deref(),
            &picks::intro_job(),
            &picks::intro_prompt(&store.folders[0].name, &read, &[]),
            writer::TIMEOUT,
        );
        let site = answer.as_ref().map(|a| picks::site(a, &read));
        println!("site: {site:?}");
        let about = answer.and_then(|a| picks::intro(&a, &home));
        println!("introduction in {:?}: {about:?}", started.elapsed());
        about.unwrap_or_default()
    });
    if std::env::var_os("VIBEMON_INTRO_ONLY").is_some() {
        return;
    }
    let about: String = about.chars().take(ABOUT).collect();
    store.folders[0].promo.site = std::env::var("VIBEMON_SITE").unwrap_or_default();
    store
        .act(
            Action::About {
                id: ids[0],
                text: about,
            },
            now,
            &home,
        )
        .expect("introduction");
    let brief = store.brief(now, Ask::Week);
    let prompt = picks::prompt(&brief, 0, "", "");
    println!(
        "{} records, {} characters",
        brief.records.len(),
        prompt.chars().count()
    );
    let started = Instant::now();
    let answer = writer::ask(
        kind,
        &program,
        account.as_deref(),
        &picks::week(),
        &prompt,
        picks::TIMEOUT,
    )
    .unwrap_or_else(|e| panic!("{e}"));
    println!("answered in {:?}\n{answer:#}", started.elapsed());
    let reply = picks::read(answer).expect("reply");
    let added = store.take_week(&brief, &reply, now, &home).len();
    println!(
        "added {added}, set aside {}, none: {}",
        store.picks.held, store.picks.none
    );
    if let Ok(post) = std::env::var("VIBEMON_REPLY") {
        let brief = store.brief(now, Ask::One(ids[0]));
        let started = Instant::now();
        let answer = writer::ask(
            kind,
            &program,
            account.as_deref(),
            &pieces::reply_job(),
            &pieces::reply_prompt(&brief, &post, "", ""),
            writer::TIMEOUT,
        );
        println!(
            "\n=== answer in {:?}\n{:?}\n{:?}",
            started.elapsed(),
            answer,
            answer
                .as_ref()
                .map(|a| pieces::reply(a, &brief, &post, &home))
        );
    }
    for o in &store.folders[0].content.offers {
        println!(
            "\n=== {} · {:?} · {} s · {:?}\n# {}\n[for] {}\n[why] {}\n[seen] {}\n[cover] {:?} {}",
            o.format.key(),
            o.medium,
            o.seconds,
            o.source,
            o.title,
            o.viewer,
            o.reason,
            o.scene,
            o.cover.back,
            o.cover.brief
        );
        for b in &o.basis {
            println!("  from: {}", b.asked.chars().take(80).collect::<String>())
        }
    }
    let folder = &store.folders[0];
    if let Some(idea) = folder.ideas.first() {
        for place in std::env::var("VIBEMON_PLACES")
            .unwrap_or_default()
            .split(',')
            .filter(|p| pieces::takes(p))
        {
            let story = pieces::Story {
                name: &folder.name,
                about: &folder.about,
                idea,
                release: &folder.promo.release,
                changes: &folder.promo.changes,
                avoid: &[],
            };
            let started = Instant::now();
            let answer = writer::ask(
                kind,
                &program,
                None,
                &pieces::piece_job(place).expect("a place with its own form"),
                &story.prompt(""),
                writer::TIMEOUT,
            );
            match answer.as_ref().map(|a| story.read(a, &home)) {
                Ok(Ok((title, body))) => println!(
                    "\n=== {place} in {:?}\n# {title}\n{body}",
                    started.elapsed()
                ),
                other => println!(
                    "\n=== {place} in {:?}: {other:?}\n{answer:?}",
                    started.elapsed()
                ),
            }
        }
    }
    let report = store.report(now, 0, &home, Live::default());
    for i in &report.projects[0].ideas {
        println!(
            "\n=== {} · {}\n{}\n[picture] {}\n--- threads\n{}\n--- x\n{}",
            i.label, i.title, i.why, i.picture, i.texts[1], i.texts[0]
        );
        for b in &i.basis {
            println!("  from: {}", b.asked.chars().take(80).collect::<String>())
        }
    }
}
