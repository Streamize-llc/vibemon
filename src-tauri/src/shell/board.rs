//! The boards' native side: the closed frame that plugins are drawn in, the
//! coding tool that draws them when the person asks, and what a finished one
//! may do through the app: keep things, tell the person something, hand work
//! to a session and open in a window of its own.
use super::{access, clock, online, persist, Runtime, Shell, REFRESH};
use buddy::{
    alerts::{Facts, Ring},
    board::{named, Errand, Kept},
    i18n::{tr, trf},
    limits::{self, Account},
    pace,
    state::Drawing,
};
use crew_core::{require, Result};
use crew_platform as os;
use std::{
    path::PathBuf,
    sync::atomic::{AtomicBool, AtomicI64, AtomicI8, Ordering},
    sync::Mutex,
    time::Duration,
};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_notification::NotificationExt;
use vibemon_desktop::{
    accounts::{self, Place},
    browser,
    diagnostics::{handled, Operation},
    errand, live,
    maker::{self, Ask},
    writer::{self, Run, Writer},
};

/// What is being drawn now. A later request for the same plugin takes the
/// place of the one before it, which then stops.
#[derive(Default)]
pub struct Making {
    name: String,
    run: u64,
    draft: Drawing,
}
#[derive(Default)]
struct Known {
    rows: Vec<Account>,
    places: Vec<Place>,
    read: i64,
    busy: bool,
}
/// Everything the plugins need that is not saved.
#[derive(Default)]
pub struct Plugins {
    making: Mutex<Making>,
    known: Mutex<Known>,
    /// The tool whose sign-in page is open.
    signing: Mutex<String>,
    stop: AtomicBool,
    /// Something a plugin kept is not on disk yet.
    unsaved: AtomicBool,
    /// Whether the service rings the phone: 0 not asked, 1 yes, -1 not yet.
    phone: AtomicI8,
    /// The dated alerts the service has, and when it may be asked again.
    coming: Mutex<String>,
    hold: AtomicI64,
}
/// Accounts are asked about again after this long.
const ACCOUNTS: i64 = 600;
/// A window of a plugin's own starts with this.
pub const OWN: &str = "own-";

fn plugins(app: &AppHandle) -> &Plugins {
    &app.state::<Shell>().inner().plugins
}

/// Pages are served from their own address, so a frame showing one shares
/// nothing with the app's own screens.
pub const SCHEME: &str = "tile";

/// Takes the parts of the web that talk to other computers without asking
/// the page's policy out of every frame the app embeds, before any of its
/// code runs.
pub fn seal<R: tauri::Runtime>() -> tauri::plugin::TauriPlugin<R> {
    tauri::plugin::Builder::new("seal")
        .js_init_script_on_all_frames(
            "if(window!==window.top)for(const n of ['RTCPeerConnection','webkitRTCPeerConnection','RTCDataChannel','RTCIceTransport','WebTransport'])try{Object.defineProperty(window,n,{value:undefined,configurable:false,writable:false})}catch{}",
        )
        .build()
}

/// Turns WebRTC off in the app's web views. Nothing here uses it.
#[cfg(target_os = "macos")]
pub fn no_peers(window: &tauri::WebviewWindow) {
    let _ = window.with_webview(|webview| {
        use objc2::{msg_send, runtime::AnyObject, sel};
        // SAFETY: the pointer is this window's live WKWebView and the call
        // runs on the main thread. The private setter is used only where the
        // system has it, and takes one BOOL.
        unsafe {
            let view = webview.inner().cast::<AnyObject>();
            let Some(view) = view.as_ref() else { return };
            let configuration: *mut AnyObject = msg_send![view, configuration];
            let Some(configuration) = configuration.as_ref() else {
                return;
            };
            let preferences: *mut AnyObject = msg_send![configuration, preferences];
            let Some(preferences) = preferences.as_ref() else {
                return;
            };
            let setter = sel!(_setPeerConnectionEnabled:);
            let known: bool = msg_send![preferences, respondsToSelector: setter];
            if known {
                let _: () = msg_send![preferences, _setPeerConnectionEnabled: false];
            }
        }
    });
}

pub fn serve(
    app: &AppHandle,
    request: &tauri::http::Request<Vec<u8>>,
) -> tauri::http::Response<Vec<u8>> {
    let path = request.uri().path();
    let theirs = path.starts_with("/team/");
    let page = (request.method() == "GET")
        .then(|| {
            if theirs {
                return online::picture(app, path).map(|html| maker::still(&html));
            }
            access(app, |rt| Ok(maker::page(&rt.store.board, path)))
                .ok()
                .flatten()
        })
        .flatten();
    let (status, body) = match page {
        Some(page) => (200, page.into_bytes()),
        None => (404, Vec::new()),
    };
    tauri::http::Response::builder()
        .status(status)
        .header("Content-Type", "text/html; charset=utf-8")
        .header(
            "Content-Security-Policy",
            if theirs { maker::STILL } else { maker::POLICY },
        )
        .header("X-Content-Type-Options", "nosniff")
        .header("Referrer-Policy", "no-referrer")
        .header("Cache-Control", "no-store")
        .body(body)
        .unwrap_or_default()
}

/// What is left of each tool's allowance, read again with the records.
pub fn gauge(app: &AppHandle) {
    let Ok(roots) = access(app, |rt| Ok(rt.roots.clone())) else {
        return;
    };
    let rows = limits::read(&roots, clock().0);
    if let Ok(mut kept) = app.state::<Shell>().limits.lock() {
        *kept = rows
    }
}

// ---- who makes them ---------------------------------------------------------

pub(super) fn programs(app: &AppHandle) -> [Option<PathBuf>; 2] {
    let shell = app.state::<Shell>();
    let found = shell.writers.lock().map(|w| w.clone()).unwrap_or_default();
    found
}
fn program(app: &AppHandle, tool: Writer) -> Option<PathBuf> {
    let [claude, codex] = programs(app);
    match tool {
        Writer::Claude => claude,
        Writer::Codex => codex,
    }
}
/// Where the accounts signed in to from here are kept.
pub fn folder() -> Result<PathBuf> {
    Ok(os::root()
        .map_err(|_| tr("Couldn't find your user folder."))?
        .join("accounts"))
}
pub(super) fn places(app: &AppHandle) -> Result<Vec<Place>> {
    let roots = access(app, |rt| Ok(rt.roots.clone()))?;
    let [claude, codex] = programs(app);
    let have = [claude.is_some(), codex.is_some()];
    Ok(accounts::places(&roots, &folder()?, have))
}
/// The folders of a tool's accounts to write with, best first. Nothing for the
/// one the tool uses by itself.
pub(super) fn accounts_of(app: &AppHandle, tool: Writer) -> Vec<Option<PathBuf>> {
    let mut places = places(app).unwrap_or_default();
    places.retain(|p| p.tool == tool);
    let chosen = access(app, |rt| Ok(rt.store.board.ai.clone())).unwrap_or_default();
    accounts::in_turn(places, &chosen, &known(app))
        .into_iter()
        .map(|p| p.dir)
        .collect()
}
/// Asks every account again, each beside the others: a tool that starts cold
/// can take many seconds, and the list is on screen meanwhile.
pub fn look(app: &AppHandle, now: bool) {
    let shell = app.state::<Shell>();
    if shell.smoke || shell.memory {
        return;
    }
    let Ok(places) = places(app) else { return };
    let at = clock().0;
    if let Ok(mut k) = plugins(app).known.lock() {
        if k.busy || (!now && at - k.read < ACCOUNTS && k.places == places) {
            return;
        }
        let rows = places
            .iter()
            .map(|p| {
                let known = k.rows.iter().find(|r| r.id == p.id).cloned();
                known.unwrap_or(Account {
                    id: p.id.clone(),
                    tool: p.tool.key().into(),
                    ..Account::default()
                })
            })
            .collect();
        k.busy = true;
        k.rows = rows;
        k.places = places.clone()
    }
    let _ = app.emit(REFRESH, "accounts");
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::scope(|all| {
            for place in &places {
                let app = &app;
                all.spawn(move || {
                    let Some(program) = program(app, place.tool) else {
                        return;
                    };
                    let row = accounts::ask(place, &program, clock().0);
                    if let Ok(mut k) = plugins(app).known.lock() {
                        if let Some(old) = k.rows.iter_mut().find(|r| r.id == row.id) {
                            *old = row
                        }
                    }
                    let _ = app.emit(REFRESH, "accounts");
                });
            }
        });
        if let Ok(mut k) = plugins(&app).known.lock() {
            k.busy = false;
            k.read = clock().0
        }
    });
}
pub fn known(app: &AppHandle) -> Vec<Account> {
    plugins(app)
        .known
        .lock()
        .map(|k| k.rows.clone())
        .unwrap_or_default()
}
pub fn signing(app: &AppHandle) -> String {
    let held = plugins(app).signing.lock();
    held.map(|s| s.clone()).unwrap_or_default()
}

/// Opens a tool's own sign-in page: for an account on the list that is signed
/// out, or for one more.
fn sign_in(app: &AppHandle, value: &str) -> Result<()> {
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Wish {
        tool: String,
        #[serde(default)]
        id: String,
    }
    require(
        !app.state::<Shell>().smoke,
        tr("The sample run doesn't start a coding tool."),
    )?;
    let wish: Wish = serde_json::from_str(value).map_err(|_| tr("That request isn't valid."))?;
    let tool = Writer::ALL
        .into_iter()
        .find(|w| w.key() == wish.tool)
        .ok_or(tr("That request isn't valid."))?;
    let program = program(app, tool).ok_or_else(|| {
        tr("Making plugins needs Claude Code or Codex on this computer.").to_owned()
    })?;
    let p = plugins(app);
    {
        let mut signing = p.signing.lock().map_err(|_| tr("Try again in a moment."))?;
        require(
            signing.is_empty(),
            tr("A sign-in page is already open. Finish it in the browser."),
        )?;
        *signing = tool.key().into()
    }
    p.stop.store(false, Ordering::Release);
    let there = places(app)?.into_iter().find(|x| x.id == wish.id);
    let app = app.clone();
    std::thread::spawn(move || {
        let _ = app.emit(REFRESH, "accounts");
        let new = there.is_none();
        let outcome = there
            .map_or_else(
                || accounts::room(&folder()?, tool, clock().0),
                Ok::<_, String>,
            )
            .and_then(|place| {
                let open = |url: &str| {
                    browser::open_account(url)
                        .map(|_| ())
                        .map_err(|_| tr("Couldn't open the browser.").to_owned())
                };
                let stop = || {
                    let shell = app.state::<Shell>();
                    plugins(&app).stop.load(Ordering::Acquire)
                        || shell.exiting.load(Ordering::Acquire)
                };
                let done = accounts::sign_in(&place, &program, &open, &stop);
                // A folder made for a sign-in that did not happen goes again.
                if let (Err(_), true, Some(dir)) = (&done, new, &place.dir) {
                    let _ = std::fs::remove_dir_all(dir);
                }
                done.map(|()| place)
            });
        if let Ok(mut signing) = plugins(&app).signing.lock() {
            signing.clear()
        }
        let stopped = plugins(&app).stop.load(Ordering::Acquire);
        let word = match outcome {
            Ok(place) => {
                if let Ok(mut k) = plugins(&app).known.lock() {
                    k.rows.retain(|r| r.id != place.id);
                    k.read = 0
                }
                "accounts".to_owned()
            }
            Err(_) if stopped => "accounts".to_owned(),
            Err(why) => format!("make-failed:{why}"),
        };
        let _ = app.emit(REFRESH, word);
        look(&app, true)
    });
    Ok(())
}

/// One account to draw with: its tool, the program and its folder.
struct Hand {
    id: String,
    tool: Writer,
    program: PathBuf,
    dir: Option<PathBuf>,
}
fn hand(app: &AppHandle, wanted: &str) -> Result<Hand> {
    require(
        !app.state::<Shell>().smoke,
        tr("The sample run doesn't start a coding tool."),
    )?;
    let id = if wanted.is_empty() {
        access(app, |rt| Ok(rt.store.board.ai.clone()))?
    } else {
        wanted.to_owned()
    };
    let place = places(app)?
        .into_iter()
        .find(|p| p.id == id)
        .ok_or_else(|| tr("Choose which AI makes it first.").to_owned())?;
    let program = program(app, place.tool).ok_or_else(|| {
        tr("Making plugins needs Claude Code or Codex on this computer.").to_owned()
    })?;
    Ok(Hand {
        id,
        tool: place.tool,
        program,
        dir: place.dir,
    })
}
/// The account chosen for making, or the tool chosen for writing.
fn tool(app: &AppHandle) -> Result<Hand> {
    if let Ok(hand) = hand(app, "") {
        return Ok(hand);
    }
    let shell = app.state::<Shell>();
    require(
        !shell.smoke,
        tr("The sample run doesn't start a coding tool."),
    )?;
    let engine = access(app, |rt| Ok(rt.store.engine))?;
    let wanted = Writer::from_engine(engine);
    Writer::ALL
        .into_iter()
        .zip(programs(app))
        .filter_map(|(w, path)| Some((w, path?)))
        .max_by_key(|(w, _)| (Some(*w) == wanted, *w == Writer::Claude))
        .map(|(tool, program)| Hand {
            id: String::new(),
            tool,
            program,
            dir: None,
        })
        .ok_or_else(|| tr("Making plugins needs Claude Code or Codex on this computer.").to_owned())
}

fn begin(app: &AppHandle, name: &str, account: &str, fixing: bool) -> Result<u64> {
    let mut m = plugins(app)
        .making
        .lock()
        .map_err(|_| tr("Try again in a moment."))?;
    require(
        m.name.is_empty() || (m.name == name && name != "chat"),
        tr("Another plugin is being made. Try again when it's done."),
    )?;
    m.run += 1;
    m.name = name.to_owned();
    m.draft = Drawing {
        since: clock().0,
        account: account.into(),
        fixing,
        ..Drawing::default()
    };
    Ok(m.run)
}
fn current(app: &AppHandle, run: u64) -> bool {
    plugins(app).making.lock().is_ok_and(|m| m.run == run)
}
fn end(app: &AppHandle, run: u64, outcome: Result<()>) {
    if let Ok(mut m) = plugins(app).making.lock() {
        if m.run != run {
            return;
        }
        m.name.clear();
        m.draft = Drawing::default()
    }
    let word = match outcome {
        Ok(()) => "made".to_owned(),
        Err(e) => format!("make-failed:{e}"),
    };
    let _ = app.emit(REFRESH, word);
}
pub fn making(app: &AppHandle) -> (String, Drawing) {
    let held = plugins(app).making.lock();
    held.map(|m| (m.name.clone(), m.draft.clone()))
        .unwrap_or_default()
}

/// Draws or changes a plugin in the background, then tells the screens.
fn make(app: &AppHandle, value: &str) -> Result<()> {
    let invalid = tr("That request isn't valid.");
    let mut ask: Ask = serde_json::from_str(value).map_err(|_| invalid)?;
    require(named(&ask.id) && value.len() <= 32 * 1024, invalid)?;
    let own = access(app, |rt| {
        rt.store
            .board
            .own(&ask.id)
            // One of the market is changed as a copy, never itself.
            .filter(|o| !o.shelf)
            .cloned()
            .ok_or_else(|| tr("That plugin is gone.").to_owned())
    })?;
    let hand = hand(app, &ask.account)?;
    if !ask.account.is_empty() {
        access(app, |rt| {
            rt.store.board.ai = hand.id.clone();
            persist(rt);
            Ok(())
        })?;
    }
    let fixing = !ask.faults.is_empty();
    let run = begin(app, &ask.id, &hand.id, fixing)?;
    let app = app.clone();
    std::thread::spawn(move || {
        let _ = app.emit(REFRESH, "making");
        let stop = || !current(&app, run) || app.state::<Shell>().exiting.load(Ordering::Acquire);
        // The rhythm counts as soon as it is understood, so the person can
        // change it while the rest is drawn. It is not set a second time.
        let paced = AtomicBool::new(false);
        let heard = |partial: &str| {
            let Some(about) = maker::about(partial) else {
                return;
            };
            let fresh = plugins(&app).making.lock().is_ok_and(|mut m| {
                let fresh = m.run == run && m.draft.shows.is_empty() && !about.shows.is_empty();
                if fresh {
                    (m.draft.shows, m.draft.press) = (about.shows, about.press);
                    (m.draft.keeps, m.draft.instead) = (about.keeps, about.instead)
                }
                fresh
            });
            if fresh {
                paced.store(true, Ordering::Release);
                if let Some(again) = pace::heard(&about.again).filter(|_| !fixing) {
                    let _ = access(&app, |rt| {
                        rt.store.board.pace(&own.id, &again)?;
                        persist(rt);
                        Ok(())
                    });
                }
                let _ = app.emit(REFRESH, "making");
            }
        };
        let how = Run {
            dir: hand.dir.as_deref(),
            timeout: maker::TIMEOUT,
            heard: Some(&heard),
            stop: Some(&stop),
        };
        let draw = |own: &buddy::board::Own, ask: &Ask| {
            maker::make(hand.tool, &hand.program, own, ask, &how)
        };
        let outcome = draw(&own, &ask)
            .and_then(|mut made| {
                // A page that reaches outside or paints its own colours is
                // sent back once before anyone sees it.
                let faults = maker::faults(&made.html, own.free, made.full);
                if made.drawn && !faults.is_empty() {
                    let mut draft = own.clone();
                    draft.versions.push(buddy::board::Version {
                        html: std::mem::take(&mut made.html),
                        free: own.free,
                        full: made.full,
                        ..Default::default()
                    });
                    draft.cur = draft.versions.len() - 1;
                    ask.faults = faults;
                    let fixed = draw(&draft, &ask)?;
                    made.full = made.full && fixed.full;
                    let left = maker::faults(&fixed.html, own.free, made.full);
                    require(
                        fixed.drawn && left.is_empty(),
                        tr("The plugin didn't pass the check. Try saying it another way."),
                    )?;
                    made.html = fixed.html
                }
                Ok(made)
            })
            .inspect_err(|why| {
                if why != writer::STOPPED {
                    handled(Operation::WritePost)
                }
            })
            .and_then(|mut made| {
                require(current(&app, run), writer::STOPPED)?;
                if paced.load(Ordering::Acquire) {
                    made.again = None
                }
                access(&app, |rt| {
                    rt.store.board.made(&own.id, made, fixing, clock().0)?;
                    persist(rt);
                    Ok(())
                })
            });
        // Something newer took its place, and that one speaks for both.
        if stop() {
            return;
        }
        if let (Err(why), false) = (&outcome, fixing) {
            let _ = access(&app, |rt| {
                rt.store.board.tell(&own.id, why, clock().0)?;
                persist(rt);
                Ok(())
            });
        }
        end(&app, run, outcome);
        // What is left of the allowance changed.
        gauge(&app);
        if let Ok(mut k) = plugins(&app).known.lock() {
            k.read = 0
        }
    });
    Ok(())
}

// ---- what a finished one may do ---------------------------------------------

/// Keeps what a plugin saves. It is in memory at once and on disk a moment
/// later, so a page that saves on every press costs one write.
/// Answers with all of it when something else had come in meanwhile, which the
/// page that saved it has yet to show.
fn keep(app: &AppHandle, from: &str, value: &str) -> Result<serde_json::Value> {
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Keep {
        id: String,
        kept: serde_json::Value,
        /// What the page had been given before.
        base: serde_json::Value,
    }
    let invalid = tr("That request isn't valid.");
    require(value.len() <= 2 * buddy::board::KEPT + 8_192, invalid)?;
    let k: Keep = serde_json::from_str(value).map_err(|_| invalid)?;
    let (how, all) = access(app, |rt| {
        let how = rt.store.board.keep(&k.id, Some(&k.base), k.kept)?;
        let all = rt.store.board.own(&k.id).and_then(|o| o.kept.clone());
        Ok((how, all))
    })?;
    if how != Kept::Same {
        let _ = app.emit(REFRESH, format!("kept:{from}"));
        settle(app);
    }
    Ok(match how {
        Kept::Joined => serde_json::json!({ "kept": all }),
        _ => serde_json::Value::Null,
    })
}
/// Writes what plugins keep to disk a moment later, once for many changes.
pub(super) fn settle(app: &AppHandle) {
    if !plugins(app).unsaved.swap(true, Ordering::AcqRel) {
        let app = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(1_200));
            plugins(&app).unsaved.store(false, Ordering::Release);
            let _ = access(&app, |rt| {
                persist(rt);
                Ok(())
            });
        });
    }
}

/// Hands work to a session the person picked, after they read the words.
fn work(app: &AppHandle, value: &str) -> Result<()> {
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Work {
        own: String,
        id: String,
        text: String,
        project: u64,
        session: String,
        title: String,
    }
    let invalid = tr("That request isn't valid.");
    require(value.len() <= 32 * 1024, invalid)?;
    let w: Work = serde_json::from_str(value).map_err(|_| invalid)?;
    let text = w.text.trim().to_owned();
    require(
        !text.is_empty() && text.chars().count() <= 4_000 && (1..=80).contains(&w.id.len()),
        invalid,
    )?;
    require(
        !app.state::<Shell>().smoke,
        tr("The sample run doesn't start a coding tool."),
    )?;
    let gone = tr("That session is no longer available. Refresh the session list.");
    let seats = app.state::<live::Shared>().seats();
    let at = clock().0;
    let roots = access(app, |rt| {
        // Only a session of a project the person chose.
        let open = live::board(&rt.store, &seats, &rt.home, at);
        let known = open.rows.iter().any(|r| r.session == w.session)
            || rt.store.kept.values().any(|k| {
                k.session.as_ref().is_some_and(|s| s.id == w.session)
                    && rt.store.folders.iter().any(|f| f.on && f.path == k.root)
            });
        require(known, gone)?;
        Ok(rt.roots.clone())
    })?;
    let target = errand::find(&roots, &seats, &w.session, at).ok_or(gone)?;
    let program = program(app, target.tool).ok_or_else(|| {
        tr("Making plugins needs Claude Code or Codex on this computer.").to_owned()
    })?;
    access(app, |rt| {
        let errand = Errand {
            id: w.id.clone(),
            text: text.clone(),
            project: w.project,
            session: w.session.clone(),
            title: buddy::mask::clip(&w.title, 80),
            tool: target.tool.name().into(),
            state: "sent".into(),
            at,
            ..Errand::default()
        };
        rt.store.board.hand(&w.own, errand)?;
        persist(rt);
        Ok(())
    })?;
    let app = app.clone();
    std::thread::spawn(move || {
        let sent = errand::send(&target, &program, &text);
        let _ = access(&app, |rt| {
            let board = &mut rt.store.board;
            match &sent {
                Ok(sent) => {
                    let own = board.own.iter_mut().find(|o| o.id == w.own);
                    if let Some(e) = own.and_then(|o| o.errands.iter_mut().find(|e| e.id == w.id)) {
                        e.job = sent.job.clone();
                        if sent.waits {
                            e.why = tr("It is waiting in the session and starts when you open it.")
                                .into()
                        }
                    }
                }
                Err(why) => {
                    let facts = Facts {
                        now: clock().0,
                        ..Facts::default()
                    };
                    board.went(&w.own, &w.id, "failed", why, &facts);
                }
            }
            persist(rt);
            Ok(())
        });
        let _ = app.emit(
            REFRESH,
            match sent {
                Ok(_) => "work".to_owned(),
                Err(why) => format!("make-failed:{why}"),
            },
        );
        app.state::<live::Shared>().kick()
    });
    Ok(())
}

fn facts(app: &AppHandle, rt: &Runtime) -> Facts {
    let (now, offset) = clock();
    let seats = app.state::<live::Shared>().seats();
    let board = live::board(&rt.store, &seats, &rt.home, now);
    let shell = app.state::<Shell>();
    let limits = shell.limits.lock().map(|l| l.clone()).unwrap_or_default();
    rt.store.facts(now, offset, &board, &limits)
}

/// Follows handed-over work to its end. Called with every look at the open
/// sessions, so it does nothing while there is none.
pub fn follow(app: &AppHandle) {
    let seats = app.state::<live::Shared>().seats();
    let rings = access(app, |rt| {
        let now = clock().0;
        let turned: Vec<_> = rt
            .store
            .board
            .own
            .iter()
            .flat_map(|o| o.errands.iter().map(move |e| (o, e)))
            .filter(|(_, e)| e.open())
            .filter_map(|(o, e)| {
                let (state, why) = errand::stands(&e.job, &e.state, e.at, &seats, now)?;
                (state != e.state).then(|| (o.id.clone(), e.id.clone(), state, why))
            })
            .collect();
        if turned.is_empty() {
            return Ok(None);
        }
        let facts = facts(app, rt);
        let rings: Vec<Ring> = turned
            .iter()
            .flat_map(|(own, id, state, why)| rt.store.board.went(own, id, state, why, &facts))
            .collect();
        persist(rt);
        Ok(Some(rings))
    });
    if let Ok(Some(rings)) = rings {
        let _ = app.emit(REFRESH, "work");
        tell(app, rings)
    }
}

/// Shows what the plugins have to say on this computer and sends it to the
/// person's phone.
fn tell(app: &AppHandle, rings: Vec<Ring>) {
    if rings.is_empty() {
        return;
    }
    let private = access(app, |rt| Ok(rt.store.private_alerts)).unwrap_or(true);
    for r in rings.iter().filter(|r| r.mac) {
        show(app, r, private);
    }
    let phone: Vec<Ring> = rings.into_iter().filter(|r| r.phone).collect();
    if phone.is_empty() {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        if let Ok(ready) = online::bells(&app, &phone, None, false) {
            note(&app, ready)
        }
    });
}
fn show(app: &AppHandle, ring: &Ring, private: bool) -> bool {
    let (title, body) = if private {
        ("Vibemon", tr("You have a notification."))
    } else {
        (ring.name.as_str(), ring.text.as_str())
    };
    let shown = app.notification().builder().title(title).body(body).show();
    shown.is_ok()
}
fn note(app: &AppHandle, ready: bool) {
    let now = if ready { 1 } else { -1 };
    if plugins(app).phone.swap(now, Ordering::AcqRel) != now {
        let _ = app.emit(REFRESH, "work");
    }
}
/// Whether the service rings the phone, as far as this run knows.
pub fn phone(app: &AppHandle) -> i8 {
    plugins(app).phone.load(Ordering::Acquire)
}

/// A tile that reads at its own hour is told when the hour has come.
pub fn due(app: &AppHandle) {
    let due = access(app, |rt| {
        let (now, offset) = clock();
        let open = rt.store.setup == super::DONE && !rt.store.paused;
        Ok(open && rt.store.board.any_due(now, offset))
    });
    if due == Ok(true) {
        let _ = app.emit(REFRESH, "due");
    }
}

/// Looks at every alert. Called every minute and a half.
pub fn ring(app: &AppHandle) {
    let found = access(app, |rt| {
        if rt.store.setup != super::DONE
            || rt.store.board.own.iter().all(|o| o.bell.list.is_empty())
        {
            return Ok(None);
        }
        let facts = facts(app, rt);
        let before: Vec<_> = rt.store.board.own.iter().map(|o| o.bell.clone()).collect();
        let rings = rt.store.board.ring(&facts);
        if !before.iter().eq(rt.store.board.own.iter().map(|o| &o.bell)) {
            persist(rt)
        }
        Ok(Some((rings, rt.store.board.coming(&facts))))
    });
    let Ok(Some((rings, coming))) = found else {
        return;
    };
    tell(app, rings);
    // The dated ones go to the service when they change, so the phone rings
    // while this computer is off.
    let p = plugins(app);
    let text = serde_json::to_string(&coming).unwrap_or_default();
    let same = p
        .coming
        .lock()
        .is_ok_and(|c| *c == text || (c.is_empty() && coming.is_empty()));
    if same || clock().0 < p.hold.load(Ordering::Acquire) {
        return;
    }
    match online::bells(app, &[], Some(&coming), false) {
        Ok(true) => {
            if let Ok(mut c) = p.coming.lock() {
                *c = text
            }
            note(app, true)
        }
        Ok(false) => {
            p.hold.store(clock().0 + 3_600, Ordering::Release);
            note(app, false)
        }
        Err(_) => {}
    }
}

/// Sends one alert now, so the person sees how it arrives. Blocks.
pub fn sample(app: &AppHandle, value: &str) -> Result<serde_json::Value> {
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Sample {
        id: String,
        alert: String,
    }
    let s: Sample = serde_json::from_str(value).map_err(|_| tr("That request isn't valid."))?;
    let (ring, private) = access(app, |rt| {
        let facts = facts(app, rt);
        let ring = rt.store.board.sample(&s.id, &s.alert, &facts);
        let ring = ring.ok_or_else(|| tr("That plugin is gone.").to_owned())?;
        Ok((ring, rt.store.private_alerts))
    })?;
    let mac = ring.mac && show(app, &ring, private);
    let phone = if !ring.phone {
        "off"
    } else {
        match online::bells(app, std::slice::from_ref(&ring), None, true) {
            Ok(ready) => {
                note(app, ready);
                if ready {
                    "sent"
                } else {
                    "soon"
                }
            }
            Err(_) => "failed",
        }
    };
    Ok(serde_json::json!({"mac": mac, "phone": phone}))
}

/// Opens a plugin in a window of its own, or brings that window forward. One
/// of the market has its name on the screen only, so that comes along.
fn window(app: &AppHandle, value: &str) -> Result<()> {
    let (id, said) = value.split_once('\t').unwrap_or((value, ""));
    let name = access(app, |rt| {
        let own = rt.store.board.own(id);
        own.map(|o| o.name.clone())
            .ok_or_else(|| tr("That plugin is gone.").to_owned())
    })?;
    let label = format!("{OWN}{id}");
    if let Some(w) = app.get_webview_window(&label) {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        return Ok(());
    }
    let said: String = said.chars().filter(|c| !c.is_control()).take(60).collect();
    let title = [&name, &said].into_iter().find(|n| !n.is_empty());
    let title = title.map_or("Vibemon", String::as_str);
    let builder = WebviewWindowBuilder::new(app, &label, WebviewUrl::App("index.html".into()))
        .title(title)
        .inner_size(980.0, 700.0)
        .min_inner_size(520.0, 420.0)
        .center()
        .disable_drag_drop_handler()
        .background_color(tauri::window::Color(33, 30, 25, 255));
    #[cfg(target_os = "macos")]
    let builder = builder
        .title_bar_style(tauri::TitleBarStyle::Overlay)
        .hidden_title(true);
    let w = builder
        .build()
        .inspect_err(|_| handled(Operation::Window))
        .map_err(|_| tr("Couldn't open the window.").to_owned())?;
    #[cfg(target_os = "macos")]
    no_peers(&w);
    let _ = w.set_focus();
    Ok(())
}
/// Windows of plugins that are gone close, and every one takes the new name.
pub fn windows(app: &AppHandle) {
    let Ok(names) = access(app, |rt| {
        let own = rt.store.board.own.iter();
        Ok(own
            .map(|o| (o.id.clone(), o.name.clone()))
            .collect::<Vec<_>>())
    }) else {
        return;
    };
    for (label, w) in app.webview_windows() {
        let Some(id) = label.strip_prefix(OWN) else {
            continue;
        };
        match names.iter().find(|n| n.0 == id) {
            Some((_, name)) if !name.is_empty() => {
                let _ = w.set_title(name);
            }
            Some(_) => {}
            None => {
                let _ = w.destroy();
            }
        }
    }
}

/// Writes the night's chat between the tools for one tile, from the short
/// facts the board already shows.
fn chat(app: &AppHandle, value: &str) -> Result<()> {
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Chat {
        board: String,
        facts: Vec<String>,
    }
    let invalid = tr("That request isn't valid.");
    let chat: Chat = serde_json::from_str(value).map_err(|_| invalid)?;
    require(named(&chat.board) && value.len() <= 8 * 1024, invalid)?;
    let hand = tool(app)?;
    let run = begin(app, "chat", &hand.id, false)?;
    let app = app.clone();
    std::thread::spawn(move || {
        let _ = app.emit(REFRESH, "making");
        let facts: String = chat
            .facts
            .iter()
            .take(12)
            .map(|f| format!("- {}\n", f.chars().take(160).collect::<String>()))
            .collect();
        let outcome = writer::ask_live(
            hand.tool,
            &hand.program,
            &Run {
                dir: hand.dir.as_deref(),
                ..Run::default()
            },
            &maker::chat_job(),
            &format!("Today's facts:\n{facts}"),
        )
        .and_then(|answer| {
            access(&app, |rt| {
                let lines = maker::chat_lines(&answer, &rt.home).ok_or_else(|| {
                    trf(
                        "Couldn't read the answer from {tool}.",
                        &[("tool", hand.tool.name())],
                    )
                })?;
                rt.store.board.change(
                    buddy::board::Change::Read {
                        board: chat.board.clone(),
                        plugin: "chat".into(),
                        data: lines,
                        away: None,
                    },
                    clock().0,
                )?;
                persist(rt);
                Ok(())
            })
        });
        end(&app, run, outcome)
    });
    Ok(())
}

pub fn act(
    app: &AppHandle,
    from: &str,
    operation: &str,
    value: Option<&str>,
) -> Option<Result<serde_json::Value>> {
    let value = value.unwrap_or_default();
    let done = match operation {
        "pluginMake" => make(app, value),
        "pluginChat" => chat(app, value),
        "pluginKeep" => return Some(keep(app, from, value)),
        "pluginWork" => work(app, value),
        "pluginWindow" => window(app, value),
        "accounts" => {
            look(app, value == "now");
            Ok(())
        }
        "accountAdd" => sign_in(app, value),
        "accountStop" => {
            plugins(app).stop.store(true, Ordering::Release);
            Ok(())
        }
        _ => return None,
    };
    Some(done.map(|()| serde_json::Value::Null))
}
