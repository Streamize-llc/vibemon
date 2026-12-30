//! People who are coding now: seeing them, greeting them and talking with
//! them. The rules (two hellos before the first word, hiding, limits) live in
//! the service. Contract: `docs/BUDDY_NEAR.md` in its repository. Until the
//! service has these routes every call ends in "none".
//! What people write is never saved on this computer and never logged.
use crate::{account::Failure, social::Api};
use buddy::i18n::tr;
use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// What someone chose to show. `zone` is empty unless they chose the city,
/// and `seen` is 0 when they do not appear.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Who {
    pub id: String,
    pub name: String,
    pub country: String,
    pub zone: String,
    pub tool: String,
    pub seen: i64,
    pub now: bool,
}
/// How I appear. `shown` is empty until this app asked.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Me {
    pub shown: String,
    pub on: bool,
    pub name: String,
    pub country: String,
    pub zone: String,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Greeting {
    #[serde(flatten)]
    pub who: Who,
    pub at: i64,
}
/// Someone I greeted and who greeted me, with the last thing said.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Talk {
    #[serde(flatten)]
    pub who: Who,
    pub open: bool,
    pub unread: u32,
    pub text: String,
    pub line: String,
    pub mine: bool,
    pub at: i64,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Person {
    #[serde(flatten)]
    pub who: Who,
    pub greeted: bool,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Hidden {
    pub id: String,
    pub name: String,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Near {
    /// "" not asked yet, "ok", "offline", or "none" while the service has
    /// none of this.
    pub state: String,
    pub me: Me,
    pub greetings: Vec<Greeting>,
    pub talks: Vec<Talk>,
    pub people: Vec<Person>,
    pub hidden: Vec<Hidden>,
}
/// One thing said: either `text`, or `line`, a ready sentence each reader sees
/// in their own language. `at` has a fraction, which older items are asked by.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Said {
    pub id: String,
    pub text: String,
    pub line: String,
    pub mine: bool,
    pub at: f64,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Open {
    pub who: Who,
    /// "talk", "greeting" (they greeted me), "greeted" (I did), "left" or "new".
    pub state: String,
    pub met: i64,
    pub items: Vec<Said>,
    pub more: bool,
    pub days: Vec<String>,
    pub together: u32,
}

/// What a request about people came to.
#[derive(Debug, PartialEq, Eq)]
pub enum Trouble {
    /// The service does not have these routes yet.
    None,
    /// That person cannot be reached: hidden, deleted or never there.
    Gone,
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
        _ if status == 0 => Failure::Offline.into(),
        _ if status == 401 => Failure::Login.into(),
        "" if matches!(status, 404 | 501 | 503) => Trouble::None,
        "gone" => Trouble::Gone,
        "not_open" => said(tr("You can talk once you both said hello.")),
        "too_many" => said(tr("That was a lot at once. Try again a little later.")),
        "too_long" | "too_large" => said(tr("That's too long. 1,000 characters are the most.")),
        "empty" => said(tr("Write something first.")),
        "bad_place" => said(tr("That place can't be shown. Choose the country instead.")),
        _ => Trouble::Other(Failure::from_status(status)),
    }
}

/// What can be done with one person, sent to the service as it is.
pub fn is_change(what: &str) -> bool {
    ["greet", "send", "read", "leave", "hide", "unhide", "report"].contains(&what)
}

impl Api<'_> {
    fn near(&self, method: Method, path: &str, body: Option<Value>) -> Result<Value, Trouble> {
        self.ask(method, &format!("/near{path}"), body)
            .map_err(|(status, code)| refusal(status, &code))
    }
    pub fn near_list(&self) -> Result<Near, Trouble> {
        let found = self.near(Method::GET, "", None)?;
        let mut near: Near =
            serde_json::from_value(found).map_err(|_| Trouble::Other(Failure::Offline))?;
        near.state = "ok".into();
        Ok(near)
    }
    /// `before` is the oldest item already there, or 0 for the newest ones.
    pub fn near_talk(&self, id: &str, before: f64) -> Result<Open, Trouble> {
        let path = if before > 0.0 {
            format!("/{id}?before={before}")
        } else {
            format!("/{id}")
        };
        serde_json::from_value(self.near(Method::GET, &path, None)?)
            .map_err(|_| Failure::Offline.into())
    }
    pub fn near_show(&self, shown: &str, zone: &str, country: &str) -> Result<(), Trouble> {
        let body = json!({ "shown": shown, "zone": zone, "country": country });
        self.near(Method::POST, "/show", Some(body)).map(|_| ())
    }
    pub fn near_change(&self, id: &str, what: &str, args: Value) -> Result<(), Trouble> {
        self.near(Method::POST, &format!("/{id}/{what}"), Some(args))
            .map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_missing_route_a_missing_person_and_a_refusal_are_told_apart() {
        assert_eq!(refusal(404, ""), Trouble::None);
        assert_eq!(refusal(404, "gone"), Trouble::Gone);
        assert_eq!(refusal(0, ""), Trouble::Other(Failure::Offline));
        assert_eq!(refusal(401, ""), Trouble::Other(Failure::Login));
        assert_eq!(
            refusal(500, "server_error"),
            Trouble::Other(Failure::Offline)
        );
        for (status, code) in [
            (409, "not_open"),
            (429, "too_many"),
            (400, "too_long"),
            (413, "too_large"),
            (400, "empty"),
            (400, "bad_place"),
        ] {
            assert!(
                matches!(refusal(status, code), Trouble::Other(Failure::Refused(_))),
                "{code}"
            );
        }
    }
    /// As the service's own function answered in its database check.
    #[test]
    fn the_services_answers_are_read_whole() {
        let near: Near = serde_json::from_value(json!({
            "me": {"shown": "city", "on": true, "name": "Me", "country": "KR", "zone": "Asia/Seoul"},
            "greetings": [{"id": "a", "name": "Min", "country": "KR", "zone": "Asia/Seoul", "tool": "claude_code", "seen": 90, "now": true, "at": 88}],
            "talks": [{"id": "b", "name": "Thabo", "country": "ZA", "zone": "", "tool": "codex", "seen": 0, "now": false,
                       "open": true, "unread": 2, "text": "", "line": "go_go", "mine": false, "at": 70}],
            "people": [{"id": "c", "name": "Nok", "country": "TH", "zone": "", "tool": "", "seen": 50, "now": false, "greeted": true}],
            "hidden": [{"id": "d", "name": "Sam"}], "later": 1
        }))
        .unwrap();
        assert_eq!(
            (near.greetings[0].who.name.as_str(), near.greetings[0].at),
            ("Min", 88)
        );
        assert_eq!(
            (near.talks[0].unread, near.talks[0].line.as_str()),
            (2, "go_go")
        );
        assert!(near.people[0].greeted && !near.people[0].who.now);
        assert_eq!(near.hidden[0].name, "Sam");
        // The screens read one flat person, as the service sends it.
        let back = serde_json::to_value(&near).unwrap();
        assert_eq!(back["talks"][0]["country"], "ZA");
        let open: Open = serde_json::from_value(json!({
            "who": {"id": "b", "name": "Thabo"}, "state": "talk", "met": 5, "more": true, "days": ["2026-12-09"], "together": 12,
            "items": [{"id": "i", "text": "hi", "line": "", "mine": true, "at": 1_798_450_707.123456}]
        }))
        .unwrap();
        assert_eq!(
            (open.together, open.items[0].at),
            (12, 1_798_450_707.123_456)
        );
    }
    #[test]
    fn only_known_words_go_into_an_address() {
        assert!(is_change("greet") && is_change("report"));
        for bad in ["", "show", "../teams", "tell"] {
            assert!(!is_change(bad), "{bad}");
        }
    }
}
