//! Draws a piece: a page with its own clock, looked at moment after moment.
//! First a sheet of it with what is wrong, as often as its maker likes, and
//! at the end the file that is posted.
use crate::{
    browser::{decoded, Serve},
    film::Film,
    lost,
    mp4::{self, Track},
    wrong, Browser, Result, Served, Size, Tab, Trouble,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc, Arc,
    },
    time::Duration,
};

const HOST: &str = "http://piece.localhost";
const HELPER: &str = include_str!("../assets/piece.js");
const DESK: &str = include_str!("../assets/desk.html");
pub const FPS: u32 = 30;
/// Long enough for a story and short enough to be watched to its end.
pub const SECONDS: std::ops::RangeInclusive<f64> = 3.0..=60.0;
pub const CARDS: usize = 10;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    #[default]
    Video,
    Picture,
    Cards,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shape {
    #[default]
    Tall,
    Portrait,
    Square,
    Wide,
}
impl Shape {
    pub fn size(self) -> (u32, u32) {
        match self {
            Self::Tall => (1080, 1920),
            Self::Portrait => (1080, 1350),
            Self::Square => (1080, 1080),
            Self::Wide => (1920, 1080),
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Form {
    pub kind: Kind,
    pub shape: Shape,
    /// How long a video is. The others have no length.
    pub seconds: f64,
}
impl Form {
    fn check(&self) -> Result<()> {
        if self.kind == Kind::Video && !SECONDS.contains(&self.seconds) {
            return Err(wrong("A video is 3 to 60 seconds long. 10 to 25 is best."));
        }
        if self.kind != Kind::Video && self.shape == Shape::Tall {
            return Err(wrong(
                "Pictures and cards are portrait, square or wide. Feeds cut a tall one off.",
            ));
        }
        Ok(())
    }
}
/// Something in a piece that a viewer could not read or see.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fault {
    pub kind: String,
    pub text: String,
    pub at: f64,
    #[serde(default)]
    pub amount: f64,
}
/// Small pictures of a piece side by side, with their times.
#[derive(Clone, Debug, PartialEq)]
pub struct Drawn {
    /// A PNG.
    pub sheet: Vec<u8>,
    pub faults: Vec<Fault>,
    /// Every line of text that was seen in it.
    pub words: Vec<String>,
    pub cards: usize,
    pub sound: Sound,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sound {
    Yes,
    /// The piece makes none.
    #[default]
    None,
    /// It should make some and nothing is heard.
    Silent,
    /// The browser here cannot put sound into a video.
    Browser,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Made {
    /// What is posted, in order.
    pub files: Vec<PathBuf>,
    /// A picture that stands for it in lists.
    pub cover: PathBuf,
    pub sound: Sound,
}

/// A name for something a piece uses, which is also the name of its file.
pub fn named(name: &str) -> bool {
    (1..=40).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}
/// What a picture is, by its first bytes.
pub fn picture(data: &[u8]) -> Option<&'static str> {
    match data {
        [0x89, b'P', b'N', b'G', ..] => Some("image/png"),
        [0xff, 0xd8, 0xff, ..] => Some("image/jpeg"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("image/webp"),
        _ => None,
    }
}

/// The clips in a piece's folder.
pub fn clips(folder: &Path) -> BTreeMap<String, Film> {
    let Ok(all) = fs::read_dir(folder.join("clips")) else {
        return BTreeMap::new();
    };
    all.flatten()
        .filter_map(|dir| {
            let name = dir.file_name().into_string().ok().filter(|n| named(n))?;
            let text = fs::read(dir.path().join("clip.json")).ok()?;
            Some((name, serde_json::from_slice(&text).ok()?))
        })
        .collect()
}
/// The pictures in it: everything else that was given to it.
pub fn media(folder: &Path) -> Vec<String> {
    let mut all: Vec<String> = fs::read_dir(folder.join("media"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|f| f.file_name().into_string().ok())
        .filter(|n| named(n))
        .collect();
    all.sort();
    all
}

fn document(page: &str, form: &Form, clips: &BTreeMap<String, Film>) -> String {
    let (w, h) = form.shape.size();
    let films: serde_json::Map<String, Value> = clips
        .iter()
        .map(|(name, f)| {
            (
                name.clone(),
                json!({ "times": f.times, "seconds": f.seconds }),
            )
        })
        .collect();
    let has = json!({ "kind": form.kind, "fps": FPS, "seconds": form.seconds, "clips": films })
        .to_string()
        // Nothing in it may end the script it stands in.
        .replace('<', "\\u003c");
    let head = format!(
        "<meta charset=\"utf-8\"><style>*,*::before,*::after{{box-sizing:border-box;pointer-events:auto!important}}html,body{{margin:0;width:{w}px;height:{h}px;overflow:hidden}}body{{position:relative;background:#fff;color:#111;font-family:Pretendard,'SF Pro Display','Apple SD Gothic Neo','Segoe UI','Malgun Gothic',sans-serif;word-break:keep-all;-webkit-font-smoothing:antialiased}}section{{position:absolute;inset:0;overflow:hidden}}[hidden]{{display:none!important}}img{{display:block}}</style><script>{}</script>",
        HELPER.replace("/*HAS*/ {}", &has)
    );
    // Before anything of its own, wherever its head begins.
    let lower = page.to_ascii_lowercase();
    let at = ["<head>", "<html>", "<!doctype html>"]
        .iter()
        .find_map(|tag| lower.find(tag).map(|i| i + tag.len()))
        .unwrap_or(0);
    let start = if lower.contains("<!doctype") {
        ""
    } else {
        "<!doctype html>"
    };
    format!("{start}{}{head}{}", &page[..at], &page[at..])
}

fn serve(folder: &Path, html: String) -> Serve {
    let folder = folder.to_owned();
    Arc::new(move |address: &str| {
        let path = address.strip_prefix(HOST)?.split(['?', '#']).next()?;
        if path == "/" {
            return Some(Served {
                kind: "text/html; charset=utf-8",
                data: html.clone().into_bytes(),
            });
        }
        let mut parts = path.strip_prefix('/')?.split('/');
        let (first, name, rest) = (parts.next()?, parts.next()?, parts.next());
        if parts.next().is_some() || !named(name) {
            return None;
        }
        let file = match (first, rest) {
            ("media", None) => folder.join("media").join(name),
            ("clip", Some(n)) => {
                let n: u32 = n.strip_suffix(".jpg")?.parse().ok()?;
                folder.join("clips").join(name).join(format!("{n}.jpg"))
            }
            _ => return None,
        };
        let data = fs::read(file).ok()?;
        Some(Served {
            kind: picture(&data)?,
            data,
        })
    })
}
/// Answers what the desk asks for besides itself, by path.
pub(crate) type More = Arc<dyn Fn(&str) -> Option<Served> + Send + Sync>;
/// The page that puts pictures together.
pub(crate) fn desk(browser: &Browser, more: More) -> Result<Tab> {
    let size = Size {
        width: 400,
        height: 300,
        sharp: 1.0,
        phone: false,
    };
    let serve: Serve = Arc::new(move |address: &str| match address.strip_prefix(HOST)? {
        "/" => Some(Served {
            kind: "text/html; charset=utf-8",
            data: DESK.into(),
        }),
        path => more(path),
    });
    let tab = browser.tab(size, Some(serve))?;
    tab.open(&format!("{HOST}/"), Duration::from_secs(20))?;
    Ok(tab)
}
fn opened(browser: &Browser, serve: &Serve, form: &Form) -> Result<Tab> {
    let (width, height) = form.shape.size();
    let size = Size {
        width,
        height,
        sharp: 1.0,
        phone: false,
    };
    let tab = browser.tab(size, Some(serve.clone()))?;
    tab.open(&format!("{HOST}/"), Duration::from_secs(20))?;
    Ok(tab)
}
/// What its scripts said went wrong, as something its maker can act on.
fn broken(tab: &Tab) -> Result<()> {
    let said = tab.errors();
    if said.is_empty() {
        return Ok(());
    }
    Err(wrong(format!(
        "The page's own script stopped: {}",
        said.join("; ")
    )))
}

/// The moments a maker sees of a piece, spread over all of it.
fn moments(form: &Form, cards: usize) -> Vec<f64> {
    match form.kind {
        Kind::Picture => vec![0.0],
        Kind::Cards => (0..cards).map(|n| n as f64).collect(),
        Kind::Video => {
            let gap = (form.seconds / 32.0).max(0.4);
            let count = (form.seconds / gap).floor() as usize;
            (0..=count)
                .map(|n| (n as f64 * gap).min(form.seconds - 0.04))
                .collect()
        }
    }
}

/// Goes through a piece quickly and says what is wrong with it. With `at`,
/// only that one moment is drawn, large.
pub fn draw(
    program: &Path,
    folder: &Path,
    page: &str,
    form: &Form,
    at: Option<f64>,
) -> Result<Drawn> {
    form.check()?;
    let browser = Browser::start(program, None)?;
    let serve = serve(folder, document(page, form, &clips(folder)));
    let tab = opened(&browser, &serve, form)?;
    broken(&tab)?;
    let cards = count(&tab, form)?;
    let desk = desk(&browser, Arc::new(|_| None))?;
    if let Some(at) = at {
        let last = if form.kind == Kind::Video {
            form.seconds - 0.04
        } else {
            cards.max(1) as f64 - 1.0
        };
        let at = at.clamp(0.0, last);
        tab.eval(&format!("__piece.to({at})"))?;
        broken(&tab)?;
        put(&desk, &tab.picture(92)?, &label(form, at), true)?;
        let wide = form.shape.size().0.min(1080);
        return Ok(Drawn {
            sheet: decoded(&desk.eval(&format!("sheet(1,{wide})"))?)?,
            faults: Vec::new(),
            words: Vec::new(),
            cards,
            sound: Sound::None,
        });
    }
    let all = moments(form, cards);
    // Of a long row the sheet shows twelve, and the first and last always.
    let shown = |n: usize| all.len() <= 12 || (0..12).any(|k| (k * (all.len() - 1) + 5) / 11 == n);
    let mut faults: Vec<Fault> = Vec::new();
    let mut still = 0.0;
    for (n, at) in all.iter().enumerate() {
        tab.eval(&format!("__piece.to({at})"))?;
        broken(&tab)?;
        let gap = all.get(1).copied().unwrap_or(1.0);
        tab.eval(&format!("__piece.look({at},{gap})"))?;
        let seen = put(&desk, &tab.picture(88)?, &label(form, *at), shown(n))?;
        let fault = |kind: &str, amount: f64| Fault {
            kind: kind.into(),
            text: String::new(),
            at: *at,
            amount,
        };
        if seen["flat"] == true && !faults.iter().any(|f| f.kind == "blank") {
            faults.push(fault("blank", 0.0))
        }
        if form.kind == Kind::Video && n > 0 {
            still = if seen["moved"].as_f64().unwrap_or(99.0) < 4.0 {
                still + gap
            } else {
                0.0
            };
            if still > 2.6 && !faults.iter().any(|f| f.kind == "still") {
                faults.push(fault("still", still))
            }
        }
    }
    let more: Vec<Fault> = serde_json::from_value(tab.eval("__piece.report()")?).map_err(lost)?;
    faults.extend(more);
    let words = serde_json::from_value(tab.eval("__piece.words()")?).map_err(lost)?;
    let (w, h) = form.shape.size();
    let cells = all.iter().enumerate().filter(|(n, _)| shown(*n)).count();
    let across = match (w * 10 / h, cells) {
        (_, 1) => 1,
        (0..=7, n) => n.min(6),
        (8..=11, n) => n.min(4),
        (_, n) => n.min(3),
    };
    let wide = if cells == 1 {
        w.min(1200)
    } else {
        1540.min(across as u32 * 520)
    };
    let sheet = decoded(&desk.eval(&format!("sheet({across},{wide})"))?)?;
    let sound = match form.kind {
        Kind::Video => hear(&tab)?.1,
        _ => Sound::None,
    };
    Ok(Drawn {
        sheet,
        faults,
        words,
        cards,
        sound,
    })
}
/// A picture as a JPEG that is at most `wide` across.
pub fn shrink(program: &Path, data: &[u8], wide: u32) -> Result<Vec<u8>> {
    if picture(data).is_none() {
        return Err(wrong("That is not a PNG, JPEG or WebP picture."));
    }
    let browser = Browser::start(program, None)?;
    let desk = desk(&browser, Arc::new(|_| None))?;
    decoded(&desk.eval(&format!("shrink(\"{}\",{wide})", STANDARD.encode(data)))?)
}
/// What a piece has to work with, at a glance: twelve moments of a clip with
/// their times, or a picture as it is. A PNG.
pub fn glance(program: &Path, folder: &Path, name: &str) -> Result<Vec<u8>> {
    if !named(name) {
        return Err(wrong(format!("\"{name}\" is not a name of anything here.")));
    }
    let browser = Browser::start(program, None)?;
    let desk = desk(&browser, Arc::new(|_| None))?;
    let Some(film) = clips(folder).remove(name) else {
        let data = fs::read(folder.join("media").join(name))
            .map_err(|_| wrong(format!("There is nothing called \"{name}\" here.")))?;
        put(&desk, &data, name, true)?;
        return decoded(&desk.eval("sheet(1,900)")?);
    };
    let last = film.times.len().saturating_sub(1);
    let count = film.times.len().min(12);
    for n in 0..count {
        let at = if count > 1 { n * last / (count - 1) } else { 0 };
        let data =
            fs::read(folder.join("clips").join(name).join(format!("{at}.jpg"))).map_err(lost)?;
        put(&desk, &data, &format!("{:.1} s", film.times[at]), true)?;
    }
    let across = if film.width > film.height { 3 } else { 6 }.min(count.max(1));
    decoded(&desk.eval(&format!("sheet({across},1540)"))?)
}
fn label(form: &Form, at: f64) -> String {
    match form.kind {
        Kind::Video => format!("{at:.1} s"),
        Kind::Picture => String::new(),
        Kind::Cards => format!("{}", at as usize + 1),
    }
}
fn count(tab: &Tab, form: &Form) -> Result<usize> {
    if form.kind != Kind::Cards {
        return Ok(0);
    }
    match tab.eval("__piece.cards()")?.as_u64().unwrap_or_default() as usize {
        n @ 2..=CARDS => Ok(n),
        _ => Err(wrong(
            "Cards are 2 to 10 <section> elements, one for each card.",
        )),
    }
}
fn put(desk: &Tab, picture: &[u8], label: &str, keep: bool) -> Result<Value> {
    let data = STANDARD.encode(picture);
    desk.eval(&format!("put(\"{data}\",{},{keep})", json!(label)))
}
fn hear(tab: &Tab) -> Result<(Option<Track>, Sound)> {
    let heard = tab.eval("__piece.hear()")?;
    broken(tab)?;
    match heard["none"].as_str() {
        Some("silent") => return Ok((None, Sound::Silent)),
        Some("browser") => return Ok((None, Sound::Browser)),
        Some(_) => return Ok((None, Sound::None)),
        None => {}
    }
    let track = Track {
        data: decoded(&heard["data"])?,
        sizes: numbers(&heard["sizes"]),
        keys: Vec::new(),
        setup: decoded(&heard["setup"])?,
    };
    Ok((Some(track), Sound::Yes))
}
fn numbers(list: &Value) -> Vec<u32> {
    list.as_array()
        .into_iter()
        .flatten()
        .filter_map(|n| n.as_u64().map(|n| n as u32))
        .collect()
}

/// Makes the file that is posted. `went` hears how far it is, from 0 to 1,
/// and can end it by saying no.
pub fn make(
    program: &Path,
    folder: &Path,
    page: &str,
    form: &Form,
    went: &(dyn Fn(f64) -> bool + Sync),
) -> Result<Made> {
    form.check()?;
    let out = folder.join("made");
    fs::create_dir_all(&out).map_err(lost)?;
    let browser = Browser::start(program, None)?;
    let serve = serve(folder, document(page, form, &clips(folder)));
    let write = |name: &str, data: &[u8]| {
        let (part, file) = (out.join(format!(".{name}.new")), out.join(name));
        fs::write(&part, data)
            .and_then(|()| fs::rename(&part, &file))
            .map_err(lost)?;
        Ok::<_, Trouble>(file)
    };
    if form.kind != Kind::Video {
        let tab = opened(&browser, &serve, form)?;
        broken(&tab)?;
        let cards = count(&tab, form)?.max(1);
        let mut files = Vec::new();
        for n in 0..cards {
            tab.eval(&format!("__piece.to({n})"))?;
            broken(&tab)?;
            files.push(write(&format!("{}.jpg", n + 1), &tab.picture(95)?)?);
            went((n + 1) as f64 / cards as f64);
        }
        return Ok(Made {
            cover: files[0].clone(),
            files,
            sound: Sound::None,
        });
    }
    let (cover, video, track, sound) = match reel(&browser, &serve, form, "quality", went) {
        // Some encoders hand pictures over out of order when they may take
        // their time. Then they may not.
        Err(Trouble::Wrong(why)) if why.contains("order") => {
            reel(&browser, &serve, form, "realtime", went)?
        }
        made => made?,
    };
    let (width, height) = form.shape.size();
    let picture = mp4::Picture {
        width: width as u16,
        height: height as u16,
        fps: FPS,
    };
    let file = write("video.mp4", &mp4::file(picture, &video, track.as_ref()))?;
    Ok(Made {
        files: vec![file],
        cover: write("cover.jpg", &cover)?,
        sound,
    })
}

type Reel = (Vec<u8>, Track, Option<Track>, Sound);
fn reel(
    browser: &Browser,
    serve: &Serve,
    form: &Form,
    mode: &str,
    went: &(dyn Fn(f64) -> bool + Sync),
) -> Result<Reel> {
    let (width, height) = form.shape.size();
    let frames = (form.seconds * f64::from(FPS)).round() as usize;
    let desk = desk(browser, Arc::new(|_| None))?;
    let how = desk.eval(&format!("begin({width},{height},{FPS},9000000,\"{mode}\")"))?;
    if how["none"] == true {
        return Err(wrong(
            "The browser on this computer cannot make a video. An up to date Chrome or Edge can.",
        ));
    }
    // Several pages draw at once, each every so many pictures, and the
    // pictures are put in order again here.
    let hands = std::thread::available_parallelism()
        .map_or(2, |n| n.get() / 3)
        .clamp(1, 4);
    let (next, done) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let (send, hear_all) = mpsc::sync_channel::<(usize, Result<Vec<u8>>)>(hands * 4);
    let mut cover = Vec::new();
    std::thread::scope(|all| {
        for _ in 0..hands {
            let (send, next, done) = (send.clone(), &next, &done);
            all.spawn(move || {
                let tab = opened(browser, serve, form);
                loop {
                    let n = next.fetch_add(1, Ordering::Relaxed);
                    if n >= frames || done.load(Ordering::Relaxed) > frames {
                        return;
                    }
                    let shot = tab.as_ref().map_err(Clone::clone).and_then(|tab| {
                        tab.eval(&format!("__piece.to({})", n as f64 / f64::from(FPS)))?;
                        broken(tab)?;
                        tab.picture(94)
                    });
                    let bad = shot.is_err();
                    if send.send((n, shot)).is_err() || bad {
                        return;
                    }
                }
            });
        }
        drop(send);
        let result = (|| {
            let mut early = BTreeMap::new();
            let mut at = 0;
            while at < frames {
                let (n, shot) = hear_all.recv().map_err(|_| lost("it closed"))?;
                early.insert(n, shot?);
                while let Some(shot) = early.remove(&at) {
                    desk.eval(&format!("add(\"{}\")", STANDARD.encode(&shot)))?;
                    // The opening has to stop a thumb, so it is the cover too.
                    if at == (FPS as usize / 2).min(frames - 1) {
                        cover = shot
                    }
                    at += 1;
                    if !went(at as f64 / frames as f64 * 0.97) {
                        return Err(wrong("It was stopped."));
                    }
                }
            }
            Ok(())
        })();
        // Whoever still draws stops, whatever came of it.
        done.store(usize::MAX, Ordering::Relaxed);
        drop(hear_all);
        result
    })?;
    let about = desk.eval("end()")?;
    let size = about["size"].as_u64().unwrap_or_default() as usize;
    const PART: usize = 6 * 1024 * 1024;
    let mut data = Vec::with_capacity(size);
    while data.len() < size {
        data.extend(decoded(
            &desk.eval(&format!("part({},{PART})", data.len()))?,
        )?)
    }
    let video = Track {
        data,
        sizes: numbers(&about["sizes"]),
        keys: numbers(&about["keys"]),
        setup: decoded(&about["setup"])?,
    };
    if video.sizes.len() != frames {
        return Err(lost("it lost pictures of the video"));
    }
    let tab = opened(browser, serve, form)?;
    let (track, sound) = hear(&tab)?;
    went(1.0);
    Ok((cover, video, track, sound))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_helper_stands_before_the_piece() {
        let form = Form {
            seconds: 5.0,
            ..Default::default()
        };
        for page in [
            "<p>a</p>",
            "<!DOCTYPE html><html><head><title>x</title></head><body>a</body></html>",
            "<html lang=\"ko\"><head><script>1</script></head></html>",
        ] {
            let whole = document(page, &form, &BTreeMap::new());
            assert!(
                whole.to_ascii_lowercase().starts_with("<!doctype html>"),
                "{whole}"
            );
            let helper = whole.find("__piece").unwrap();
            assert!(whole.find("<script>1").is_none_or(|own| own > helper));
            assert!(whole.contains("\"kind\":\"video\""));
        }
    }
    #[test]
    fn only_what_is_in_its_folder_is_served() {
        let temp = tempfile::tempdir().unwrap();
        let png = [0x89, b'P', b'N', b'G', 1, 2];
        fs::create_dir_all(temp.path().join("media")).unwrap();
        fs::write(temp.path().join("media/shop"), png).unwrap();
        fs::write(temp.path().join("media/notes"), "text").unwrap();
        fs::write(temp.path().join("secret"), png).unwrap();
        let serve = serve(temp.path(), "<p>".into());
        let get = |path: &str| serve(&format!("{HOST}{path}")).map(|s| s.kind);
        assert_eq!(get("/media/shop"), Some("image/png"));
        for no in [
            "/media/notes",
            "/media/../secret",
            "/media/%2e%2e/secret",
            "/secret",
            "/clip/a/../0.jpg",
            "/media/none",
        ] {
            assert_eq!(get(no), None, "{no}");
        }
        assert!(serve("https://example.com/media/shop").is_none());
        assert_eq!(media(temp.path()), ["notes", "shop"]);
    }
    #[test]
    fn a_form_that_no_feed_shows_whole_is_refused() {
        let form = |kind, shape, seconds| {
            Form {
                kind,
                shape,
                seconds,
            }
            .check()
            .is_ok()
        };
        assert!(form(Kind::Video, Shape::Tall, 15.0));
        assert!(!form(Kind::Video, Shape::Tall, 90.0));
        assert!(!form(Kind::Cards, Shape::Tall, 0.0));
        assert!(form(Kind::Cards, Shape::Portrait, 0.0));
    }
    #[test]
    fn moments_go_from_the_first_to_the_last() {
        let form = Form {
            seconds: 15.0,
            ..Default::default()
        };
        let all = moments(&form, 0);
        assert_eq!(all[0], 0.0);
        assert!(all.windows(2).all(|w| w[0] < w[1]) && *all.last().unwrap() > 14.5);
    }
}
