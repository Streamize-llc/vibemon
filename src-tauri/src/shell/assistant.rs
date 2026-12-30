//! Assistant apps that may ask about the person's work, as the MCP connection
//! page asks for them.
use super::{online, report, Shell};
use buddy::{i18n::tr, promo};
use crew_core::{require, Result};
use serde_json::{json, Value};
use std::{
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};
use tauri::{AppHandle, Manager};
use vibemon_desktop::{
    account::Failure,
    assistant::{Assistant, Trouble, ADD},
    browser,
    social::Api,
};

/// How long the page waits for the person to finish in the browser. The
/// sign-in there is good for as long.
const WAIT: Duration = Duration::from_secs(15 * 60);
/// Asked often at first, when most people finish, then less.
const SOON: Duration = Duration::from_secs(3);
const LATER: Duration = Duration::from_secs(10);
const QUICK: Duration = Duration::from_secs(120);

/// Counts the forms opened in the browser; only the last one is waited for.
static TURN: AtomicU64 = AtomicU64::new(0);
pub(super) fn stop_waiting() {
    TURN.fetch_add(1, Ordering::AcqRel);
}

fn note(app: &AppHandle, trouble: Trouble) -> String {
    match trouble {
        Trouble::None => {
            online::changed(app, |v| {
                v.assistant = Assistant {
                    state: "none".into(),
                    ..Default::default()
                }
            });
            tr("Connecting Claude isn't open yet.").into()
        }
        Trouble::Unknown => {
            tr("This project hasn't reached your account yet. Try again in a moment.").into()
        }
        Trouble::Other(failure) => {
            if failure == Failure::Offline {
                online::changed(app, |v| v.assistant.state = "offline".into())
            }
            if failure == Failure::Login {
                online::fail(app, &failure)
            }
            failure.message()
        }
    }
}

/// Reads who is connected and what they know, and says whether the Claude app is.
fn load(app: &AppHandle, api: &Api, device: &str) -> std::result::Result<bool, Trouble> {
    let since = report(app)
        .map(|r| promo::begins(r.now, r.offset))
        .map_err(|_| Failure::Offline)?;
    let found = api.assistant(device, since)?;
    let linked = found.app();
    online::changed(app, |v| {
        let waiting = v.assistant.waiting && !linked;
        v.assistant = Assistant { waiting, ..found };
    });
    Ok(linked)
}

/// Waits in the background until the Claude app is connected in the browser.
fn follow(app: AppHandle, turn: u64) {
    let began = std::time::Instant::now();
    let ours = || TURN.load(Ordering::Acquire) == turn;
    let mut linked = false;
    while !linked && began.elapsed() < WAIT {
        std::thread::sleep(if began.elapsed() < QUICK { SOON } else { LATER });
        if !ours() {
            return;
        }
        match online::with_api(&app, |api, device| load(&app, api, device)) {
            Ok(found) => linked = found,
            // The network may come back while the person is still signing in.
            Err(Trouble::Other(Failure::Offline)) => {}
            Err(trouble) => {
                note(&app, trouble);
                break;
            }
        }
    }
    if ours() {
        online::changed(&app, |v| {
            v.assistant.waiting = false;
            if linked {
                v.message = tr("Connected to Claude.").into()
            }
        })
    }
}

/// One request from the page. The answer comes back to the screen that asked.
pub async fn act(app: &AppHandle, value: Option<String>) -> Result<Value> {
    let invalid = || tr("That request isn't valid.").to_owned();
    require(
        !app.state::<Shell>().smoke,
        tr("The sample doesn't connect to an account, X or Threads."),
    )?;
    let request: Value = value
        .filter(|v| v.len() <= 4096)
        .and_then(|v| serde_json::from_str(&v).ok())
        .ok_or_else(invalid)?;
    let what = request["do"].as_str().unwrap_or_default().to_owned();
    match what.as_str() {
        "open" => {
            let turn = TURN.fetch_add(1, Ordering::AcqRel) + 1;
            let other = browser::open_account(ADD).map_err(|_| tr("Couldn't open the browser."))?;
            online::changed(app, |v| v.assistant.waiting = true);
            let handle = app.clone();
            std::thread::spawn(move || follow(handle, turn));
            return Ok(json!({ "browser": other }));
        }
        "stop" => {
            stop_waiting();
            online::changed(app, |v| v.assistant.waiting = false);
            return Ok(json!(true));
        }
        "list" | "allow" | "leave" => {}
        _ => return Err(invalid()),
    }
    if what == "leave" {
        stop_waiting();
        online::changed(app, |v| v.assistant.waiting = false);
    }
    let quiet = what == "list";
    let handle = app.clone();
    let outcome = tauri::async_runtime::spawn_blocking(move || {
        let app = &handle;
        let word = |key: &str| request[key].as_str().unwrap_or_default().to_owned();
        let (from, local, on) = (word("device"), word("local"), request["on"] == true);
        let here = from.is_empty();
        // The service only lets an app know what it holds itself.
        if what == "allow" && on && here {
            online::sync_now(app);
        }
        online::with_api(app, |api, device| {
            match what.as_str() {
                "allow" if here && device.is_empty() => return Err(Trouble::Unknown),
                "allow" => api.assistant_allow(if here { device } else { &from }, &local, on)?,
                "leave" => api.assistant_leave()?,
                _ => {}
            }
            load(app, api, device).map(|_| ())
        })
    })
    .await
    .unwrap_or(Err(Trouble::Other(Failure::Offline)));
    match outcome {
        Ok(()) => Ok(json!(true)),
        Err(trouble) => {
            let said = note(app, trouble);
            // Looking in the background is not something to report.
            if quiet {
                Ok(Value::Null)
            } else {
                Err(said)
            }
        }
    }
}
