//! Two local windows and one menu bar item. The work window holds every
//! screen. The small window opens under the menu bar mark. Neither can reach
//! the network, a shell or the file system except through the commands here.
use buddy::{
    history::Roots,
    i18n::{self, tr, trf},
    now,
    picks::Ask,
    state::{self, Action, Live, Report, Store, DONE},
};
use crew_core::{require, Result};
use crew_platform as os;
use crew_storage::Vault;
use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicI64, AtomicU64, AtomicUsize, Ordering},
        Mutex,
    },
    time::Duration,
};
use tauri::{
    image::Image,
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewWindow, WindowEvent,
};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
use tauri_plugin_notification::NotificationExt;
use vibemon_desktop::{
    diagnostics::{self, handled, Operation},
    live, locale, maker, motion, sample, tools, updates, upgrade,
    writer::{self, Writer},
};

mod assistant;
mod board;
mod carry;
mod content;
mod near;
mod online;
mod phone;
mod posts;
mod readers;
mod teams;
mod terminal;
mod workshop;

const REFRESH: &str = "buddy-refresh";
const ROUTE: &str = "buddy-route";
const STORE_FILES: [&str; 5] = [
    "crew.sqlite3",
    "crew.sqlite3-wal",
    "crew.sqlite3-shm",
    "crew.sqlite3-journal",
    "workspace.lock",
];
const MAX_IMAGE: usize = 8 * 1024 * 1024;

struct Runtime {
    store: Store,
    vault: Option<Vault>,
    roots: Roots,
    home: String,
    error: String,
}
pub struct Shell {
    data: Mutex<Runtime>,
    scanning: AtomicBool,
    /// A folder was added while a pass was under way: read once more.
    again: AtomicBool,
    /// The person asked for ideas: look for them after this pass.
    wanted: AtomicBool,
    broker: AtomicBool,
    /// Claude Code and Codex on this computer, looked up at start.
    writers: Mutex<[Option<PathBuf>; 2]>,
    writing: AtomicU64,
    plugins: board::Plugins,
    bench: workshop::Bench,
    command: terminal::Bench,
    studio: content::Bench,
    /// What goes to the networks and to the person's phone.
    carry: carry::Carry,
    limits: Mutex<Vec<buddy::limits::Gauge>>,
    /// What is read only while a page asks for it.
    facts: Mutex<buddy::readings::Readings>,
    /// The pages a terminal shows, and the second each is looked at until.
    watch: Mutex<Vec<(String, i64)>>,
    /// How many sessions waited for the person at the last look.
    waiting: AtomicUsize,
    /// The minute the screens were last told how long sessions have waited.
    minute: AtomicI64,
    /// Waits the person was already told about: the row and when it began.
    told: Mutex<BTreeMap<String, i64>>,
    exiting: AtomicBool,
    hidden_at: AtomicI64,
    /// The work window was closed in full screen: hide it once it is out.
    #[cfg(target_os = "macos")]
    conceal: AtomicBool,
    smoke: bool,
    memory: bool,
}

fn clock() -> (i64, i32) {
    let now = jiff::ZonedDateTime::now();
    (now.timestamp().as_second(), now.offset().seconds() / 60)
}
fn millis() -> i64 {
    jiff::Timestamp::now().as_millisecond()
}
fn data_dir() -> Result<PathBuf> {
    Ok(os::root()
        .map_err(|_| tr("Couldn't find your user folder."))?
        .join("buddy"))
}
fn open_store() -> std::result::Result<(Vault, Store), String> {
    let dir = data_dir().inspect_err(|_| handled(Operation::OpenStore))?;
    let vault = Vault::unlock(&dir)
        .inspect_err(|_| handled(Operation::OpenStore))
        .map_err(|_| tr("Couldn't open the local store."))?;
    let mut store = vault
        .load::<Store>()
        .inspect_err(|_| handled(Operation::LoadStore))
        .map_err(|_| tr("Couldn't read what was stored."))?;
    store.upgrade();
    Ok((vault, store))
}
fn persist(rt: &mut Runtime) {
    let Runtime {
        vault,
        store,
        error,
        ..
    } = rt;
    if let Some(v) = vault {
        if v.save(store).is_err() {
            handled(Operation::SaveStore);
            *error = tr("Couldn't save your changes.").into()
        }
    }
}
fn access<T>(app: &AppHandle, f: impl FnOnce(&mut Runtime) -> Result<T>) -> Result<T> {
    let shell = app.state::<Shell>();
    let mut rt = shell
        .data
        .lock()
        .inspect_err(|_| handled(Operation::LockStore))
        .map_err(|_| tr("The app's data is locked. Try again."))?;
    // The week a post counts in is the one where the person is now.
    rt.store.offset = clock().1;
    f(&mut rt)
}
fn guard(window: &WebviewWindow) -> Result<()> {
    let url = window
        .url()
        .map_err(|_| tr("This window isn't available."))?;
    let local = matches!(
        (url.scheme(), url.host_str()),
        ("tauri", Some("localhost"))
            | ("http", Some("tauri.localhost"))
            | ("https", Some("tauri.localhost"))
    );
    let dev = cfg!(debug_assertions)
        && url.scheme() == "http"
        && url.host_str() == Some("127.0.0.1")
        && url.port() == Some(1420);
    require(
        (matches!(window.label(), "main" | "pop") || own(window))
            && (local || dev)
            && url.username().is_empty()
            && url.password().is_none(),
        tr("Only the app's own screens can do this."),
    )
}
/// A window that shows one plugin and nothing else of the app.
fn own(window: &WebviewWindow) -> bool {
    window.label().starts_with(board::OWN)
}
/// The little such a window may ask for.
const OF_OWN: [&str; 9] = [
    "account",
    "ready",
    "main",
    "pluginKeep",
    "pluginWork",
    "resumeText",
    "minimize",
    "zoom",
    "pluginWindow",
];
#[tauri::command]
fn report_error(window: WebviewWindow, fault: diagnostics::WebFault) -> Result<()> {
    guard(&window)?;
    diagnostics::web(window.label() == "pop", fault);
    Ok(())
}
fn report(app: &AppHandle) -> Result<Report> {
    let shell = app.state::<Shell>();
    let unlocked = online::unlocked(app);
    let scanning = shell.scanning.load(Ordering::Acquire);
    let smoke = shell.smoke;
    let update = upgrade::view(app);
    let writers = shell
        .writers
        .lock()
        .map(|w| [w[0].is_some(), w[1].is_some()])
        .unwrap_or_default();
    let seats = app.state::<live::Shared>().seats();
    let (making, draft) = board::making(app);
    let accounts = board::known(app);
    let signing = board::signing(app);
    let fitting = workshop::fitting(app);
    let bells = board::phone(app);
    let able = content::able(app);
    let limits = shell.limits.lock().map(|l| l.clone()).unwrap_or_default();
    let facts = shell.facts.lock().map(|f| f.clone()).unwrap_or_default();
    let watched = readers::watched(app);
    let (writing, picking) = posts::busy(&shell.writing);
    access(app, |rt| {
        let (now, offset) = clock();
        let locked = Store {
            system: rt.store.system,
            language: rt.store.language,
            ..Store::default()
        };
        let store = if unlocked { &rt.store } else { &locked };
        let facts = readers::begun(store, &watched, facts);
        Ok(store.report(
            now,
            offset,
            &rt.home,
            Live {
                scanning,
                error: rt.error.clone(),
                claude: rt.roots.claude.len(),
                codex: rt.roots.codex.len(),
                protected: rt.vault.is_some(),
                sample: smoke,
                writers,
                writing,
                picking,
                update,
                now: live::board(store, if unlocked { &seats } else { &[] }, &rt.home, now),
                limits: if unlocked { limits } else { Vec::new() },
                facts: if unlocked { facts } else { Default::default() },
                making,
                draft,
                accounts: if unlocked { accounts } else { Vec::new() },
                signing,
                bells,
                fitting,
                able,
            },
        ))
    })
}

/// What the menu bar needs to know: paused, ideas not looked at yet, and how
/// many open sessions wait for the person and work.
fn glance(app: &AppHandle) -> (bool, usize, usize, usize) {
    if !online::unlocked(app) {
        return (true, 0, 0, 0);
    }
    let seats = app.state::<live::Shared>().seats();
    access(app, |rt| {
        let b = live::board(&rt.store, &seats, &rt.home, clock().0);
        Ok((
            rt.store.paused,
            waiting_posts(&rt.store),
            b.waiting(),
            b.working(),
        ))
    })
    .unwrap_or((false, 0, 0, 0))
}

/// Products with a post nobody has looked at yet, new proposals, and pieces
/// that wait for a decision.
fn waiting_posts(store: &Store) -> usize {
    store
        .folders
        .iter()
        .filter(|f| f.on)
        .filter(|f| f.ideas.iter().any(|i| i.waits() && !i.seen))
        .count()
        + store.content_waits(clock().0)
}

fn mark(app: &AppHandle) {
    let (asleep, posts, waiting, _) = glance(app);
    if let Some(tray) = app.tray_by_id("buddy") {
        let mac = cfg!(target_os = "macos");
        let eyes = if asleep {
            motion::Eyes::Closed
        } else {
            motion::Eyes::Front
        };
        // As many as the moving slime shows, so the item keeps its width.
        let size = match app.try_state::<motion::Handle>() {
            Some(motion) if !asleep => motion.size(),
            _ => 1,
        };
        let frames = vec![(motion::Pose::Rest, eyes); size];
        let (rgba, w, h) = motion::row(&frames, posts > 0, mac);
        // Plain set_icon drops the template flag on macOS.
        let _ = tray.set_icon_with_as_template(
            Some(Image::new_owned(rgba, w, h)),
            motion::shape_only(posts > 0, mac),
        );
    }
    status(app, asleep, posts, waiting);
    // The moving slime draws its next frame over this still one at once.
    if let Some(motion) = app.try_state::<motion::Handle>() {
        motion.kick()
    }
    // A change of folders, tools or pause is looked at again at once.
    app.state::<live::Shared>().kick()
}

/// The tooltip, and on macOS a number beside the slime: how many sessions
/// wait for the person, or else how many ideas for a post are new. Only the
/// number shows in the menu bar, nothing of a session or a post.
fn status(app: &AppHandle, asleep: bool, posts: usize, waiting: usize) {
    if let Some(tray) = app.tray_by_id("buddy") {
        let waits = trf(
            "Vibemon · {count} waiting for you",
            &[("count", &waiting.to_string())],
        );
        let _ = tray.set_tooltip(Some(if asleep {
            tr("Vibemon · Paused")
        } else if waiting > 0 {
            waits.as_str()
        } else if posts > 0 {
            tr("Vibemon · Something to post")
        } else {
            "Vibemon"
        }));
        let shown = if asleep {
            0
        } else if waiting > 0 {
            waiting
        } else {
            posts
        };
        let _ = tray.set_title((shown > 0).then(|| shown.to_string()));
    }
}

/// The number and the tooltip after something changed on its own.
fn status_now(app: &AppHandle) {
    let (asleep, posts, waiting, _) = glance(app);
    status(app, asleep, posts, waiting);
    if let Some(motion) = app.try_state::<motion::Handle>() {
        motion.kick()
    }
}

/// Runs after every look at the open sessions. Tells the screens when
/// something changed, keeps the number beside the slime right, and sends one
/// notice for a session that has been stopped for the person for a minute.
fn now_tick(app: &AppHandle, changed: bool) {
    if !online::unlocked(app) {
        return;
    }
    let shell = app.state::<Shell>();
    let seats = app.state::<live::Shared>().seats();
    let (_, looking) = posts::busy(&shell.writing);
    let Ok((asleep, posts, board, allowed, private, open)) = access(app, |rt| {
        let s = &rt.store;
        let time = jiff::ZonedDateTime::now();
        let (at, offset) = clock();
        let board = live::board(s, &seats, &rt.home, at);
        // What a signed-in computer tells the phone: sessions of projects
        // whose sync is on by title and state, every other one as a count.
        // Before setup is finished there is nothing to say at all.
        let open = (s.setup == DONE).then(|| {
            let (mut open, ripe) =
                buddy::snapshot::open(&board, &s.folders, &rt.home, !s.paused, at);
            open.finding = Some(s.finding(looking, at, offset));
            (open, ripe)
        });
        Ok((
            s.paused,
            waiting_posts(s),
            board,
            s.setup == DONE && s.notify && s.waiting && !s.resting(time.hour(), time.minute()),
            s.private_alerts,
            open,
        ))
    }) else {
        return;
    };
    if let Some((open, ripe)) = open {
        if !upgrade::required(app) {
            online::now(app, open, ripe)
        }
    }
    board::follow(app);
    content::mind(app);
    let waiting = board.waiting();
    let now = clock().0;
    // The screens show how long each session has been in its state, so they
    // are told once a minute while any is open, and at once on a change.
    let minute = if board.rows.is_empty() { 0 } else { now / 60 };
    let turned = shell.minute.swap(minute, Ordering::AcqRel) != minute;
    if changed || turned || shell.waiting.swap(waiting, Ordering::AcqRel) != waiting {
        shell.waiting.store(waiting, Ordering::Release);
        status(app, asleep, posts, waiting);
        let _ = app.emit(REFRESH, "now");
    }
    let mut due: Vec<&now::Now> = Vec::new();
    if let Ok(mut told) = shell.told.lock() {
        // A session that went on is forgotten, so its next stop is told again.
        told.retain(|id, since| {
            board
                .rows
                .iter()
                .any(|r| &r.id == id && r.since == *since && r.status.blocked())
        });
        for row in &board.rows {
            if row.waits
                && row.status.blocked()
                && now - row.since >= now::NOTICE
                && !told.contains_key(&row.id)
                && allowed
            {
                told.insert(row.id.clone(), row.since);
                due.push(row)
            }
        }
    }
    let Some(first) = due.first() else {
        return;
    };
    // A project name is the person's own label and the reason is one of
    // three fixed sentences. Nothing a session said is sent.
    let title = if private {
        "Vibemon".to_owned()
    } else if due.len() > 1 {
        trf(
            "{count} sessions are waiting for you",
            &[("count", &due.len().to_string())],
        )
    } else {
        trf("{name} is waiting for you", &[("name", &first.name)])
    };
    let body = if private {
        tr("You have a notification.")
    } else {
        match first.status {
            now::Status::Approval => tr("It needs your approval to go on."),
            now::Status::Question => tr("It asked you a question."),
            _ => tr("It stopped until you look."),
        }
    };
    let _ = app.notification().builder().title(title).body(body).show();
}

/// One notice on Friday afternoon that the week's review is ready. Sent at
/// most once a week and only when the person turned it on.
fn remind(app: &AppHandle) {
    if !online::unlocked(app) {
        return;
    }
    if upgrade::required(app) {
        return;
    }
    let now = jiff::ZonedDateTime::now();
    let due = now.weekday() == jiff::civil::Weekday::Friday && (16..22).contains(&now.hour());
    let week =
        (now.timestamp().as_second() + i64::from(now.offset().seconds())).div_euclid(7 * 86_400);
    let send = access(app, |rt| {
        let s = &mut rt.store;
        let active = s.folders.iter().any(|f| f.on && f.ver > 0);
        if s.resting(now.hour(), now.minute())
            || !(due && s.setup == DONE && s.notify && s.topics[2] && active && s.nudged != week)
        {
            return Ok(false);
        }
        s.nudged = week;
        persist(rt);
        Ok(true)
    })
    .unwrap_or(false);
    if send {
        let _ = app
            .notification()
            .builder()
            .title("Vibemon")
            .body(tr("Your weekly review is ready."))
            .show();
    }
}

/// The command that makes plugins and the one for the terminal come switched
/// on: once the first setup is finished, and after an update once the person
/// has read what is new. A development build would point their own tools at
/// itself, so there the switches wait to be pressed.
fn greet(app: &AppHandle) {
    if cfg!(debug_assertions)
        || !online::unlocked(app)
        || upgrade::required(app)
        || upgrade::view(app).after
    {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let typed = terminal::greet(&app);
        if workshop::greet(&app) || typed {
            let _ = app.emit(REFRESH, "greeted");
        }
    });
}

/// Reads changed session files off the main thread, then merges the result.
/// No listener for a preview, a locked vault, or an app without grants.
fn start_tools(app: &AppHandle) {
    workshop::start(app);
    terminal::start(app);
    if !online::unlocked(app) {
        return;
    }
    let state = app.state::<Shell>();
    if state.memory || state.smoke || state.broker.load(Ordering::Acquire) {
        return;
    }
    if !access(app, |rt| {
        Ok(rt.vault.is_some()
            && rt
                .store
                .folders
                .iter()
                .any(|f| f.connections.iter().any(|c| c.kind != 0)))
    })
    .unwrap_or(false)
    {
        return;
    }
    let Ok(dir) = tools::endpoint() else { return };
    if state.broker.swap(true, Ordering::AcqRel) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let mut last = 0i64;
        let _ = os::serve(&dir, |raw| {
            if !online::unlocked(&app)
                || upgrade::required(&app)
                || app.state::<Shell>().exiting.load(Ordering::Acquire)
            {
                return None;
            }
            let response = access(&app, |rt| {
                Ok(rt
                    .vault
                    .as_ref()
                    .and_then(|_| tools::answer(&rt.store, clock().0, raw)))
            })
            .ok()??;
            match response {
                tools::Answer::Data(b) => Some(b),
                tools::Answer::Signal => {
                    let now = millis();
                    if now.saturating_sub(last) > 800 {
                        last = now;
                        rescan(&app)
                    }
                    Some(b"true".to_vec())
                }
            }
        });
        app.state::<Shell>().broker.store(false, Ordering::Release);
    });
}

fn rescan(app: &AppHandle) {
    let shell = app.state::<Shell>();
    // A version that must update reads nothing new until it does.
    if shell.smoke
        || !online::unlocked(app)
        || upgrade::required(app)
        || shell.scanning.swap(true, Ordering::AcqRel)
    {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let planned = access(&app, |rt| {
            Ok((!rt.store.paused).then(|| (rt.store.plan(clock().0), rt.roots.clone())))
        })
        .ok()
        .flatten();
        let _ = app.emit(REFRESH, "scan");
        if let Some((plan, roots)) = planned {
            board::gauge(&app);
            let scanned = state::scan(&plan, &roots);
            if !online::unlocked(&app) {
                app.state::<Shell>()
                    .scanning
                    .store(false, Ordering::Release);
                return;
            }
            let _ = access(&app, |rt| {
                rt.store.absorb(clock().0, scanned);
                persist(rt);
                Ok(())
            });
        }
        app.state::<Shell>()
            .scanning
            .store(false, Ordering::Release);
        let _ = app.emit(REFRESH, "change");
        status_now(&app);
        let shell = app.state::<Shell>();
        if shell.again.swap(false, Ordering::AcqRel) {
            return rescan(&app);
        }
        if shell.wanted.swap(false, Ordering::AcqRel) {
            if let Err(why) = posts::pick(&app, Ask::Week, true) {
                let _ = app.emit(REFRESH, format!("write-failed:{why}"));
            }
            return;
        }
        // Once a week, and only where the person agreed to it.
        let due = access(&app, |rt| {
            let (now, offset) = clock();
            Ok(rt.vault.is_some() && rt.store.offers_due(now, offset))
        });
        if due == Ok(true) {
            let _ = posts::pick(&app, Ask::Week, false);
        }
    });
}

/// Hide a window. On macOS a window in full screen has a Space of its own:
/// hidden there it stays in full screen and keeps that Space, and hidden
/// while it is leaving, macOS shows it again when the animation ends, so the
/// close button seemed not to work. Leave full screen first and hide on
/// AppKit's notice that the window is out (hide_when_out_of_full_screen).
fn conceal(window: &tauri::Window) {
    #[cfg(target_os = "macos")]
    if window.is_fullscreen().unwrap_or(false) || in_full_screen(window) {
        let shell = window.state::<Shell>();
        shell.conceal.store(true, Ordering::Release);
        let _ = window.set_fullscreen(false);
        // If macOS never reports the end of the animation, hide anyway.
        let w = window.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(3));
            if w.state::<Shell>().conceal.swap(false, Ordering::AcqRel) {
                let _ = w.hide();
            }
        });
        return;
    }
    let _ = window.hide();
}
/// macOS orders a window back in when it finishes leaving full screen, so a
/// window hidden any earlier comes straight back. Hide it on the notice
/// AppKit posts once the window is out.
#[cfg(target_os = "macos")]
fn hide_when_out_of_full_screen(window: &WebviewWindow) {
    use objc2::runtime::AnyObject;
    use objc2_app_kit::{NSWindow, NSWindowDidExitFullScreenNotification};
    use objc2_foundation::NSNotificationCenter;
    let Ok(ptr) = window.ns_window() else {
        return;
    };
    let w = window.clone();
    let block = block2::RcBlock::new(move |_| {
        if w.state::<Shell>().conceal.swap(false, Ordering::AcqRel) {
            let _ = w.hide();
        }
    });
    // SAFETY: the pointer is this window's live NSWindow; setup runs on the
    // main thread, and with no queue the block runs where AppKit posts the
    // notice, the main thread.
    unsafe {
        let ns = &*(ptr as *const NSWindow);
        let token = NSNotificationCenter::defaultCenter()
            .addObserverForName_object_queue_usingBlock(
                Some(NSWindowDidExitFullScreenNotification),
                Some(AsRef::<AnyObject>::as_ref(ns)),
                None,
                &block,
            );
        // The work window lives as long as the app; so does the observer.
        std::mem::forget(token);
    }
}
/// What AppKit says, not what was last asked for.
#[cfg(target_os = "macos")]
fn in_full_screen(window: &tauri::Window) -> bool {
    use objc2_app_kit::{NSWindow, NSWindowStyleMask};
    let Ok(ptr) = window.ns_window() else {
        return false;
    };
    // SAFETY: Tauri hands out the live NSWindow of this window, and window
    // events arrive on the main thread.
    let ns = unsafe { &*(ptr as *const NSWindow) };
    ns.styleMask().contains(NSWindowStyleMask::FullScreen)
}

fn show_main(app: &AppHandle, route: Option<&str>) {
    if let Some(pop) = app.get_webview_window("pop") {
        let _ = pop.hide();
    }
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
        if let Some(route) = route {
            let _ = app.emit_to("main", ROUTE, route);
        }
    }
}
fn show_pop(app: &AppHandle, anchor: Option<PhysicalPosition<f64>>) {
    let Some(win) = app.get_webview_window("pop") else {
        return;
    };
    let at = anchor.or_else(|| app.cursor_position().ok());
    let monitor = at
        .and_then(|p| app.monitor_from_point(p.x, p.y).ok().flatten())
        .or_else(|| app.primary_monitor().ok().flatten());
    if let Some(m) = monitor {
        let area = m.work_area();
        let f = m.scale_factor();
        let gap = (8. * f) as i32;
        let w = (372. * f) as i32;
        let h = ((728. * f) as i32).min(area.size.height as i32 - gap * 2);
        let _ = win.set_size(PhysicalSize::new(w as u32, h as u32));
        let left = area.position.x + gap;
        let right = area.position.x + area.size.width as i32 - w - gap;
        let top = area.position.y + gap;
        let bottom = area.position.y + area.size.height as i32 - h - gap;
        let x = at
            .filter(|_| anchor.is_some())
            .map_or(right, |p| p.x as i32 - w / 2)
            .clamp(left, right.max(left));
        // The Windows tray sits under the work area. The macOS bar sits above it.
        let y = if at.is_some_and(|p| p.y as i32 > area.position.y + area.size.height as i32 / 2) {
            bottom
        } else {
            top
        };
        let _ = win.set_position(PhysicalPosition::new(x, y));
    }
    let _ = win.show();
    let _ = win.set_focus();
    let _ = app.emit_to("pop", REFRESH, "open");
}
fn toggle_pop(app: &AppHandle, anchor: Option<PhysicalPosition<f64>>) {
    let shell = app.state::<Shell>();
    let visible = app
        .get_webview_window("pop")
        .is_some_and(|w| w.is_visible().unwrap_or(false));
    // A click on the mark first blurs the open window. Do not reopen it.
    if visible || millis() - shell.hidden_at.load(Ordering::Acquire) < 250 {
        if let Some(pop) = app.get_webview_window("pop") {
            let _ = pop.hide();
        }
        return;
    }
    let done = access(app, |rt| Ok(rt.store.setup == DONE)).unwrap_or(false);
    if done {
        show_pop(app, anchor)
    } else {
        show_main(app, None)
    }
}
/// The last thing before the process ends, however it ends: save, then put a
/// downloaded update in place, which opens next time. Safe to call twice.
fn wrap_up(app: &AppHandle) {
    let Some(shell) = app.try_state::<Shell>() else {
        return;
    };
    if !shell.exiting.swap(true, Ordering::AcqRel) {
        let _ = access(app, |rt| {
            persist(rt);
            if let Some(v) = &rt.vault {
                let _ = v.checkpoint();
            }
            Ok(())
        });
        if shell.smoke {
            println!("CREW_SAVED")
        }
    }
    if app.try_state::<upgrade::Upgrades>().is_some() {
        upgrade::quit(app)
    }
}
fn finish(app: &AppHandle) {
    wrap_up(app);
    app.exit(0)
}
/// Saves everything before an update replaces the app. Waits for a coding
/// tool that is still writing a draft.
fn before_update(app: &AppHandle) -> Result<()> {
    let shell = app.state::<Shell>();
    require(
        shell.writing.load(Ordering::Acquire) == 0,
        tr("A draft is being written. Restart after it finishes."),
    )?;
    shell.exiting.store(true, Ordering::Release);
    access(app, |rt| {
        persist(rt);
        if let Some(v) = &rt.vault {
            let _ = v.checkpoint();
        }
        Ok(())
    })
}
fn update_failed(app: &AppHandle) {
    app.state::<Shell>().exiting.store(false, Ordering::Release)
}

/// The menu bar item's menu, in the current language.
fn tray_menu(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let open = MenuItem::with_id(app, "main", tr("Open work window"), true, None::<&str>)?;
    let pause = MenuItem::with_id(
        app,
        "pause",
        tr("Pause or resume reading"),
        true,
        None::<&str>,
    )?;
    let quit = MenuItem::with_id(app, "quit", tr("Quit Vibemon"), true, None::<&str>)?;
    let divider = PredefinedMenuItem::separator(app)?;
    Menu::with_items(app, &[&open, &pause, &divider, &quit])
}

/// The menus at the top of the Mac's screen, in the current language. They are
/// the usual ones, and carry the shortcuts for copying and closing.
#[cfg(target_os = "macos")]
fn app_menu(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    use tauri::menu::{AboutMetadata, Submenu, WINDOW_SUBMENU_ID};
    type Item = PredefinedMenuItem<tauri::Wry>;
    let about = AboutMetadata {
        name: Some("Vibemon".into()),
        version: Some(app.package_info().version.to_string()),
        ..Default::default()
    };
    let rule = || Item::separator(app);
    Menu::with_items(
        app,
        &[
            &Submenu::with_items(
                app,
                "Vibemon",
                true,
                &[
                    &Item::about(app, Some(tr("About Vibemon")), Some(about))?,
                    &rule()?,
                    &Item::services(app, Some(tr("Services")))?,
                    &rule()?,
                    &Item::hide(app, Some(tr("Hide Vibemon")))?,
                    &Item::hide_others(app, Some(tr("Hide Others")))?,
                    &rule()?,
                    &Item::quit(app, Some(tr("Quit Vibemon")))?,
                ],
            )?,
            &Submenu::with_items(
                app,
                tr("File"),
                true,
                &[&Item::close_window(app, Some(tr("Close Window")))?],
            )?,
            &Submenu::with_items(
                app,
                tr("Edit"),
                true,
                &[
                    &Item::undo(app, Some(tr("Undo")))?,
                    &Item::redo(app, Some(tr("Redo")))?,
                    &rule()?,
                    &Item::cut(app, Some(tr("Cut")))?,
                    &Item::copy(app, Some(tr("Copy")))?,
                    &Item::paste(app, Some(tr("Paste")))?,
                    &Item::select_all(app, Some(tr("Select All")))?,
                ],
            )?,
            &Submenu::with_items(
                app,
                tr("View"),
                true,
                &[&Item::fullscreen(app, Some(tr("Enter Full Screen")))?],
            )?,
            &Submenu::with_id_and_items(
                app,
                WINDOW_SUBMENU_ID,
                tr("Window"),
                true,
                &[
                    &Item::minimize(app, Some(tr("Minimize")))?,
                    &Item::maximize(app, Some(tr("Zoom")))?,
                ],
            )?,
        ],
    )
}

/// Draws every native menu again in the current language.
fn relabel(app: &AppHandle) {
    if let (Some(tray), Ok(menu)) = (app.tray_by_id("buddy"), tray_menu(app)) {
        let _ = tray.set_menu(Some(menu));
    }
    #[cfg(target_os = "macos")]
    if let Ok(menu) = app_menu(app) {
        let _ = app.set_menu(menu);
    }
}

fn tray(app: &AppHandle) -> tauri::Result<()> {
    let menu = tray_menu(app)?;
    let (rgba, w, h) = motion::pixels(
        (motion::Pose::Rest, motion::Eyes::Front),
        false,
        cfg!(target_os = "macos"),
    );
    let builder = TrayIconBuilder::with_id("buddy")
        .icon(Image::new_owned(rgba, w, h))
        .tooltip("Vibemon")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "main" => show_main(app, None),
            "pause" => {
                let _ = access(app, |rt| {
                    rt.store.paused = !rt.store.paused;
                    persist(rt);
                    Ok(())
                });
                mark(app);
                let _ = app.emit(REFRESH, "change");
                rescan(app)
            }
            "quit" => finish(app),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                position,
                ..
            } = event
            {
                toggle_pop(tray.app_handle(), Some(position))
            }
        });
    #[cfg(target_os = "macos")]
    let builder = builder.icon_as_template(true);
    builder.build(app)?;
    Ok(())
}

#[tauri::command]
fn load(window: WebviewWindow, app: AppHandle) -> Result<Report> {
    guard(&window)?;
    report(&app)
}

#[tauri::command]
fn act(window: WebviewWindow, app: AppHandle, mut action: Action) -> Result<Report> {
    guard(&window)?;
    require(
        !own(&window) || matches!(&action, Action::Board { .. }),
        tr("Only the app's own screens can do this."),
    )?;
    maker::fill(&mut action);
    require(!upgrade::required(&app), upgrade::HELD)?;
    // The words on the sign-in page can be changed before signing in.
    let words = matches!(&action, Action::Level { key, .. } if key == "language");
    require(
        words || online::unlocked(&app),
        tr("Sign in to open your workspace."),
    )?;
    let removing = matches!(&action, Action::Remove { .. });
    let boards = matches!(&action, Action::Board { .. });
    let finished = matches!(&action, Action::Finish {});
    let effect = access(&app, |rt| {
        let home = rt.home.clone();
        if let Action::Remove { id } = &action {
            if rt.vault.is_some() {
                if let Some(folder) = rt.store.folders.iter().find(|f| f.id == *id) {
                    tools::forget(folder)
                }
            }
        }
        let effect = rt.store.act(action, clock().0, &home)?;
        persist(rt);
        Ok(effect)
    })?;
    if removing {
        let _ = app.emit(REFRESH, "social");
    }
    if boards {
        board::windows(&app)
    }
    if finished {
        greet(&app)
    }
    if let Some(on) = effect.autostart.filter(|_| !app.state::<Shell>().smoke) {
        let launcher = app.autolaunch();
        let changed = if on {
            launcher.enable()
        } else {
            launcher.disable()
        };
        if changed.is_err() {
            handled(Operation::ConfigureAutostart);
            let _ = access(&app, |rt| {
                rt.store.login = !on;
                persist(rt);
                Ok(())
            });
            return Err(tr("Couldn't change the open-at-login setting.").into());
        }
    }
    if effect.relabel {
        relabel(&app)
    }
    mark(&app);
    if effect.pick {
        app.state::<Shell>().wanted.store(true, Ordering::Release)
    }
    if effect.rescan || effect.pick {
        // The ideas are looked for once the newest work has been read.
        let shell = app.state::<Shell>();
        if shell.scanning.load(Ordering::Acquire) {
            shell.again.store(true, Ordering::Release)
        }
        rescan(&app)
    }
    let _ = app.emit(REFRESH, "change");
    report(&app)
}

/// A small request a window sent as JSON.
fn asked<T: serde::de::DeserializeOwned>(value: Option<&str>, most: usize) -> Result<T> {
    value
        .filter(|v| v.len() <= most)
        .and_then(|v| serde_json::from_str(v).ok())
        .ok_or_else(|| tr("That request isn't valid.").into())
}

async fn save_as(name: &str, kind: &str, extension: &str, bytes: Vec<u8>) -> Result<bool> {
    let Some(target) = rfd::AsyncFileDialog::new()
        .set_file_name(name)
        .add_filter(kind, &[extension])
        .save_file()
        .await
    else {
        return Ok(false);
    };
    target
        .write(&bytes)
        .await
        .inspect_err(|_| handled(Operation::SaveFile))
        .map_err(|_| tr("Couldn't save the file."))?;
    Ok(true)
}

#[tauri::command]
async fn shell_action(
    window: WebviewWindow,
    app: AppHandle,
    operation: String,
    value: Option<String>,
) -> Result<serde_json::Value> {
    guard(&window)?;
    require(
        !own(&window) || OF_OWN.contains(&operation.as_str()),
        tr("Only the app's own screens can do this."),
    )?;
    require(upgrade::allowed(&app, &operation), upgrade::HELD)?;
    require(
        matches!(
            operation.as_str(),
            "account"
                | "login"
                | "logout"
                | "loginStop"
                | "number"
                | "policy"
                | "terms"
                | "ready"
                | "hide"
                | "main"
                | "pop"
                | "minimize"
                | "zoom"
                | "quit"
                | "updateCheck"
                | "updateInstall"
                | "updateLater"
                | "updateSeen"
                | "download"
        ) || online::unlocked(&app),
        tr("Sign in to open your workspace."),
    )?;
    let smoke = app.state::<Shell>().smoke;
    let mut out = serde_json::Value::Null;
    if operation == "number" {
        require(
            window.label() == "main",
            tr("Only the app's own screens can do this."),
        )?;
    }
    if let Some(done) = board::act(&app, window.label(), &operation, value.as_deref()) {
        return done;
    }
    if let Some(done) = workshop::act(&app, window.label(), &operation, value.as_deref()) {
        return done;
    }
    if let Some(done) = terminal::act(&app, window.label(), &operation, value.as_deref()).await {
        return done;
    }
    if let Some(done) = content::act(&app, &operation, value.as_deref()).await {
        return done;
    }
    if let Some(done) = carry::act(&app, &operation, value.as_deref()) {
        return done;
    }
    // The account, SNS posting and sync operations live in their own module.
    if let Some(done) = online::act(&app, &operation, value.clone()).await {
        return done;
    }
    match operation.as_str() {
        "previewTools" => {
            require(
                window.label() == "main",
                tr("Only the app's own screens can do this."),
            )?;
            let change = tools::parse(value.as_deref().unwrap_or(""))?;
            let result = access(&app, |rt| {
                let error = tr("This connection needs an unlocked local workspace.");
                require(rt.vault.is_some(), error)?;
                let binary = std::env::current_exe().map_err(|_| error)?;
                tools::preview(
                    &rt.store,
                    &change,
                    clock().0,
                    std::path::Path::new(&rt.home),
                    &binary,
                )?;
                Ok(binary.to_string_lossy().into_owned())
            });
            out = match result {
                Ok(binary) => serde_json::json!({"binary":binary}),
                Err(error) => serde_json::json!({"error":error}),
            }
        }
        "tools" | "setTools" => {
            require(
                window.label() == "main",
                tr("Only the app's own screens can do this."),
            )?;
            let change = if operation == "setTools" {
                Some(tools::parse(value.as_deref().unwrap_or(""))?)
            } else {
                None
            };
            let items = access(&app, |rt| {
                let Some(change) = change else {
                    return Ok(tools::status(&rt.store, clock().0));
                };
                let error = tr("This connection needs an unlocked local workspace.");
                let vault = rt.vault.as_mut().ok_or(error)?;
                let binary = std::env::current_exe().map_err(|_| error)?;
                tools::apply(
                    &mut rt.store,
                    change,
                    clock().0,
                    std::path::Path::new(&rt.home),
                    &binary,
                    |s| {
                        vault
                            .save(s)
                            .inspect_err(|_| handled(Operation::SaveStore))
                            .map_err(|_| tr("Couldn't save your changes.").into())
                    },
                )
            })?;
            start_tools(&app);
            out = serde_json::to_value(items).map_err(|_| tr("Couldn't read what was stored."))?;
        }
        "terms" | "policy" | "download" => {
            if !smoke {
                let url = match operation.as_str() {
                    "terms" => "https://streamize.notion.site/vibemon-terms",
                    "policy" => "https://streamize.notion.site/vibemon-privacy",
                    _ => "https://vibemon.dev/download",
                };
                open::that_detached(url)
                    .inspect_err(|_| handled(Operation::OpenBrowser))
                    .map_err(|_| tr("Couldn't open the browser."))?;
            }
        }
        "ready" => {
            let setup = access(&app, |rt| Ok(rt.store.setup))?;
            if window.label() == "main" && (smoke || setup != DONE || !online::unlocked(&app)) {
                show_main(&app, None)
            }
        }
        "hide" if smoke && window.label() == "main" => finish(&app),
        "hide" => window
            .hide()
            .inspect_err(|_| handled(Operation::Window))
            .map_err(|_| tr("Couldn't hide the window."))?,
        "minimize" => window
            .minimize()
            .inspect_err(|_| handled(Operation::Window))
            .map_err(|_| tr("Couldn't minimize the window."))?,
        "zoom" => {
            let full = window.is_maximized().unwrap_or(false);
            if full {
                window.unmaximize()
            } else {
                window.maximize()
            }
            .inspect_err(|_| handled(Operation::Window))
            .map_err(|_| tr("Couldn't resize the window."))?
        }
        "main" => show_main(&app, value.as_deref().filter(|v| v.len() <= 80)),
        "resumeText" => {
            // Copy only on request. No process is launched and nothing is approved.
            let seats = app.state::<live::Shared>().seats();
            let command = access(&app, |rt| {
                Ok(live::resume_command(
                    &rt.store,
                    &seats,
                    &rt.home,
                    clock().0,
                    value.as_deref().unwrap_or_default(),
                ))
            })?;
            out = command
                .ok_or(tr(
                    "That session is no longer available. Refresh the session list.",
                ))?
                .into();
        }
        "pop" => show_pop(&app, None),
        "quit" => finish(&app),
        "scan" => rescan(&app),
        "updateCheck" => {
            require(!smoke, updates::INACTIVE)?;
            let auto = access(&app, |rt| Ok(rt.store.auto_update))?;
            upgrade::check(&app, true, auto)
        }
        "updateInstall" => upgrade::install(&app)?,
        "updateLater" => upgrade::later(&app),
        "updateSeen" => {
            upgrade::seen(&app);
            greet(&app)
        }
        "pluginRing" => {
            let app = app.clone();
            out = tauri::async_runtime::spawn_blocking(move || {
                board::sample(&app, value.as_deref().unwrap_or_default())
            })
            .await
            .map_err(|_| tr("Try again in a moment."))??
        }
        "write" => {
            require(!smoke, tr("The sample run doesn't start other programs."))?;
            #[derive(serde::Deserialize)]
            #[serde(deny_unknown_fields)]
            struct Wish {
                id: u64,
                #[serde(default)]
                wish: String,
            }
            let ask: Wish = asked(value.as_deref(), 2_000)?;
            posts::write(&app, ask.id, &ask.wish)?
        }
        "look" => {
            require(!smoke, tr("The sample run doesn't start other programs."))?;
            #[derive(serde::Deserialize)]
            #[serde(deny_unknown_fields)]
            struct Look {
                /// One product, or all whose turn it is.
                #[serde(default)]
                id: u64,
            }
            let ask: Look = asked(value.as_deref(), 200)?;
            let what = if ask.id == 0 {
                Ask::Week
            } else {
                Ask::One(ask.id)
            };
            posts::pick(&app, what, true)?
        }
        "answer" => {
            #[derive(serde::Deserialize)]
            #[serde(deny_unknown_fields)]
            struct Answer {
                id: u64,
                post: String,
                #[serde(default)]
                before: String,
            }
            let ask: Answer = asked(value.as_deref(), 20_000)?;
            let app = app.clone();
            out = tauri::async_runtime::spawn_blocking(move || {
                posts::answer(&app, ask.id, &ask.post, &ask.before)
            })
            .await
            .map_err(|_| tr("Try again in a moment."))??
            .into()
        }
        "piece" => {
            #[derive(serde::Deserialize)]
            #[serde(deny_unknown_fields)]
            struct Place {
                id: u64,
                idea: String,
                place: String,
            }
            let ask: Place = asked(value.as_deref(), 400)?;
            let to = app.clone();
            tauri::async_runtime::spawn_blocking(move || {
                posts::piece(&to, ask.id, &ask.idea, &ask.place)
            })
            .await
            .map_err(|_| tr("Try again in a moment."))??;
            let _ = app.emit(REFRESH, "change");
        }
        "writeFrom" => {
            #[derive(serde::Deserialize)]
            #[serde(deny_unknown_fields)]
            struct From {
                id: u64,
                source: String,
            }
            let from: From = asked(value.as_deref(), 200)?;
            posts::write_from(&app, from.id, &from.source)?
        }
        "introduce" => {
            let id: u64 = value
                .as_deref()
                .and_then(|v| v.parse().ok())
                .ok_or(tr("Choose a project from the list."))?;
            let app = app.clone();
            let about = tauri::async_runtime::spawn_blocking(move || posts::introduce(&app, id))
                .await
                .map_err(|_| tr("Try again in a moment."))??;
            out = about
        }
        "addFolder" => {
            require(!smoke, tr("The sample run doesn't add folders."))?;
            let Some(folder) = rfd::AsyncFileDialog::new()
                .set_title(tr("Choose a project folder"))
                .pick_folder()
                .await
            else {
                return Ok(out);
            };
            let path = folder.path().to_path_buf();
            let text = path
                .to_str()
                .ok_or(tr("This path isn't supported."))?
                .to_owned();
            require(
                path.is_absolute() && path.is_dir() && !os::network_path(&text),
                tr("Choose a folder on this computer."),
            )?;
            access(&app, |rt| {
                let home = rt.home.clone();
                rt.store.add(&text, &home);
                persist(rt);
                Ok(())
            })?;
            rescan(&app)
        }
        "erase" => {
            require(!smoke, tr("The sample run has no data to erase."))?;
            let memory = app.state::<Shell>().memory;
            let (command, link) = access(&app, |rt| {
                Ok((rt.store.workshop.clone(), rt.store.terminal.clone()))
            })?;
            access(&app, |rt| {
                if rt.vault.is_some() {
                    for folder in &rt.store.folders {
                        tools::forget(folder)
                    }
                }
                rt.vault = None;
                rt.store = Store::default();
                rt.error.clear();
                if memory {
                    return Ok(());
                }
                let dir = data_dir()?;
                for name in STORE_FILES {
                    match std::fs::remove_file(dir.join(name)) {
                        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                            handled(Operation::EraseStore);
                            return Err(tr("Couldn't erase the stored files.").to_string());
                        }
                        _ => (),
                    }
                }
                match open_store() {
                    Ok((vault, store)) => {
                        rt.vault = Some(vault);
                        rt.store = store
                    }
                    Err(e) => rt.error = e,
                }
                Ok(())
            })?;
            let _ = app.autolaunch().disable();
            workshop::forget(&app, command);
            terminal::forget(&app, &link);
            // Accounts signed in to from here go with everything else.
            if let Ok(dir) = board::folder() {
                let _ = std::fs::remove_dir_all(dir);
            }
            board::windows(&app);
            content::forget();
            diagnostics::forget_reports();
            upgrade::forget(&app);
            mark(&app);
            let _ = app.emit(REFRESH, "change");
            rescan(&app)
        }
        "export" => {
            let data = access(&app, |rt| Ok(rt.store.export()))?;
            let bytes = serde_json::to_vec_pretty(&data)
                .inspect_err(|_| handled(Operation::Export))
                .map_err(|_| tr("Couldn't export."))?;
            out = save_as("Vibemon_Local.json", "JSON", "json", bytes)
                .await?
                .into()
        }
        "diagnose" => {
            let view = report(&app)?;
            let data = serde_json::json!({
                "client": "Vibemon", "build": view.build, "platform": std::env::consts::OS,
                "collector": if view.settings.paused { "paused" } else { "ready" },
                "protected": view.live.protected, "historyFolders": view.live.claude + view.live.codex,
                "projects": view.projects.len(),
                "sessions": view.projects.iter().map(|p| p.count).sum::<u32>(),
                "lastScan": view.settings.scanned,
            });
            let bytes = serde_json::to_vec_pretty(&data)
                .inspect_err(|_| handled(Operation::Export))
                .map_err(|_| tr("Couldn't export."))?;
            out = save_as("Vibemon_Diagnostics.json", "JSON", "json", bytes)
                .await?
                .into()
        }
        "savePng" => {
            use base64::Engine;
            let encoded = value.ok_or(tr("No image."))?;
            require(
                encoded.len() <= MAX_IMAGE * 4 / 3 + 4,
                tr("The image is too large."),
            )?;
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(encoded)
                .map_err(|_| tr("Couldn't read the image."))?;
            require(
                bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]),
                tr("Only PNG images can be saved."),
            )?;
            out = save_as("Vibemon.png", "PNG", "png", bytes).await?.into()
        }
        _ => return Err(tr("Unknown window command.").into()),
    }
    Ok(out)
}

#[derive(serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Render {
    ok: bool,
    entry_screens: usize,
    width: u32,
    height: u32,
    projects: usize,
    drafts: usize,
    overflow: bool,
    rendered: bool,
    /// Length of a plugin page drawn in its closed frame.
    frames: usize,
    palettes: usize,
    png: usize,
}

#[tauri::command]
async fn smoke_verified(window: WebviewWindow, app: AppHandle, value: Render) -> Result<()> {
    guard(&window)?;
    require(
        app.state::<Shell>().smoke,
        tr("Only available in the sample run."),
    )?;
    let view = report(&app)?;
    let tray = app.tray_by_id("buddy").is_some();
    let isolated = access(&app, |rt| {
        Ok(rt.vault.is_none() && rt.roots.claude.is_empty() && rt.roots.codex.is_empty())
    })?;
    let windows = ["main", "pop"]
        .iter()
        .all(|label| app.get_webview_window(label).is_some());
    let visible = window.is_visible().unwrap_or(false);
    let drawing = app.clone();
    let photographs = tauri::async_runtime::spawn_blocking(move || workshop::probe(&drawing))
        .await
        .unwrap_or(0);
    let asking = app.clone();
    let told = tauri::async_runtime::spawn_blocking(move || terminal::probe(&asking))
        .await
        .unwrap_or(0);
    let passed = value.ok
        && photographs > 4_000
        && told == 3
        && visible
        && value.entry_screens == 5
        && value.rendered
        && value.frames > 200
        && !value.overflow
        && value.width >= 900
        && value.height >= 600
        && value.projects == view.projects.len()
        && value.projects == 3
        && value.drafts == 2
        && value.palettes == state::THEMES.len()
        && value.png > 20_000
        && tray
        && windows
        && isolated;
    let result = serde_json::json!({
        "passed": passed, "platform": std::env::consts::OS, "app": env!("CARGO_PKG_VERSION"),
        "render": value, "tray": tray, "windows": windows, "visible": visible, "isolated": isolated,
        "projects": view.projects.len(), "photographs": photographs, "told": told,
    });
    // A Windows GUI program may have no stdout. Only an actual render can
    // acknowledge a test run. No filename or content comes from the webview.
    if let Ok(nonce) = std::env::var("CREW_SMOKE_NONCE") {
        use std::io::Write;
        require(
            nonce.len() == 32 && nonce.bytes().all(|b| b.is_ascii_hexdigit()),
            "Bad fixture",
        )?;
        let file = std::env::temp_dir().join(format!("crew-render-{nonce}.json"));
        if std::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(file)
            .and_then(|mut output| writeln!(output, "{result}"))
            .is_err()
        {
            app.exit(4);
            return Ok(());
        }
    }
    println!("CREW_SMOKE {result}");
    // A person checking the windows by eye keeps them open until the timer ends.
    if let Some(hold) = std::env::var_os("CREW_SMOKE_HOLD") {
        if hold == "pop" {
            show_pop(&app, None);
        }
        return Ok(());
    }
    // The Mac run ends the way Cmd+Q does, so the test sees that it saves.
    #[cfg(target_os = "macos")]
    if passed {
        return app
            .run_on_main_thread(|| {
                if let Some(main) = objc2::MainThreadMarker::new() {
                    // From the run loop, as a key press would. Called from
                    // here it would wait for the event being handled now.
                    let app = objc2_app_kit::NSApplication::sharedApplication(main);
                    let none: Option<&objc2::runtime::AnyObject> = None;
                    // SAFETY: NSApplication answers terminate: with one object.
                    unsafe {
                        let _: () = objc2::msg_send![
                            &*app,
                            performSelector: objc2::sel!(terminate:),
                            withObject: none,
                            afterDelay: 0.0f64
                        ];
                    }
                }
            })
            .map_err(|e| e.to_string());
    }
    app.exit(if passed { 0 } else { 2 });
    Ok(())
}

pub fn launch(smoke: bool, memory: bool, demo: bool) -> tauri::Result<()> {
    // All isolation controls are shared with the automated, offline sample.
    let smoke = smoke || demo;
    let mut builder = tauri::Builder::default();
    if !smoke {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _, _| {
            show_main(app, None)
        }));
    }
    // Builds without a signed channel never load the updater.
    if let Ok(source) = updates::Source::config() {
        builder = builder.plugin(
            tauri_plugin_updater::Builder::new()
                .pubkey(source.key())
                .build(),
        );
    }
    builder
        .register_uri_scheme_protocol(board::SCHEME, |context, request| {
            board::serve(context.app_handle(), &request)
        })
        .register_asynchronous_uri_scheme_protocol(content::SCHEME, |context, request, answer| {
            let (app, window) = (
                context.app_handle().clone(),
                context.webview_label().to_owned(),
            );
            // A video is read from the disk, which a window does not wait for.
            std::thread::spawn(move || answer.respond(content::serve(&app, &window, &request)));
        })
        .plugin(board::seal())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::Builder::new().build())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .setup(move |app| {
            // Messages before the store opens use the system's language.
            i18n::set(locale::system());
            let home = if smoke {
                PathBuf::from(sample::HOME)
            } else {
                directories_home().ok_or_else(|| std::io::Error::other("no home folder"))?
            };
            let mut rt = Runtime {
                store: Store::default(),
                vault: None,
                roots: Roots::default(),
                home: home.to_string_lossy().into_owned(),
                error: String::new(),
            };
            if smoke {
                rt.store = sample::store(clock().0);
                if demo {
                    rt.store.setup = 0;
                }
            } else {
                rt.roots = Roots::discover(&home, |key| std::env::var(key).ok());
                if memory {
                    rt.error = tr("Nothing is saved in this run.").into()
                } else {
                    match open_store() {
                        Ok((vault, store)) => {
                            rt.vault = Some(vault);
                            rt.store = store;
                            rt.store.board.stock(maker::shelf, clock().0);
                        }
                        Err(e) => {
                            rt.error =
                                trf("{error} Nothing is saved in this run.", &[("error", &e)])
                        }
                    }
                }
                rt.store.login = app.autolaunch().is_enabled().unwrap_or(false);
            }
            rt.store.system = locale::system();
            let shown = rt.home.clone();
            rt.store.apply_language(clock().0, &shown);
            // The invented sample never runs a program; the real app looks for
            // the two coding tools once, off the main thread.
            let writers = Mutex::new([None, None]);
            app.manage(Shell {
                data: Mutex::new(rt),
                scanning: AtomicBool::new(false),
                again: AtomicBool::new(false),
                wanted: AtomicBool::new(false),
                broker: AtomicBool::new(false),
                #[cfg(target_os = "macos")]
                conceal: AtomicBool::new(false),
                writers,
                writing: AtomicU64::new(0),
                plugins: board::Plugins::default(),
                bench: workshop::Bench::default(),
                command: terminal::Bench::default(),
                studio: content::Bench::default(),
                carry: carry::Carry::default(),
                limits: Mutex::new(if smoke {
                    sample::limits(clock().0)
                } else {
                    Vec::new()
                }),
                facts: Mutex::new(if smoke {
                    sample::facts(clock().0, clock().1)
                } else {
                    Default::default()
                }),
                watch: Mutex::default(),
                waiting: AtomicUsize::new(0),
                minute: AtomicI64::new(0),
                told: Mutex::new(BTreeMap::new()),
                exiting: AtomicBool::new(false),
                hidden_at: AtomicI64::new(0),
                smoke,
                memory,
            });
            // Updates need a place for their small policy file, so the
            // invented sample and a run that stores nothing have none.
            let dir = (!smoke && !memory).then(|| data_dir().ok()).flatten();
            app.manage(online::Online::new(smoke));
            if !smoke {
                online::attach(app.handle());
            }
            app.manage(upgrade::Upgrades::new(
                app.package_info().version.clone(),
                dir,
                upgrade::Hooks {
                    prepare: before_update,
                    abort: update_failed,
                },
            ));
            let open = live::Shared::default();
            if smoke {
                open.put(sample::seats(clock().0));
            }
            app.manage(open.clone());
            // Only now, with everything a page can ask for in place. Windows
            // answers the first page while it still makes the second window,
            // so windows made before this could ask too early and end the app.
            for window in &app.config().app.windows.clone() {
                tauri::WebviewWindowBuilder::from_config(app.handle(), window)?.build()?;
            }
            #[cfg(target_os = "macos")]
            for window in app.webview_windows().values() {
                board::no_peers(window)
            }
            #[cfg(target_os = "macos")]
            if let Some(main) = app.get_webview_window("main") {
                hide_when_out_of_full_screen(&main);
            }
            start_tools(app.handle());
            content::sweep(app.handle());
            relabel(app.handle());
            tray(app.handle())?;
            mark(app.handle());
            if !smoke {
                let handle = app.handle().clone();
                let home = home.clone();
                std::thread::spawn(move || {
                    let path = std::env::var("PATH").ok();
                    let found = Writer::ALL.map(|w| writer::find(w, &home, path.as_deref()));
                    if let Ok(mut w) = handle.state::<Shell>().writers.lock() {
                        *w = found
                    }
                    let _ = handle.emit(REFRESH, "writers");
                    workshop::repair(&handle);
                    terminal::repair(&handle);
                    greet(&handle);
                });
            }
            if demo {
                if let Some(how) = workshop::trial() {
                    workshop::start(app.handle());
                    let handle = app.handle().clone();
                    std::thread::spawn(move || {
                        std::thread::sleep(Duration::from_secs(3));
                        let _ = access(&handle, |rt| {
                            rt.store.setup = DONE;
                            Ok(())
                        });
                        let _ = handle.emit(REFRESH, "change");
                        if let Some(w) = handle
                            .get_webview_window("main")
                            .filter(|_| how == "hidden")
                        {
                            let _ = w.hide();
                        }
                    });
                }
                return Ok(());
            }
            if smoke {
                let handle = app.handle().clone();
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_secs(35));
                    eprintln!("CREW_SMOKE timed out");
                    handle.exit(3)
                });
                return Ok(());
            }
            let _ =
                app.global_shortcut()
                    .on_shortcut("CommandOrControl+Shift+Space", |app, _, e| {
                        if e.state == ShortcutState::Pressed {
                            toggle_pop(app, None)
                        }
                    });
            rescan(app.handle());
            if !smoke && !memory {
                let account_app = app.handle().clone();
                std::thread::spawn(move || loop {
                    online::maintain(&account_app);
                    std::thread::sleep(Duration::from_secs(45));
                    if account_app.state::<Shell>().exiting.load(Ordering::Acquire) {
                        break;
                    }
                });
            }
            // What may be read, for the slime and for the look at open sessions.
            let allowed = |app: &AppHandle| {
                if !online::unlocked(app) || upgrade::required(app) {
                    return None;
                }
                access(app, |rt| {
                    Ok(motion::Settings {
                        paused: rt.store.paused || rt.store.setup != DONE,
                        roots: rt.roots.clone(),
                        folders: rt
                            .store
                            .folders
                            .iter()
                            .filter(|f| f.on)
                            .map(|f| f.path.clone())
                            .collect(),
                        sources: [rt.store.sources[0], rt.store.sources[1]],
                        drafts: waiting_posts(&rt.store),
                    })
                })
                .ok()
            };
            let (reader, looker, painter, watcher) = (
                app.handle().clone(),
                app.handle().clone(),
                app.handle().clone(),
                app.handle().clone(),
            );
            let ended = open.clone();
            let moving = motion::spawn(
                cfg!(target_os = "macos"),
                move || allowed(&reader),
                move || {
                    let (_, _, waiting, working) = glance(&looker);
                    motion::Tally {
                        working,
                        waiting,
                        ended: ended.take_ended(),
                    }
                },
                move |rgba, w, h, template| {
                    // Plain set_icon drops the template flag on macOS.
                    if let Some(tray) = painter.tray_by_id("buddy") {
                        let image = Some(Image::new_owned(rgba, w, h));
                        let _ = tray.set_icon_with_as_template(image, template);
                    }
                },
                move || watcher.state::<Shell>().exiting.load(Ordering::Acquire),
            );
            let (reader, ticker, watcher) = (
                app.handle().clone(),
                app.handle().clone(),
                app.handle().clone(),
            );
            live::spawn(
                open,
                move || allowed(&reader),
                move |changed| now_tick(&ticker, changed),
                move || watcher.state::<Shell>().exiting.load(Ordering::Acquire),
            );
            app.manage(moving);
            readers::start(app.handle());
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                // Let the windows settle. A version that must update checks at once.
                if !upgrade::required(&handle) {
                    std::thread::sleep(Duration::from_secs(20));
                }
                let auto = access(&handle, |rt| Ok(rt.store.auto_update)).unwrap_or(false);
                upgrade::tick(&handle, auto)
            });
            let handle = app.handle().clone();
            std::thread::spawn(move || loop {
                std::thread::sleep(Duration::from_secs(90));
                if handle.state::<Shell>().exiting.load(Ordering::Acquire) {
                    break;
                }
                remind(&handle);
                if online::unlocked(&handle) && !upgrade::required(&handle) {
                    board::ring(&handle);
                    board::due(&handle)
                }
                rescan(&handle);
                if !upgrade::required(&handle) {
                    online::tick(&handle)
                }
                let auto = access(&handle, |rt| Ok(rt.store.auto_update)).unwrap_or(false);
                upgrade::tick(&handle, auto)
            });
            Ok(())
        })
        .on_window_event(|window, event| match event {
            WindowEvent::CloseRequested { api, .. } => {
                if window.label() == "main" && window.state::<Shell>().smoke {
                    finish(window.app_handle());
                } else if window.label().starts_with(board::OWN) {
                    // It holds nothing: what the plugin keeps is saved here.
                } else if !window.state::<Shell>().exiting.load(Ordering::Acquire) {
                    api.prevent_close();
                    conceal(window);
                }
            }
            WindowEvent::Focused(false) if window.label() == "pop" => {
                let shell = window.state::<Shell>();
                if !shell.smoke && window.is_visible().unwrap_or(false) {
                    shell.hidden_at.store(millis(), Ordering::Release);
                    let _ = window.hide();
                }
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            load,
            act,
            shell_action,
            report_error,
            smoke_verified
        ])
        .build(tauri::generate_context!())?
        .run(|app, event| match event {
            // Clicking the Dock icon brings the work window back.
            #[cfg(target_os = "macos")]
            tauri::RunEvent::Reopen { .. } => show_main(app, None),
            // Cmd+Q, the Dock, logging out and shutting down end a Mac app
            // without asking first: this is the only event they send.
            tauri::RunEvent::Exit => wrap_up(app),
            tauri::RunEvent::ExitRequested {
                code: None, api, ..
            } => {
                if !app.state::<Shell>().exiting.load(Ordering::Acquire) {
                    api.prevent_exit();
                    finish(app)
                }
            }
            _ => {}
        });
    Ok(())
}

fn directories_home() -> Option<PathBuf> {
    #[cfg(windows)]
    let key = "USERPROFILE";
    #[cfg(not(windows))]
    let key = "HOME";
    std::env::var_os(key)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
}
