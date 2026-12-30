//! A synthetic contract producer. No access to the desktop vault or network.
use base64::{engine::general_purpose::STANDARD, Engine};
use crew_core::*;
use crew_providers::api::{apply_receipt, valid_account, Acknowledged, Call};
use std::io::{self, BufRead, Write};
use vibemon_desktop::card;
fn main() {
    let now = 1_800_000_000_000;
    let mut lines = io::stdin().lock().lines();
    let accounts: Vec<Connection> = serde_json::from_str(&lines.next().unwrap().unwrap()).unwrap();
    let mut desk = demo::sample(now, 0);
    let mut approvals = Vec::new();
    let d = desk.snapshot(now).drafts[0].draft.clone();
    let e = desk.evidence.get(&d.evidence).unwrap();
    let (asset, bytes) = card::generate(&e.proof).unwrap();
    let image = STANDARD.encode(&bytes);
    for c in accounts {
        assert!(valid_account(&c));
        desk.set_connection(c.clone());
        let media = c.media.then_some(asset.clone());
        let draft = desk.drafts[&d.id].clone();
        desk.revise(
            crew_core::DraftEdit {
                id: &d.id,
                revision: draft.revision,
                channel: c.channel,
                text: draft.copy.get(c.channel).into(),
                caret: 0,
                asset: media.clone(),
            },
            now,
        )
        .unwrap();
        let updated = desk.drafts[&d.id].clone();
        let approval = desk
            .approve(
                crew_core::PostReview {
                    id: &d.id,
                    revision: updated.revision,
                    account: &c.id,
                    version: c.version,
                    channel: c.channel,
                    visible: updated.copy.get(c.channel),
                    asset: media.as_ref(),
                },
                now,
            )
            .unwrap();
        let send = desk.take_for_send(&approval.request_id).unwrap();
        approvals.push(
            serde_json::to_value(Call::Publish {
                approval: &send,
                image: c.media.then_some(image.as_str()),
            })
            .unwrap(),
        );
    }
    println!("{}", serde_json::to_string(&approvals).unwrap());
    io::stdout().flush().unwrap();
    let responses: Vec<Acknowledged> =
        serde_json::from_str(&lines.next().unwrap().unwrap()).unwrap();
    for item in responses {
        let id = item.request_id.clone();
        apply_receipt(&mut desk, &id, item, false, now).unwrap()
    }
    println!(
        "{}",
        serde_json::to_string(&desk.snapshot(now).posts).unwrap()
    );
}
