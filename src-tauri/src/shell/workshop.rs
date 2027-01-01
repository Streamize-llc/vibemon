//! The app's end of making plugins from inside a coding tool: it listens on
//! this computer's private socket while the person has the switch on, keeps
//! what is drawn as a draft, has the work window photograph it, and tells the
//! person when it is done.
use super::{
    access, board, clock, content, millis, online, persist, upgrade, Shell, DONE, REFRESH,
};
use buddy::{
    board::Change,
    content::Stage,
    i18n::{tr, trf},
    state::Workshop,
};
use crew_core::{require, Result};
use crew_platform as os;
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Mutex,
    },
    time::Duration,
};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_notification::NotificationExt;
use uuid::Uuid;
use vibemon_desktop::{
    terminal::link,
    workshop::{self, install, Answer, Call, Drawn, Last, Proof},
};

/// How long the window may take for the photographs. The coding tool itself
/// waits a minute.
const LOOKING: Duration = Duration::from_secs(40);

#[derive(Default)]
pub struct Bench {
    listening: AtomicBool,
    /// The command is being put into the tools, or taken out.
    fitting: AtomicBool,
    /// What each session of a coding tool drew last, newest at the end.
    last: Mutex<Vec<(String, Last)>>,
    /// Drawings the window is looking at.
    eyes: Mutex<Vec<(String, mpsc::SyncSender<Proof>)>>,
}
fn bench(app: &AppHandle) -> &Bench {
    &app.state::<Shell>().inner().bench
}
pub fn fitting(app: &AppHandle) -> bool {
    bench(app).fitting.load(Ordering::Acquire)
}
/// Trying the whole way out by hand: a development build with the invented
/// sample listens too. What is shipped has no such run.
pub fn trial() -> Option<String> {
    let how = cfg!(debug_assertions).then(|| std::env::var("CREW_WORKSHOP_TRIAL"));
    how.and_then(|h| h.ok())
}
fn real(app: &AppHandle) -> bool {
    let shell = app.state::<Shell>();
    !shell.smoke && !shell.memory
}
fn open(app: &AppHandle) -> bool {
    if trial().is_some() {
        return !app.state::<Shell>().exiting.load(Ordering::Acquire);
    }
    real(app)
        && online::unlocked(app)
        && !upgrade::required(app)
        && !app.state::<Shell>().exiting.load(Ordering::Acquire)
        && access(app, |rt| {
            let store = &rt.store;
            // What was started from the app is answered with the switch off too.
            let making = || {
                let all = store.folders.iter().flat_map(|f| &f.content.pieces);
                all.into_iter().any(|p| p.stage == Stage::Making)
            };
            Ok(rt.vault.is_some() && store.setup == DONE && (store.workshop.on || making()))
        })
        .unwrap_or(false)
}

/// Listens from now on, if the person wants it.
pub fn start(app: &AppHandle) {
    if !open(app) {
        return;
    }
    let Ok(dir) = workshop::endpoint() else {
        return;
    };
    if bench(app).listening.swap(true, Ordering::AcqRel) {
        return;
    }
    let app = app.clone();
    // The app from before an update can still hold the place, and a system can
    // take it away later, so it is tried again.
    std::thread::spawn(move || loop {
        let asked = app.clone();
        let _ = os::serve_wide(&dir, move |raw| {
            if !open(&asked) {
                return None;
            }
            let call: Call = serde_json::from_slice(raw).ok()?;
            serde_json::to_vec(&answer(&asked, call)?).ok()
        });
        std::thread::sleep(Duration::from_secs(1))
    });
}

fn answer(app: &AppHandle, call: Call) -> Option<Answer> {
    let failed = |why: String| Answer::fails(why);
    if vibemon_desktop::content::TOOLS.contains(&call.tool.as_str()) {
        return Some(content::answer(app, call));
    }
    // A piece being made keeps the door open, for its own tools only.
    if trial().is_none() && !access(app, |rt| Ok(rt.store.workshop.on)).unwrap_or(false) {
        return None;
    }
    Some(match call.tool.as_str() {
        "plugin_guide" => workshop::guide(call.args),
        "plugin_open" => {
            access(app, |rt| Ok(workshop::open(&rt.store.board, call.args))).unwrap_or_else(failed)
        }
        "plugin_draw" => draw(app, call),
        "plugin_finish" => finish(app, call),
        _ => return None,
    })
}

fn draw(app: &AppHandle, call: Call) -> Answer {
    let id = call.args["id"].as_str().unwrap_or_default().to_owned();
    if !id.is_empty() && board::making(app).0 == id {
        return Answer::fails(
            "The app itself is changing this plugin right now. Try again in a minute.",
        );
    }
    let last = bench(app).last.lock().ok().and_then(|all| {
        let mine = all
            .iter()
            .rev()
            .find(|(t, l)| *t == call.turn && l.id == id);
        mine.map(|(_, l)| l.clone())
    });
    let fresh = format!("my-{:x}", millis());
    let drawn = access(app, |rt| {
        let drawn = workshop::draw(
            &mut rt.store.board,
            call.args,
            last.as_ref(),
            &fresh,
            clock().0,
        );
        if drawn.is_ok() {
            persist(rt)
        }
        Ok(drawn)
    });
    let drawn = match drawn {
        Ok(Ok(drawn)) => drawn,
        Ok(Err(why)) => return why,
        Err(why) => return Answer::fails(why),
    };
    if let Ok(mut all) = bench(app).last.lock() {
        all.retain(|(t, l)| *t != call.turn || l.id != drawn.last.id);
        all.push((call.turn, drawn.last.clone()));
        let extra = all.len().saturating_sub(64);
        all.drain(..extra);
    }
    let _ = app.emit(REFRESH, "draft");
    let proof = seen(app, &drawn);
    if let Some(p) = proof.as_ref().filter(|p| p.ran && drawn.full) {
        let fit = Change::Fit {
            id: drawn.last.id.clone(),
            at: drawn.last.at,
            fits: p.phone.is_empty(),
        };
        let _ = access(app, |rt| {
            rt.store.board.change(fit, clock().0)?;
            persist(rt);
            Ok(())
        });
    }
    workshop::judged(&drawn, proof)
}

/// Has the work window look at a drawing, hidden or not.
fn seen(app: &AppHandle, drawn: &Drawn) -> Option<Proof> {
    let token = Uuid::new_v4().to_string();
    let (send, looked) = mpsc::sync_channel(1);
    bench(app).eyes.lock().ok()?.push((token.clone(), send));
    let wish = workshop::wish(&token, drawn);
    let sent = app.emit_to("main", REFRESH, format!("proof:{wish}"));
    let proof = sent.ok().and_then(|()| looked.recv_timeout(LOOKING).ok());
    if let Ok(mut eyes) = bench(app).eyes.lock() {
        eyes.retain(|(t, _)| *t != token)
    }
    proof
}

/// For the sample run: draws one page the way a coding tool asks for it and
/// gives back how much the photographs hold, so a system whose web view can't
/// take them is found before anyone relies on it.
pub fn probe(app: &AppHandle) -> usize {
    let call = Call {
        turn: "probe".into(),
        client: String::new(),
        tool: "plugin_draw".into(),
        place: String::new(),
        args: serde_json::json!({"request": "probe", "html": workshop::PROBE, "name": "Probe", "lang": "en"}),
    };
    let answer = draw(app, call);
    if answer.failed || !answer.text.contains("nothing broken") {
        eprintln!("CREW_SMOKE drawing: {}", answer.text);
        return 0;
    }
    answer.pictures.iter().map(String::len).min().unwrap_or(0)
}

fn finish(app: &AppHandle, call: Call) -> Answer {
    let id = call.args["id"].as_str().unwrap_or_default().to_owned();
    let done = access(app, |rt| {
        let done = workshop::finish(&mut rt.store.board, call.args, clock().0);
        if done.is_ok() {
            persist(rt)
        }
        Ok(done)
    });
    let (name, answer) = match done {
        Ok(Ok(done)) => done,
        Ok(Err(why)) => return why,
        Err(why) => return Answer::fails(why),
    };
    let _ = app.emit(REFRESH, format!("draft:{id}"));
    board::windows(app);
    tell(app, &name, workshop::known(&call.client));
    answer
}
/// The person works in the coding tool, so the app is behind other windows.
fn tell(app: &AppHandle, name: &str, tool: &str) {
    let main = app.get_webview_window("main");
    if main.is_some_and(|w| w.is_focused().unwrap_or(false)) {
        return;
    }
    let now = jiff::ZonedDateTime::now();
    let how = access(app, |rt| {
        let s = &rt.store;
        let quiet = !s.notify || s.resting(now.hour(), now.minute());
        Ok((!quiet).then_some(s.private_alerts))
    });
    let Ok(Some(private)) = how else { return };
    let body = if private {
        tr("You have a notification.").to_owned()
    } else {
        trf(
            "{tool} drew {name}. Look at it and put it on your board.",
            &[("tool", tool), ("name", name)],
        )
    };
    let note = app.notification().builder().title("Vibemon").body(body);
    let _ = note.show();
}

// ---- the switch ---------------------------------------------------------------

struct Around {
    spots: Vec<buddy::state::Spot>,
    programs: [Option<PathBuf>; 2],
    home: PathBuf,
    binary: PathBuf,
}
fn around(app: &AppHandle) -> Result<Around> {
    let places = board::places(app)?;
    Ok(Around {
        spots: install::spots(&places, &board::folder()?),
        programs: board::programs(app),
        home: access(app, |rt| Ok(rt.roots.home.clone()))?,
        binary: std::env::current_exe().map_err(|_| tr("Try again in a moment."))?,
    })
}
fn switch(app: &AppHandle, on: bool) -> Result<()> {
    require(
        !app.state::<Shell>().smoke,
        tr("The sample run doesn't start a coding tool."),
    )?;
    let error = tr("This connection needs an unlocked local workspace.");
    require(access(app, |rt| Ok(rt.vault.is_some()))?, error)?;
    require(
        !on || board::programs(app).iter().any(Option::is_some),
        tr("Making plugins needs Claude Code or Codex on this computer."),
    )?;
    fit(app, on)
}
/// Starting two programs for every account takes seconds, so it happens
/// beside the screens.
fn fit(app: &AppHandle, on: bool) -> Result<()> {
    alone(app)?;
    let app = app.clone();
    std::thread::spawn(move || {
        if let Err(why) = fitted(&app, on) {
            let _ = app.emit(REFRESH, format!("make-failed:{why}"));
        }
    });
    Ok(())
}
/// One change of the command at a time. `fitted` ends it.
fn alone(app: &AppHandle) -> Result<()> {
    require(
        !bench(app).fitting.swap(true, Ordering::AcqRel),
        tr("Try again in a moment."),
    )
}
fn fitted(app: &AppHandle, on: bool) -> Result<()> {
    let _ = app.emit(REFRESH, "accounts");
    let outcome = if on { put(app) } else { take(app) };
    bench(app).fitting.store(false, Ordering::Release);
    start(app);
    let _ = app.emit(REFRESH, "accounts");
    outcome
}
/// Gives the tools the command for somebody who has not decided about it yet.
/// Without a tool, or when none takes it, nothing is said, and the next start
/// tries again: they did not ask for it. It takes seconds.
pub fn greet(app: &AppHandle) -> bool {
    let due = real(app)
        && board::programs(app).iter().any(Option::is_some)
        && std::env::current_exe().is_ok_and(|program| !link::passing(&program))
        && access(app, |rt| {
            Ok(rt.vault.is_some() && rt.store.commands_due()[0])
        })
        .unwrap_or(false);
    if !due || alone(app).is_err() {
        return false;
    }
    let _ = fitted(app, true);
    access(app, |rt| Ok(rt.store.workshop.on)).unwrap_or(false)
}
fn put(app: &AppHandle) -> Result<()> {
    let a = around(app)?;
    let before = access(app, |rt| Ok(rt.store.workshop.clone()))?;
    let (gone, kept): (Vec<_>, Vec<_>) =
        before.spots.into_iter().partition(|s| !a.spots.contains(s));
    install::remove(&gone, &a.programs, &a.home);
    let (spots, why) = install::add(&a.spots, &a.programs, &a.binary, &a.home);
    // One that did not take it this time keeps nothing half done.
    install::remove(&install::lost(kept, &spots), &a.programs, &a.home);
    access(app, |rt| {
        rt.store.workshop = Workshop {
            on: !spots.is_empty(),
            // On before, and no tool here takes it now: that was nobody's
            // decision, so it comes back with the tool.
            settled: !spots.is_empty() || (before.settled && !before.on),
            given: install::given(&a.binary),
            spots,
        };
        persist(rt);
        Ok(())
    })?;
    why.map_or(Ok(()), Err)
}
fn take(app: &AppHandle) -> Result<()> {
    // Off at once: the tools hear that before their settings are changed.
    let spots = access(app, |rt| {
        rt.store.workshop.on = false;
        rt.store.workshop.settled = true;
        persist(rt);
        Ok(rt.store.workshop.spots.clone())
    })?;
    let a = around(app)?;
    install::remove(&spots, &a.programs, &a.home);
    access(app, |rt| {
        rt.store.workshop = Workshop::off();
        persist(rt);
        Ok(())
    })
}
/// After an update the program can be somewhere else, a tool can be new, and
/// a switch-off can have been cut short. Called once the tools are known.
pub fn repair(app: &AppHandle) {
    if !real(app) {
        return;
    }
    let Ok(state) = access(app, |rt| {
        Ok(rt.vault.is_some().then(|| rt.store.workshop.clone()))
    }) else {
        return;
    };
    let Some(state) = state else { return };
    if !state.on {
        if !state.spots.is_empty() {
            let _ = fit(app, false);
        }
        return;
    }
    let Ok(a) = around(app) else { return };
    if install::stale(&state, &a.spots, &a.programs, &install::given(&a.binary)) {
        let _ = fit(app, true);
    }
}
/// Everything was erased: nothing of ours stays in the tools either.
pub fn forget(app: &AppHandle, state: Workshop) {
    let Ok(a) = around(app) else { return };
    if !state.spots.is_empty() {
        std::thread::spawn(move || install::remove(&state.spots, &a.programs, &a.home));
    }
}

pub fn act(
    app: &AppHandle,
    from: &str,
    operation: &str,
    value: Option<&str>,
) -> Option<Result<serde_json::Value>> {
    let value = value.unwrap_or_default();
    let run = match operation {
        "workshop" => |app: &AppHandle, value: &str| switch(app, value == "on"),
        "pluginProof" => looked,
        _ => return None,
    };
    let done = require(
        from == "main",
        tr("Only the app's own screens can do this."),
    )
    .and_then(|()| run(app, value));
    Some(done.map(|()| serde_json::Value::Null))
}
fn looked(app: &AppHandle, value: &str) -> Result<()> {
    let invalid = tr("That request isn't valid.");
    let proof: Proof = serde_json::from_str(value).map_err(|_| invalid)?;
    let eyes = bench(app).eyes.lock().map_err(|_| invalid)?;
    if let Some((_, send)) = eyes.iter().find(|(t, _)| *t == proof.token) {
        let _ = send.try_send(proof);
    }
    Ok(())
}
