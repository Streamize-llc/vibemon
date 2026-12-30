//! Read explicitly selected, minimized Codex app-server request records. No transport,
//! callbacks, session resume, tool arguments or inferred permission decisions.
use crew_core::*;
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Export {
    schema: u8,
    stream_id: String,
    notifications: Vec<Record>,
}
#[derive(Deserialize, PartialEq, Eq, Clone, PartialOrd, Ord)]
#[serde(untagged)]
enum Id {
    Text(String),
    Number(i64),
}
impl Id {
    fn opaque_id(&self) -> Result<String> {
        match self {
            Self::Text(s) if usable(s) => Ok(key(&["text", s])),
            Self::Number(n) if n.unsigned_abs() < (1 << 53) => {
                Ok(key(&["integer", &n.to_string()]))
            }
            _ => Err(INVALID.into()),
        }
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Record {
    method: String,
    id: Option<Id>,
    observed_at: i64,
    params: Fields,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Fields {
    thread_id: String,
    turn_id: Option<String>,
    item_id: Option<String>,
    started_at_ms: Option<i64>,
    request_id: Option<Id>,
}
const INVALID: &str = "Choose a matching, minimized Codex review export";
fn usable(s: &str) -> bool {
    !s.is_empty() && s.len() <= 160 && s.is_ascii() && !s.chars().any(char::is_control)
}

pub fn import(desk: &mut Desk, session: &str, bytes: &[u8], now: i64) -> Result<usize> {
    require(bytes.len() <= 2 * 1024 * 1024, INVALID)?;
    let mut export: Export = serde_json::from_slice(bytes).map_err(|_| INVALID)?;
    require(
        export.schema == 1
            && opaque(&export.stream_id)
            && !export.notifications.is_empty()
            && export.notifications.len() <= 512,
        INVALID,
    )?;
    let source = Provider::Codex;
    let known = desk
        .ledger
        .0
        .values()
        .find(|s| s.source == source && s.session_key() == session)
        .ok_or(INVALID)?;
    let project = known.project.clone();
    let scoped = known.session.clone();
    let since = desk.projects.get(&project).ok_or(INVALID)?.since;
    let mut pending = BTreeMap::new();
    export
        .notifications
        .sort_by_key(|e| (e.observed_at, e.method == "serverRequest/resolved"));
    let mut rows = Vec::new();
    for row in export.notifications {
        let fields = row.params;
        let at = row.observed_at;
        require(
            usable(&fields.thread_id)
                && key(&[&project, source.name(), &fields.thread_id]) == scoped
                && at >= since
                && at >= now - 86_400_000
                && at <= now + 30_000,
            INVALID,
        )?;
        let (kind, id, turn) = match row.method.as_str() {
            "item/commandExecution/requestApproval"
            | "item/fileChange/requestApproval"
            | "item/permissions/requestApproval" => {
                let id = row.id.ok_or(INVALID)?.opaque_id()?;
                let raw = fields.turn_id.ok_or(INVALID)?;
                let started = fields.started_at_ms.ok_or(INVALID)?;
                require(
                    usable(&raw)
                        && fields.item_id.as_deref().is_some_and(usable)
                        && fields.request_id.is_none()
                        && started >= since
                        && started <= at
                        && at - started <= 900000,
                    INVALID,
                )?;
                let turn = key(&[&scoped, &raw]);
                require(
                    desk.ledger.0.values().any(|s| {
                        s.project == project
                            && s.session == scoped
                            && s.turn == turn
                            && s.at <= at
                            && s.kind == EventKind::Prompt
                    }),
                    INVALID,
                )?;
                require(
                    pending
                        .insert(id.clone(), (turn.clone(), at, false))
                        .is_none(),
                    INVALID,
                )?;
                (EventKind::Permission, id, turn)
            }
            "serverRequest/resolved" => {
                require(
                    row.id.is_none()
                        && fields.item_id.is_none()
                        && fields.turn_id.is_none()
                        && fields.started_at_ms.is_none(),
                    INVALID,
                )?;
                let id = fields.request_id.ok_or(INVALID)?.opaque_id()?;
                let (turn, asked, done) = pending.get_mut(&id).ok_or(INVALID)?;
                require(!*done && *asked <= at, INVALID)?;
                *done = true;
                (EventKind::Resolved, id, turn.clone())
            }
            _ => return Err(INVALID.into()),
        };
        let request = key(&["codex-rpc", &export.stream_id, &scoped, &turn, &id]);
        rows.push(Signal {
            id: key(&["rpc-v1", &request, &row.method]),
            project: project.clone(),
            session: scoped.clone(),
            source,
            at,
            turn,
            kind,
            request: Some(request),
            usage: None,
            correlation: None,
        });
    }
    let mut next = desk.clone();
    let mut count = 0;
    for row in rows {
        count += usize::from(next.receive(row, now, false)?)
    }
    *desk = next;
    Ok(count)
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn only_matching_captured_questions_can_be_cleared() {
        let now = 1800000000000;
        let mut d = demo::sample(now, 0);
        let project = d.projects.keys().next().unwrap().clone();
        let prompt = from_hook(
            &project,
            Provider::Codex,
            &json!({"session_id":"t","turn_id":"r","hook_event_name":"UserPromptSubmit"}),
            now - 33,
        )
        .unwrap();
        let session = prompt.session_key();
        d.receive(prompt, now, false).unwrap();
        let ask = json!({"method":"item/commandExecution/requestApproval","observedAt":now-10,"id":1,"params":{"threadId":"t","turnId":"r","itemId":"x1","startedAtMs":now-12}});
        let done = json!({"method":"serverRequest/resolved","observedAt":now-3,"params":{"threadId":"t","requestId":1}});
        let bytes = |v| {
            serde_json::to_vec(
                &json!({"schema":1,"streamId":digest("transport"),"notifications":v}),
            )
            .unwrap()
        };
        let state = |d: &Desk| {
            d.ledger
                .sessions(now)
                .into_iter()
                .find(|s| s.id == session)
                .unwrap()
                .phase
        };
        assert_eq!(
            import(&mut d, &session, &bytes(vec![ask.clone()]), now).unwrap(),
            1
        );
        assert_eq!(state(&d), Phase::Review);
        for (name, value) in [
            ("threadId", json!("other")),
            ("requestId", json!("1")),
            ("requestId", json!(155)),
            ("verdict", json!("approve")),
            ("command", json!("private")),
        ] {
            let mut bad = done.clone();
            bad["params"][name] = value;
            assert!(import(&mut d, &session, &bytes(vec![ask.clone(), bad]), now).is_err());
            assert_eq!(state(&d), Phase::Review)
        }
        let report = bytes(vec![done, ask]);
        assert_eq!(import(&mut d, &session, &report, now).unwrap(), 1);
        assert_eq!(state(&d), Phase::Unknown);
        assert_eq!(import(&mut d, &session, &report, now).unwrap(), 0);
        d.projects.get_mut(&project).unwrap().consent.hooks = false;
        assert!(import(&mut d, &session, &report, now).is_err());
        println!("REVIEW_RPC new=1 cleared=1 wrong_scope_or_body_denied=5 duplicate=0 permission_decisions=0");
    }
}
