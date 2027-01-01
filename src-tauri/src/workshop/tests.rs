use super::*;
use std::{cell::RefCell, io::Cursor};

const PAGE_OK: &str = "<!doctype html><html><body><div class=say id=a></div><script>addEventListener(\"message\",e=>{if(e.data?.type===\"vibemon:data\")a.textContent=e.data.payload.totalText});parent.postMessage({type:\"tile:ready\"},\"*\")</script></body></html>";

fn ask(id: &str, request: &str, html: &str) -> Value {
    json!({"id": id, "request": request, "html": html, "name": "Week", "label": "First", "lang": "en"})
}
fn text(e: Answer) -> String {
    assert!(e.failed);
    e.text
}

#[test]
fn a_better_drawing_takes_the_place_of_the_last_and_a_new_wish_is_added() {
    let mut b = Board {
        open: "other".into(),
        ..Board::default()
    };
    let one = draw(&mut b, ask("", "My week", PAGE_OK), None, "my-1", 100).unwrap();
    assert_eq!(
        (one.last.id.as_str(), one.version, one.full),
        ("my-1", 0, false)
    );
    assert_eq!(b.open, "other", "the person's own conversation stays open");
    let own = b.own("my-1").unwrap();
    assert_eq!((own.says.len(), own.says[0].text.as_str()), (1, "My week"));
    assert!(!own.free && own.shown.is_none());

    // The same second, the same wish: still one look, known by a later moment.
    let mut better = ask("my-1", "My week", "");
    better["edits"] = json!([{"find": "totalText", "replace": "readText"}]);
    let two = draw(&mut b, better, Some(&one.last), "my-2", 100).unwrap();
    assert_eq!((two.version, two.last.at), (0, 101));
    let own = b.own("my-1").unwrap();
    assert_eq!((own.versions.len(), own.says.len()), (1, 1));
    assert!(own.versions[0].html.contains("readText"));

    // "fix" says so by itself, whatever else is written.
    let mut fix = ask("my-1", "Make it calmer", PAGE_OK);
    fix["fix"] = true.into();
    let three = draw(&mut b, fix, Some(&two.last), "my-2", 102).unwrap();
    assert_eq!(b.own("my-1").unwrap().versions.len(), 1);

    // Another wish, or another session, adds a look and keeps the last.
    let four = draw(
        &mut b,
        ask("my-1", "Bigger", PAGE_OK),
        Some(&three.last),
        "x",
        103,
    )
    .unwrap();
    assert_eq!((four.version, b.own("my-1").unwrap().says.len()), (1, 2));
    draw(&mut b, ask("my-1", "Bigger", PAGE_OK), None, "x", 104).unwrap();
    assert_eq!(b.own("my-1").unwrap().versions.len(), 3);
}

#[test]
fn what_the_board_shows_is_never_replaced() {
    let mut b = Board::default();
    let one = draw(&mut b, ask("", "My week", PAGE_OK), None, "my-1", 100).unwrap();
    let show = Change::Show {
        id: "my-1".into(),
        board: buddy::board::MINE.into(),
    };
    b.change(show, 101).unwrap();
    draw(
        &mut b,
        ask("my-1", "My week", PAGE_OK),
        Some(&one.last),
        "x",
        102,
    )
    .unwrap();
    let own = b.own("my-1").unwrap();
    assert_eq!((own.versions.len(), own.shown), (2, Some(0)));
}

#[test]
fn a_page_that_may_not_be_shown_is_never_kept() {
    let mut b = Board::default();
    for (bad, why) in [
        (
            PAGE_OK.replace("</body>", "<script>fetch('/x')</script></body>"),
            "fetch",
        ),
        (
            PAGE_OK.replace("class=say", "style=\"color:#fff\""),
            "colours",
        ),
        (PAGE_OK.replace("vibemon:data", "nothing"), "vibemon:data"),
        ("x".repeat(PAGE + 1), "the most"),
        (String::new(), "\"html\""),
    ] {
        let said = text(draw(&mut b, ask("", "My week", &bad), None, "my-1", 1).unwrap_err());
        assert!(said.contains(why), "{said}");
    }
    assert!(b.own.is_empty());
    let mut edits = ask("", "My week", "");
    edits["edits"] = json!([{"find": "a", "replace": "b"}]);
    assert!(text(draw(&mut b, edits.clone(), None, "my-1", 1).unwrap_err()).contains("no page"));
    draw(&mut b, ask("", "My week", PAGE_OK), None, "my-1", 1).unwrap();
    edits["id"] = "my-1".into();
    assert!(text(draw(&mut b, edits, None, "x", 2).unwrap_err()).contains("exactly once"));
    assert!(draw(&mut b, ask("pet", "My week", PAGE_OK), None, "x", 2).is_err());
    assert!(draw(
        &mut b,
        json!({"request": "x", "path": "/etc"}),
        None,
        "x",
        2
    )
    .is_err());
    // Its own style may use its own colours.
    let mut own = ask(
        "",
        "Neon",
        &PAGE_OK.replace("class=say", "style=\"color:#fff\""),
    );
    own["style"] = "own".into();
    let drawn = draw(&mut b, own, None, "my-2", 3).unwrap();
    assert!(drawn.free && b.own("my-2").unwrap().versions[0].free);
}

#[test]
fn opening_one_shows_the_shape_of_what_it_keeps_and_no_word_of_it() {
    let mut b = Board::default();
    assert!(open(&b, Value::Null).text.contains("no plugin"));
    draw(&mut b, ask("", "My list", PAGE_OK), None, "my-1", 1).unwrap();
    b.keep(
        "my-1",
        None,
        json!({"todo": [{"id": "a", "text": "Call the bank"}]}),
    )
    .unwrap();
    let list = open(&b, json!({}));
    assert!(list.text.contains("my-1") && !list.failed);
    let one = open(&b, json!({"id": "my-1"}));
    assert!(one.text.contains(PAGE_OK) && one.text.contains("My list"));
    assert!(one.text.contains("todo") && !one.text.contains("bank"));
    assert!(open(&b, json!({"id": "my-9"})).failed);
}

#[test]
fn a_finished_one_waits_for_the_person_and_its_alerts_stay_off() {
    let mut b = Board::default();
    let placed = b.places.clone();
    assert!(finish(&mut b, json!({"id": "my-1", "say": "x"}), 1).is_err());
    draw(&mut b, ask("", "My week", PAGE_OK), None, "my-1", 5).unwrap();
    assert!(finish(&mut b, json!({"id": "my-1", "say": " "}), 6).is_err());
    assert!(finish(
        &mut b,
        json!({"id": "my-1", "say": "x", "again": "hourly"}),
        6
    )
    .is_err());
    let done = json!({"id": "my-1", "say": "It shows your week.", "again": "day 08:00", "alerts": [{
        "id": "left", "title": "Left", "how": "Every day at nine", "text": "Look", "kind": "clock", "time": "09:00", "asked": true
    }]});
    let (name, answer) = finish(&mut b, done, 7).unwrap();
    assert_eq!(name, "Week");
    assert!(answer.text.contains("allow"));
    let own = b.own("my-1").unwrap();
    assert!(own.bell.list.len() == 1 && !own.bell.allowed && own.shown.is_none());
    assert_eq!(pace::read(&own.fresh).unwrap().words(), "day 08:00");
    assert_eq!(b.open, "my-1");
    let said = own.says.last().unwrap();
    assert!(!said.mine && said.at == own.versions[0].at);
    assert_eq!(b.places, placed, "nothing goes on the board by itself");
}

#[test]
fn the_guide_holds_the_rules_and_a_picture_of_the_app() {
    let g = guide(json!({"language": "ko"}));
    assert!(!g.failed && g.pictures.len() == 1);
    for part in ["plugin_draw", "THE VIBEMON LOOK", "168px", "Korean"] {
        assert!(g.text.contains(part), "{part}");
    }
    assert!(!g.text.contains("{PAYLOAD}") && !g.text.contains("\"drawn\""));
    assert!(!g.text.contains("alertsChanged"));
    let own = guide(json!({"language": "ja", "style": "own"}));
    assert!(own.pictures.is_empty() && own.text.contains("person's own style"));
    assert!(own.text.contains("\"ja\""));
    assert!(guide(json!({"style": "pretty"})).failed);
    // Codex cuts an answer that is much longer than this.
    assert!(g.text.len() < 40_000, "{}", g.text.len());
}

#[test]
fn what_was_found_and_the_photographs_go_back() {
    let drawn = Drawn {
        last: Last {
            id: "my-1".into(),
            ..Last::default()
        },
        version: 0,
        free: true,
        full: false,
        dots: false,
        lang: "en".into(),
        example: Value::Null,
    };
    let proof = Proof {
        ran: true,
        here: vec!["cut".into()],
        look: vec!["no sentence".into()],
        pictures: vec!["data:image/png;base64,AAAA".into(), "https://x".into()],
        ..Proof::default()
    };
    let a = judged(&drawn, Some(proof));
    assert_eq!(a.pictures, ["AAAA"]);
    assert!(a.text.contains("- cut") && !a.text.contains("no sentence"));
    assert!(judged(&drawn, None).text.contains("could not photograph"));
}

#[test]
fn the_helper_lists_its_tools_and_says_when_the_app_is_closed() {
    let lines = [
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18", "clientInfo": {"name": "codex-mcp-client"}}}),
        json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
        json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "plugin_open", "arguments": {}}}),
        json!({"jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": {"name": "plugin_guide", "arguments": {"language": "ko"}}}),
        json!({"jsonrpc": "2.0", "id": 5, "method": "tools/call", "params": {"name": "rm", "arguments": {}}}),
    ];
    let input = lines.map(|l| l.to_string()).join("\n") + "\n";
    let calls = RefCell::new(Vec::new());
    let mut out = Vec::new();
    rpc::run(Cursor::new(input), &mut out, |call| {
        calls.borrow_mut().push(call.clone());
        (call.tool == "plugin_guide").then(|| Answer {
            text: "rules".into(),
            pictures: vec!["iVBORw0KAAAA".into(), "/9j/4AAQ".into()],
            failed: false,
        })
    })
    .unwrap();
    let out = String::from_utf8(out).unwrap();
    let rows: Vec<Value> = out
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(rows.len(), 5);
    assert_eq!(rows[0]["result"]["serverInfo"]["name"], NAME);
    assert!(rows[0]["result"]["instructions"].is_string());
    let tools = rows[1]["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 4 + crate::content::TOOLS.len());
    assert!(tools
        .iter()
        .all(|t| t["annotations"]["destructiveHint"] == false));
    assert_eq!(rows[2]["result"]["isError"], true);
    assert!(rows[2]["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .contains("open VibeMon"));
    assert_eq!(rows[3]["result"]["content"][1]["type"], "image");
    let kinds = [1, 2].map(|n| rows[3]["result"]["content"][n]["mimeType"].clone());
    assert_eq!(kinds, ["image/png", "image/jpeg"]);
    assert_eq!(rows[4]["error"]["code"], -32602);
    let calls = calls.into_inner();
    assert_eq!(calls.len(), 2);
    assert_eq!(known(&calls[0].client), "Codex");
    assert_eq!(calls[0].turn, calls[1].turn);
}
