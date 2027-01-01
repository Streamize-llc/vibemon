//! Films a product as a viewer would use it: a page is opened, the steps are
//! done one after another, and each picture of it is kept with the time it
//! came at.
use crate::{browser::decoded, lost, wrong, Browser, Result, Served, Size, Tab};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    fs,
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};

/// Longer than any scene is. What is filmed for longer is mostly waiting.
pub const LONGEST: f64 = 40.0;
const LOAD: Duration = Duration::from_secs(25);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Screen {
    #[default]
    Phone,
    Desktop,
    Square,
}
impl Screen {
    fn size(self) -> Size {
        let (width, height, sharp) = match self {
            Self::Phone => (390, 844, 2.75),
            Self::Desktop => (1280, 800, 1.5),
            Self::Square => (900, 900, 1.5),
        };
        Size {
            width,
            height,
            sharp,
            phone: self == Self::Phone,
        }
    }
}

/// One thing a person would do. Exactly one of them is given.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Step {
    /// Seconds to let it run.
    pub wait: Option<f64>,
    /// A CSS selector, or the words on what is pressed.
    pub click: Option<String>,
    /// Typed where the cursor is, letter by letter.
    pub r#type: Option<String>,
    /// A key, such as Enter or ArrowLeft.
    pub press: Option<String>,
    /// How far down in pixels, or up when it is less than nothing.
    pub scroll: Option<f64>,
    /// Another address.
    pub go: Option<String>,
    /// Something to run in the page, for what no finger can do.
    pub run: Option<String>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Shoot {
    pub address: String,
    pub screen: Screen,
    pub steps: Vec<Step>,
    /// Filming begins once the page is open and this has run.
    pub before: Option<String>,
}
/// When something was done, and where on the picture, from 0 to 1.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Mark {
    pub at: f64,
    pub what: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<f64>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Film {
    pub width: u32,
    pub height: u32,
    pub seconds: f64,
    /// When each picture came.
    pub times: Vec<f64>,
    pub marks: Vec<Mark>,
}

/// What may be opened: a product that runs on this computer, or a page that
/// anybody can open.
fn address(text: &str) -> Result<String> {
    let url = url::Url::parse(text.trim()).map_err(|_| {
        wrong(format!(
            "\"{text}\" is not an address. Give it whole, such as http://localhost:3000/."
        ))
    })?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
        return Err(wrong("Only http and https addresses can be filmed. Serve the files of a product on localhost first."));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(wrong("An address with a password in it is not opened."));
    }
    Ok(url.into())
}

/// One photograph of a page, as a JPEG, once it had time to settle.
pub fn still(program: &Path, page: &str, screen: Screen) -> Result<Vec<u8>> {
    let start = address(page)?;
    let size = screen.size();
    let browser = Browser::start(program, Some(size.sharp))?;
    let tab = browser.tab(size, None)?;
    tab.open(&start, LOAD)?;
    std::thread::sleep(Duration::from_millis(1_800));
    tab.picture(90)
}

/// Films into a folder of its own, which must not be there yet.
pub fn film(program: &Path, shoot: &Shoot, folder: &Path) -> Result<Film> {
    let start = address(&shoot.address)?;
    let size = shoot.screen.size();
    let browser = Browser::start(program, Some(size.sharp))?;
    let tab = browser.tab(size, None)?;
    tab.open(&start, LOAD)?;
    if let Some(code) = &shoot.before {
        tab.eval(code)?;
    }
    fs::create_dir_all(folder).map_err(lost)?;
    let (width, height) = (
        (f64::from(size.width) * size.sharp).round() as u32,
        (f64::from(size.height) * size.sharp).round() as u32,
    );
    let mut reel = Reel {
        tab: &tab,
        folder,
        began: None,
        begun: Instant::now(),
        times: Vec::new(),
        last: Vec::new(),
    };
    tab.call(
        "Page.startScreencast",
        json!({ "format": "jpeg", "quality": 92, "maxWidth": width, "maxHeight": height, "everyNthFrame": 1 }),
    )?;
    reel.run(0.25)?;
    let mut marks = Vec::new();
    for step in &shoot.steps {
        if reel.now() > LONGEST {
            break;
        }
        reel.step(step, size, &mut marks)?
    }
    if shoot.steps.is_empty() {
        reel.run(6.0)?
    }
    reel.run(0.3)?;
    tab.tell("Page.stopScreencast", json!({}));
    let seconds = reel.now().min(LONGEST);
    if reel.times.is_empty() {
        // Nothing on it ever moved.
        reel.keep(0.0, tab.picture(92)?)?
    }
    let film = Film {
        width,
        height,
        seconds,
        times: reel.times,
        marks,
    };
    save(folder, &film)?;
    Ok(film)
}
fn save(folder: &Path, film: &Film) -> Result<()> {
    let text = serde_json::to_vec(film).map_err(lost)?;
    fs::write(folder.join("clip.json"), text).map_err(lost)
}

struct Reel<'a> {
    tab: &'a Tab,
    folder: &'a Path,
    /// The page's own clock when the first picture came.
    began: Option<f64>,
    begun: Instant,
    times: Vec<f64>,
    last: Vec<u8>,
}
impl Reel<'_> {
    fn now(&self) -> f64 {
        self.begun.elapsed().as_secs_f64()
    }
    fn keep(&mut self, at: f64, picture: Vec<u8>) -> Result<()> {
        if picture == self.last {
            return Ok(());
        }
        let file = self.folder.join(format!("{}.jpg", self.times.len()));
        fs::write(file, &picture).map_err(lost)?;
        self.times.push(at);
        self.last = picture;
        Ok(())
    }
    fn take(&mut self, event: &Value) -> Result<()> {
        if event["method"] != "Page.screencastFrame" {
            return Ok(());
        }
        let p = &event["params"];
        self.tab.tell(
            "Page.screencastFrameAck",
            json!({ "sessionId": p["sessionId"] }),
        );
        let clock = p["metadata"]["timestamp"].as_f64().unwrap_or_default();
        let began = *self.began.get_or_insert_with(|| {
            self.begun = Instant::now();
            clock
        });
        self.keep((clock - began).max(0.0), decoded(&p["data"])?)
    }
    /// Lets the page go on for a while.
    fn run(&mut self, seconds: f64) -> Result<()> {
        let until = Instant::now() + Duration::from_secs_f64(seconds.clamp(0.0, LONGEST));
        loop {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Ok(());
            }
            match self.tab.news.recv_timeout(left) {
                Ok(event) => self.take(&event)?,
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => return Ok(()),
                Err(_) => return Err(lost("it closed")),
            }
        }
    }
    fn step(&mut self, step: &Step, size: Size, marks: &mut Vec<Mark>) -> Result<()> {
        let mut note = |at: f64, what: String, place: Option<(f64, f64)>| {
            marks.push(Mark {
                at: (at * 100.0).round() / 100.0,
                what,
                x: place.map(|p| (p.0 * 1000.0).round() / 1000.0),
                y: place.map(|p| (p.1 * 1000.0).round() / 1000.0),
            })
        };
        let at = self.now();
        if let Some(seconds) = step.wait {
            self.run(seconds)?
        } else if let Some(what) = &step.click {
            let (x, y) = self.find(what)?;
            let place = (x / f64::from(size.width), y / f64::from(size.height));
            note(self.now(), format!("click {what}"), Some(place));
            self.press(x, y, size.phone)?;
            self.run(0.4)?
        } else if let Some(text) = &step.r#type {
            note(at, "type".into(), None);
            for letter in text.chars().take(200) {
                self.tab
                    .call("Input.insertText", json!({ "text": letter.to_string() }))?;
                self.run(0.055)?
            }
        } else if let Some(key) = &step.press {
            note(at, format!("press {key}"), None);
            self.key(key)?;
            self.run(0.25)?
        } else if let Some(down) = step.scroll {
            note(at, "scroll".into(), None);
            let code = format!("(()=>{{let e=document.scrollingElement;const m=()=>e.scrollHeight>innerHeight+4;if(!m())e=[...document.querySelectorAll('*')].filter(x=>x.scrollHeight>x.clientHeight+20&&/auto|scroll/.test(getComputedStyle(x).overflowY)).sort((a,b)=>b.clientHeight*b.clientWidth-a.clientHeight*a.clientWidth)[0]||e;const a=e.scrollTop,d={down},s=performance.now(),n=Math.min(1600,500+Math.abs(d)*.7);const f=()=>{{const p=Math.min(1,(performance.now()-s)/n);e.scrollTop=a+d*(p<.5?4*p*p*p:1-Math.pow(-2*p+2,3)/2);if(p<1)requestAnimationFrame(f)}};f();return n}})()");
            let took = self.tab.eval(&code)?.as_f64().unwrap_or(900.0);
            self.run(took / 1000.0 + 0.2)?
        } else if let Some(to) = &step.go {
            note(at, format!("go {to}"), None);
            let to = address(to)?;
            self.tab.call("Page.navigate", json!({ "url": to }))?;
            self.run(1.5)?
        } else if let Some(code) = &step.run {
            self.tab.eval(code)?;
            self.run(0.1)?
        } else {
            return Err(wrong(
                "A step has one of wait, click, type, press, scroll, go and run.",
            ));
        }
        Ok(())
    }
    /// Where the middle of something is, once it is in view.
    fn find(&mut self, what: &str) -> Result<(f64, f64)> {
        let name = json!(what).to_string();
        let code = format!("(()=>{{const w={name};let e=null;try{{e=document.querySelector(w)}}catch{{}}if(!e){{const t=w.trim().toLowerCase();const all=[...document.querySelectorAll('button,a,[role=button],[role=tab],[role=link],input,label,summary,li,span,div,p,h1,h2,h3')].filter(x=>x.getClientRects().length);const say=x=>(x.innerText||x.value||x.getAttribute('aria-label')||x.placeholder||'').trim().toLowerCase();e=all.find(x=>say(x)===t)||all.filter(x=>say(x).includes(t)).sort((a,b)=>say(a).length-say(b).length)[0]}}if(!e)return null;e.scrollIntoView({{block:'center',behavior:'instant'}});const r=e.getBoundingClientRect();return [r.left+r.width/2,r.top+r.height/2]}})()");
        // What comes a little later is waited for.
        for _ in 0..25 {
            let found = self.tab.eval(&code)?;
            if let (Some(x), Some(y)) = (found[0].as_f64(), found[1].as_f64()) {
                return Ok((x, y));
            }
            self.run(0.2)?
        }
        Err(wrong(format!(
            "Nothing on the page is \"{what}\". Give a CSS selector, or the words that are on it."
        )))
    }
    fn press(&mut self, x: f64, y: f64, finger: bool) -> Result<()> {
        if finger {
            for (kind, points) in [
                ("touchStart", json!([{ "x": x, "y": y }])),
                ("touchEnd", json!([])),
            ] {
                self.tab.call(
                    "Input.dispatchTouchEvent",
                    json!({ "type": kind, "touchPoints": points }),
                )?;
                self.run(0.05)?
            }
            return Ok(());
        }
        for (kind, buttons) in [("mouseMoved", 0), ("mousePressed", 1), ("mouseReleased", 0)] {
            let button = if kind == "mouseMoved" { "none" } else { "left" };
            self.tab.call(
                "Input.dispatchMouseEvent",
                json!({ "type": kind, "x": x, "y": y, "button": button, "buttons": buttons, "clickCount": 1 }),
            )?;
            if kind == "mousePressed" {
                self.run(0.06)?
            }
        }
        Ok(())
    }
    fn key(&mut self, key: &str) -> Result<()> {
        let code = match key {
            "Enter" => 13,
            "Escape" => 27,
            "Tab" => 9,
            "Backspace" => 8,
            "ArrowLeft" => 37,
            "ArrowUp" => 38,
            "ArrowRight" => 39,
            "ArrowDown" => 40,
            " " | "Space" => 32,
            one if one.chars().count() == 1 => one
                .chars()
                .next()
                .map_or(0, |c| c.to_ascii_uppercase() as u32),
            other => return Err(wrong(format!("There is no key called \"{other}\"."))),
        };
        let name = if key == "Space" { " " } else { key };
        let text = match name {
            "Enter" => "\r",
            one if one.chars().count() == 1 => one,
            _ => "",
        };
        for kind in ["keyDown", "keyUp"] {
            let mut event = json!({ "type": kind, "key": name, "windowsVirtualKeyCode": code });
            if kind == "keyDown" && !text.is_empty() {
                event["text"] = text.into()
            }
            self.tab.call("Input.dispatchKeyEvent", event)?;
            self.run(0.04)?
        }
        Ok(())
    }
}

/// A recording the person made themself, taken apart the same way, for
/// products that no browser can open.
pub fn take(program: &Path, recording: &Path, folder: &Path) -> Result<Film> {
    const MOST: u64 = 300 * 1024 * 1024;
    let size = fs::metadata(recording)
        .map_err(|_| wrong("That recording is not there."))?
        .len();
    if size > MOST {
        return Err(wrong("That recording is larger than 300 MB. Cut it first."));
    }
    let data = fs::read(recording).map_err(lost)?;
    let kind = match data.get(..12) {
        Some(h) if &h[4..8] == b"ftyp" => "video/mp4",
        Some([0x1a, 0x45, 0xdf, 0xa3, ..]) => "video/webm",
        _ => return Err(wrong("That is not an MP4, MOV or WebM recording.")),
    };
    let browser = Browser::start(program, None)?;
    let held = std::sync::Mutex::new(Some(data));
    let desk = crate::piece::desk(
        &browser,
        Arc::new(move |path: &str| {
            (path == "/tape")
                .then(|| held.lock().ok()?.take())
                .flatten()
                .map(|data| Served { kind, data })
        }),
    )?;
    let about = desk.eval("thread('/tape')")?;
    let seconds = about["seconds"].as_f64().unwrap_or_default().min(LONGEST);
    let side = |name: &str| about[name].as_u64().unwrap_or_default() as u32;
    let (w, h) = (side("width"), side("height"));
    if seconds <= 0.0 || w == 0 || h == 0 {
        return Err(wrong("That recording has no picture in it."));
    }
    fs::create_dir_all(folder).map_err(lost)?;
    const WIDE: u32 = 1440;
    let width = w.min(WIDE);
    let mut times = Vec::new();
    let mut last = Value::Null;
    for n in 0..(seconds * 30.0) as usize {
        let at = n as f64 / 30.0;
        let data = desk.eval(&format!("still({},{WIDE})", at + 0.005))?;
        if data == last {
            continue;
        }
        fs::write(folder.join(format!("{}.jpg", times.len())), decoded(&data)?).map_err(lost)?;
        times.push(at);
        last = data
    }
    let film = Film {
        width,
        height: (f64::from(h) * f64::from(width) / f64::from(w)).round() as u32,
        seconds,
        times,
        marks: Vec::new(),
    };
    save(folder, &film)?;
    Ok(film)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_pages_are_opened() {
        assert_eq!(
            address("http://localhost:3000").unwrap(),
            "http://localhost:3000/"
        );
        for no in [
            "file:///etc/passwd",
            "localhost:3000",
            "chrome://version",
            concat!("https://a:b", "@example.com"),
            "",
        ] {
            assert!(address(no).is_err(), "{no}");
        }
    }
    #[test]
    fn a_step_says_one_thing_and_nothing_unknown() {
        let steps: Vec<Step> = serde_json::from_value(
            json!([{"wait":1},{"click":"#go"},{"type":"hi"},{"scroll":-200}]),
        )
        .unwrap();
        assert_eq!(steps[2].r#type.as_deref(), Some("hi"));
        assert!(serde_json::from_value::<Step>(json!({"tap":"#go"})).is_err());
    }
}
