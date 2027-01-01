//! The browser the person already has, started without a window and with an
//! empty profile, so none of their pages, sign-ins or settings is in reach.
use crate::{lost, wire::Wire, wrong, Result, Trouble};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::{
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{mpsc, Arc, Mutex},
    time::{Duration, Instant},
};

const START: Duration = Duration::from_secs(25);
const PATIENCE: Duration = Duration::from_secs(30);

/// Browsers that take the same orders, the most common first. `VIBEMON_BROWSER`
/// is for a computer where none of them is in its usual place.
pub fn find(home: &Path) -> Option<PathBuf> {
    let named = std::env::var_os("VIBEMON_BROWSER").map(PathBuf::from);
    named
        .into_iter()
        .chain(places(home))
        .find(|p| p.is_absolute() && p.is_file())
}
fn places(home: &Path) -> Vec<PathBuf> {
    let mut all = Vec::new();
    if cfg!(target_os = "macos") {
        for name in [
            "Google Chrome",
            "Microsoft Edge",
            "Brave Browser",
            "Chromium",
            "Google Chrome Beta",
            "Google Chrome Canary",
        ] {
            for base in [Path::new("/Applications"), &home.join("Applications")] {
                all.push(base.join(format!("{name}.app/Contents/MacOS/{name}")))
            }
        }
    } else if cfg!(windows) {
        let bases: Vec<PathBuf> = ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"]
            .iter()
            .filter_map(|n| std::env::var_os(n).map(PathBuf::from))
            .collect();
        for rest in [
            "Google/Chrome/Application/chrome.exe",
            "Microsoft/Edge/Application/msedge.exe",
            "BraveSoftware/Brave-Browser/Application/brave.exe",
            "Chromium/Application/chrome.exe",
        ] {
            all.extend(bases.iter().map(|b| b.join(rest)))
        }
    } else {
        for name in [
            "google-chrome",
            "chromium",
            "chromium-browser",
            "microsoft-edge",
        ] {
            all.push(Path::new("/usr/bin").join(name))
        }
    }
    all
}

/// How big a page is, and how many dots stand for one of its pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Size {
    pub width: u32,
    pub height: u32,
    pub sharp: f64,
    /// Held in a hand: touched, not pointed at.
    pub phone: bool,
}

pub struct Browser {
    child: Child,
    wire: Arc<Wire>,
    // Gone with the browser.
    _home: tempfile::TempDir,
}
impl Browser {
    /// `outside` lets its pages reach the network, which filming a product
    /// needs and drawing a piece never does. It is how many dots one of their
    /// pixels has, since what is filmed is only as sharp as the whole browser.
    pub fn start(program: &Path, outside: Option<f64>) -> Result<Self> {
        let home = tempfile::Builder::new()
            .prefix("vibemon-studio-")
            .tempdir()
            .map_err(lost)?;
        let mut cmd = Command::new(program);
        cmd.args([
            "--headless=new",
            "--remote-debugging-port=0",
            "--no-first-run",
            "--no-default-browser-check",
            "--no-service-autorun",
            "--disable-background-networking",
            "--disable-background-timer-throttling",
            "--disable-backgrounding-occluded-windows",
            "--disable-breakpad",
            "--disable-component-update",
            "--disable-default-apps",
            "--disable-domain-reliability",
            "--disable-extensions",
            "--disable-renderer-backgrounding",
            "--disable-sync",
            "--metrics-recording-only",
            "--password-store=basic",
            "--use-mock-keychain",
            "--mute-audio",
            "--hide-scrollbars",
            "--force-color-profile=srgb",
            "--font-render-hinting=none",
            "--webrtc-ip-handling-policy=disable_non_proxied_udp",
        ]);
        match outside {
            Some(sharp) => cmd.arg(format!("--force-device-scale-factor={sharp}")),
            // Even if a page found a way around what it is served.
            None => cmd.args([
                "--force-device-scale-factor=1",
                "--host-resolver-rules=MAP * ~NOTFOUND",
            ]),
        };
        if cfg!(target_os = "linux") {
            cmd.arg("--no-sandbox");
        }
        let mut profile = std::ffi::OsString::from("--user-data-dir=");
        profile.push(home.path());
        cmd.arg(profile).arg("about:blank");
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        let child = cmd
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(lost)?;
        // From here on it is ended again whatever happens.
        let mut begun = Begun(Some(child));
        let note = home.path().join("DevToolsActivePort");
        let until = Instant::now() + START;
        let (port, path) = loop {
            let text = std::fs::read_to_string(&note).unwrap_or_default();
            let mut lines = text.lines();
            if let (Some(Ok(port)), Some(path)) = (lines.next().map(str::parse), lines.next()) {
                break (port, path.to_owned());
            }
            let ended = begun
                .0
                .as_mut()
                .is_some_and(|c| matches!(c.try_wait(), Ok(Some(_))));
            if ended || Instant::now() > until {
                return Err(lost("it did not start"));
            }
            std::thread::sleep(Duration::from_millis(20))
        };
        let wire = Arc::new(Wire::open(port, &path)?);
        Ok(Self {
            child: begun.0.take().ok_or_else(|| lost("it did not start"))?,
            wire,
            _home: home,
        })
    }

    /// A page of its own. `serve` answers every request it makes; without it,
    /// the page reaches the network like any other.
    pub fn tab(&self, size: Size, serve: Option<Serve>) -> Result<Tab> {
        let made = self.wire.call(
            "",
            "Target.createTarget",
            json!({ "url": "about:blank", "newWindow": true, "width": size.width, "height": size.height }),
            PATIENCE,
        )?;
        let target = made["targetId"].as_str().unwrap_or_default().to_owned();
        let joined = self.wire.call(
            "",
            "Target.attachToTarget",
            json!({ "targetId": target, "flatten": true }),
            PATIENCE,
        )?;
        let session = joined["sessionId"].as_str().unwrap_or_default().to_owned();
        let heard = self.wire.room(&session);
        let (send, news) = mpsc::channel();
        let closed = serve.is_some();
        let errors = Arc::new(Mutex::new(Vec::new()));
        let helper = Helper {
            wire: self.wire.clone(),
            session: session.clone(),
            serve,
            errors: errors.clone(),
            news: send,
        };
        std::thread::spawn(move || helper.listen(heard));
        let tab = Tab {
            wire: self.wire.clone(),
            target,
            session,
            errors,
            news,
        };
        if closed {
            tab.call(
                "Fetch.enable",
                json!({ "patterns": [{ "urlPattern": "*" }] }),
            )?;
        }
        tab.call("Page.enable", json!({}))?;
        tab.call("Runtime.enable", json!({}))?;
        tab.call(
            "Emulation.setDeviceMetricsOverride",
            json!({
                "width": size.width, "height": size.height,
                "deviceScaleFactor": size.sharp, "mobile": size.phone,
            }),
        )?;
        if size.phone {
            tab.call(
                "Emulation.setTouchEmulationEnabled",
                json!({ "enabled": true, "maxTouchPoints": 5 }),
            )?;
        }
        Ok(tab)
    }
}
impl Drop for Browser {
    fn drop(&mut self) {
        // It tidies up after itself when it is asked. When it does not, it is
        // ended, so none is ever left behind.
        let _ = self.wire.ask("", "Browser.close", json!({}));
        let until = Instant::now() + Duration::from_secs(2);
        while Instant::now() < until {
            if matches!(self.child.try_wait(), Ok(Some(_))) {
                break;
            }
            std::thread::sleep(Duration::from_millis(20))
        }
        self.wire.close();
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
struct Begun(Option<Child>);
impl Drop for Begun {
    fn drop(&mut self) {
        if let Some(mut child) = self.0.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// What a page is given for an address it asks for.
pub struct Served {
    pub kind: &'static str,
    pub data: Vec<u8>,
}
/// Answers the requests of a page, or nothing for one that has no answer.
pub type Serve = Arc<dyn Fn(&str) -> Option<Served> + Send + Sync>;

struct Helper {
    wire: Arc<Wire>,
    session: String,
    serve: Option<Serve>,
    errors: Arc<Mutex<Vec<String>>>,
    news: mpsc::Sender<Value>,
}
impl Helper {
    fn listen(self, heard: mpsc::Receiver<Value>) {
        for event in heard {
            let params = &event["params"];
            match event["method"].as_str().unwrap_or_default() {
                "Fetch.requestPaused" => self.answer(params),
                // A page that asks something would wait for ever.
                "Page.javascriptDialogOpening" => {
                    let accept = params["type"] == "beforeunload";
                    let shut = json!({ "accept": accept });
                    let _ = self
                        .wire
                        .ask(&self.session, "Page.handleJavaScriptDialog", shut);
                }
                "Runtime.exceptionThrown" => {
                    let d = &params["exceptionDetails"];
                    let said = d["exception"]["description"]
                        .as_str()
                        .or(d["text"].as_str())
                        .unwrap_or("error");
                    self.note(said, d["lineNumber"].as_i64())
                }
                "Page.loadEventFired" | "Page.screencastFrame" => {
                    if self.news.send(event).is_err() {
                        break;
                    }
                }
                _ => {}
            }
        }
    }
    fn note(&self, said: &str, line: Option<i64>) {
        let first = said.lines().next().unwrap_or("error");
        let mut text: String = first.chars().take(200).collect();
        if let Some(line) = line.filter(|l| *l > 0) {
            text.push_str(&format!(" (line {})", line + 1))
        }
        if let Ok(mut errors) = self.errors.lock() {
            if errors.len() < 20 && !errors.contains(&text) {
                errors.push(text)
            }
        }
    }
    fn answer(&self, params: &Value) {
        let (id, address) = (&params["requestId"], params["request"]["url"].as_str());
        let served = address
            .zip(self.serve.as_ref())
            .and_then(|(a, serve)| serve(a));
        let (method, reply) = match served {
            Some(s) => (
                "Fetch.fulfillRequest",
                json!({
                    "requestId": id, "responseCode": 200,
                    "responseHeaders": [
                        { "name": "content-type", "value": s.kind },
                        { "name": "cache-control", "value": "no-store" },
                    ],
                    "body": STANDARD.encode(s.data),
                }),
            ),
            None => (
                "Fetch.failRequest",
                json!({ "requestId": id, "errorReason": "BlockedByClient" }),
            ),
        };
        let _ = self.wire.ask(&self.session, method, reply);
    }
}

/// One page.
pub struct Tab {
    wire: Arc<Wire>,
    target: String,
    session: String,
    errors: Arc<Mutex<Vec<String>>>,
    pub(crate) news: mpsc::Receiver<Value>,
}
impl Tab {
    pub fn call(&self, method: &str, params: Value) -> Result<Value> {
        self.wire.call(&self.session, method, params, PATIENCE)
    }
    /// Sends something whose answer nobody needs.
    pub(crate) fn tell(&self, method: &str, params: Value) {
        let _ = self.wire.ask(&self.session, method, params);
    }
    /// Opens an address and waits until it has loaded.
    pub fn open(&self, address: &str, patience: Duration) -> Result<()> {
        while self.news.try_recv().is_ok() {}
        let went = self.call("Page.navigate", json!({ "url": address }))?;
        if let Some(why) = went["errorText"].as_str().filter(|w| !w.is_empty()) {
            return Err(wrong(format!("{address} could not be opened: {why}.")));
        }
        let until = Instant::now() + patience;
        loop {
            let left = until.saturating_duration_since(Instant::now());
            match self.news.recv_timeout(left) {
                Ok(e) if e["method"] == "Page.loadEventFired" => return Ok(()),
                Ok(_) => {}
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    return Err(wrong(format!("{address} did not finish loading.")))
                }
                Err(_) => return Err(lost("it closed")),
            }
        }
    }
    /// Runs something in the page and gives back what comes of it.
    pub fn eval(&self, code: &str) -> Result<Value> {
        let mut said = self.call(
            "Runtime.evaluate",
            json!({ "expression": code, "awaitPromise": true, "returnByValue": true, "userGesture": true }),
        )?;
        if let Some(d) = said["exceptionDetails"].as_object() {
            let why = d
                .get("exception")
                .and_then(|e| e["description"].as_str())
                .or(d.get("text").and_then(Value::as_str))
                .unwrap_or("error");
            return Err(wrong(why.lines().next().unwrap_or("error").to_owned()));
        }
        Ok(said["result"]["value"].take())
    }
    /// The page as it looks now, as a JPEG.
    pub fn picture(&self, quality: u8) -> Result<Vec<u8>> {
        let shot = self.call(
            "Page.captureScreenshot",
            json!({ "format": "jpeg", "quality": quality, "optimizeForSpeed": true }),
        )?;
        decoded(&shot["data"])
    }
    /// What went wrong in the page's own scripts since this was last asked.
    pub fn errors(&self) -> Vec<String> {
        self.errors
            .lock()
            .map(|mut e| std::mem::take(&mut *e))
            .unwrap_or_default()
    }
}
impl Drop for Tab {
    fn drop(&mut self) {
        let target = json!({ "targetId": self.target });
        let _ = self.wire.ask("", "Target.closeTarget", target);
        self.wire.leave(&self.session)
    }
}
pub(crate) fn decoded(data: &Value) -> Result<Vec<u8>> {
    STANDARD
        .decode(data.as_str().unwrap_or_default())
        .ok()
        .filter(|d| !d.is_empty())
        .ok_or_else(|| Trouble::Lost("it sent no picture".into()))
}
