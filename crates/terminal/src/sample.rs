//! Invented records and a few widgets, for the tests.
use serde_json::{json, Value};

pub const CAMPFIRE: &str = include_str!("../tests/widgets/campfire.js");
pub const TODO: &str = include_str!("../tests/widgets/todo.js");
pub const COST: &str = include_str!("../tests/widgets/cost.js");
pub const JUMP: &str = include_str!("../tests/widgets/jump.js");
pub const WIDGETS: [(&str, &str); 4] = [
    ("cost", COST),
    ("todo", TODO),
    ("campfire", CAMPFIRE),
    ("jump", JUMP),
];

pub fn records(lang: &str) -> Value {
    json!({
        "lang": lang, "at": 1_798_700_000, "streak": {"days": 15, "today": true},
        "money": {"state": "ok", "today": 658.7, "todayText": "$659", "hour": 148.4, "hourText": "$148", "projects": [
            // One of the names is wide. i18n-ok
            {"name": "receipt-app", "usd": 216.3, "text": "$216"}, {"name": "메모 상자", "usd": 201.3, "text": "$201"},
            {"name": "travel-map", "usd": 53.5, "text": "$53.50"}, {"name": "tiny", "usd": 1.2, "text": "$1.20"}],
            "models": [], "unpriced": [], "prices": "2026-12-01"},
        "now": [], "waiting": []
    })
}
pub fn payload(lang: &str) -> String {
    records(lang).to_string()
}
/// Names somebody made to break the screen, and numbers that are none.
pub fn hostile() -> String {
    let evil =
        "\x1b[2J\x1b]0;owned\x07\u{9b}31m\u{202e}drow\u{2066}\t\r\n\u{0}👨\u{200d}👩\u{200d}👧";
    json!({
        "lang": "ko", "at": "soon", "streak": {"days": -3},
        "money": {"state": "ok", "today": -1, "hour": null, "projects": [
            {"name": evil, "usd": 1e300}, {"name": evil.repeat(300), "usd": 5}, {"name": null, "usd": 3}, {"usd": "7"}, null]},
        "now": null, "waiting": {}
    })
    .to_string()
}
/// The widgets the app brings along, as soon as they are written for dots.
/// Another folder can be named, for trying some out.
pub fn of_the_app() -> Vec<(String, String)> {
    let own = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../src-tauri/src/maker/samples"
    );
    let dir = std::env::var("VIBEMON_SAMPLES").unwrap_or_else(|_| own.into());
    let read = |f: std::io::Result<std::fs::DirEntry>| {
        let path = f.ok()?.path();
        let page = std::fs::read_to_string(&path).ok()?;
        let code = page.split_once("<script data-dots>")?.1;
        let id = path.file_stem()?.to_str()?.to_owned();
        Some((id, code.split_once("</script>")?.0.to_owned()))
    };
    let mut all: Vec<_> = std::fs::read_dir(dir).unwrap().filter_map(read).collect();
    all.sort();
    all
}
