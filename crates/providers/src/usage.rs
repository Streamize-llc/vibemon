//! User-selected local OTLP/JSON log exports and captured Codex app-server
//! notifications. No live port, transcript scanning or SDK tracing required.
use crew_core::*;
use serde_json::Value;
fn attribute<'a>(entry: &'a Value, k: &str) -> Option<&'a Value> {
    let values = entry.get("attributes")?.as_array()?;
    let mut items = values.iter().filter(|a| a["key"] == k);
    let v = &items.next()?["value"];
    if items.next().is_some() {
        return None;
    }
    v.get("stringValue")
        .or_else(|| v.get("intValue"))
        .or_else(|| v.get("doubleValue"))
}
fn unsigned(v: &Value) -> Option<u64> {
    v.as_u64()
        .or_else(|| v.as_str()?.parse().ok())
        .filter(|n| *n <= 1_000_000_000_000)
}
fn claude(log: &Value) -> Option<(&str, i64, Usage)> {
    if attribute(log, "event.name")?.as_str()? != "api_request" {
        return None;
    }
    let raw = attribute(log, "session.id")?.as_str()?;
    let request = attribute(log, "request_id")
        .or_else(|| attribute(log, "client_request_id"))?
        .as_str()?;
    if request.is_empty() || request.len() > 160 {
        return None;
    }
    let at = (log["timeUnixNano"].as_str()?.parse::<u64>().ok()? / 1_000_000) as i64;
    let cache = unsigned(attribute(log, "cache_read_tokens")?)?;
    let write = unsigned(attribute(log, "cache_creation_tokens")?)?;
    let input = unsigned(attribute(log, "input_tokens")?)? + cache + write;
    let output = unsigned(attribute(log, "output_tokens")?)?;
    Some((
        raw,
        at,
        Usage {
            input,
            output,
            cache,
            measurement: key(&["otel", raw, request]),
            basis: Basis::Otel,
            retry: false,
        },
    ))
}
fn codex(entry: &Value) -> Option<(&str, i64, Usage)> {
    if entry["method"] != "thread/tokenUsage/updated" {
        return None;
    }
    let raw = entry["params"]["threadId"].as_str()?;
    let total = &entry["params"]["tokenUsage"]["total"];
    let input = unsigned(&total["inputTokens"])?;
    let cache = unsigned(&total["cachedInputTokens"])?;
    let output = unsigned(&total["outputTokens"])?;
    let at = entry["observedAt"].as_i64()?;
    Some((
        raw,
        at,
        Usage {
            input,
            output,
            cache,
            basis: Basis::Cumulative,
            retry: false,
            measurement: key(&["cumulative", raw, &input.to_string(), &output.to_string()]),
        },
    ))
}
pub fn import(
    desk: &mut Desk,
    bytes: &[u8],
    now: i64,
    verified: &std::collections::BTreeSet<Provider>,
) -> Result<usize> {
    require(bytes.len() <= 2_097_152, "Choose a report under 2 MB")?;
    let json: Value = serde_json::from_slice(bytes)
        .map_err(|_| "Use a JSON export from the selected local collector")?;
    let mut events = Vec::new();
    if let Some(resources) = json["resourceLogs"].as_array() {
        for block in resources {
            for scope in block["scopeLogs"].as_array().into_iter().flatten() {
                for log in scope["logRecords"].as_array().into_iter().flatten() {
                    if let Some(item) = claude(log) {
                        events.push((Provider::Claude, item))
                    }
                }
            }
        }
    }
    for entry in json["notifications"].as_array().into_iter().flatten() {
        if let Some(item) = codex(entry) {
            events.push((Provider::Codex, item))
        }
    }
    require(
        !events.is_empty() && events.len() <= 1000,
        "No supported usage records, or too many events",
    )?;
    let mut accepted = 0;
    let mut eligible = 0;
    let mut target = desk.ledger.clone();
    for (source, (raw, at, u)) in events {
        if !verified.contains(&source)
            || raw.len() > 128
            || raw.is_empty()
            || at < now - 7 * 86_400_000
            || !u.validate()
        {
            continue;
        }
        let mut matches = desk
            .projects
            .values()
            .filter(|p| {
                !p.paused
                    && p.consent.usage
                    && p.consent.tools.contains(&source)
                    && (source == Provider::Codex || p.consent.otel)
            })
            .filter_map(|p| {
                let session = key(&[&p.id, source.name(), raw]);
                desk.ledger
                    .0
                    .values()
                    .find(|s| {
                        s.project == p.id
                            && s.source == source
                            && s.session == session
                            && !s.imported_usage()
                    })
                    .map(|s| (p, s))
            });
        let Some((p, s)) = matches.next() else {
            continue;
        };
        if matches.next().is_some() {
            continue;
        }
        let id = key(&[&s.session, &u.measurement]);
        // A later hook can change which signal sorts first. A repeated
        // session-level import must still match its original identifier.
        let turn = target
            .0
            .get(&id)
            .map(|old| old.turn.clone())
            .unwrap_or_else(|| key(&[&s.session, "usage-import"]));
        let e = Signal {
            correlation: None,
            source,
            at,
            session: s.session.clone(),
            turn,
            project: p.id.clone(),
            kind: EventKind::Usage,
            id,
            request: None,
            usage: Some(u),
        };
        let added = target.ingest(e, now, p.consent.otel)?;
        eligible += 1;
        accepted += usize::from(added)
    }
    require(
        eligible > 0,
        "No matching opted-in sessions in this workspace",
    )?;
    desk.ledger = target;
    Ok(accepted)
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn otlp_and_rpc_usage_is_bound_and_deduplicated() {
        let now = 1_800_000_000_000;
        let mut d = demo::sample(now, 0);
        let p = d.projects.keys().next().unwrap().clone();
        for tool in [Provider::Claude, Provider::Codex] {
            d.receive(
                from_hook(
                    &p,
                    tool,
                    &json!({"session_id":tool.name(),"event":"SessionStart"}),
                    now - 400,
                )
                .unwrap(),
                now,
                false,
            )
            .unwrap();
        }
        let mut attrs = vec![];
        for (k, v) in [
            ("session.id", "claude"),
            ("event.name", "api_request"),
            ("request_id", "safe"),
            ("user.email", "NEVER_STORE"),
            ("input_tokens", "7"),
            ("output_tokens", "19"),
            ("cache_read_tokens", "3"),
            ("cache_creation_tokens", "5"),
        ] {
            attrs.push(json!({"key":k,"value":{"stringValue":v}}));
        }
        let otel = json!({"resourceLogs":[{"scopeLogs":[{"logRecords":[{"timeUnixNano":"1800000000000000000","attributes":attrs}]}]}]});
        let rpc = json!({"notifications":[{"observedAt":now,"method":"thread/tokenUsage/updated","params":{"threadId":"codex","tokenUsage":{"total":{"inputTokens":123,"cachedInputTokens":100,"outputTokens":20}}}}]});
        let o = serde_json::to_vec(&otel).unwrap();
        let c = serde_json::to_vec(&rpc).unwrap();
        d.projects.get_mut(&p).unwrap().consent.otel = false;
        let both = std::collections::BTreeSet::from([Provider::Codex, Provider::Claude]);
        assert!(import(&mut d, &o, now, &both).is_err());
        d.projects.get_mut(&p).unwrap().consent.otel = true;
        assert!(import(&mut d, &o, now, &[Provider::Codex].into()).is_err());
        assert!(import(&mut d, &c, now, &[Provider::Claude].into()).is_err());
        for payload in [&o, &c] {
            assert_eq!(import(&mut d, payload, now, &both).unwrap(), 1);
            assert_eq!(import(&mut d, payload, now, &both).unwrap(), 0);
        }
        let list = d.ledger.sessions(now);
        for (kind, total) in [(Basis::Otel, 34), (Basis::Cumulative, 143)] {
            assert!(list
                .iter()
                .any(|s| s.meter.basis == Some(kind) && s.meter.total() == Some(total)));
        }
        assert!(!serde_json::to_string(&d).unwrap().contains("NEVER_STORE"));
        let mut project = d.projects[&p].clone();
        project.consent.otel = false;
        d.add_project(project.clone()).unwrap();
        let s = d.ledger.sessions(now);
        assert!(!s.iter().any(|v| v.meter.basis == Some(Basis::Otel)));
        assert!(s
            .iter()
            .any(|v| v.meter.basis == Some(Basis::Cumulative) && v.meter.total() == Some(143)));
        assert_eq!(s.len(), list.len());
        assert!(import(&mut d, &o, now, &both).is_err());
        project.consent.otel = true;
        d.add_project(project).unwrap();
        assert_eq!(import(&mut d, &o, now, &both).unwrap(), 1);
        // A derived usage entry cannot keep a deselected conversation alive.
        let original = key(&[&p, "claude", "claude"]);
        for event in d
            .ledger
            .0
            .values_mut()
            .filter(|s| s.session == original && s.kind == EventKind::Start)
        {
            event.kind = EventKind::Imported;
        }
        d.retain_history(&Default::default());
        assert!(!d.ledger.0.values().any(|s| s.session == original));
        assert!(import(&mut d, &o, now, &both).is_err());
    }
}
