use super::*;
use crate::sample;
use buddy::content::{Change, Offer, Out};
use buddy::Action;

const NOW: i64 = 1_798_000_000;
const ONE: &str = "0123456789abcdef01234567";

fn words(a: &Answer) -> &str {
    &a.text
}
fn store() -> Store {
    i18n::pin(Lang::En);
    let mut store = sample::store(NOW);
    store.language = 1;
    sample::contents(&mut store, NOW);
    store
}
fn begin(store: &mut Store) -> String {
    let path = store.folders[0].path.clone();
    let args = json!({"request": "a clip about the wait", "title": "How long is one minute?", "viewer": "people who edit clips",
        "reason": "they will guess wrong", "form": "guess", "medium": "video", "story": "A bar. A guess. The answer."});
    let (id, said) = start(store, args, &path, "claude-code", NOW, sample::HOME).unwrap();
    assert!(!said.failed);
    id
}
fn piece<'a>(store: &'a Store, id: &str) -> &'a Piece {
    find(store, id).map_err(|a| a.text).unwrap().1
}
fn drawn(at: &Path, page: Page) {
    keep(at, &page).unwrap()
}
fn text(answer: Result<impl Sized, Answer>) -> String {
    match answer {
        Ok(_) => panic!("it was accepted"),
        Err(a) => {
            assert!(a.failed);
            a.text
        }
    }
}

#[test]
fn a_wish_in_the_persons_words_becomes_a_piece_of_the_product_they_stand_in() {
    let mut store = store();
    let id = begin(&mut store);
    let (folder, p) = find(&store, &id).map_err(|a| a.text).unwrap();
    assert_eq!(folder.id, store.folders[0].id);
    assert_eq!((p.stage, p.tool, p.heard), (Stage::Making, 1, NOW));
    assert_eq!(p.steps.story, "A bar. A guess. The answer.");
    assert_eq!((p.format, p.medium), (Format::Guess, Medium::Video));

    let temp = tempfile::tempdir().unwrap();
    let brief = open(&store, temp.path(), json!({"id": id}), "", NOW, 0);
    for part in [
        "a clip about the wait",
        "How long is one minute?",
        "guess",
        "Nothing is drawn yet",
    ] {
        assert!(words(&brief).contains(part), "{part}: {}", brief.text)
    }
    // Somewhere else, the product has to be named, and the names are given.
    let args = json!({"request": "x", "title": "x", "viewer": "x", "reason": "x", "form": "pick", "medium": "cards"});
    let why = text(start(
        &mut store,
        args,
        "/somewhere/else",
        "codex",
        NOW,
        sample::HOME,
    ));
    assert!(why.contains(&store.folders[1].name), "{why}");
}

#[test]
fn what_is_missing_or_unknown_is_said() {
    let mut store = store();
    let path = store.folders[0].path.clone();
    let full = json!({"request": "a", "title": "b", "viewer": "c", "reason": "d", "form": "pick", "medium": "video"});
    for (key, value, want) in [
        ("title", json!(""), "\"title\""),
        ("form", json!("essay"), "\"form\""),
        ("medium", json!("text"), "\"medium\""),
        ("title", json!("see https://example.com"), "title"),
        ("unknown", json!(1), "unknown"),
    ] {
        let mut args = full.clone();
        args[key] = value;
        let why = text(start(&mut store, args, &path, "codex", NOW, sample::HOME));
        assert!(why.contains(want), "{key}: {why}");
    }
    assert!(text(find(&store, "nothing")).contains("no piece"));
}

#[test]
fn a_proposal_is_begun_only_once_and_the_list_shows_what_waits() {
    let mut store = store();
    let all = listed(&store, "", NOW, 0);
    let offer: Offer = store.folders[2].content.offers[0].clone();
    assert!(
        all.text.contains(&offer.id) && all.text.contains("not picked"),
        "{}",
        all.text
    );
    assert!(
        !all.text.contains("How many can you clear?"),
        "posted ones are over"
    );
    let begin = |store: &mut Store| {
        start(
            store,
            json!({"proposal": offer.id}),
            "",
            "codex",
            NOW,
            sample::HOME,
        )
    };
    let (id, _) = begin(&mut store).map_err(|a| a.text).unwrap();
    assert_eq!(
        (piece(&store, &id).tool, piece(&store, &id).stage),
        (2, Stage::Making)
    );
    let again = begin(&mut store).map_err(|a| a.text).unwrap().0;
    assert_eq!(again, id);
    assert!(listed(&store, "", NOW, 0).text.contains("being made"));
}

#[test]
fn a_page_is_refused_before_it_is_drawn_when_it_cannot_work() {
    let temp = tempfile::tempdir().unwrap();
    let at = temp.path();
    let try_it = |args: Value| {
        let d: Drawing = serde_json::from_value(args).unwrap();
        drawing(at, Medium::Video, &d)
    };
    assert!(text(try_it(json!({"id": ONE}))).contains("\"html\""));
    assert!(text(try_it(json!({"id": ONE, "html": "<p>a"}))).contains("\"seconds\""));
    assert!(text(try_it(
        json!({"id": ONE, "edits": [{"find": "a", "replace": "b"}]})
    ))
    .contains("no page"));
    let out = json!({"id": ONE, "html": "<img src=\"https://example.com/a.png\">", "seconds": 12});
    assert!(text(try_it(out)).contains("network"));
    let big = "x".repeat(PAGE + 1);
    assert!(text(try_it(json!({"id": ONE, "html": big, "seconds": 12}))).contains("KB"));

    let (page, moment) = try_it(json!({"id": ONE, "html": "<p>one</p>", "seconds": 12, "numbers": [{"number": "42", "from": "counted"}, {"number": "7", "from": ""}]}))
        .map_err(|a| a.text).unwrap();
    assert_eq!(
        (page.form.kind, page.form.shape, page.form.seconds, moment),
        (Kind::Video, Shape::Tall, 12.0, None)
    );
    assert_eq!(page.proofs.len(), 1);
    drawn(at, page);
    // What is not said again stays as it was.
    let (page, _) = try_it(json!({"id": ONE, "edits": [{"find": "one", "replace": "two"}]}))
        .map_err(|a| a.text)
        .unwrap();
    assert_eq!(
        (page.html.as_str(), page.form.seconds, page.proofs.len()),
        ("<p>two</p>", 12.0, 1)
    );
    assert!(text(try_it(
        json!({"id": ONE, "edits": [{"find": "three", "replace": "x"}]})
    ))
    .contains("exactly once"));
    // Cards out of a video start with the shape of cards.
    let (page, _) = try_it(json!({"id": ONE, "html": "<section>", "kind": "cards"}))
        .map_err(|a| a.text)
        .unwrap();
    assert_eq!((page.form.shape, page.form.seconds), (Shape::Portrait, 0.0));
}

#[test]
fn nothing_is_finished_that_may_not_go_out() {
    let mut store = store();
    let id = begin(&mut store);
    let temp = tempfile::tempdir().unwrap();
    let at = temp.path();
    let end = |store: &Store, caption: &str| {
        let (folder, p) = find(store, &id).map_err(|a| a.text).unwrap();
        let f = Finishing {
            id: id.clone(),
            caption: caption.into(),
            alt: "A bar that fills up".into(),
            checks: vec!["Filmed in the real app".into(), String::new()],
        };
        ending(folder, p, at, &f, sample::HOME)
    };
    assert!(text(end(&store, "Guess.")).contains("Nothing is drawn"));
    let form = Form {
        kind: Kind::Video,
        shape: Shape::Tall,
        seconds: 12.0,
    };
    let page = Page {
        form,
        proofs: vec![Proof {
            number: "57".into(),
            from: "timed".into(),
        }],
        html: "<p>a</p>".into(),
        ..Page::default()
    };
    drawn(
        at,
        Page {
            broken: vec!["cut off".into()],
            ..page.clone()
        },
    );
    assert!(text(end(&store, "Guess.")).contains("cut off"));
    drawn(at, page);
    for (caption, want) in [
        ("", "\"caption\""),
        ("Look at https://example.com", "caption"),
        ("With @somebody", "caption"),
        ("It takes 913 seconds", "number"),
    ] {
        let why = text(end(&store, caption));
        assert!(why.contains(want), "{caption}: {why}")
    }
    let fine = end(&store, "It takes 57 seconds. What did you guess?")
        .map_err(|a| a.text)
        .unwrap();
    assert_eq!(fine.checks, ["Filmed in the real app"]);

    let made = Made {
        files: 1,
        width: 1080,
        height: 1920,
        seconds: 12,
        ..Made::default()
    };
    assert_eq!(
        done(&mut store, &id, made.clone(), fine.clone(), NOW + 60).as_deref(),
        Some("How long is one minute?")
    );
    let p = piece(&store, &id);
    assert_eq!(
        (p.stage, p.made.version, p.caption.as_str()),
        (Stage::Ready, 1, "It takes 57 seconds. What did you guess?")
    );
    assert!(store.content_waits(NOW + 60) > 0);

    // The person wants something else, and writes the words themselves.
    let product = store.folders[0].id;
    let mut act = |change: Value| {
        let change: Change = serde_json::from_value(change).unwrap();
        store
            .act(
                Action::Content {
                    id: product,
                    change,
                },
                NOW + 90,
                sample::HOME,
            )
            .unwrap()
    };
    act(json!({"do": "caption", "piece": id, "text": "My own words, 913 of them"}));
    act(json!({"do": "wish", "piece": id, "text": "start faster"}));
    let brief = open(&store, at, json!({"id": id}), "", NOW, 0);
    assert!(
        brief.text.contains("start faster") && brief.text.contains("word for word"),
        "{}",
        brief.text
    );
    heard(&mut store, &id, "claude-code", NOW + 95);
    let own = end(&store, "something else").map_err(|a| a.text).unwrap();
    assert_eq!(own.caption, "My own words, 913 of them");
    done(&mut store, &id, made, own, NOW + 120);
    let p = piece(&store, &id);
    assert_eq!((p.made.version, p.open_wishes().count()), (2, 0));
}

#[test]
fn only_what_was_made_is_handed_on_and_the_rest_is_swept() {
    let mut store = store();
    let id = begin(&mut store);
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    let at = folder(home, &id).unwrap();
    fs::create_dir_all(at.join("made")).unwrap();
    for file in ["made/video.mp4", "made/1.jpg", "page.html"] {
        fs::write(at.join(file), "x").unwrap()
    }
    assert_eq!(files(&at, piece(&store, &id)), [at.join("made/video.mp4")]);

    let offer = store.folders[2].content.offers[0].id.clone();
    fs::write(cover(home, &offer).unwrap(), "x").unwrap();
    let gone = folder(home, ONE).unwrap();
    fs::create_dir_all(&gone).unwrap();
    fs::write(cover(home, "fedcba9876543210").unwrap(), "x").unwrap();
    fs::write(home.join("notes.txt"), "the person's own").unwrap();
    sweep(home, &store);
    assert!(
        at.exists() && cover(home, &offer).unwrap().exists() && home.join("notes.txt").exists()
    );
    assert!(!gone.exists() && !cover(home, "fedcba9876543210").unwrap().exists());
    for no in ["..", "", "../../etc", "0123", "0123456789abcdefg"] {
        assert!(folder(home, no).is_none(), "{no}")
    }
}

#[test]
fn every_tool_is_described_and_only_two_change_nothing() {
    for name in TOOLS {
        let (about, properties, needed) = spec(name).unwrap();
        assert!(about.len() > 40);
        for key in needed.as_array().unwrap() {
            assert!(
                properties[key.as_str().unwrap()].is_object(),
                "{name}: {key}"
            )
        }
    }
    assert!(spec("content_post").is_none());
    assert_eq!(TOOLS.iter().filter(|t| reads(t)).count(), 2);
    assert!(words(&guide(json!({"language": "ko"}))).contains("content_open"));
    assert!(guide(json!({"other": 1})).failed);
    // Posting is the person's alone, and the guide says so.
    assert!(HOW.contains("You never post anything"));
}

/// The whole way the tool goes, with a real browser and no window.
#[test]
fn a_piece_is_filmed_drawn_and_finished() {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"));
    let Some(program) = home.and_then(|h| studio::find(Path::new(&h))) else {
        println!("SKIPPED: no browser on this computer");
        return;
    };
    let mut store = store();
    let id = begin(&mut store);
    let temp = tempfile::tempdir().unwrap();
    let at = temp.path();
    // A picture from this computer, and one that is no picture.
    let png = include_bytes!("../../icons/128x128.png");
    fs::write(at.join("shot.png"), png).unwrap();
    fs::write(at.join("notes.txt"), "secret").unwrap();
    let give = |name: &str, path: &Path| {
        add(
            &program,
            at,
            &Adding {
                id: ONE.into(),
                name: name.into(),
                path: path.to_string_lossy().into(),
                story: String::new(),
            },
        )
    };
    let (clip, said) = give("shot", &at.join("shot.png"))
        .map_err(|a| a.text)
        .unwrap();
    assert!(!clip && said.pictures.len() == 1);
    assert!(text(give("notes", &at.join("notes.txt"))).contains("recording"));
    assert!(text(give("gone", &at.join("gone.png"))).contains("no such file"));
    assert!(text(give("Bad Name", &at.join("shot.png"))).contains("\"name\""));

    let html = r#"<!doctype html><style>body{margin:0;background:#fff;color:#111;font-family:system-ui}h1{position:absolute;left:80px;top:200px;font-size:100px;margin:0}img{position:absolute;left:80px;top:500px;width:500px}</style><h1>57 seconds or 913?</h1><img src="/media/shot">"#;
    let first: Drawing =
        serde_json::from_value(json!({"id": id, "html": html, "kind": "picture"})).unwrap();
    let show = |d: &Drawing| {
        let (page, moment) = drawing(at, Medium::Picture, d).map_err(|a| a.text).unwrap();
        let (folder, p) = find(&store, &id).map_err(|a| a.text).unwrap();
        draw(&program, at, page, moment, |texts, proofs| {
            folder
                .unproved(p, texts, proofs)
                .into_iter()
                .map(str::to_owned)
                .collect()
        })
    };
    // Numbers nobody explained hold it back until they are explained.
    let said = show(&first);
    assert!(
        said.text.contains("913") && said.pictures.len() == 1,
        "{}",
        said.text
    );
    assert!(!page(at).unwrap().broken.is_empty());
    let told: Drawing = serde_json::from_value(json!({"id": id, "edits": [{"find": "or 913?", "replace": "or 913"}], "numbers": [{"number": "57", "from": "timed"}, {"number": "913", "from": "the wrong answer of the question"}]})).unwrap();
    let said = show(&told);
    let page = page(at).unwrap();
    assert!(page.broken.is_empty(), "{}", said.text);
    let made = make(&program, at, &page, &|_| true).unwrap();
    assert_eq!((made.files, made.width, made.height), (1, 1080, 1350));
    let p = Piece {
        medium: Medium::Picture,
        made,
        ..Piece::default()
    };
    assert_eq!(files(at, &p).len(), 1);
    let _ = Out::default();
}
