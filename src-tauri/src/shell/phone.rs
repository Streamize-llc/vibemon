//! The apps a person made, on their own phone: the page, what it shows and
//! what it keeps go up, and what was ticked or typed there comes back and is
//! put together with what is on this computer. Contract: `docs/BUDDY_APPS.md`
//! in the service's repository. A service without it is asked again later,
//! and the phone then goes on showing pictures.
use super::{access, clock, online, persist, Shell, REFRESH};
use buddy::{board::Stroke, i18n::tr};
use crew_core::{require, Result};
use serde_json::{json, Value};
use std::sync::{
    atomic::{AtomicI64, Ordering},
    Mutex,
};
use tauri::{AppHandle, Emitter, Manager};
use vibemon_desktop::{
    account::Failure,
    carry::{self, Sheet},
    social::Api,
};

/// How long to wait before asking a service that did not carry apps.
const AGAIN: i64 = 3_600;
static HOLD: AtomicI64 = AtomicI64::new(0);
/// Taking a change in and telling the service so happen one after another.
static TURN: Mutex<()> = Mutex::new(());

/// Puts what was done on the phone into the apps here, and says so when
/// something was taken.
fn take(app: &AppHandle, waiting: &[Stroke]) {
    let news = access(app, |rt| {
        let had = |rt: &super::Runtime| {
            rt.store
                .board
                .own
                .iter()
                .map(|o| o.took.as_ref().map(|t| t.rev))
                .collect::<Vec<_>>()
        };
        let before = had(rt);
        let changed = rt.store.board.take(waiting);
        // Which change was taken is written down with it, so that a restart
        // does not take it twice. The next upload tells the service.
        let now = had(rt);
        if changed || before != now {
            persist(rt)
        }
        let taken = now.iter().zip(&before).any(|(a, b)| a.is_some() && a != b);
        Ok(changed || taken)
    });
    if news.unwrap_or(false) {
        let _ = app.emit(REFRESH, "kept:phone");
    }
}

/// The service said that something waits.
pub(super) fn fetch(app: &AppHandle, api: &Api, device: &str) {
    let Ok(_turn) = TURN.lock() else { return };
    if let Ok(Some(waiting)) = api.strokes(device) {
        take(app, &waiting)
    }
}

fn send(app: &AppHandle, sheets: Vec<Sheet>) -> std::result::Result<bool, Failure> {
    let _turn = TURN.lock().map_err(|_| Failure::Offline)?;
    online::with_api(app, |api, device| {
        if device.is_empty() {
            return Ok(false);
        }
        // What waits is taken in first. An app that leaves the list takes its
        // changes with it, so they have to be here before that.
        let Some(waiting) = api.strokes(device)? else {
            HOLD.store(clock().0 + AGAIN, Ordering::Release);
            return Ok(false);
        };
        take(app, &waiting);
        let (body, pages) =
            access(app, |rt| Ok(carry::pack(&rt.store.board, sheets))).map_err(Failure::Refused)?;
        let Some((need, left)) = api.apps(device, body)? else {
            HOLD.store(clock().0 + AGAIN, Ordering::Release);
            return Ok(false);
        };
        take(app, &left);
        for (id, stamp, page) in pages.iter().filter(|p| need.contains(&p.0)) {
            api.app_page(device, id, stamp, page)?
        }
        Ok(true)
    })
}

/// Sends the apps the screens read just now. "sent", "soon" while the service
/// does not carry them, or "" when it did not work this time, which stays
/// quiet: the phone says how old what it shows is.
pub async fn act(app: &AppHandle, value: Option<String>) -> Result<Value> {
    if app.state::<Shell>().smoke || !online::unlocked(app) {
        return Ok(json!(""));
    }
    let held = || clock().0 < HOLD.load(Ordering::Acquire);
    if held() {
        return Ok(json!("soon"));
    }
    let invalid = tr("That request isn't valid.");
    let value = value.ok_or(invalid)?;
    require(value.len() <= carry::LOAD, invalid)?;
    let sheets: Vec<Sheet> = serde_json::from_str(&value).map_err(|_| invalid)?;
    let app = app.clone();
    let sent = tauri::async_runtime::spawn_blocking(move || send(&app, sheets)).await;
    Ok(json!(match sent {
        Ok(Ok(true)) => "sent",
        _ if held() => "soon",
        _ => "",
    }))
}
