//! Accept typed metadata only. Never serialize the incoming hook or a tool result.
use crate::{key, opaque, require, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    Codex,
    Claude,
}
impl Provider {
    pub fn name(self) -> &'static str {
        match self {
            Self::Codex => "codex",
            Self::Claude => "claude",
        }
    }
}
impl std::str::FromStr for Provider {
    type Err = String;
    fn from_str(s: &str) -> Result<Self> {
        match s {
            "codex" => Ok(Self::Codex),
            "claude" => Ok(Self::Claude),
            _ => Err("Unsupported tool".into()),
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EventKind {
    Start,
    Prompt,
    Permission,
    Activity,
    Notice,
    Granted,
    Resolved,
    Denied,
    ToolOk,
    ToolFailed,
    Usage,
    Stop,
    Failed,
    Interrupted,
    End,
    Compacted,
    ChildEnd,
    Imported,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    Working,
    Review,
    Idle,
    Failed,
    Stopped,
    Ended,
    #[default]
    Unknown,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Basis {
    Request,
    Cumulative,
    Otel,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Usage {
    pub basis: Basis,
    pub measurement: String,
    pub input: u64,
    pub output: u64,
    pub cache: u64,
    pub retry: bool,
}
impl Usage {
    pub fn validate(&self) -> bool {
        opaque(&self.measurement)
            && self.input <= 1_000_000_000_000
            && self.output <= 1_000_000_000_000
            && self.cache <= self.input
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Signal {
    pub id: String,
    pub project: String,
    pub source: Provider,
    pub session: String,
    pub turn: String,
    pub request: Option<String>,
    /// Optional, session-salted equality test when a permission hook omits its ID.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub correlation: Option<String>,
    pub at: i64,
    pub kind: EventKind,
    pub usage: Option<Usage>,
}
impl Signal {
    pub fn validate(&self, now: i64) -> Result<()> {
        require(
            [&self.id, &self.project, &self.session, &self.turn]
                .iter()
                .all(|id| opaque(id))
                && self.request.as_deref().is_none_or(opaque)
                && self.correlation.as_deref().is_none_or(opaque),
            "Unrecognized event scope",
        )?;
        require(
            self.at > 0
                && self.at <= now.saturating_add(30_000)
                && now.saturating_sub(self.at) <= 31 * 86_400_000,
            "Outside the capture window",
        )?;
        require(
            self.usage.as_ref().is_none_or(|u| {
                u.validate()
                    && match self.source {
                        Provider::Claude => u.basis == Basis::Otel,
                        Provider::Codex => u.basis != Basis::Otel,
                    }
            }),
            "Invalid usage measurement",
        )
    }
    /// A local export can add measurements to an observed session, but
    /// it cannot establish an independent observation of that session.
    pub fn imported_usage(&self) -> bool {
        self.kind == EventKind::Usage
            && self
                .usage
                .as_ref()
                .is_some_and(|u| matches!(u.basis, Basis::Otel | Basis::Cumulative))
    }
    pub fn session_key(&self) -> String {
        key(&[&self.project, self.source.name(), &self.session])
    }
}
fn field<'a>(v: &'a Value, names: &[&str]) -> Option<&'a str> {
    names.iter().find_map(|name| {
        v.get(name)?
            .as_str()
            .filter(|s| !s.is_empty() && s.len() <= 256)
    })
}
fn number(v: &Value, names: &[&str]) -> Option<u64> {
    names.iter().find_map(|name| v.get(name)?.as_u64())
}
/// The relay checks the canonical working directory before calling this parser.
pub fn from_hook(project: &str, source: Provider, hook: &Value, now: i64) -> Result<Signal> {
    use EventKind::*;
    let raw = field(hook, &["session_id", "sessionId", "thread_id"])
        .ok_or("Missing session identifier")?;
    let session = key(&[project, source.name(), raw]);
    // Claude uses prompt_id across the prompt, tool and stop hooks. A session
    // can have many of these. Hash the identifier in its session scope.
    let prompt_id = (source == Provider::Claude)
        .then(|| field(hook, &["prompt_id"]))
        .flatten();
    let raw_turn = prompt_id
        .or_else(|| field(hook, &["turn_id", "turnId"]))
        .unwrap_or("");
    let turn = key(&[&session, raw_turn]);
    let name = field(hook, &["hook_event_name", "event"]).ok_or("Unknown event")?;

    let request = field(hook, &["tool_use_id", "toolUseId", "request_id", "call_id"])
        .map(|s| key(&[&session, s]));
    let kind = match name {
        "SessionStart" => Start,
        "UserPromptSubmit" => Prompt,
        "PreToolUse" => Activity,
        "PermissionRequest" => Permission,
        "Notification"
            if source == Provider::Claude
                && field(hook, &["notification_type"]) == Some("permission_prompt") =>
        {
            Notice
        }
        "PermissionDenied" => Denied,
        "PostToolUse" => {
            let response = &hook["tool_response"];
            let code = response
                .get("exit_code")
                .or_else(|| response.get("exitCode"))
                .and_then(Value::as_i64);
            if code.is_some_and(|n| n != 0)
                || response["is_error"] == true
                || response["success"] == false
            {
                ToolFailed
            } else if code == Some(0) || response["success"] == true {
                ToolOk
            } else {
                Activity
            }
        }
        "PostToolUseFailure" => ToolFailed,
        "Stop" => Stop,
        "StopFailure" => Failed,
        "Interrupt" => Interrupted,
        "SessionEnd" => End,
        "SubagentStop" => ChildEnd,
        "PreCompact" | "PostCompact" => Compacted,
        "PostModelRequest" if source == Provider::Codex => Usage,
        _ => return Err("Event is not supported".into()),
    };
    let at = field(hook, &["timestamp"])
        .and_then(|s| s.parse::<jiff::Timestamp>().ok())
        .map(|dt| dt.as_millisecond())
        .unwrap_or(now);
    let event = field(
        hook,
        &[
            "event_id",
            "eventId",
            "request_id",
            "requestId",
            "response_id",
            "message_id",
        ],
    );
    // An old prompt can be delivered again after the next prompt. Collapse
    // that retry, while keeping distinct tool calls within one prompt.
    let event = if kind == Prompt {
        prompt_id.or(event)
    } else {
        event
    };
    // PermissionRequest can omit tool_use_id. Only correlate an anonymous
    // prompt with an unambiguous completion for this exact session, turn,
    // tool and arguments. Never persist the arguments or an approval decision.
    let correlation = if matches!(
        name,
        "PermissionRequest" | "PostToolUse" | "PostToolUseFailure" | "PermissionDenied"
    ) {
        field(hook, &["tool_name"])
            .zip(hook.get("tool_input").and_then(Value::as_object))
            .and_then(|(tool, input)| {
                let filtered: BTreeMap<_, _> = input
                    .iter()
                    .filter(|(k, _)| {
                        !(matches!(tool, "Bash" | "apply_patch") && k.as_str() == "description")
                    })
                    .collect();
                if filtered.is_empty() {
                    return None;
                }
                let args = serde_json::to_vec(&filtered).ok()?;
                Some(key(&[
                    "tool-match-v1",
                    project,
                    raw,
                    &turn,
                    tool,
                    &crate::digest(&args),
                ]))
            })
    } else {
        None
    };
    let discriminator = event
        .map(str::to_owned)
        .or_else(|| request.clone())
        .unwrap_or_else(|| {
            if raw_turn.is_empty() {
                at.to_string()
            } else {
                raw_turn.to_owned()
            }
        });
    let id = if event.is_some() || request.is_some() {
        key(&[&session, &turn, name, &discriminator])
    } else {
        key(&[
            &session,
            &turn,
            name,
            &discriminator,
            &at.to_string(),
            correlation.as_deref().unwrap_or(""),
        ])
    };
    let usage = if kind == Usage {
        let raw = hook.get("token_usage").unwrap_or(&hook["usage"]);
        number(raw, &["input_tokens", "inputTokens"])
            .zip(number(raw, &["output_tokens", "outputTokens"]))
            .map(|(input, output)| {
                let cache = number(raw, &["cached_input_tokens", "cachedInputTokens"])
                    .or_else(|| number(&raw["input_tokens_details"], &["cached_tokens"]))
                    .unwrap_or(0);
                // A request ID is not guaranteed in PostModelRequest. Collapse
                // indistinguishable attempts conservatively and show Partial.
                let measurement = event.map(|id| key(&[&session, id])).unwrap_or_else(|| {
                    key(&[
                        &session,
                        &turn,
                        "unattributed",
                        &input.to_string(),
                        &output.to_string(),
                        &cache.to_string(),
                        field(hook, &["model"]).unwrap_or(""),
                        field(hook, &["status"]).unwrap_or(""),
                        &hook["attempt_number"].as_u64().unwrap_or(0).to_string(),
                    ])
                });
                self::Usage {
                    basis: Basis::Request,
                    measurement,
                    input,
                    output,
                    cache,
                    retry: hook["retry"] == true
                        || hook["attempt_number"].as_u64().is_some_and(|i| i > 1),
                }
            })
    } else {
        None
    };
    let request = if kind == Usage {
        event.map(|id| key(&[&session, id]))
    } else {
        request
    };
    let sig = Signal {
        id,
        project: project.to_owned(),
        source,
        session,
        turn,
        request,
        correlation,
        at,
        kind,
        usage,
    };
    sig.validate(now)?;
    Ok(sig)
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Meter {
    pub input: u64,
    pub output: u64,
    pub cached: u64,
    pub retries: usize,
    pub measurements: usize,
    pub basis: Option<Basis>,
    pub gaps: bool,
}
impl Meter {
    pub fn total(&self) -> Option<u64> {
        self.basis.map(|_| self.input.saturating_add(self.output))
    }
    /// All prices are user-supplied estimates in millionths of a currency unit per million tokens.
    pub fn estimated_micros(&self, rates: Option<[u64; 3]>) -> Option<u64> {
        let [input, cache, output] = rates?;
        self.total()?;
        let n = (self.input.saturating_sub(self.cached) as u128 * input as u128)
            .checked_add(self.cached as u128 * cache as u128)?
            .checked_add(self.output as u128 * output as u128)?;
        (n / 1_000_000).try_into().ok()
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub id: String,
    pub project: String,
    pub source: Provider,
    pub at: i64,
    pub phase: Phase,
    pub meter: Meter,
    pub requests: usize,
    pub last_kind: EventKind,
    pub events: usize,
    pub turn: String,
    pub last_activity: i64,
}
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Ledger(pub BTreeMap<String, Signal>);
impl Ledger {
    pub fn ingest(&mut self, s: Signal, now: i64, otel: bool) -> Result<bool> {
        s.validate(now)?;
        require(
            otel || !matches!(s.usage.as_ref().map(|u| u.basis), Some(Basis::Otel)),
            "Usage collection needs consent",
        )?;
        if let Some(existing) = self.0.get(&s.id) {
            let mut material = s.clone();
            material.at = existing.at;
            require(existing == &material, "Event identifier conflict")?;
            // A retry without a provider timestamp can have a different local
            // receive time. Keep the first observation in either order.
            if s.at < existing.at {
                self.0.insert(s.id.clone(), s);
                return Ok(true);
            }
            return Ok(false);
        }
        self.0.insert(s.id.clone(), s);
        Ok(true)
    }
    pub fn expire(&mut self, now: i64) {
        self.0
            .retain(|_, s| now.saturating_sub(s.at) < 30 * 86_400_000);
        if self.0.len() > 10_000 {
            let mut ordered = self
                .0
                .values()
                .map(|s| (s.at, s.id.clone()))
                .collect::<Vec<_>>();
            ordered.sort_unstable();
            for (_, id) in ordered.drain(..ordered.len() - 10_000) {
                self.0.remove(&id);
            }
        }
    }
    pub fn sessions(&self, now: i64) -> Vec<Session> {
        let mut groups: BTreeMap<String, Vec<&Signal>> = BTreeMap::new();
        for s in self.0.values() {
            groups.entry(s.session_key()).or_default().push(s);
        }
        let mut list = Vec::new();
        for (id, mut rows) in groups {
            rows.sort_by_key(|s| (s.at, s.kind, &s.id));
            let first = rows[0];
            let mut phase = Phase::Unknown;
            let mut meter = Meter::default();
            let mut outstanding = BTreeMap::new();
            let mut recorded = BTreeSet::new();
            let mut turn = first.turn.clone();
            let mut highest = None;
            let mut last = first;
            let mut active_turn = false;
            for &s in &rows {
                if let Some(u) = &s.usage {
                    if u.basis == Basis::Request
                        && s.request.is_none()
                        && s.kind == EventKind::Usage
                    {
                        meter.gaps = true;
                    }
                    if u.basis == Basis::Cumulative {
                        if highest
                            .is_none_or(|v: &self::Usage| v.input + v.output < u.input + u.output)
                        {
                            highest = Some(u)
                        }
                    } else if recorded.insert(u.measurement.clone()) {
                        meter.basis = Some(u.basis);
                        meter.input = meter.input.saturating_add(u.input);
                        meter.output = meter.output.saturating_add(u.output);
                        meter.cached = meter.cached.saturating_add(u.cache);
                        meter.retries += usize::from(u.retry);
                        meter.measurements += 1;
                    }
                } else if s.kind == EventKind::Usage {
                    meter.gaps = true
                }
                use EventKind::*;
                match s.kind {
                    Notice | ChildEnd | Usage | Compacted | Imported => continue,
                    Start | Prompt => {
                        outstanding.clear();
                        turn = s.turn.clone();
                        phase = if s.kind == Prompt {
                            Phase::Working
                        } else {
                            Phase::Idle
                        };
                        active_turn = s.kind == Prompt;
                    }
                    // A session-wide end can have no turn (notably Codex).
                    // An explicit end for an older prompt cannot close a
                    // newer prompt's outstanding permission request.
                    _ if s.turn != turn
                        && active_turn
                        && (s.kind != End || s.turn != key(&[&s.session, ""])) =>
                    {
                        continue
                    }
                    Permission => {
                        turn = s.turn.clone();
                        active_turn = true;
                        if let Some(id) = &s.request {
                            outstanding.insert(id.clone(), None);
                        } else {
                            outstanding.insert(s.id.clone(), s.correlation.clone());
                        }
                        phase = Phase::Review;
                    }
                    Resolved => {
                        if s.request
                            .as_ref()
                            .is_none_or(|id| outstanding.remove(id).is_none())
                        {
                            continue;
                        }
                        phase = if outstanding.is_empty() {
                            Phase::Unknown
                        } else {
                            Phase::Review
                        };
                    }
                    Granted | Denied | ToolOk | ToolFailed | Activity => {
                        let exact = s
                            .request
                            .as_ref()
                            .is_some_and(|id| outstanding.remove(id).is_some());
                        if !exact && s.kind != Granted {
                            if let Some(hint) = &s.correlation {
                                let mut matches =
                                    outstanding.iter().filter(|(_, h)| h.as_ref() == Some(hint));
                                if let (Some((id, _)), None) = (matches.next(), matches.next()) {
                                    let id = id.clone();
                                    outstanding.remove(&id);
                                }
                            }
                        }
                        phase = if !outstanding.is_empty() {
                            Phase::Review
                        } else if matches!(s.kind, Denied | ToolFailed) {
                            Phase::Failed
                        } else {
                            Phase::Working
                        };
                    }
                    Stop | Failed | Interrupted | End => {
                        outstanding.clear();
                        phase = match s.kind {
                            Stop => Phase::Idle,
                            Failed => Phase::Failed,
                            End => Phase::Ended,
                            _ => Phase::Stopped,
                        };
                    }
                }
                last = s;
            }
            if let Some(top) = highest {
                let (i, o, c) = (top.input, top.output, top.cache);
                if meter.basis.is_some() && (meter.input != i || meter.output != o) {
                    meter.gaps = true
                }
                // Never add a thread total to individual request measurements.
                if i + o >= meter.input + meter.output {
                    meter.input = i;
                    meter.output = o;
                    meter.cached = c;
                    meter.basis = Some(Basis::Cumulative);
                    meter.measurements = 1;
                }
            }
            if meter.basis.is_none() {
                meter.gaps = true
            }
            if matches!(phase, Phase::Review | Phase::Working)
                && now.saturating_sub(last.at) > 900_000
            {
                phase = Phase::Unknown;
                outstanding.clear();
            }
            list.push(Session {
                id,
                project: first.project.clone(),
                source: first.source,
                at: rows.last().unwrap().at,
                phase,
                meter,
                requests: outstanding.len(),
                last_kind: last.kind,
                events: rows.len(),
                turn,
                last_activity: last.at,
            });
        }
        list.sort_by_key(|s| {
            (
                s.phase != Phase::Review,
                s.phase != Phase::Failed,
                std::cmp::Reverse(s.last_activity),
                s.id.clone(),
            )
        });
        list
    }
}
