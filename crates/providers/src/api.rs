//! The sole network destination for social operations is the VibeMon API.
//! Social consent is delegated to the operating system's web browser.
use crate::account::{client, json, Config, Login, AUTH, OFF};
use crew_core::*;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::collections::BTreeMap;
use url::Url;

#[derive(Serialize)]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Call<'a> {
    Register,
    Logout,
    Link,
    LinkStatus {
        attempt_id: &'a str,
    },
    Confirm {
        attempt_id: &'a str,
        binding: &'a str,
    },
    Cancel {
        attempt_id: &'a str,
    },
    Accounts,
    Unlink {
        id: &'a str,
    },
    Publish {
        approval: &'a Approval,
        image: Option<&'a str>,
    },
    Receipt {
        id: &'a str,
        metrics: bool,
    },
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Registered {
    pub registered: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Detached {
    pub detached: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cancelled {
    pub cancelled: bool,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Link {
    pub attempt_id: String,
    pub consent_url: String,
    pub expires_at: i64,
}
#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Pending {
    pub attempt_id: String,
    pub expires_at: i64,
    pub binding: Option<String>,
    pub display: Option<String>,
    pub channel: Option<Channel>,
    pub media: bool,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Review {
    pub state: String,
    pub expires_at: i64,
    pub binding: Option<String>,
    pub display: Option<String>,
    pub channel: Option<Channel>,
    pub media: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Linked {
    pub connection: Connection,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Accounts {
    pub connections: Vec<Connection>,
}
#[derive(Deserialize, Serialize, Clone)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Acknowledged {
    pub request_id: String,
    pub job_id: String,
    pub status: Delivery,
    pub remote_id: Option<String>,
    pub url: Option<String>,
    pub published_at: Option<i64>,
    pub metrics: BTreeMap<String, u64>,
    pub snapshots: Vec<MetricsAt>,
}
pub async fn request<T: DeserializeOwned>(cfg: &Config, user: &Login, op: Call<'_>) -> Result<T> {
    let response = client()?
        .post(
            cfg.supabase
                .join("/functions/v1/api/desktop/v1")
                .map_err(|_| OFF)?,
        )
        .header("apikey", &cfg.publishable)
        .header("x-crew-device", &user.device)
        .bearer_auth(&user.access)
        .json(&op)
        .send()
        .await
        .map_err(|_| "The service did not respond. Check status before retrying.")?;
    if !response.status().is_success() {
        return Err(match response.status().as_u16() {
            401 => AUTH,
            403 => "Confirm your account and desktop access.",
            404 => "No matching receipt yet. Nothing was resent.",
            409 => "The account or request changed. Reconnect through Tellscene.",
            410 => "The connection request expired.",
            429 => "Publishing limit reached. Copy your draft to keep it.",
            _ => "Tellscene is unavailable. Your local draft is safe.",
        }
        .into());
    }
    json(response, 32768).await
}
fn label_ok(s: &str) -> bool {
    let handle = s.trim_start_matches('@');
    (1..=64).contains(&handle.len())
        && s.len() <= handle.len() + 1
        && handle
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}
pub fn valid_account(c: &Connection) -> bool {
    opaque(&c.id) && c.version > 0 && label_ok(&c.display)
}
impl Pending {
    pub fn apply(&mut self, r: Review, now: i64) -> Result<()> {
        require(
            r.expires_at == self.expires_at && now < self.expires_at,
            "Connection request expired",
        )?;
        if r.state == "waiting" {
            require(
                self.binding.is_none() && r.binding.is_none(),
                "Start a new connection",
            )?;
            return Ok(());
        }
        require(
            r.state == "review"
                && r.display.as_deref().is_some_and(label_ok)
                && r.channel.is_some()
                && r.binding.as_deref().is_some_and(opaque),
            "Confirm the account in Tellscene",
        )?;
        require(
            self.binding.is_none() || self.binding == r.binding,
            "The selected account changed",
        )?;
        self.display = r.display;
        self.binding = r.binding;
        self.channel = r.channel;
        self.media = r.media;
        Ok(())
    }
    pub fn matches(&self, c: &Connection) -> bool {
        valid_account(c)
            && self.channel == Some(c.channel)
            && self.display.as_deref() == Some(c.display.as_str())
            && self.media == c.media
    }
}
pub fn link_target(channel: Channel, raw: &str, id: &str) -> Result<Url> {
    let u = Url::parse(raw).map_err(|_| "Invalid post link")?;
    let pieces = u
        .path_segments()
        .map(|p| p.collect::<Vec<_>>())
        .unwrap_or_default();
    require(
        u.scheme() == "https"
            && u.username().is_empty()
            && u.password().is_none()
            && u.port().is_none()
            && u.query().is_none()
            && u.fragment().is_none()
            && pieces.len() == 3
            && label_ok(pieces[0])
            && match channel {
                Channel::X => {
                    u.host_str() == Some("x.com") && pieces[1] == "status" && pieces[2] == id
                }
                Channel::Threads => {
                    matches!(
                        u.host_str(),
                        Some("threads.net" | "threads.com" | "www.threads.net" | "www.threads.com")
                    ) && pieces[0].starts_with('@')
                        && pieces[1] == "post"
                        && label_ok(pieces[2])
                }
            },
        "This post link cannot be verified",
    )?;
    Ok(u)
}
pub fn apply_receipt(
    desk: &mut Desk,
    request_id: &str,
    report: Acknowledged,
    metrics: bool,
    now: i64,
) -> Result<()> {
    let o = desk
        .posts
        .get_mut(request_id)
        .ok_or("Review the original post")?;
    let invalid = "Unexpected job response";
    require(
        report.request_id == request_id
            && opaque(&report.job_id)
            && o.job.as_ref().is_none_or(|s| s == &report.job_id),
        invalid,
    )?;
    require(
        matches!(
            o.status,
            Delivery::Unknown | Delivery::LinkPending | Delivery::Confirmed
        ),
        invalid,
    )?;
    let confirmed = matches!(report.status, Delivery::LinkPending | Delivery::Confirmed);
    require(
        !matches!(o.status, Delivery::LinkPending | Delivery::Confirmed) || confirmed,
        invalid,
    )?;
    if o.status == Delivery::Confirmed {
        require(report.status == Delivery::Confirmed, invalid)?;
    }
    require(
        report.remote_id.as_ref().is_none_or(|s| {
            !s.is_empty() && s.len() <= 32 && s.bytes().all(|b| b.is_ascii_digit())
        }) && o
            .remote_id
            .as_ref()
            .is_none_or(|old| Some(old) == report.remote_id.as_ref()),
        invalid,
    )?;
    if confirmed {
        require(
            report
                .published_at
                .is_none_or(|v| v > 0 && v < now + 300000),
            invalid,
        )?;
        if report.status == Delivery::Confirmed {
            require(report.url.is_some() && report.remote_id.is_some(), invalid)?
        }
        if let Some(ref raw) = report.url {
            let _ = link_target(
                o.approval.channel,
                raw,
                report.remote_id.as_deref().ok_or(invalid)?,
            )?;
        }
    } else {
        require(
            report.published_at.is_none() && report.remote_id.is_none() && report.url.is_none(),
            invalid,
        )?;
    }
    if metrics && confirmed {
        let allowed = |m: &BTreeMap<String, u64>| {
            m.iter().all(|(s, v)| {
                matches!(
                    s.as_str(),
                    "views" | "shares" | "reposts" | "likes" | "quotes" | "replies"
                ) && *v <= 9_007_199_254_740_991
            })
        };
        require(
            allowed(&report.metrics) && report.snapshots.len() <= 2,
            invalid,
        )?;
        let mut days = std::collections::BTreeSet::new();
        for snapshot in &report.snapshots {
            require(
                matches!(snapshot.day, 1 | 7)
                    && days.insert(snapshot.day)
                    && !snapshot.values.is_empty()
                    && allowed(&snapshot.values)
                    && report.published_at.is_some_and(|at| {
                        snapshot.checked_at
                            >= at.saturating_add(i64::from(snapshot.day) * 86_400_000)
                    })
                    && snapshot.checked_at <= now + 300_000
                    && o.snapshots
                        .iter()
                        .all(|old| old.day != snapshot.day || old == snapshot),
                invalid,
            )?;
        }
        for snapshot in report.snapshots {
            if !o.snapshots.contains(&snapshot) {
                o.snapshots.push(snapshot)
            }
        }
        o.snapshots.sort_by_key(|s| s.day);
        o.metrics = o
            .snapshots
            .last()
            .map(|capture| capture.values.clone())
            .unwrap_or(report.metrics);
    }
    o.job = Some(report.job_id);
    o.url = report.url;
    o.remote_id = report.remote_id;
    o.published_at = report.published_at;
    o.status = if report.status == Delivery::Pending {
        Delivery::Unknown
    } else {
        report.status
    };
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn status_only_after_lost_or_partial_ack() {
        let now = 1_800_000_000_000;
        let mut desk = demo::sample(now, 0);
        let draft = desk.drafts.values().next().unwrap().clone();
        let conn = Connection {
            id: digest("link"),
            channel: Channel::X,
            version: 1,
            writable: true,
            media: false,
            display: "@tester".into(),
        };
        desk.set_connection(conn.clone());
        let post = desk
            .approve(
                crew_core::PostReview {
                    id: &draft.id,
                    revision: 1,
                    account: &conn.id,
                    version: 1,
                    channel: Channel::X,
                    visible: &draft.copy.x,
                    asset: None,
                },
                now,
            )
            .unwrap();
        let id = &post.request_id;
        desk.take_for_send(id).unwrap();
        let pending = Acknowledged {
            request_id: id.clone(),
            job_id: digest("job"),
            remote_id: None,
            status: Delivery::Pending,
            published_at: None,
            url: None,
            metrics: BTreeMap::new(),
            snapshots: vec![],
        };
        apply_receipt(&mut desk, id, pending.clone(), false, now).unwrap();
        assert_eq!(desk.posts[id].status, Delivery::Unknown);
        assert!(desk.take_for_send(id).is_err());
        let published = Acknowledged {
            status: Delivery::LinkPending,
            published_at: Some(now),
            ..pending.clone()
        };
        apply_receipt(&mut desk, id, published.clone(), false, now).unwrap();
        assert!(apply_receipt(&mut desk, id, pending, false, now).is_err());
        let done = Acknowledged {
            status: Delivery::Confirmed,
            remote_id: Some("123".into()),
            url: Some("https://x.com/tester/status/123".into()),
            metrics: BTreeMap::from([("likes".into(), 2)]),
            ..published
        };
        for url in [
            "https://x.com@evil.invalid/tester/status/123",
            "https://x.com/tester/status/456",
            "https://x.com/tester/status/123?next=123",
        ] {
            let bad = Acknowledged {
                url: Some(url.into()),
                ..done.clone()
            };
            assert!(apply_receipt(&mut desk, id, bad, false, now).is_err());
        }
        apply_receipt(&mut desk, id, done.clone(), false, now).unwrap();
        assert!(desk.posts[id].metrics.is_empty());
        apply_receipt(&mut desk, id, done, true, now).unwrap();
        assert_eq!(desk.posts[id].metrics["likes"], 2);
    }
}
