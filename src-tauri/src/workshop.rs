//! Making plugins from inside the person's own coding tool. The tool starts a
//! small helper (this program with one flag), the helper passes what it is
//! asked to the app over this computer's private socket, and the app draws,
//! checks and photographs the page and keeps it as a draft. What goes back is
//! rules, made-up numbers and pictures of made-up numbers, never a record.
//! Putting a draft on the board stays with the person.
use crate::maker;
use buddy::{
    alerts::Alert,
    board::{draws_full, named, Board, Change, Edit, Made, Own, OWN, PAGE},
    i18n::Lang,
    pace,
};
use crew_platform as os;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::PathBuf;

pub mod install;
mod rpc;
#[cfg(test)]
mod tests;

pub use rpc::cli;

/// The one word a person types, after a slash or a dollar sign. The terminal
/// has the same one.
pub const COMMAND: &str = "vibemon";
/// The name of the connection. `vibemon` is taken: the service's own
/// connection has it. Up to 0.9.0 the command had this name as well.
pub const NAME: &str = "vibemon-plugin";
pub const FLAG: &str = "--vibemon-plugin";
pub(crate) const TOOLS: [&str; 4] = [
    "plugin_guide",
    "plugin_draw",
    "plugin_open",
    "plugin_finish",
];
const HOW: &str = include_str!("workshop/how.md");
/// A board of the app itself, with a made-up week on it.
const BOARD: [&[u8]; 2] = [
    include_bytes!("workshop/board-en.png"),
    include_bytes!("workshop/board-ko.png"),
];

/// A page with a card and a full view, for the sample run to photograph.
pub const PROBE: &str = include_str!("workshop/probe.html");

pub fn endpoint() -> std::io::Result<PathBuf> {
    Ok(os::root()?.join("buddy").join("maker"))
}

/// What the helper passes on.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Call {
    /// One run of the helper, which is one session of the coding tool.
    pub turn: String,
    /// What the coding tool calls itself.
    pub client: String,
    pub tool: String,
    pub args: Value,
    /// The folder the coding tool works in.
    #[serde(default)]
    pub place: String,
}
/// What the app says back.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct Answer {
    pub text: String,
    /// PNG files in base64.
    pub pictures: Vec<String>,
    pub failed: bool,
}
impl Answer {
    pub fn says(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }
    pub fn fails(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            failed: true,
            ..Self::default()
        }
    }
}
/// The name a person knows the coding tool by.
pub fn known(client: &str) -> &'static str {
    if client.to_ascii_lowercase().contains("codex") {
        "Codex"
    } else {
        "Claude Code"
    }
}

// ---- what a page has to be ----------------------------------------------------

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Guide {
    style: String,
    language: String,
}
fn style(word: &str) -> Result<Option<bool>, Answer> {
    match word {
        "" => Ok(None),
        "vibemon" => Ok(Some(false)),
        "own" => Ok(Some(true)),
        _ => Err(Answer::fails("\"style\" is \"vibemon\" or \"own\".")),
    }
}
fn language(code: &str) -> (Lang, String) {
    let code = code.trim().to_lowercase();
    match code.get(..2).unwrap_or("") {
        "ko" => (Lang::Ko, "Korean".into()),
        "" | "en" => (Lang::En, "English".into()),
        _ => {
            let code: String = code.chars().filter(char::is_ascii_alphabetic).collect();
            (Lang::En, format!("the language with the code \"{code}\""))
        }
    }
}
pub fn guide(args: Value) -> Answer {
    let g: Guide = match read(args) {
        Ok(g) => g,
        Err(a) => return a,
    };
    let free = match style(&g.style) {
        Ok(free) => free.unwrap_or(false),
        Err(a) => return a,
    };
    let (lang, words) = language(&g.language);
    let mut text = HOW.to_owned();
    // On one line: a tool cuts long answers, and this is the longest part.
    text.push_str(&maker::rules(
        free,
        &words,
        &maker::example(lang).to_string(),
    ));
    let mut pictures = Vec::new();
    if !free {
        text.push_str("\nThe picture is a board of the app with a made-up week. A new box stands among these. Take over the size of the words, the calm, the flat blocks and the empty space, never an idea that is already there.\n");
        pictures.push(base64(BOARD[usize::from(lang == Lang::Ko)]))
    }
    Answer {
        text,
        pictures,
        failed: false,
    }
}
pub fn base64(bytes: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(bytes)
}
pub fn read<T: serde::de::DeserializeOwned>(args: Value) -> Result<T, Answer> {
    let args = if args.is_null() { json!({}) } else { args };
    serde_json::from_value(args)
        .map_err(|why| Answer::fails(format!("These arguments cannot be read: {why}.")))
}

// ---- drawing ------------------------------------------------------------------

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Draw {
    id: String,
    request: String,
    html: String,
    edits: Vec<Edit>,
    name: String,
    label: String,
    full: bool,
    lang: String,
    style: String,
    fix: bool,
    example_kept: Value,
}
/// The last thing one session drew, so that drawing it better takes its place.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Last {
    pub id: String,
    pub at: i64,
    pub request: String,
}
/// A draft that is stored and waits for its photographs.
#[derive(Clone, Debug, PartialEq)]
pub struct Drawn {
    pub last: Last,
    pub version: usize,
    pub free: bool,
    pub full: bool,
    /// Drawn with dots, so it comes to the board in its own colours.
    pub dots: bool,
    pub lang: String,
    /// What a page that keeps things shows them with. Never what it keeps.
    pub example: Value,
}
/// Stores a page as a draft. `fresh` names a new one.
pub fn draw(
    board: &mut Board,
    args: Value,
    last: Option<&Last>,
    fresh: &str,
    now: i64,
) -> Result<Drawn, Answer> {
    let d: Draw = read(args)?;
    let request = d.request.trim();
    if request.is_empty() {
        return Err(Answer::fails(
            "Say in \"request\" what the person asked for, in their own words.",
        ));
    }
    let own = if d.id.is_empty() {
        None
    } else {
        Some(find(board, &d.id)?.clone())
    };
    let again = last.filter(|l| l.id == d.id && (d.fix || l.request == request));
    // The page this session drew last, or the one on screen.
    let page = own
        .as_ref()
        .and_then(|o| {
            let theirs = |l: &Last| o.versions.iter().find(|v| v.at == l.at);
            again.and_then(theirs).or_else(|| o.versions.get(o.cur))
        })
        .map_or("", |v| v.html.as_str());
    let html = match (d.html.trim(), d.edits.is_empty()) {
        ("", true) => return Err(Answer::fails("Send the page in \"html\", or spots of the last one to change in \"edits\".")),
        ("", false) if page.is_empty() => return Err(Answer::fails("There is no page to change yet. Send the whole page in \"html\".")),
        ("", false) => maker::mend(page, &d.edits).ok_or_else(|| Answer::fails("Nothing was changed: a \"find\" is not in the last page exactly once. Copy more of the text around it, or send the whole page in \"html\"."))?,
        (html, _) => html.to_owned(),
    };
    if html.len() > PAGE {
        return Err(Answer::fails(format!(
            "The page is {} KB. {} KB is the most.",
            html.len() / 1024,
            PAGE / 1024
        )));
    }
    let free = style(&d.style)?.unwrap_or(own.as_ref().is_some_and(|o| o.free));
    // One that draws a full view has it, whatever was said.
    let full = draws_full(&html);
    let mut faults = maker::faults(&html, free, d.full);
    if d.name.trim().is_empty() && own.as_ref().is_none_or(|o| o.name.is_empty()) {
        faults.push("Give it a short \"name\" in the person's language, at most 12 letters.".into())
    }
    if !faults.is_empty() {
        return Err(Answer::fails(format!(
            "Not drawn, because the app does not show a page like this:\n- {}\nPut it right and send it again.",
            faults.join("\n- ")
        )));
    }
    // The person may be in the middle of another one, which stays open.
    let open = board.open.clone();
    let id = match &own {
        Some(o) => o.id.clone(),
        None => {
            if board.own.iter().filter(|o| !o.shelf).count() >= OWN {
                return Err(Answer::fails("There is no room for another plugin. Ask the person to delete one in VibeMon, or change one they have."));
            }
            let new = Change::New {
                id: fresh.into(),
                base: String::new(),
                name: d.name.clone(),
                html: String::new(),
                free,
                scope: "all".into(),
                fresh: "open".into(),
                span: 1,
                say: String::new(),
                chips: Vec::new(),
            };
            board.change(new, now).map_err(Answer::fails)?;
            fresh.to_owned()
        }
    };
    // The moment is what a look is known by, so a new one is always later.
    let mut at = now;
    if let Some(l) = again {
        // The same wish in the same session is drawn better, not once more.
        at = at.max(l.at + 1);
        board.retract(&id, l.at);
    }
    if let Some(v) = board.own(&id).and_then(|o| o.versions.last()) {
        at = at.max(v.at + 1)
    }
    if again.is_none() {
        let said = Change::Say {
            id: id.clone(),
            text: request.into(),
        };
        let said = board.change(said, now);
        board.open = open;
        said.map_err(Answer::fails)?;
    }
    if let Some(o) = board.own.iter_mut().find(|o| o.id == id) {
        o.free = free
    }
    let made = Made {
        name: d.name,
        label: d.label,
        html,
        drawn: true,
        full,
        lang: d.lang.clone(),
        ..Made::default()
    };
    board.made(&id, made, false, at).map_err(Answer::fails)?;
    let own = find(board, &id)?;
    Ok(Drawn {
        version: own.cur,
        free,
        full,
        dots: own.versions[own.cur].dots(),
        lang: own.versions[own.cur].lang.clone(),
        example: if d.example_kept.is_object() {
            d.example_kept
        } else {
            Value::Null
        },
        last: Last {
            id,
            at,
            request: request.into(),
        },
    })
}
fn find<'a>(board: &'a Board, id: &str) -> Result<&'a Own, Answer> {
    board
        .own(id)
        .filter(|o| !o.shelf && named(id))
        .ok_or_else(|| {
            Answer::fails("There is no plugin of the person's with this id. plugin_open without an id lists them.")
        })
}

/// What the window is told to look at.
pub fn wish(token: &str, d: &Drawn) -> Value {
    json!({
        "token": token, "id": d.last.id, "at": d.last.at, "version": d.version,
        "lang": d.lang, "full": d.full, "free": d.free, "dots": d.dots, "kept": d.example,
    })
}
/// What the app's own window saw in the page.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Proof {
    pub token: String,
    pub here: Vec<String>,
    pub phone: Vec<String>,
    pub look: Vec<String>,
    pub ran: bool,
    /// Pictures as data addresses.
    pub pictures: Vec<String>,
}
/// What the coding tool hears about what it drew.
pub fn judged(drawn: &Drawn, proof: Option<Proof>) -> Answer {
    let id = &drawn.last.id;
    let kept = format!("It is kept as a draft with the id \"{id}\".");
    let Some(proof) = proof.filter(|p| p.ran || !p.here.is_empty()) else {
        return Answer::says(format!("{kept} The app could not photograph it this time, so nobody has seen it yet. Go through the page once more yourself, or send it again with \"fix\": true to try once more."));
    };
    let mut faults = proof.here;
    faults.extend(proof.phone);
    if !drawn.free {
        faults.extend(proof.look)
    }
    let mut text = kept;
    let broken = !faults.is_empty();
    if !broken {
        text.push_str(" The app found nothing broken. ")
    } else {
        text.push_str(" The app found this, which has to be put right:");
        for f in faults.iter().take(14) {
            text.push_str("\n- ");
            text.push_str(&f.chars().take(240).collect::<String>())
        }
        text.push('\n')
    }
    let pictures: Vec<String> = proof
        .pictures
        .iter()
        .filter_map(|p| p.strip_prefix("data:image/png;base64,"))
        .filter(|p| p.len() < 6 * 1024 * 1024)
        .take(2)
        .map(str::to_owned)
        .collect();
    text.push_str(match pictures.len() {
        0 => "There is no photograph this time.",
        1 => "The photograph shows the card with a made-up week. Look at it before you go on.",
        _ => "The first photograph shows the card with a made-up week, the second the full view. Look at both before you go on.",
    });
    text.push_str(if broken {
        " Then draw again with \"fix\": true. Leave a finding only when the photographs plainly show that it is not so."
    } else {
        " Better: draw again with \"fix\": true. Good: call plugin_finish."
    });
    Answer {
        text,
        pictures,
        failed: false,
    }
}

// ---- one that is there ----------------------------------------------------------

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Open {
    id: String,
}
pub fn open(board: &Board, args: Value) -> Answer {
    let o: Open = match read(args) {
        Ok(o) => o,
        Err(a) => return a,
    };
    let mine = || board.own.iter().rev().filter(|o| !o.shelf);
    if o.id.is_empty() {
        let rows: Vec<Value> = mine()
            .filter(|o| o.versions.iter().any(|v| !v.html.is_empty()))
            .take(40)
            .map(|o| json!({"id": o.id, "name": o.name, "onBoard": o.shown.is_some()}))
            .collect();
        return Answer::says(if rows.is_empty() {
            "The person has made no plugin yet.".to_owned()
        } else {
            format!("Plugins the person made, newest first. Call plugin_open with an id to see its page.\n{}", Value::Array(rows))
        });
    }
    let own = match find(board, &o.id) {
        Ok(own) => own,
        Err(a) => return a,
    };
    let Some(v) = own.versions.get(own.cur).filter(|v| !v.html.is_empty()) else {
        return Answer::fails(
            "Nothing is drawn for this one yet. Send a whole page with plugin_draw and this id.",
        );
    };
    let mut text = format!(
        "The plugin \"{}\", id \"{}\". style: \"{}\". full: {}. lang: \"{}\".",
        own.name,
        own.id,
        if v.free { "own" } else { "vibemon" },
        v.full,
        v.lang
    );
    if let Some(p) = pace::read(&own.fresh) {
        text.push_str(&format!(" It reads the records again: {}.", p.words()))
    }
    if let Some(kept) = &own.kept {
        text.push_str(&format!(
            "\nWhat it keeps, by shape only: {}. Go on reading this shape.",
            maker::shape(kept)
        ))
    }
    if !own.bell.list.is_empty() {
        text.push_str(&format!(
            "\nIts alerts: {}",
            Value::Array(own.bell.list.iter().map(maker::alert).collect())
        ))
    }
    let said: Vec<&str> = own
        .says
        .iter()
        .rev()
        .filter(|s| s.mine)
        .take(4)
        .map(|s| s.text.as_str())
        .collect();
    if !said.is_empty() {
        text.push_str(&format!(
            "\nWhat the person asked for so far, newest first: {}",
            json!(said)
        ))
    }
    text.push_str("\nIts page, to change with plugin_draw, this id and \"edits\":\n");
    text.push_str(&v.html);
    Answer::says(text)
}

// ---- done -----------------------------------------------------------------------

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Finish {
    id: String,
    say: String,
    name: String,
    again: String,
    alerts: Option<Vec<Alert>>,
}
/// Leaves the draft for the person. Gives back its name.
pub fn finish(board: &mut Board, args: Value, now: i64) -> Result<(String, Answer), Answer> {
    let f: Finish = read(args)?;
    let own = find(board, &f.id)?;
    let Some(v) = own.versions.last().filter(|v| !v.html.is_empty()) else {
        return Err(Answer::fails("Nothing is drawn for this one yet."));
    };
    // Said at the same moment as the look, so the screen shows them together.
    let at = v.at;
    if f.say.trim().is_empty() {
        return Err(Answer::fails("Say in \"say\" what it shows, in one or two short sentences in the person's language. They read it next to the draft."));
    }
    let again = match f.again.trim() {
        "" => None,
        word => Some(pace::heard(word).ok_or_else(|| Answer::fails("\"again\" is one of \"day 21:00\", \"week 1 09:00\", \"month\", \"open\", \"work\" and \"change\"."))?),
    };
    if let Some(again) = again {
        board.pace(&f.id, &again).map_err(Answer::fails)?
    }
    let bells = f.alerts.as_ref().is_some_and(|a| a.iter().any(|a| a.asked));
    if let Some(own) = board.own.iter_mut().find(|o| o.id == f.id) {
        if let Some(alerts) = f.alerts {
            own.bell.take(alerts, now)
        }
        let name = buddy::board::line(&f.name, 40);
        if !name.is_empty() {
            own.name = name.clone();
            if let Some(v) = own.versions.last_mut() {
                v.name = name
            }
        }
    }
    board.tell(&f.id, &f.say, at).map_err(Answer::fails)?;
    board.open = f.id.clone();
    let own = find(board, &f.id)?;
    let mut text = "Done. The draft is waiting in VibeMon under \"Make your own\" (\"직접 만들기\" in Korean). The person looks at it there and puts it on the board. Tell them that, and what it shows, in one or two short sentences.".to_owned(); // i18n-ok
    if bells && !own.bell.allowed {
        text.push_str(" Its alerts stay off until they allow them in VibeMon. Tell them that too.")
    }
    Ok((own.name.clone(), Answer::says(text)))
}
