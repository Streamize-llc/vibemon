//! The whole way with a real browser and without a window: a small product is
//! served on this computer, filmed, put into a piece, looked over and made
//! into files, and the video is read back. Where no browser is installed
//! there is nothing to try; `VIBEMON_NEEDS_BROWSER` makes that a failure.
use std::{
    io::{Read, Write},
    net::TcpListener,
    path::{Path, PathBuf},
    time::Instant,
};
use vibemon_studio::{
    clips, draw, film, glance, make, media, picture, shrink, still, take, Form, Kind, Screen,
    Shape, Shoot, Sound, Step,
};

const SHOP: &str = r#"<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width">
<style>body{margin:0;font:600 24px system-ui;background:#123;color:#fff}button{font:inherit;padding:24px;margin:24px}
#n{font-size:96px;margin:24px}#b{width:80px;height:80px;background:#fd5;position:relative;left:0;animation:go 1s infinite alternate}
@keyframes go{to{left:200px}}</style><p id=n>0</p><button onclick="n.textContent=+n.textContent+1">Jump</button><div id=b></div>"#;
const VIDEO: &str = r#"<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#151c24;color:#fff;font-family:system-ui}
h1{position:absolute;left:80px;top:200px;margin:0;font-size:110px;line-height:1.15}
.box{position:absolute;left:190px;top:620px;width:700px;height:900px;overflow:hidden}.box img{width:100%}
b{position:absolute;left:80px;top:1540px;font-size:72px;animation:in .4s 1.2s both}@keyframes in{from{opacity:0}}
</style><h1>How high<br>can it jump?</h1><div class=box><img data-clip="jump" data-at="0" data-from="0"></div><b>42 meters</b>
<script>window.sound=s=>{s.pop(0.2);s.hit(1.2);s.pad(0,3,[196,294])}</script>"#;
const CARDS: &str = r#"<!doctype html><meta charset="utf-8"><style>body{margin:0;font-family:system-ui}
section{width:1080px;height:1350px;background:#fff;color:#111;position:relative}h1{position:absolute;left:80px;top:300px;font-size:110px;margin:0}
img{position:absolute;left:80px;top:600px;width:600px}</style>
<section><h1>One</h1><img src="/media/shot"></section><section style="background:#143;color:#fff"><h1>Two</h1></section>"#;

fn browser() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))?;
    let found = vibemon_studio::find(Path::new(&home));
    assert!(
        found.is_some() || std::env::var_os("VIBEMON_NEEDS_BROWSER").is_none(),
        "no browser was found"
    );
    if found.is_none() {
        println!("SKIPPED: no browser on this computer")
    }
    found
}
/// The product, on a port of its own.
fn shop() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}/", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut stream = stream;
            let _ = stream.read(&mut [0; 4096]);
            let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{SHOP}", SHOP.len());
        }
    });
    address
}

#[test]
fn a_product_is_filmed_and_becomes_a_video() {
    let Some(program) = browser() else { return };
    let (temp, began) = (tempfile::tempdir().unwrap(), Instant::now());
    let at = temp.path();
    let step = |f: fn(&mut Step)| {
        let mut s = Step::default();
        f(&mut s);
        s
    };
    let shoot = Shoot {
        address: shop(),
        screen: Screen::Phone,
        before: Some("document.title = 'ready'".into()),
        steps: vec![
            step(|s| s.click = Some("Jump".into())),
            step(|s| s.wait = Some(0.8)),
            step(|s| s.click = Some("button".into())),
            step(|s| s.wait = Some(0.6)),
        ],
    };
    let clip = film(&program, &shoot, &at.join("clips/jump")).unwrap();
    println!("filmed {:?}: {clip:?}", began.elapsed());
    assert!(clip.seconds > 1.4 && clip.times.len() > 10, "{clip:?}");
    assert_eq!(clip.marks.len(), 2);
    assert!(clip
        .marks
        .iter()
        .all(|m| m.x.is_some_and(|x| x > 0.0 && x < 0.6)));
    assert_eq!(clips(at).len(), 1);
    assert!(picture(&glance(&program, at, "jump").unwrap()).is_some());

    let form = Form {
        kind: Kind::Video,
        shape: Shape::Tall,
        seconds: 3.0,
    };
    let drawn = draw(&program, at, VIDEO, &form, None).unwrap();
    println!(
        "drawn {:?}: {:?} {:?}",
        began.elapsed(),
        drawn.faults,
        drawn.words
    );
    assert!(drawn.words.iter().any(|w| w == "42 meters"));
    assert!(
        drawn
            .faults
            .iter()
            .all(|f| !matches!(f.kind.as_str(), "blank" | "cut" | "missing" | "overlap")),
        "{:?}",
        drawn.faults
    );
    let sounds = drawn.sound != Sound::Browser;
    assert!(!sounds || drawn.sound == Sound::Yes);
    // One moment, large.
    let one = draw(&program, at, VIDEO, &form, Some(1.0)).unwrap();
    assert!(picture(&one.sheet).is_some() && one.faults.is_empty());

    let made = make(&program, at, VIDEO, &form, &|_| true).unwrap();
    println!("made {:?}", began.elapsed());
    let video = std::fs::read(&made.files[0]).unwrap();
    assert_eq!(&video[4..8], b"ftyp");
    assert_eq!(made.sound, drawn.sound);
    assert_eq!(
        picture(&std::fs::read(&made.cover).unwrap()),
        Some("image/jpeg")
    );
    // A player can read it: it is taken in again as a recording.
    let back = take(&program, &made.files[0], &at.join("clips/back")).unwrap();
    println!(
        "read back {:?}: {}x{} {}",
        began.elapsed(),
        back.width,
        back.height,
        back.seconds
    );
    assert!((back.seconds - 3.0).abs() < 0.2, "{}", back.seconds);
    assert!(back.height > back.width && back.times.len() > 20);
    // Somebody who changes their mind ends it.
    assert!(make(&program, at, VIDEO, &form, &|_| false).is_err());
}

#[test]
fn cards_and_pictures_are_made() {
    let Some(program) = browser() else { return };
    let temp = tempfile::tempdir().unwrap();
    let at = temp.path();
    let shot = still(&program, &shop(), Screen::Phone).unwrap();
    assert_eq!(picture(&shot), Some("image/jpeg"));
    std::fs::create_dir_all(at.join("media")).unwrap();
    std::fs::write(at.join("media/shot"), &shot).unwrap();
    assert_eq!(media(at), ["shot"]);
    assert!(picture(&glance(&program, at, "shot").unwrap()).is_some());
    let small = shrink(&program, &shot, 300).unwrap();
    assert!(picture(&small) == Some("image/jpeg") && small.len() < shot.len());
    assert!(shrink(&program, b"not a picture", 300).is_err());

    let form = Form {
        kind: Kind::Cards,
        shape: Shape::Portrait,
        seconds: 0.0,
    };
    let drawn = draw(&program, at, CARDS, &form, None).unwrap();
    assert_eq!(
        (drawn.cards, drawn.words.len()),
        (2, 2),
        "{:?}",
        drawn.words
    );
    let made = make(&program, at, CARDS, &form, &|_| true).unwrap();
    assert_eq!(made.files.len(), 2);
    // A picture that is not there, and words that leave the picture.
    let bad = CARDS
        .replace("/media/shot", "/media/gone")
        .replace("left:80px;top:300px", "left:980px;top:300px");
    let faults = draw(&program, at, &bad, &form, None).unwrap().faults;
    for kind in ["missing", "cut"] {
        assert!(faults.iter().any(|f| f.kind == kind), "{kind}: {faults:?}")
    }
    // A mistake in the page is told in its own words.
    let why = draw(
        &program,
        at,
        "<section>1</section><section>2</section><script>nope()</script>",
        &form,
        None,
    )
    .unwrap_err();
    assert!(why.to_string().contains("nope"), "{why}");
}
