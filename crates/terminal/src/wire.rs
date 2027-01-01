//! What a terminal and the app say to each other on this computer's private
//! socket: one question, one answer, both JSON. A field that is empty is left
//! out of an answer, and one that is left out reads as empty, so both sides
//! can be of different versions.
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Goes up when an older side could misread a message.
pub const VERSION: u32 = 1;
/// What a terminal can ask for at once.
pub const MOST: usize = 24;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Request {
    pub v: u32,
    #[serde(flatten)]
    pub op: Op,
}
impl Request {
    pub fn new(op: Op) -> Self {
        Self { v: VERSION, op }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum Op {
    /// The widgets with these ids or names. None at all means the wall: those
    /// on the person's own board.
    Show {
        #[serde(default)]
        ids: Vec<String>,
        /// The stamp of the last answer, or nothing.
        #[serde(default)]
        have: String,
    },
    /// All of them, or the one that goes by this id or name.
    Names {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        of: String,
    },
    /// Puts a widget on the person's own board. Only ever sent because they
    /// said so.
    Place { id: String },
    /// Saves what a widget keeps. `base` is what it had been given, so that a
    /// change from the phone in the meantime is not lost.
    Keep {
        id: String,
        kept: Value,
        #[serde(default)]
        base: Option<Value>,
    },
    /// Brings the app's window forward, at this record if there is one. Only
    /// ever sent because the person pressed a key.
    Open {
        #[serde(default)]
        id: String,
    },
}

/// Whether there is an answer, and otherwise why not.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum State {
    #[default]
    Ok,
    /// Nobody is signed in to the app.
    Signin,
    /// The first setup is not finished.
    Setup,
    /// This version of the app has to be updated first.
    Update,
    /// The person paused reading.
    Paused,
    /// The switch in the app's settings is off.
    Off,
    /// Nothing goes by that id or name.
    Unknown,
    /// The records could not be read in time. Asking again may work.
    Busy,
    /// The app does not know this question. It is older than the terminal.
    Newer,
    /// A reason a later app gives.
    #[serde(other)]
    Other,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Answer {
    pub v: u32,
    pub state: State,
    /// The language the app speaks, "en" or "ko". Known in every state.
    pub lang: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub stamp: String,
    /// The records. Left out when they are the ones of the stamp in `have`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub payload: Option<Value>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub widgets: Vec<Widget>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub names: Vec<Name>,
    /// After `Keep`: what the app keeps now, which can be more than was sent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kept: Option<Value>,
    /// After `Keep` and `Place`: it is on the person's board.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub placed: bool,
    /// With `Unknown`: there is one, but it opens in the app only.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub inside: bool,
    /// A sentence for the person, in their language.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub note: String,
}

impl From<State> for Answer {
    fn from(state: State) -> Self {
        Self {
            v: VERSION,
            state,
            ..Self::default()
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Widget {
    pub id: String,
    pub title: String,
    /// The widget's own script. Empty when it is the one of the stamp in
    /// `have`.
    pub code: String,
    pub kept: Option<Value>,
    /// It is on the person's own board.
    pub placed: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Name {
    pub id: String,
    pub title: String,
    /// What it answers, in a few words.
    pub ask: String,
    pub placed: bool,
}
