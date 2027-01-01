//! The person's dot widgets in a real terminal. The program that draws them
//! there asks this app over this computer's private socket. The app says which
//! widgets there are and hands over their scripts, what they keep and the same
//! records their cards get. Nothing of it leaves this computer.
use crate::maker;
use buddy::{
    board::{Board, Change, Own, MINE},
    i18n::{tr, trf, Lang},
};
use crew_platform as os;
use regex::Regex;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{path::PathBuf, sync::LazyLock};
use vibemon_terminal::wire::{Name, Widget, MOST};

pub mod desk;
pub mod link;

/// The dot widgets of the market, in the order they are listed.
pub const DOTS: [&str; 15] = [
    "turn", "cost", "tank", "city", "clock", "memory", "todo", "deploy", "rocket", "timer", "race",
    "star", "lines", "campfire", "jump",
];
/// The wall of someone who has none on their board yet. These need nothing
/// typed and ask nobody outside.
const FIRST: [&str; 5] = ["turn", "tank", "city", "clock", "campfire"];

pub fn endpoint() -> std::io::Result<PathBuf> {
    Ok(os::root()?.join("buddy").join("terminal"))
}

/// Where the pages of the market come from.
pub type Shelf = fn(&str) -> Option<String>;

// ---- pages ----------------------------------------------------------------

/// The widget's own script in a page: what is between `<script data-dots>` and
/// `</script>`. A page without one draws in the app only.
pub fn code(html: &str) -> Option<&str> {
    static OPEN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)<script\b[^>]*\bdata-dots\b[^>]*>").expect("a fixed pattern")
    });
    static CLOSE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)</script\b").expect("a fixed pattern"));
    let rest = &html[OPEN.find(html)?.end()..];
    let code = rest[..CLOSE.find(rest)?.start()].trim();
    (!code.is_empty()).then_some(code)
}
/// `name` or `ask` as the script says it: in English and in Korean, or once
/// for both.
fn said(code: &str, key: &str) -> [String; 2] {
    const TEXT: &str = r#"('(?:\\.|[^'\\\n])*'|"(?:\\.|[^"\\\n])*"|`(?:\\.|[^`\\$])*`)"#;
    static SAID: LazyLock<[Regex; 2]> = LazyLock::new(|| {
        ["name", "ask"].map(|key| {
            Regex::new(&format!(
                r"\b{key}\s*:\s*(?:\[\s*{TEXT}\s*,\s*{TEXT}\s*,?\s*\]|{TEXT})"
            ))
            .expect("a fixed pattern")
        })
    });
    let Some(m) = SAID[usize::from(key == "ask")].captures(code) else {
        return Default::default();
    };
    let text = |i: usize| m.get(i).map(|t| plain(t.as_str())).unwrap_or_default();
    if m.get(3).is_some() {
        return [text(3), text(3)];
    }
    [text(1), text(2)]
}
/// The words of a quoted text in a script.
fn plain(quoted: &str) -> String {
    let mut out = String::new();
    let mut all = quoted[1..quoted.len() - 1].chars();
    while let Some(c) = all.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match all.next() {
            Some('n' | 't' | 'r') => out.push(' '),
            Some('u') => {
                let hex: String = all.by_ref().take(4).collect();
                out.extend(u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32))
            }
            Some(other) => out.push(other),
            None => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}
/// Names are the same however they are spaced and in capitals or not.
fn squash(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect()
}

// ---- the person's widgets --------------------------------------------------

/// A dot widget as the person has it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    pub id: String,
    name: [String; 2],
    ask: [String; 2],
    pub code: String,
    pub kept: Option<Value>,
    pub placed: bool,
}
impl Found {
    pub fn title(&self, lang: Lang) -> String {
        let said = &self.name[usize::from(lang == Lang::Ko)];
        [said, &self.name[0], &self.id]
            .into_iter()
            .find(|n| !n.is_empty())
            .cloned()
            .unwrap_or_default()
    }
    fn called(&self, name: &str) -> bool {
        self.name.iter().any(|n| squash(n) == name)
    }
    pub fn name(&self, lang: Lang) -> Name {
        Name {
            id: self.id.clone(),
            title: self.title(lang),
            ask: self.ask[usize::from(lang == Lang::Ko)].clone(),
            placed: self.placed,
        }
    }
    pub fn widget(&self, lang: Lang, with_code: bool) -> Widget {
        Widget {
            id: self.id.clone(),
            title: self.title(lang),
            code: if with_code {
                self.code.clone()
            } else {
                String::new()
            },
            kept: self.kept.clone(),
            placed: self.placed,
        }
    }
    /// Shows days from before this week, one by one.
    fn days(&self) -> bool {
        self.code.contains("pastDays")
    }
    /// Shows what the person typed to their tools.
    fn asks(&self) -> bool {
        static ASKS: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"\basks\b").expect("a fixed pattern"));
        ASKS.is_match(&self.code)
    }
}

fn placed(board: &Board, id: &str) -> bool {
    let mine = board.places.get(MINE);
    mine.is_some_and(|tiles| tiles.iter().any(|t| t.plugin == id))
}
/// The widget with this id, if it is one that draws with dots.
fn look(board: &Board, shelf: Shelf, id: &str) -> Option<Found> {
    let own = board.own(id);
    let kept = board.page(id, None).and_then(code).map(str::to_owned);
    // A market page from before it drew with dots is drawn as it is now.
    let now = || shelf(id).as_deref().and_then(code).map(str::to_owned);
    let code = kept.or_else(now)?;
    let mine = own.filter(|o| !o.shelf && !o.name.is_empty());
    Some(Found {
        id: id.into(),
        name: mine.map_or_else(|| said(&code, "name"), |o| [o.name.clone(), o.name.clone()]),
        ask: said(&code, "ask"),
        kept: own.and_then(|o| o.kept.clone()),
        placed: placed(board, id),
        code,
    })
}
/// Those of the market, then those the person made.
pub fn all(board: &Board, shelf: Shelf) -> Vec<Found> {
    let made = board.own.iter().filter(|o| !o.shelf);
    let made = made.map(|o| o.id.as_str()).filter(|id| !DOTS.contains(id));
    DOTS.into_iter()
        .chain(made)
        .filter_map(|id| look(board, shelf, id))
        .collect()
}
/// The one that goes by this id or name. Of several with one name the one on
/// the board is meant.
pub fn find(board: &Board, shelf: Shelf, word: &str) -> Option<Found> {
    let word = word.trim();
    if let Some(found) = look(board, shelf, word) {
        return Some(found);
    }
    let word = squash(word);
    if word.is_empty() {
        return None;
    }
    let all = all(board, shelf);
    let named = |f: &&Found| f.id == word || f.called(&word);
    all.iter()
        .filter(named)
        .find(|f| f.placed)
        .or_else(|| all.iter().find(named))
        .cloned()
}
/// What a terminal shows, and a sentence to go with it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wall {
    pub widgets: Vec<Found>,
    pub note: String,
}
/// Why there is nothing to show.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Missing {
    /// A sentence for the person.
    pub note: String,
    /// It is there, but opens in the app only.
    pub inside: bool,
}

/// The widgets that were asked for, or the person's wall.
pub fn wall(board: &Board, shelf: Shelf, ids: &[String]) -> Result<Wall, Missing> {
    if ids.is_empty() {
        let tiles = board.places.get(MINE).into_iter().flatten();
        let mut mine: Vec<Found> = tiles
            .filter_map(|t| look(board, shelf, &t.plugin))
            .collect();
        if !mine.is_empty() {
            let note = if mine.len() > MOST {
                mine.truncate(MOST);
                trf(
                    "These are the first {count} of your board. The others open by name.",
                    &[("count", &MOST.to_string())],
                )
            } else {
                String::new()
            };
            return Ok(Wall {
                widgets: mine,
                note,
            });
        }
        return Ok(Wall {
            widgets: FIRST
                .iter()
                .filter_map(|id| look(board, shelf, id))
                .collect(),
            note: tr("These are to begin with. What you put on your board shows here instead.")
                .into(),
        });
    }
    let mut widgets: Vec<Found> = Vec::new();
    for word in ids.iter().take(MOST) {
        let found = find(board, shelf, word).ok_or_else(|| missing(board, word))?;
        if !widgets.iter().any(|w| w.id == found.id) {
            widgets.push(found)
        }
    }
    Ok(Wall {
        widgets,
        note: String::new(),
    })
}
pub fn missing(board: &Board, word: &str) -> Missing {
    let name: String = word.trim().chars().take(40).collect();
    let named = |o: &&Own| o.id == name || (!o.name.is_empty() && squash(&o.name) == squash(&name));
    if let Some(own) = board.own.iter().find(named) {
        let name = if own.name.is_empty() {
            &own.id
        } else {
            &own.name
        };
        return Missing {
            note: trf("{name} opens in the app only.", &[("name", name)]),
            inside: true,
        };
    }
    Missing {
        note: trf(
            "There is no plugin called {name} for the terminal.",
            &[("name", &name)],
        ),
        inside: false,
    }
}

/// How saving what a widget keeps went.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Saved {
    /// What the app keeps now.
    pub kept: Option<Value>,
    pub placed: bool,
    pub note: String,
    /// There is something to save and to tell the screens.
    pub changed: bool,
    /// It is new on the board.
    pub came: bool,
}
/// Keeps what was changed in a terminal. Only what is on the person's board
/// can keep anything, so a widget that is not comes there first. What can't be
/// kept is answered with what is, and why.
pub fn keep(
    board: &mut Board,
    shelf: Shelf,
    id: &str,
    base: Option<Value>,
    kept: Value,
    now: i64,
) -> Option<Saved> {
    let found = look(board, shelf, id)?;
    let refused = |note: String| Saved {
        kept: found.kept.clone(),
        placed: found.placed,
        note,
        ..Saved::default()
    };
    if !kept.is_object() || base.as_ref().is_some_and(|b| !b.is_object()) {
        return Some(refused(tr("That request isn't valid.").into()));
    }
    // Too much is refused before anything comes to the board.
    if kept.to_string().len() > buddy::board::KEPT {
        return Some(refused(
            tr("This app is keeping too much. Remove something first.").into(),
        ));
    }
    if !found.placed && put(board, shelf, id, now).is_err() {
        return Some(refused(full()));
    }
    let base = base.unwrap_or_default();
    match board.keep(id, Some(&base), kept) {
        Ok(how) => Some(Saved {
            kept: board.own(id).and_then(|o| o.kept.clone()),
            placed: true,
            note: if found.placed {
                String::new()
            } else {
                tr("It is on your board in the app now, so it can keep this.").into()
            },
            changed: !found.placed || how != buddy::board::Kept::Same,
            came: !found.placed,
        }),
        Err(why) => Some(refused(why)),
    }
}
fn full() -> String {
    tr("Your board is full. Take something off it in the app, then try again.").into()
}
/// Puts the one they just made on their board, because they said so in the
/// terminal.
pub fn place(board: &mut Board, shelf: Shelf, id: &str, now: i64) -> Option<Saved> {
    let found = look(board, shelf, id)?;
    let came = !found.placed;
    let fits = !came || put(board, shelf, id, now).is_ok();
    Some(Saved {
        kept: None,
        placed: fits,
        note: if fits { String::new() } else { full() },
        changed: came && fits,
        came: came && fits,
    })
}
/// Puts a widget at the end of the person's board, as it was there before or
/// as the market would.
fn put(board: &mut Board, shelf: Shelf, id: &str, now: i64) -> Result<(), String> {
    let old = board.own(id).cloned().unwrap_or_default();
    let or = |old: &str, first: &str| if old.is_empty() { first } else { old }.to_owned();
    board.change(
        Change::Put {
            board: MINE.into(),
            plugin: id.into(),
            span: old.span.clamp(1, 3),
            scope: or(&old.scope, "all"),
            fresh: or(&old.fresh, "now"),
            page: shelf(id),
            raw: None,
        },
        now,
    )?;
    // The board goes on showing this look when a newer one is drawn.
    if let Some(own) = board.own.iter_mut().find(|o| o.id == id) {
        own.shown = own.shown.or(Some(own.cur))
    }
    Ok(())
}

/// A short mark that changes with what it is made of.
fn mark(parts: impl IntoIterator<Item = impl AsRef<[u8]>>) -> String {
    let mut sum = Sha256::new();
    for part in parts {
        let part = part.as_ref();
        sum.update((part.len() as u64).to_le_bytes());
        sum.update(part)
    }
    hex::encode(&sum.finalize()[..8])
}

#[cfg(test)]
mod tests;
