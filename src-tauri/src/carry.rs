//! What leaves of the apps a person made when their phone may open them.
//! Contract: `docs/BUDDY_APPS.md` in the service's repository.
use crate::maker;
use buddy::board::Board;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

/// The most one upload may weigh. The first apps of the board go, and the
/// rest stay on this computer.
const LOAD: usize = 3_500_000;
const APPS: usize = 40;
/// The most the service takes of what one app shows.
const FACTS: usize = 256 * 1024;

/// One app as the screens read it. What it keeps and its page are added here,
/// so they are never older than what this computer has taken in.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sheet {
    app: String,
    /// What the screens call it now, in the person's language.
    #[serde(default)]
    name: String,
    fit: bool,
    look: Value,
    facts: Value,
}
/// The name of an app, the stamp of its page, and the page.
pub type Page = (String, String, String);

/// What the screens hand over. A full board weighs more than one upload, which
/// is no reason to send nothing: `pack` takes as many as fit.
pub fn read(value: &str) -> Option<Vec<Sheet>> {
    (value.len() <= APPS * FACTS)
        .then(|| serde_json::from_str(value).ok())
        .flatten()
}

/// The upload, and the page of each app in it. An app that may not leave is
/// left out whatever the screens say.
pub fn pack(board: &Board, sheets: Vec<Sheet>) -> (Value, Vec<Page>) {
    let (mut apps, mut pages, mut load) = (Vec::new(), Vec::new(), 0);
    for sheet in sheets.into_iter().take(APPS) {
        let Some((own, _)) = board.away(&sheet.app) else {
            continue;
        };
        let Some(page) = maker::page(board, &format!("/own/{}/shown", own.id)) else {
            continue;
        };
        let stamp = hex::encode(&Sha256::digest(page.as_bytes())[..16]);
        let work: Vec<Value> = own
            .errands
            .iter()
            .rev()
            .take(APPS)
            .rev()
            .map(|e| json!({"id": e.id, "state": e.state, "text": e.text}))
            .collect();
        let row = json!({
            "app": own.id,
            "name": buddy::mask::clip(if own.name.is_empty() { &sheet.name } else { &own.name }, 60),
            "stamp": stamp,
            "fit": sheet.fit,
            "look": sheet.look,
            "facts": sheet.facts,
            "kept": own.kept,
            "work": work,
        });
        let text = row.to_string();
        // The service can't store this character or so much at once, and would
        // refuse every app along with it.
        if text.contains("\\u0000") || row["facts"].to_string().len() > FACTS {
            continue;
        }
        load += text.len();
        if load > LOAD {
            break;
        }
        apps.push(row);
        pages.push((own.id.clone(), stamp, page))
    }
    let took: Vec<Value> = board
        .own
        .iter()
        .filter_map(|o| o.took.as_ref())
        .map(|t| json!({"app": t.app, "rev": t.rev}))
        .collect();
    (json!({ "apps": apps, "took": took }), pages)
}

#[cfg(test)]
mod tests {
    use super::*;
    use buddy::board::{Own, Stroke, Tile, Version, MINE};

    fn own(id: &str, html: &str) -> Own {
        Own {
            id: id.into(),
            name: "Launch".into(),
            versions: vec![Version {
                html: html.into(),
                full: true,
                ..Version::default()
            }],
            kept: Some(json!({"n": 1})),
            ..Own::default()
        }
    }
    fn sheet(id: &str) -> Sheet {
        Sheet {
            app: id.into(),
            name: String::new(),
            fit: true,
            look: json!({"--ink": "#111"}),
            facts: json!({"week": []}),
        }
    }

    #[test]
    fn an_app_leaves_whole_and_one_that_may_not_stays() {
        let mut board = Board {
            own: vec![own("a1", "<p>one</p>"), own("a2", "<p>two</p>")],
            ..Board::default()
        };
        board.own[1].stay = true;
        board.own[0].took = Some(Stroke {
            app: "a1".into(),
            rev: 7,
            base: Value::Null,
            kept: Value::Null,
        });
        let placed = |id: &str| Tile {
            plugin: id.into(),
            ..Tile::default()
        };
        board
            .places
            .insert(MINE.into(), vec![placed("a1"), placed("a2")]);
        let asked = || vec![sheet("a1"), sheet("a2"), sheet("nobody")];
        let (body, pages) = pack(&board, asked());
        assert_eq!(body["apps"].as_array().unwrap().len(), 1);
        assert_eq!(body["apps"][0]["app"], "a1");
        assert_eq!(body["apps"][0]["kept"]["n"], 1);
        assert_eq!(body["took"], json!([{"app": "a1", "rev": 7}]));
        assert!(pages[0].2.contains("<p>one</p>"));
        assert_eq!(body["apps"][0]["stamp"], pages[0].1.as_str());
        // The same page has the same stamp, and another one does not.
        board.own[0].kept = None;
        let (again, _) = pack(&board, asked());
        assert_eq!(again["apps"][0]["stamp"], body["apps"][0]["stamp"]);
        assert!(again["apps"][0]["kept"].is_null());
        board.own[0].versions[0].html = "<p>new</p>".into();
        let (changed, _) = pack(&board, asked());
        assert_ne!(changed["apps"][0]["stamp"], body["apps"][0]["stamp"]);
        // One app the service can't store does not hold up the others.
        board.own[0].kept = Some(json!({"t": "a\u{0}b"}));
        assert_eq!(pack(&board, asked()).0["apps"], json!([]));
    }
    #[test]
    fn a_board_too_heavy_for_one_upload_sends_its_first_apps() {
        let ids: Vec<String> = (0..APPS).map(|n| format!("a{n}")).collect();
        let mut board = Board {
            own: ids.iter().map(|id| own(id, "<p>one</p>")).collect(),
            ..Board::default()
        };
        let placed = |id: &String| Tile {
            plugin: id.clone(),
            ..Tile::default()
        };
        board
            .places
            .insert(MINE.into(), ids.iter().map(placed).collect());
        // The largest history a phone gets, in every one of them.
        let full = |bytes: usize| {
            let sheets: Vec<Value> = ids
                .iter()
                .map(|id| json!({"app": id, "fit": true, "look": {}, "facts": {"past": "x".repeat(bytes)}}))
                .collect();
            read(&Value::from(sheets).to_string())
        };
        let apps = |sheets| pack(&board, sheets).0["apps"].as_array().unwrap().clone();
        let sent = apps(full(185_000).unwrap());
        assert_eq!(sent.len(), 18);
        assert_eq!(sent[17]["app"], "a17");
        // One the service would refuse, with all the others, stays here.
        let mut sheets = full(1_000).unwrap();
        sheets[0].facts = json!({"past": "x".repeat(FACTS)});
        let sent = apps(sheets);
        assert_eq!((sent.len(), &sent[0]["app"]), (APPS - 1, &json!("a1")));
        assert!(read("[{}]").is_none());
    }
}
