//! Assistant apps, like Claude, that the person lets ask about their work.
//! The apps sign in and ask on vibemon.dev; this side only shows who is
//! connected, which projects they may know, and what they were told. Contract:
//! `docs/BUDDY_ASSISTANT.md` in the service's repository. Until the service
//! has these functions every call ends in "none".
use crate::{account::Failure, social::Api};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// Claude's own form for adding a connector, with the name and the address
/// filled in. The person still has to add it there and sign in.
pub const ADD: &str = "https://claude.ai/customize/connectors?modal=add-custom-connector&connectorName=VibeMon&connectorUrl=https%3A%2F%2Fvibemon.dev%2Fmcp";

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Linked {
    /// "claude" or "claude_code".
    pub app: String,
    pub at: i64,
}
/// A project the service holds for this person, from any of their computers.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Known {
    pub device: String,
    pub computer: String,
    pub local: String,
    pub name: String,
    pub on: bool,
    /// It is a project of this computer.
    pub here: bool,
}
/// One answer an app got. The question is never kept.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Told {
    pub app: String,
    /// "waiting", "posts" or "progress".
    pub what: String,
    /// How many; -1 when the computer was off or paused.
    pub n: i64,
    pub project: String,
    pub at: i64,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Assistant {
    /// "" not asked yet, "ok", "offline", or "none" while the service has no
    /// assistant connections.
    pub state: String,
    pub links: Vec<Linked>,
    pub projects: Vec<Known>,
    /// Answers given since Monday.
    pub week: i64,
    /// The newest ones first.
    pub told: Vec<Told>,
    /// The form is open in the browser and nobody signed in there yet.
    pub waiting: bool,
}

impl Assistant {
    /// The Claude app itself, which is what the page waits for. Claude Code
    /// may have been connected long before.
    pub fn app(&self) -> bool {
        self.links.iter().any(|x| x.app == "claude")
    }
}

/// What a request about assistant apps came to.
#[derive(Debug, PartialEq, Eq)]
pub enum Trouble {
    /// The service does not have these functions yet.
    None,
    /// The service does not hold that project.
    Unknown,
    Other(Failure),
}
impl From<Failure> for Trouble {
    fn from(value: Failure) -> Self {
        Self::Other(value)
    }
}
fn refusal((status, word): (u16, String)) -> Trouble {
    match (status, word.as_str()) {
        (0, _) => Failure::Offline.into(),
        (404, _) => Trouble::None,
        (401, _) | (_, "not_authenticated") => Failure::Login.into(),
        (_, "project_not_found") => Trouble::Unknown,
        _ => Failure::from_status(status).into(),
    }
}

impl Api<'_> {
    /// `since` is when this week began where the person is.
    pub fn assistant(&self, device: &str, since: i64) -> Result<Assistant, Trouble> {
        let since = jiff::Timestamp::from_second(since).unwrap_or_default();
        let found = self
            .rpc("assistant_mine", json!({ "p_since": since.to_string() }))
            .map_err(refusal)?;
        let mut mine: Assistant =
            serde_json::from_value(found).map_err(|_| Trouble::Other(Failure::Offline))?;
        mine.state = "ok".into();
        for p in &mut mine.projects {
            p.here = !device.is_empty() && p.device == device
        }
        Ok(mine)
    }
    pub fn assistant_allow(&self, device: &str, local: &str, on: bool) -> Result<(), Trouble> {
        let args = json!({ "p_device": device, "p_local": local, "p_on": on });
        self.done("assistant_allow", args)
    }
    /// Disconnects every assistant app at once.
    pub fn assistant_leave(&self) -> Result<(), Trouble> {
        self.done("assistant_leave", json!({}))
    }
    fn done(&self, name: &str, args: Value) -> Result<(), Trouble> {
        self.rpc(name, args).map(|_| ()).map_err(refusal)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_form_in_claude_opens_with_our_address() {
        let url = url::Url::parse(ADD).unwrap();
        assert_eq!(url.host_str(), Some("claude.ai"));
        let asked: std::collections::HashMap<_, _> = url.query_pairs().into_owned().collect();
        assert_eq!(asked["connectorUrl"], "https://vibemon.dev/mcp");
        assert_eq!(asked["connectorName"], "VibeMon");
        assert_eq!(asked["modal"], "add-custom-connector");
    }
    /// As the service's own function answered in its database check.
    #[test]
    fn the_services_real_answer_is_read_whole() {
        let mine: Assistant = serde_json::from_str(
            r#"{"told": [{"n": 0, "at": 1798450707, "app": "claude", "what": "progress", "project": ""},
                {"n": 1, "at": 1798450707, "app": "claude_code", "what": "posts", "project": "openly"}],
                "week": 2, "links": [{"at": 1798450707, "app": "claude_code"}],
                "projects": [{"on": true, "name": "openly on pc", "local": "open1",
                "device": "a0000000-0000-4000-8000-000000000002", "computer": "PC"}]}"#,
        )
        .unwrap();
        assert_eq!((mine.week, mine.told.len()), (2, 2));
        assert_eq!(
            (mine.told[1].app.as_str(), mine.told[1].project.as_str()),
            ("claude_code", "openly")
        );
        assert_eq!(mine.links[0].app, "claude_code");
        assert!(!mine.app());
        let pc = &mine.projects[0];
        assert_eq!((pc.computer.as_str(), pc.on, pc.here), ("PC", true, false));
        assert_eq!(mine.told[0].at, 1_798_450_707);
    }
    #[test]
    fn claude_code_alone_does_not_end_the_wait_for_the_app() {
        let with = |apps: &[&str]| Assistant {
            links: apps
                .iter()
                .map(|app| Linked {
                    app: app.to_string(),
                    at: 1,
                })
                .collect(),
            ..Default::default()
        };
        assert!(!with(&[]).app());
        assert!(!with(&["claude_code"]).app());
        assert!(with(&["claude_code", "claude"]).app());
    }
    #[test]
    fn a_missing_function_is_not_a_refusal() {
        let of = |status, word: &str| refusal((status, word.into()));
        assert_eq!(of(404, "Could not find the function"), Trouble::None);
        assert_eq!(of(400, "project_not_found"), Trouble::Unknown);
        assert_eq!(of(403, "not_authenticated"), Trouble::Other(Failure::Login));
        assert_eq!(of(401, "JWT expired"), Trouble::Other(Failure::Login));
        assert_eq!(of(0, ""), Trouble::Other(Failure::Offline));
        assert_eq!(of(500, ""), Trouble::Other(Failure::Offline));
    }
}
