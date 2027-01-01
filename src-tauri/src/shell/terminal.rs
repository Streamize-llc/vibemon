//! The app's end of the command `vibemon`: it answers terminals on this
//! computer's private socket while the person has the switch on, has the work
//! window read the records for them, and makes and removes the command.
use super::{access, board, clock, online, persist, show_main, upgrade, Shell, DONE, REFRESH};
use buddy::{board::Board, i18n::tr, state::Terminal};
use crew_core::{require, Result};
use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};
use tauri::{AppHandle, Emitter, Listener, Manager};
use vibemon_desktop::{
    live,
    terminal::{self, desk, desk::Desk, link},
};
use vibemon_terminal::wire::{Answer, State};

#[derive(Default)]
pub struct Bench {
    listening: AtomicBool,
    /// The command is being made or removed.
    fitting: AtomicBool,
    desk: Arc<Desk>,
}
fn bench(app: &AppHandle) -> &Bench {
    &app.state::<Shell>().inner().command
}
/// The invented sample and a run that stores nothing have no terminal, and
/// never touch this computer's folders.
fn real(app: &AppHandle) -> bool {
    let shell = app.state::<Shell>();
    !shell.smoke && !shell.memory
}
fn wanted(app: &AppHandle) -> bool {
    access(app, |rt| Ok(rt.store.terminal.on)).unwrap_or(false)
}

/// Listens from now on, if the person wants it. Once it does, it stays and
/// says what is in the way, also that the switch is off again.
pub fn start(app: &AppHandle) {
    if !real(app) || !wanted(app) {
        return;
    }
    let Ok(dir) = terminal::endpoint() else {
        return;
    };
    if bench(app).listening.swap(true, Ordering::AcqRel) {
        return;
    }
    // Whatever tells the screens to look again may read differently now.
    let desk = bench(app).desk.clone();
    app.listen_any(REFRESH, {
        let desk = desk.clone();
        move |event| {
            let why = event.payload().trim_start_matches('"');
            if !["terminal:", "proof:", "kept:"]
                .iter()
                .any(|own| why.starts_with(own))
            {
                desk.stale()
            }
        }
    });
    let host = Host {
        app: app.clone(),
        sample: false,
    };
    std::thread::spawn(move || desk::serve(&dir, desk, host));
}

/// For the sample run: hides the work window, has it read the invented
/// records the way a terminal does, and gives back how many projects came. So
/// a system whose hidden window falls asleep is found before anyone relies on
/// it. The window is shown again.
pub fn probe(app: &AppHandle) -> usize {
    let ask = serde_json::json!({"v": 1, "op": "show", "ids": [], "have": ""});
    let main = app.get_webview_window("main");
    if let Some(main) = &main {
        let _ = main.hide();
        // Long enough for the system to notice.
        std::thread::sleep(std::time::Duration::from_secs(2));
    }
    let host = Host {
        app: app.clone(),
        sample: true,
    };
    let raw = bench(app).desk.answer(&host, ask.to_string().as_bytes());
    if let Some(main) = &main {
        let _ = main.show();
    }
    raw.and_then(|raw| serde_json::from_slice::<Answer>(&raw).ok())
        .and_then(|answer| answer.payload?["projects"].as_array().map(Vec::len))
        .unwrap_or(0)
}

struct Host {
    app: AppHandle,
    /// The invented sample asks itself, without the switch.
    sample: bool,
}
impl desk::Host for Host {
    fn state(&self) -> Option<State> {
        let app = &self.app;
        if self.sample {
            return Some(State::Ok);
        }
        if app.state::<Shell>().exiting.load(Ordering::Acquire) {
            return None;
        }
        let now = access(app, |rt| {
            let s = &rt.store;
            Ok((
                rt.vault.is_some() && s.terminal.on,
                s.setup == DONE,
                s.paused,
            ))
        });
        let (on, done, paused) = now.unwrap_or_default();
        Some(if !on {
            State::Off
        } else if !online::unlocked(app) {
            State::Signin
        } else if upgrade::required(app) {
            State::Update
        } else if !done {
            State::Setup
        } else if paused {
            State::Paused
        } else {
            State::Ok
        })
    }
    fn boards(&self, run: &mut dyn FnMut(&mut Board)) -> bool {
        access(&self.app, |rt| {
            run(&mut rt.store.board);
            Ok(())
        })
        .is_ok()
    }
    fn kept(&self, came: bool) {
        // A card that is new on the board is more than a card that changed.
        let why = if came { "change" } else { "kept:terminal" };
        let _ = self.app.emit(REFRESH, why);
        board::settle(&self.app)
    }
    fn ask(&self, wish: &str) -> bool {
        // Without the window there is nobody who could answer.
        self.app.get_webview_window("main").is_some()
            && self
                .app
                .emit_to("main", REFRESH, format!("terminal:{wish}"))
                .is_ok()
    }
    fn watch(&self, ids: &[String]) {
        let shell = self.app.state::<Shell>();
        let list = shell.watch.lock();
        if list.is_ok_and(|mut l| desk::watch(&mut l, ids, clock().0)) {
            self.app.state::<live::Shared>().kick()
        }
    }
    fn show(&self, record: Option<&str>) {
        let route = record.map(|id| format!("evidence:{id}"));
        let app = self.app.clone();
        // Windows belong to the main thread.
        let _ = self
            .app
            .run_on_main_thread(move || show_main(&app, route.as_deref()));
    }
}

// ---- the switch ---------------------------------------------------------------

/// One change of the command at a time.
fn alone(app: &AppHandle, run: impl FnOnce() -> Result<()>) -> Result<()> {
    require(
        !bench(app).fitting.swap(true, Ordering::AcqRel),
        tr("Try again in a moment."),
    )?;
    let done = run();
    bench(app).fitting.store(false, Ordering::Release);
    done
}
fn save(app: &AppHandle, state: Terminal) -> Result<()> {
    access(app, |rt| {
        rt.store.terminal = state;
        persist(rt);
        Ok(())
    })
}
fn program() -> Result<PathBuf> {
    link::program().ok_or_else(|| tr("Try again in a moment.").into())
}
fn put(app: &AppHandle) -> Result<()> {
    let (home, old) = access(app, |rt| {
        Ok((rt.roots.home.clone(), rt.store.terminal.clone()))
    })?;
    let made = link::make(
        &link::Computer {
            home: &home,
            program: &program()?,
            folders: link::folders(&home),
            known: link::known(),
            shell: link::shell(),
            ask: &link::ask,
        },
        &old,
    );
    match made {
        Ok(state) => {
            save(app, state)?;
            start(app);
            Ok(())
        }
        Err(why) => {
            // It was on and its command is gone or somebody else's now.
            if old.on && !link::stands(&old) {
                save(
                    app,
                    Terminal {
                        on: true,
                        settled: true,
                        ..Terminal::default()
                    },
                )?
            }
            Err(why)
        }
    }
}
fn take(app: &AppHandle) -> Result<()> {
    // Off at once: terminals hear that before the command goes.
    let link = access(app, |rt| {
        rt.store.terminal.on = false;
        rt.store.terminal.settled = true;
        persist(rt);
        Ok(rt.store.terminal.link.clone())
    })?;
    bench(app).desk.clear();
    if !link.is_empty() && link::remove(Path::new(&link)).is_err() {
        // Tried again at the next start.
        return Err(tr("The command couldn't be removed. Terminals get nothing any more.").into());
    }
    save(app, Terminal::off())
}
fn switch(app: &AppHandle, on: bool) -> Result<()> {
    require(
        !app.state::<Shell>().smoke,
        tr("The sample run leaves this computer as it is."),
    )?;
    let error = tr("This connection needs an unlocked local workspace.");
    let kept = real(app) && access(app, |rt| Ok(rt.vault.is_some()))?;
    require(kept, error)?;
    alone(app, || if on { put(app) } else { take(app) })?;
    let _ = app.emit(REFRESH, "change");
    Ok(())
}
/// After an update or a move the program can be somewhere else, and a
/// switch-off can have been cut short.
pub fn repair(app: &AppHandle) {
    if !real(app) {
        return;
    }
    let Ok(Some(state)) = access(app, |rt| {
        Ok(rt.vault.is_some().then(|| rt.store.terminal.clone()))
    }) else {
        return;
    };
    let Ok(program) = program() else { return };
    link::come_back();
    let wrong = if state.on {
        link::stale(&state, &program)
    } else {
        !state.link.is_empty()
    };
    if wrong {
        let _ = alone(app, || if state.on { put(app) } else { take(app) });
        let _ = app.emit(REFRESH, "change");
    }
}
/// Makes the command for somebody who has not decided about it yet. When it
/// can't be made nothing is said, and the next start tries again: they did
/// not ask for it.
pub fn greet(app: &AppHandle) -> bool {
    let due = real(app) && access(app, |rt| Ok(rt.store.commands_due()[1])).unwrap_or(false);
    let made = due && alone(app, || put(app)).is_ok();
    if made {
        let _ = app.emit(REFRESH, "change");
    }
    made
}
/// Everything was erased: the command goes, and nothing stays in memory.
pub fn forget(app: &AppHandle, state: &Terminal) {
    bench(app).desk.clear();
    if let Ok(mut list) = app.state::<Shell>().watch.lock() {
        list.clear()
    }
    if real(app) && !state.link.is_empty() {
        let _ = link::remove(Path::new(&state.link));
    }
}

pub async fn act(
    app: &AppHandle,
    from: &str,
    operation: &str,
    value: Option<&str>,
) -> Option<Result<serde_json::Value>> {
    if !matches!(operation, "terminal" | "terminalFacts") {
        return None;
    }
    let value = value.unwrap_or_default();
    let done = async {
        require(
            from == "main",
            tr("Only the app's own screens can do this."),
        )?;
        if operation == "terminalFacts" {
            let fine = bench(app).desk.take(value);
            return require(fine, tr("That request isn't valid."));
        }
        // The person's shell may be asked, which can take seconds.
        let (app, on) = (app.clone(), value == "on");
        tauri::async_runtime::spawn_blocking(move || switch(&app, on))
            .await
            .unwrap_or_else(|_| Err(tr("Try again in a moment.").into()))
    };
    Some(done.await.map(|()| serde_json::Value::Null))
}
