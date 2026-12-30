//! Synthetic compatibility cases. An installed version is tested separately.
use crew_core::*;
use serde::Deserialize;
use serde_json::{json, Value};
const T: i64 = 1800000000000;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    source: Provider,
    version: String,
    fixture: String,
    scenarios: Vec<Case>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    name: String,
    phase: Phase,
    events: Vec<Value>,
    elapsed: Option<i64>,
    tokens: Option<u64>,
    retries: Option<usize>,
}
#[test]
fn replay_versioned_signals() {
    for (expected, text) in [
        (
            "0.177.4",
            include_str!("../../../contracts/fixtures/hooks/codex-0.177.4.json"),
        ),
        (
            "2.1.347",
            include_str!("../../../contracts/fixtures/hooks/claude-2.1.347.json"),
        ),
        (
            "2.1.351",
            include_str!("../../../contracts/fixtures/hooks/claude-2.1.351.json"),
        ),
    ] {
        let file: File = serde_json::from_str(text).unwrap();
        assert_eq!(file.fixture, "invented");
        assert_eq!(file.version, expected);
        let mut rows = Vec::new();
        let mut a = Ledger::default();
        let mut b = Ledger::default();
        let project = digest("versioned-scope");
        let mut targets = Vec::new();
        for (n, test) in file.scenarios.iter().enumerate() {
            let name = format!("example-{n}");
            for (i, v) in test.events.iter().enumerate() {
                let mut hook = v.clone();
                hook["session_id"] = json!(name);
                if file.source == Provider::Codex && hook["hook_event_name"] != "SessionStart" {
                    hook["turn_id"] = json!("example-turn")
                }
                let signal = from_hook(&project, file.source, &hook, T + i as i64).unwrap();
                if i == 0 {
                    targets.push((test, signal.session_key()));
                }
                rows.push(signal);
            }
        }
        for r in &rows {
            a.ingest(r.clone(), T, false).unwrap();
        }
        for r in rows.iter().rev().chain(rows.iter()) {
            b.ingest(r.clone(), T, false).unwrap();
        }
        assert_eq!(a.sessions(T), b.sessions(T));
        assert_eq!(targets.len(), a.sessions(T).len());
        for (test, id) in targets {
            let all = a.sessions(T + test.elapsed.unwrap_or(0));
            let s = all.iter().find(|s| s.id == id).unwrap();
            assert_eq!(s.phase, test.phase, "{}", test.name);
            assert_eq!(s.meter.total(), test.tokens);
            assert_eq!(s.meter.retries, test.retries.unwrap_or(0));
        }
        assert!(!serde_json::to_string(&a).unwrap().contains("synthetic-"));
        println!(
            "VERSION source={} version={} cases={} events={} orders=2 replay_mismatch=0",
            file.source.name(),
            file.version,
            file.scenarios.len(),
            rows.len()
        );
    }
}

#[test]
fn late_claude_prompt_cannot_disturb_the_next_review() {
    let id = digest("separate prompts");
    let event = |name: &str, prompt: &str, when: i64| {
        let mut raw = json!({"session_id":"hidden-conversation", "hook_event_name":name});
        if !prompt.is_empty() {
            raw["prompt_id"] = json!(prompt)
        }
        if name == "PermissionRequest" || name == "PostToolUseFailure" {
            raw["tool_name"] = json!("Bash");
            raw["tool_input"] = json!({"command":"never-store-sample"});
        }
        from_hook(&id, Provider::Claude, &raw, T + when).unwrap()
    };
    let a = "synthetic-prompt-before";
    let b = "synthetic-prompt-now";
    let first = event("UserPromptSubmit", a, 1);
    let second = event("UserPromptSubmit", b, 2);
    let review = event("PermissionRequest", b, 3);
    for late in [
        "Stop",
        "StopFailure",
        "Interrupt",
        "SessionEnd",
        "PostToolUseFailure",
        "PermissionRequest",
        "UserPromptSubmit",
    ] {
        let mut desk = Ledger::default();
        let rows = [
            first.clone(),
            second.clone(),
            review.clone(),
            event(late, a, 4),
        ];
        for s in rows.iter().rev().chain(rows.iter()) {
            desk.ingest(s.clone(), T + 10, false).unwrap();
        }
        let result = &desk.sessions(T + 10)[0];
        assert_eq!(
            (result.phase, result.requests, result.last_activity),
            (Phase::Review, 1, T + 3),
            "{late}"
        );
        assert_eq!(result.turn, second.turn);
        assert_ne!(first.turn, second.turn);
        let safe = serde_json::to_string(&desk).unwrap();
        for word in [a, b, "never-store-sample", "hidden-conversation"] {
            assert!(!safe.contains(word));
        }
        desk.ingest(event("Stop", b, 5), T + 10, false).unwrap();
        assert_eq!(desk.sessions(T + 10)[0].phase, Phase::Idle);
        desk.ingest(event("SessionEnd", "", 6), T + 10, false)
            .unwrap();
        assert_eq!(desk.sessions(T + 10)[0].phase, Phase::Ended);
    }
}
