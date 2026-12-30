//! Teams and board pictures, as the work window asks for them.
use super::{access, online, persist, Shell, REFRESH};
use buddy::{board::Spot, i18n::tr};
use crew_core::{require, Result};
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager};
use vibemon_desktop::{
    account::Failure,
    social::Api,
    teams::{self, Team, Trouble},
};

fn note(app: &AppHandle, trouble: Trouble) -> String {
    match trouble {
        Trouble::None => {
            online::changed(app, |v| {
                v.teams.state = "none".into();
                v.teams.list.clear()
            });
            tr("Teams aren't connected yet.").into()
        }
        Trouble::Changed => tr("Someone changed the board first. Try once more.").into(),
        Trouble::Other(failure) => {
            if failure == Failure::Offline {
                online::changed(app, |v| v.teams.state = "offline".into())
            }
            if failure == Failure::Login {
                online::fail(app, &failure)
            }
            failure.message()
        }
    }
}

/// Puts the boards teammates arranged where the screens read boards.
fn lay(app: &AppHandle, list: &[Team]) {
    let done = access(app, |rt| {
        let before = rt.store.board.clone();
        for team in list {
            let spots: Vec<Spot> = team
                .board
                .tiles
                .iter()
                .map(|t| Spot {
                    plugin: t.plugin.clone(),
                    span: t.span,
                    fresh: t.fresh.clone(),
                })
                .collect();
            rt.store.board.lay(&format!("t-{}", team.id), &spots)
        }
        let kept: Vec<String> = list.iter().map(|t| format!("t-{}", t.id)).collect();
        rt.store.board.keep_teams(&kept);
        if rt.store.board == before {
            return Ok(false);
        }
        persist(rt);
        Ok(true)
    });
    if done == Ok(true) {
        let _ = app.emit(REFRESH, "board");
    }
}

fn load(app: &AppHandle, api: &Api) -> std::result::Result<(), Trouble> {
    let list = api.team_list()?;
    lay(app, &list);
    online::changed(app, |v| {
        v.teams.state = "ok".into();
        v.teams.list = list
    });
    Ok(())
}

/// One request about teams. The answer comes back to the screen that asked.
pub async fn act(app: &AppHandle, value: Option<String>) -> Result<Value> {
    let invalid = || tr("That request isn't valid.").to_owned();
    require(
        !app.state::<Shell>().smoke,
        tr("The sample doesn't connect to an account, X or Threads."),
    )?;
    let request: Value = value
        .filter(|v| v.len() <= 1024 * 1024)
        .and_then(|v| serde_json::from_str(&v).ok())
        .ok_or_else(invalid)?;
    let what = request["do"].as_str().unwrap_or_default().to_owned();
    if what == "decline" {
        online::changed(app, |v| v.teams.guest = None);
        return Ok(json!(true));
    }
    let team = request["team"].as_str().unwrap_or_default().to_owned();
    if teams::is_change(&what) {
        require(teams::is_id(&team), &invalid())?
    } else {
        require(
            ["list", "create", "look", "join"].contains(&what.as_str()),
            &invalid(),
        )?
    }
    let quiet = ["list", "picture"].contains(&what.as_str());
    if !quiet {
        online::changed(app, |v| v.teams.busy = true)
    }
    let handle = app.clone();
    let outcome = tauri::async_runtime::spawn_blocking(move || {
        let app = &handle;
        online::with_api(app, |api, _| -> std::result::Result<Value, Trouble> {
            let done = match what.as_str() {
                "list" => Value::Null,
                "create" => {
                    let name = request["name"].as_str().unwrap_or_default();
                    json!({ "id": api.team_create(name, &request["shares"])? })
                }
                "look" => {
                    let guest = api.team_look(request["code"].as_str().unwrap_or_default())?;
                    online::changed(app, |v| v.teams.guest = Some(guest));
                    return Ok(json!(true));
                }
                "join" => {
                    let code = request["code"].as_str().unwrap_or_default();
                    let (id, waiting) = api.team_join(code, &request["shares"])?;
                    online::changed(app, |v| v.teams.guest = None);
                    json!({ "id": id, "waiting": waiting })
                }
                _ => {
                    let mut args = request.clone();
                    if let Some(map) = args.as_object_mut() {
                        map.remove("do");
                        map.remove("team");
                        // The service calls what a person shows "shares" everywhere.
                        if let Some(projects) = map.remove("projects") {
                            map.insert("shares".into(), projects);
                        }
                    }
                    let done = api.team_change(&team, &what, args);
                    if done == Err(Trouble::Changed) {
                        load(app, api)?;
                    }
                    done?
                }
            };
            if what != "picture" {
                load(app, api)?;
            }
            Ok(if done.is_null() { json!(true) } else { done })
        })
    })
    .await
    .unwrap_or(Err(Trouble::Other(Failure::Offline)));
    if !quiet {
        online::changed(app, |v| v.teams.busy = false)
    }
    match outcome {
        Ok(done) => Ok(done),
        Err(trouble) => {
            let said = note(app, trouble);
            // Looking for teams in the background is not something to report.
            if quiet {
                Ok(Value::Null)
            } else {
                Err(said)
            }
        }
    }
}

/// Sends still pictures of my board to my phone. The screens leave out every
/// project that is not synced. Quiet: the phone says how old they are.
pub async fn pictures(app: &AppHandle, value: Option<String>) -> Result<Value> {
    if app.state::<Shell>().smoke || !online::unlocked(app) {
        return Ok(json!(false));
    }
    let body: Value = value
        .filter(|v| v.len() <= 1024 * 1024)
        .and_then(|v| serde_json::from_str(&v).ok())
        .ok_or(tr("That request isn't valid."))?;
    let handle = app.clone();
    let sent = tauri::async_runtime::spawn_blocking(move || {
        online::with_api(&handle, |api, device| {
            if device.is_empty() {
                return Err(Trouble::None);
            }
            api.board(device, body)
        })
    })
    .await;
    Ok(json!(matches!(sent, Ok(Ok(())))))
}
