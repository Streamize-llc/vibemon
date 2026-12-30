//! The teams a person is in, as the Vibemon service reports them, and the
//! still pictures of a board that go to that person's phone and teammates.
//! Contract: `docs/BUDDY_TEAMS.md` in the service's repository. Until the
//! service has these routes every call ends in "none" and nothing is sent.
use crate::{account::Failure, social::Api};
use buddy::i18n::tr;
use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Waiting {
    pub title: String,
    pub project: String,
    pub since: i64,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Member {
    pub id: String,
    pub name: String,
    pub role: String,
    pub me: bool,
    pub shares: Vec<String>,
    pub products: Vec<Told>,
    pub working: u32,
    pub waiting: Vec<Waiting>,
    pub doing: String,
    pub seen: i64,
}
/// A project shown to the team, and where telling people about it stands this
/// week. `stand` is one of the words in `buddy::weeks`, or empty when nobody
/// tells about it. What was written is never part of it.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Told {
    pub id: String,
    pub name: String,
    pub stand: String,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Asking {
    pub id: String,
    pub name: String,
    pub at: i64,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Invite {
    pub url: String,
    pub code: String,
    pub days: u32,
    pub approve: bool,
    pub expires: i64,
}
/// One place on a team's board. `page` is a still picture without scripts.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Place {
    pub plugin: String,
    pub span: u8,
    pub scope: String,
    pub fresh: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub by: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub page: String,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Layout {
    pub rev: u32,
    pub tiles: Vec<Place>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Team {
    pub id: String,
    pub name: String,
    pub role: String,
    pub members: Vec<Member>,
    pub asks: Vec<Asking>,
    pub invite: Option<Invite>,
    pub open: bool,
    pub edit: String,
    pub alarm: String,
    pub mine: Vec<String>,
    pub board: Layout,
}
/// The picture a page address like `/team/<id>/<plugin>` points at.
pub fn picture<'a>(teams: &'a Teams, path: &str) -> Option<&'a str> {
    let mut parts = path.strip_prefix("/team/")?.split('/');
    let (team, plugin, None) = (parts.next()?, parts.next()?, parts.next()) else {
        return None;
    };
    let team = teams.list.iter().find(|t| t.id == team)?;
    let tile = team.board.tiles.iter().find(|t| t.plugin == plugin)?;
    (!tile.page.is_empty()).then_some(tile.page.as_str())
}
/// A team someone asked this person into, before they said yes.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Guest {
    pub code: String,
    pub name: String,
    pub from: String,
    pub members: Vec<String>,
    pub approve: bool,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Teams {
    /// "" not asked yet, "ok", "offline", or "none" while the service has no teams.
    pub state: String,
    pub list: Vec<Team>,
    pub guest: Option<Guest>,
    pub busy: bool,
}

/// What a request about teams came to.
#[derive(Debug, PartialEq, Eq)]
pub enum Trouble {
    /// The service does not have these routes yet.
    None,
    /// Someone else changed the board first.
    Changed,
    Other(Failure),
}
impl From<Failure> for Trouble {
    fn from(value: Failure) -> Self {
        Self::Other(value)
    }
}

fn refusal(status: u16, code: &str) -> Trouble {
    let said = |text: &str| Trouble::Other(Failure::Refused(text.into()));
    match code {
        "" if matches!(status, 404 | 501 | 503) => Trouble::None,
        "not_ready" => Trouble::None,
        "changed" => Trouble::Changed,
        "bad_name" => said(tr("Write a team name of up to 40 characters.")),
        "bad_code" => said(tr("That code doesn't work. Ask for a new link.")),
        "too_many_tries" => said(tr("Too many wrong codes. Try again in an hour.")),
        "no_team" => said(tr("That team is gone.")),
        "no_ask" | "no_member" => said(tr("They're no longer on the list.")),
        "not_allowed" => said(tr("Only the owner or an admin can do that.")),
        "needs_pro" => said(tr(
            "Inviting people needs a Pro subscription. You can subscribe in the phone app.",
        )),
        "closed" => said(tr("This team can't take in new people right now.")),
        "full" => said(tr("This team is full. 20 people are the most.")),
        "already_in" => said(tr("You're already in this team.")),
        "too_many_teams" => said(tr("You're in 20 teams, which is the most.")),
        _ => Trouble::Other(Failure::from_status(status)),
    }
}

/// Changes inside a team that go to the service as they are.
const INSIDE: [&str; 11] = [
    "show", "role", "kick", "answer", "invite", "rename", "rules", "board", "picture", "leave",
    "delete",
];
pub fn is_change(what: &str) -> bool {
    INSIDE.contains(&what)
}
pub fn is_id(id: &str) -> bool {
    id.len() == 36 && id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
}

impl Api<'_> {
    fn teams(&self, method: Method, path: &str, body: Option<Value>) -> Result<Value, Trouble> {
        match self.ask(method, &format!("/teams{path}"), body) {
            Ok(value) => Ok(value),
            Err((0, _)) => Err(Failure::Offline.into()),
            Err((401, _)) => Err(Failure::Login.into()),
            Err((status, code)) => Err(refusal(status, &code)),
        }
    }
    pub fn team_list(&self) -> Result<Vec<Team>, Trouble> {
        let value = self.teams(Method::GET, "", None)?;
        serde_json::from_value(value["teams"].clone()).map_err(|_| Failure::Offline.into())
    }
    pub fn team_create(&self, name: &str, shares: &Value) -> Result<String, Trouble> {
        let made = self.teams(
            Method::POST,
            "",
            Some(json!({ "name": name, "shares": shares })),
        )?;
        made["id"]
            .as_str()
            .filter(|id| is_id(id))
            .map(str::to_owned)
            .ok_or_else(|| Failure::Offline.into())
    }
    pub fn team_look(&self, code: &str) -> Result<Guest, Trouble> {
        let found = self.teams(Method::POST, "/look", Some(json!({ "code": code })))?;
        serde_json::from_value(found).map_err(|_| Failure::Offline.into())
    }
    pub fn team_join(&self, code: &str, shares: &Value) -> Result<(String, bool), Trouble> {
        let done = self.teams(
            Method::POST,
            "/join",
            Some(json!({ "code": code, "shares": shares })),
        )?;
        let id = done["id"].as_str().filter(|id| is_id(id));
        Ok((
            id.ok_or(Trouble::Other(Failure::Offline))?.to_owned(),
            done["waiting"] == true,
        ))
    }
    pub fn team_change(&self, team: &str, what: &str, args: Value) -> Result<Value, Trouble> {
        self.teams(Method::POST, &format!("/{team}/{what}"), Some(args))
    }
    /// Still pictures of my board, for my phone.
    pub fn board(&self, device: &str, body: Value) -> Result<(), Trouble> {
        match self.ask(Method::PUT, &format!("/devices/{device}/board"), Some(body)) {
            Ok(_) => Ok(()),
            Err((0, _)) => Err(Failure::Offline.into()),
            Err((status, code)) => Err(refusal(status, &code)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_missing_route_is_not_a_refusal() {
        assert_eq!(refusal(404, ""), Trouble::None);
        assert_eq!(refusal(503, "not_ready"), Trouble::None);
        assert_eq!(refusal(409, "changed"), Trouble::Changed);
        for (status, code) in [(404, "bad_code"), (409, "needs_pro"), (404, "no_team")] {
            assert!(matches!(
                refusal(status, code),
                Trouble::Other(Failure::Refused(_))
            ));
        }
        assert_eq!(refusal(500, ""), Trouble::Other(Failure::Offline));
    }
    #[test]
    fn the_answer_reads_as_the_screens_need_it() {
        let team: Team = serde_json::from_value(json!({
            "id": "10000000-0000-4000-8000-000000000001", "name": "Shop", "role": "admin", "open": true,
            "edit": "all", "alarm": "asked", "mine": ["p1"], "asks": [], "invite": null, "later": 1,
            "members": [{"id": "a", "name": "Ann", "role": "owner", "me": false, "shares": ["site"], "working": 1,
                         "waiting": [{"title": "t", "project": "site", "since": 5}], "doing": "d", "seen": 9,
                         "products": [{"id": "p", "name": "site", "stand": "reply"}]},
                        {"id": "b", "name": "Ben"}],
            "board": {"rev": 3, "tiles": [{"plugin": "own-1", "span": 1, "scope": "all", "fresh": "open", "name": "n", "by": "a", "page": "<b>1</b>"}]}
        }))
        .unwrap();
        assert_eq!(team.board.tiles[0].page, "<b>1</b>");
        assert_eq!(team.members[0].waiting[0].since, 5);
        assert_eq!(team.members[0].products[0].stand, "reply");
        assert!(
            team.members[1].products.is_empty(),
            "An older service sends none"
        );
        let plain = serde_json::to_value(Place::default()).unwrap();
        assert!(plain.get("page").is_none() && plain.get("by").is_none());
    }
    #[test]
    fn only_a_team_id_goes_into_an_address() {
        assert!(is_id("10000000-0000-4000-8000-000000000001"));
        for bad in [
            "",
            "../sns/accounts",
            "10000000-0000-4000-8000-00000000000/",
        ] {
            assert!(!is_id(bad), "{bad}");
        }
        assert!(is_change("rules") && !is_change("create") && !is_change("../x"));
    }
}
