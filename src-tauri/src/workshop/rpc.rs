//! The helper a coding tool starts. It keeps nothing, reads no file and
//! reaches no network: every question goes to the app on this computer.
use super::*;
use crate::content;
use crate::tools::rpc::{error, greet, lines, reply};
use std::io;
use uuid::Uuid;

/// A page, its edits and the words around them, on one line.
const MAX_LINE: u64 = 1024 * 1024;
const ABOUT: &str = "Two things of the VibeMon app on this computer. content_*: makes a video, a picture or cards that bring new people to the person's product. Use it only when they ask for something to post or give you the id of a piece, and call content_guide first. plugin_*: makes and changes plugins for the person's board in VibeMon. Use it only when they ask for a plugin, a card or a widget for VibeMon, and call plugin_guide first.";
const CLOSED: &str = "VibeMon does not answer. Either it is not open on this computer, or working from here is switched off in it. Ask the person to open VibeMon and to check the switch in its settings under \"Connections\", then try again.";

pub fn cli() -> Option<i32> {
    let mut args = std::env::args_os().skip(1);
    if args.next()? != FLAG {
        return None;
    }
    if args.next().is_some() {
        return Some(2);
    }
    let ask = |call: &Call| -> Option<Answer> {
        let bytes = serde_json::to_vec(call).ok()?;
        if bytes.len() > os::WIDE_PACKET {
            return Some(Answer::fails(
                "That is more than fits. Make the page smaller.",
            ));
        }
        let raw = os::exchange_wide(&endpoint().ok()?, &bytes).ok()?;
        serde_json::from_slice(&raw).ok()
    };
    let done = run(io::stdin().lock(), io::stdout().lock(), ask);
    Some(i32::from(done.is_err()))
}

/// What a picture in base64 is. A tool refuses one that is called another.
fn kind(picture: &str) -> &'static str {
    if picture.starts_with("/9j/") {
        "image/jpeg"
    } else {
        "image/png"
    }
}
pub(super) fn run(
    input: impl io::BufRead,
    out: impl io::Write,
    ask: impl Fn(&Call) -> Option<Answer>,
) -> io::Result<()> {
    let turn = Uuid::new_v4().to_string();
    let (mut ready, mut client) = (false, String::new());
    let place = std::env::current_dir()
        .map(|d| d.to_string_lossy().into_owned())
        .unwrap_or_default();
    lines(input, out, MAX_LINE, |request| {
        if request["method"] == "initialize" {
            let name = request["params"]["clientInfo"]["name"].as_str();
            client = name.unwrap_or_default().chars().take(60).collect()
        }
        let (id, method) = match greet(request, &mut ready, NAME, ABOUT) {
            Ok(left) => left,
            Err(done) => return done,
        };
        let result = match method {
            "tools/list" => {
                let all: Vec<Value> = TOOLS.into_iter().chain(content::TOOLS).map(spec).collect();
                json!({ "tools": all })
            }
            "tools/call" => {
                let tool = request["params"]["name"].as_str().unwrap_or("");
                if !TOOLS.contains(&tool) && !content::TOOLS.contains(&tool) {
                    return Some(error(id, -32602, "Unknown tool"));
                }
                let call = Call {
                    turn: turn.clone(),
                    client: client.clone(),
                    tool: tool.into(),
                    args: request["params"]["arguments"].clone(),
                    place: place.clone(),
                };
                let answer = ask(&call).unwrap_or_else(|| Answer::fails(CLOSED));
                let mut content = vec![json!({"type": "text", "text": answer.text})];
                content.extend(
                    answer
                        .pictures
                        .iter()
                        .map(|p| json!({"type": "image", "data": p, "mimeType": kind(p)})),
                );
                json!({"content": content, "isError": answer.failed})
            }
            _ => return Some(error(id, -32601, "Method not found")),
        };
        Some(reply(id, result))
    })
}

fn spec(name: &str) -> Value {
    if let Some((about, properties, required)) = content::spec(name) {
        return described(name, about, properties, required, content::reads(name));
    }
    let text = |about: &str| json!({"type": "string", "description": about});
    let id = text("The id plugin_draw or plugin_open gave.");
    let look = json!({"type": "string", "enum": ["vibemon", "own"], "description": "\"vibemon\", the look of the app, unless the person asked for a look of its own such as an old game, a neon sign or a certain colour. Then \"own\"."});
    let (about, properties, required) = match name {
        "plugin_guide" => (
            "How to make a plugin for the person's VibeMon board: the way to work, what a page has to be, the data it gets with made-up values, and a picture of the app's look. Read it once before the first plugin_draw. It holds nothing of the person's records.",
            json!({"style": look, "language": text("The language the person writes in, as a two-letter code such as \"ko\" or \"en\".")}),
            json!(["language"]),
        ),
        "plugin_draw" => (
            "Draws a page in the VibeMon app, checks it, and gives back what the app found and photographs of it with a made-up week. It is kept as a draft that only the person can put on their board. Takes up to a minute.",
            json!({
                "id": text("Leave out for a new plugin. Else the id of the one to change."),
                "request": text("What the person asked for, in their own words. Keep it the same while you only make the drawing better."),
                "fix": {"type": "boolean", "description": "true when you draw the last one again to make it better, not because the person asked for something new."},
                "html": text("The whole page from <!doctype html> to </html>. Leave out when you use \"edits\"."),
                "edits": {"type": "array", "description": "Spots of the last page to change instead of sending it all again. \"find\" is copied exactly and occurs in it exactly once.", "items": {"type": "object", "properties": {"find": {"type": "string"}, "replace": {"type": "string"}}, "required": ["find", "replace"], "additionalProperties": false}},
                "name": text("A short name in the person's language, at most 12 letters."),
                "label": text("What this drawing changed, in their language, at most 10 letters."),
                "full": {"type": "boolean", "description": "Whether the page has a full view."},
                "lang": text("The language the page is in, as a two-letter code."),
                "style": look,
                "example_kept": {"type": "object", "description": "Only for a page that keeps things: made-up things in the shape it keeps them, so that the photographs show it in use."}
            }),
            json!(["request", "lang"]),
        ),
        "plugin_open" => (
            "Without an id: the plugins the person made in VibeMon. With one: its page and settings, to change it. Of what it keeps, only the shape.",
            json!({"id": id}),
            json!([]),
        ),
        _ => (
            "Says that the draft is ready, once, after the last plugin_draw. The app shows it to the person, who puts it on their board.",
            json!({
                "id": id,
                "say": text("One or two short sentences to the person in their language: what it shows or what changed. No code words."),
                "name": text("Leave out to keep the name."),
                "again": text("When it reads the records again, only if the person said something about it: \"day 21:00\", \"week 1 09:00\", \"month\", \"open\", \"work\" or \"change\"."),
                "alerts": maker::alerts(),
            }),
            json!(["id", "say"]),
        ),
    };
    let reads = matches!(name, "plugin_guide" | "plugin_open");
    described(name, about, properties, required, reads)
}
fn described(name: &str, about: &str, properties: Value, required: Value, reads: bool) -> Value {
    let mut spec = json!({
        "name": name,
        "description": about,
        "inputSchema": {"type": "object", "properties": properties, "required": required, "additionalProperties": false},
        "annotations": {"readOnlyHint": reads, "destructiveHint": false, "openWorldHint": false}
    });
    if reads {
        // Claude Code would put a long answer into a file otherwise.
        spec["_meta"] = json!({"anthropic/maxResultSizeChars": 400_000})
    }
    spec
}
