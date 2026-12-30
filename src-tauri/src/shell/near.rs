//! People who are coding now, as the page about them asks. The page asks
//! again by itself while it is open, so its reading is quiet.
use super::{online, Shell};
use buddy::i18n::tr;
use crew_core::{require, Result};
use serde_json::{json, Value};
use tauri::{AppHandle, Manager};
use vibemon_desktop::{
    account::Failure,
    near::{is_change, Near, Trouble},
    social::Api,
    teams::is_id,
};

/// The page asks again every few seconds. The windows are told only when
/// something is different from what they show.
fn keep(app: &AppHandle, near: Near) {
    if online::near(app) != near {
        online::changed(app, |v| v.near = near)
    }
}
fn note(app: &AppHandle, trouble: Trouble) -> String {
    match trouble {
        Trouble::None => {
            keep(
                app,
                Near {
                    state: "none".into(),
                    ..Default::default()
                },
            );
            tr("Meeting other people isn't open yet.").into()
        }
        Trouble::Gone => tr("They can't be reached any more.").into(),
        Trouble::Other(failure) => {
            if failure == Failure::Offline {
                keep(
                    app,
                    Near {
                        state: "offline".into(),
                        ..online::near(app)
                    },
                )
            }
            if failure == Failure::Login {
                online::fail(app, &failure)
            }
            failure.message()
        }
    }
}
fn load(app: &AppHandle, api: &Api) -> std::result::Result<(), Trouble> {
    keep(app, api.near_list()?);
    Ok(())
}

/// One request about people. The answer comes back to the screen that asked:
/// a conversation for "talk", true for a change that went through, and
/// nothing when a quiet reading did not work out.
pub async fn act(app: &AppHandle, value: Option<String>) -> Result<Value> {
    let invalid = || tr("That request isn't valid.").to_owned();
    require(
        !app.state::<Shell>().smoke,
        tr("The sample doesn't connect to an account, X or Threads."),
    )?;
    let request: Value = value
        .filter(|v| v.len() <= 16 * 1024)
        .and_then(|v| serde_json::from_str(&v).ok())
        .ok_or_else(invalid)?;
    let word = |key: &str| request[key].as_str().unwrap_or_default().to_owned();
    let (what, id) = (word("do"), word("id"));
    let quiet = what == "list" || request["quiet"] == true;
    if is_change(&what) || what == "talk" {
        require(is_id(&id), &invalid())?
    } else {
        require(["list", "show"].contains(&what.as_str()), &invalid())?
    }
    let (shown, zone, country) = (word("shown"), word("zone"), word("country"));
    let handle = app.clone();
    let outcome = tauri::async_runtime::spawn_blocking(move || {
        let app = &handle;
        online::with_api(app, |api, _| -> std::result::Result<Value, Trouble> {
            match what.as_str() {
                "list" => {}
                "talk" => {
                    let before = request["before"].as_f64().unwrap_or_default();
                    let open = api.near_talk(&id, before)?;
                    return Ok(serde_json::to_value(open).unwrap_or_default());
                }
                "show" => api.near_show(&shown, &zone, &country)?,
                _ => {
                    let mut args = request.clone();
                    if let Some(map) = args.as_object_mut() {
                        map.retain(|k, _| {
                            ["line", "text", "reason", "detail"].contains(&k.as_str())
                        })
                    }
                    api.near_change(&id, &what, args)?
                }
            }
            match load(app, api) {
                // The change itself went through.
                Err(Trouble::Other(Failure::Offline)) if what != "list" => {}
                other => other?,
            }
            Ok(json!(true))
        })
    })
    .await
    .unwrap_or(Err(Trouble::Other(Failure::Offline)));
    match outcome {
        Ok(done) => Ok(done),
        // The page closes the conversation of someone who is gone.
        Err(Trouble::Gone) if quiet => Ok(json!({ "state": "gone" })),
        Err(trouble) => {
            let said = note(app, trouble);
            if quiet {
                Ok(Value::Null)
            } else {
                Err(said)
            }
        }
    }
}
