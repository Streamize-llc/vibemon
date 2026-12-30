//! Optional, single-use, separately billed style classification. Never read a
//! CLI token, environment key, command line secret or model-generated prose.
use crew_core::{opaque, require, Brand, Evidence, Proof, Result, ToneDecision, Topic, Voice};
use reqwest::{header::HeaderValue, Client, Request};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::time::Duration;
use zeroize::Zeroizing;
pub const DAY: i64 = 86_400_000;
pub const MAX_ATTEMPTS: usize = 3;
const INSTRUCTION:&str="Pick the clearest style for this developer update. Plain leads with the result. Curious starts with a question. Compact is shortest. Prefer a style different from current. Echo evidenceId verbatim. Return the two JSON fields only.";
const FAILED: &str = "No style applied. Review the local draft.";
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Vendor {
    OpenAI,
    Anthropic,
}
impl Vendor {
    pub fn version(self) -> &'static str {
        match self {
            Self::OpenAI => "gpt-5.4-mini-2026-03-17",
            Self::Anthropic => "claude-haiku-5-5",
        }
    }
    fn endpoint(self) -> &'static str {
        match self {
            Self::OpenAI => "https://api.openai.com/v1/responses",
            Self::Anthropic => "https://api.anthropic.com/v1/messages",
        }
    }
    pub fn check(self, key: &str) -> Result<()> {
        let prefix = match self {
            Self::OpenAI => "sk-proj-",
            Self::Anthropic => "sk-ant-api",
        };
        require((32..=512).contains(&key.len())&&key.starts_with(prefix)&&key.bytes().all(|b|b.is_ascii_alphanumeric()||b"-_".contains(&b)),"Use a separate API key for the selected provider. Subscription credentials are unsupported.")
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Attempt {
    pub id: String,
    pub at: i64,
    pub provider: Vendor,
    pub model: String,
    pub input: Option<u32>,
    pub output: Option<u32>,
    pub retries: u8,
    pub state: String,
    pub schema: u8,
    pub cap: usize,
}
#[derive(Default, Clone, Serialize, Deserialize)]
pub struct Book(pub Vec<Attempt>);
impl Book {
    pub fn recent(&self, now: i64) -> Vec<Attempt> {
        self.0
            .iter()
            .filter(|r| r.at > now - DAY)
            .cloned()
            .collect()
    }
    pub fn reserve(&mut self, now: i64, v: Vendor, cap: usize) -> Result<String> {
        require(
            (1..=MAX_ATTEMPTS).contains(&cap),
            "Choose one to three calls per day",
        )?;
        self.0.retain(|r| r.at > now - 30 * DAY);
        let recent = self.recent(now);
        require(
            recent.len() < cap,
            "Daily cap reached. The local draft is still available.",
        )?;
        require(
            !recent
                .iter()
                .any(|r| r.state == "reserved" && r.at > now - 90_000),
            "A style pass is already in progress",
        )?;
        let id = uuid::Uuid::new_v4().simple().to_string();
        self.0.push(Attempt {
            id: id.clone(),
            at: now,
            provider: v,
            model: v.version().to_owned(),
            input: None,
            output: None,
            retries: 0,
            state: "reserved".into(),
            schema: 1,
            cap,
        });
        Ok(id)
    }
    pub fn finish(&mut self, id: &str, usage: Option<[u32; 2]>, accepted: bool) -> Result<()> {
        let a = self
            .0
            .iter_mut()
            .find(|item| item.id == id && item.state == "reserved")
            .ok_or("Stale style request")?;
        if let Some([i, o]) = usage {
            a.input = Some(i);
            a.output = Some(o)
        }
        a.state = if accepted { "applied" } else { "discarded" }.into();
        Ok(())
    }
}
#[derive(Serialize, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Input {
    evidence_id: String,
    topic: Topic,
    proof: Proof,
    language: String,
    current: Voice,
    preferred: Voice,
}
impl Input {
    pub fn new(e: &Evidence, b: &Brand, current: Voice) -> Result<Self> {
        require(
            e.valid && e.proof.score() > 0 && e.proof.valid() && opaque(&e.id) && b.public,
            "Verify this source first",
        )?;
        b.validate()?;
        Ok(Self {
            evidence_id: e.id.clone(),
            topic: e.topic,
            proof: e.proof.clone(),
            language: b.language.clone(),
            preferred: b.voice(),
            current,
        })
    }
    fn body(&self, v: Vendor) -> Value {
        let schema = json!({"type":"object","properties":{"evidenceId":{"type":"string"},"voice":{"type":"string","enum":["plain","curious","compact"]}},"required":["evidenceId","voice"],"additionalProperties":false});
        let input = serde_json::to_string(self).expect("closed vocabulary");
        match v {
            Vendor::OpenAI => {
                json!({"model":v.version(),"store":false,"instructions":INSTRUCTION,"input":input,
       "reasoning":{"effort":"none"},"max_output_tokens":256,
       "text":{"format":{"type":"json_schema","name":"style_v1","strict":true,"schema":schema}}})
            }
            Vendor::Anthropic => json!({"model":v.version(),"max_tokens":256,"system":INSTRUCTION,
       "messages":[{"role":"user","content":input}],"output_config":{"format":{"type":"json_schema","schema":schema}}}),
        }
    }
    fn prepare(&self, v: Vendor, secret: Zeroizing<String>) -> Result<(Client, Request)> {
        v.check(&secret)?;
        let client = Client::builder()
            .https_only(true)
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .timeout(Duration::from_secs(20))
            .connect_timeout(Duration::from_secs(6))
            .build()
            .map_err(|_| FAILED)?;
        let req = client.post(v.endpoint()).json(&self.body(v));
        let (name, raw) = match v {
            Vendor::OpenAI => (
                "authorization",
                Zeroizing::new(format!("Bearer {}", secret.as_str())),
            ),
            Vendor::Anthropic => ("x-api-key", secret),
        };
        let mut header = HeaderValue::from_str(&raw).map_err(|_| FAILED)?;
        header.set_sensitive(true);
        let mut req = req.header(name, header);
        if v == Vendor::Anthropic {
            req = req.header("anthropic-version", "2026-10-21")
        }
        Ok((client, req.build().map_err(|_| FAILED)?))
    }
    pub async fn send(&self, v: Vendor, secret: Zeroizing<String>) -> Result<Decision> {
        let (client, req) = self.prepare(v, secret)?;
        let mut reply = client.execute(req).await.map_err(|_| FAILED)?;
        require(
            reply.status().is_success() && reply.content_length().is_none_or(|n| n <= 65536),
            FAILED,
        )?;
        let mut bytes = Vec::new();
        while let Some(chunk) = reply.chunk().await.map_err(|_| FAILED)? {
            require(bytes.len() + chunk.len() <= 65536, FAILED)?;
            bytes.extend_from_slice(&chunk);
        }
        let value: Value = serde_json::from_slice(&bytes).map_err(|_| FAILED)?;
        Ok(self.decode(v, &value))
    }
    fn decode(&self, v: Vendor, reply: &Value) -> Decision {
        let usage = (|| {
            let units = |k: &str| {
                reply["usage"][k]
                    .as_u64()
                    .and_then(|n| u32::try_from(n).ok())
                    .filter(|n| *n <= 1_000_000)
            };
            Some([units("input_tokens")?, units("output_tokens")?])
        })();
        let voice = (|| {
            if reply["model"] != v.version() || usage.is_none() || !reply["error"].is_null() {
                return None;
            }
            let text = match v {
                Vendor::OpenAI => {
                    if reply["status"] != "completed" || !reply["incomplete_details"].is_null() {
                        return None;
                    }
                    let mut messages = reply["output"]
                        .as_array()?
                        .iter()
                        .filter(|m| m["type"] != "reasoning");
                    let msg = messages.next()?;
                    if messages.next().is_some()
                        || msg["type"] != "message"
                        || msg["role"] != "assistant"
                        || msg["content"].as_array()?.len() != 1
                        || msg["content"][0]["type"] != "output_text"
                    {
                        return None;
                    }
                    msg["content"][0]["text"].as_str()?
                }
                Vendor::Anthropic => {
                    if reply["role"] != "assistant"
                        || reply["stop_reason"] != "end_turn"
                        || reply["content"].as_array()?.len() != 1
                        || reply["content"][0]["type"] != "text"
                    {
                        return None;
                    }
                    reply["content"][0]["text"].as_str()?
                }
            };
            let value: ToneDecision = serde_json::from_str(text).ok()?;
            (value.evidence_id == self.evidence_id).then_some(value.voice)
        })();
        Decision { usage, voice }
    }
}
pub struct Decision {
    pub usage: Option<[u32; 2]>,
    pub voice: Option<Voice>,
}
#[cfg(test)]
mod tests {
    use super::*;
    fn input() -> Input {
        let evidence = Evidence::new(
            &"a".repeat(64),
            &"b".repeat(64),
            Some("d".repeat(40)),
            Topic::Search,
            47,
            Proof::Checks {
                passed: 12,
                failed: 2,
            },
            &"c".repeat(64),
        )
        .unwrap();
        let b = Brand {
            public: true,
            name: "Canary".into(),
            sample: Some("Canary question?".into()),
            ..Default::default()
        };
        Input::new(&evidence, &b, Voice::Compact).unwrap()
    }
    #[test]
    fn request_has_no_brand_or_raw_session_and_cannot_follow_cli_auth() {
        for v in [Vendor::OpenAI, Vendor::Anthropic] {
            for invalid in ["token", "sk-ant-oat01-", "eyJ", "sk-svcacct-"] {
                assert!(v.check(&format!("{}{}", invalid, "a".repeat(60))).is_err())
            }
            let secret = format!(
                "{}{}",
                if v == Vendor::OpenAI {
                    "sk-proj-"
                } else {
                    "sk-ant-api03-"
                },
                "t".repeat(40)
            );
            let (_, req) = input().prepare(v, Zeroizing::new(secret.clone())).unwrap();
            let body = std::str::from_utf8(req.body().unwrap().as_bytes().unwrap()).unwrap();
            assert!(
                !body.contains(&secret)
                    && !body.contains("Canary")
                    && !body.contains("tools")
                    && !body.contains(&"c".repeat(64))
            );
            assert!(
                body.contains("curious") && body.contains("failed") && body.contains(v.version())
            );
            assert_eq!(req.url().as_str(), v.endpoint());
            assert!(req
                .headers()
                .get(if v == Vendor::OpenAI {
                    "authorization"
                } else {
                    "x-api-key"
                })
                .unwrap()
                .is_sensitive());
            assert!(!format!("{req:?}").contains(&secret));
        }
    }
    #[test]
    fn only_exact_output_is_actionable() {
        let input = input();
        let approved = json!({"evidenceId":input.evidence_id,"voice":"plain"});
        for v in [Vendor::OpenAI, Vendor::Anthropic] {
            let answer = |s: &str| match v {
                Vendor::OpenAI => {
                    json!({"model":v.version(),"status":"completed","output":[{"type":"message","role":"assistant","content":[{"type":"output_text","text":s}]}],"usage":{"input_tokens":122,"output_tokens":48}})
                }
                Vendor::Anthropic => {
                    json!({"model":v.version(),"stop_reason":"end_turn","role":"assistant","content":[{"type":"text","text":s}],"usage":{"input_tokens":122,"output_tokens":48}})
                }
            };
            let mut valid = answer(&approved.to_string());
            assert_eq!(input.decode(v, &valid).voice, Some(Voice::Plain));
            valid["model"] = json!("substituted");
            assert!(input.decode(v, &valid).voice.is_none());
            for bad in [
                json!({"evidenceId":input.evidence_id,"voice":"curious","result":19}),
                json!({"evidenceId":"unknown","voice":"compact"}),
                json!({"evidenceId":input.evidence_id,"voice":"https://example.org"}),
            ] {
                let d = input.decode(v, &answer(&bad.to_string()));
                assert_eq!(d.usage, Some([122, 48]));
                assert!(d.voice.is_none());
            }
        }
    }
    #[test]
    fn failed_attempts_consume_quota_across_vendor_restart_and_clock_changes() {
        let mut b = Book::default();
        let id = b.reserve(DAY, Vendor::OpenAI, 1).unwrap();
        assert!(b.reserve(DAY, Vendor::Anthropic, 2).is_err());
        b.finish(&id, None, false).unwrap();
        let mut b: Book = serde_json::from_str(&serde_json::to_string(&b).unwrap()).unwrap();
        assert!(b.reserve(DAY - 600, Vendor::Anthropic, 1).is_err());
        assert!(b.reserve(2 * DAY - 1, Vendor::OpenAI, 1).is_err());
        assert!(b.reserve(2 * DAY, Vendor::Anthropic, 1).is_ok());
        assert!(b
            .reserve(3 * DAY, Vendor::OpenAI, MAX_ATTEMPTS + 1)
            .is_err())
    }
}
