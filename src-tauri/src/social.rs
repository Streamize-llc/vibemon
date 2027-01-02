//! Posting to Threads, X and Instagram through the Vibemon server.
//!
//! This computer never holds a token of theirs. The Vibemon server asks
//! the partner service (Tellscene) to keep them; this module only calls the
//! Vibemon server with the person's own session, and opens two kinds of page
//! in the system browser: the partner's consent page the server hands back,
//! and the networks' public "write a post" pages. Every address is checked
//! here before it is opened.
use crate::account::{http, Config, Failure};
use buddy::{board::Stroke, i18n::tr};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

pub const BASE: &str = "/functions/v1/api/buddy/v1";
/// How often a pending link is asked about, and for how long.
pub const POLL: Duration = Duration::from_secs(2);
pub const LINK_WAIT: Duration = Duration::from_secs(600);
/// A post with a picture is uploaded and checked before the answer comes.
const PICTURE_WAIT: Duration = Duration::from_secs(60);
/// A finished video on a slow line.
const FILE_WAIT: Duration = Duration::from_secs(600);
/// Hosts that may serve the partner consent page.
const CONSENT_HOSTS: [&str; 2] = ["tellscene.com", "www.tellscene.com"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Channel {
    X,
    Threads,
    /// Takes finished pieces only, never words alone.
    Instagram,
}

impl Channel {
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "x" => Some(Self::X),
            "threads" => Some(Self::Threads),
            "instagram" => Some(Self::Instagram),
            _ => None,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::X => "x",
            Self::Threads => "threads",
            Self::Instagram => "instagram",
        }
    }
    /// The draft slot this network uses on the screens: 0 is X, 1 Threads.
    /// Instagram has no drafts, and its words follow the rules of Threads.
    pub fn slot(self) -> usize {
        match self {
            Self::X => 0,
            Self::Threads | Self::Instagram => 1,
        }
    }
}

/// The networks' public "write a post" page, with the draft filled in. No
/// account or server is involved; the person posts it themselves.
pub fn intent(channel: Channel, text: &str) -> String {
    let base = match channel {
        Channel::X => "https://x.com/intent/post",
        Channel::Threads => "https://www.threads.net/intent/post",
        // It has no page like that, and `intent_ok` refuses this one.
        Channel::Instagram => "https://www.instagram.com/",
    };
    let mut url = url::Url::parse(base).expect("fixed address");
    url.query_pairs_mut().append_pair("text", text);
    url.into()
}

/// Pages a week's work leads to: where people ask about something, where a
/// post for a place with its own form is written, and where replies show up.
/// The addresses are fixed here; a screen only names the place, and what it
/// looks for goes into the query and nowhere else.
pub fn page(place: &str, to: &str, words: &str) -> Option<String> {
    let words = words.trim();
    let (base, query): (&str, Vec<(&str, &str)>) = match (to, place) {
        ("search", _) if words.is_empty() || words.chars().count() > 60 => return None,
        ("search", "threads") => (
            "https://www.threads.net/search",
            vec![("q", words), ("filter", "recent")],
        ),
        ("search", "x") => ("https://x.com/search", vec![("q", words), ("f", "live")]),
        ("search", "naver") => (
            "https://search.naver.com/search.naver",
            vec![("ssc", "tab.cafe.all"), ("query", words)],
        ),
        ("search", "reddit") => (
            "https://www.reddit.com/search/",
            vec![("q", words), ("sort", "new")],
        ),
        ("replies", "threads") => ("https://www.threads.net/activity", vec![]),
        ("replies", "x") => ("https://x.com/notifications", vec![]),
        ("write", "instagram") => ("https://www.instagram.com/", vec![]),
        ("write", "youtube") => ("https://www.youtube.com/upload", vec![]),
        ("write", "tiktok") => ("https://www.tiktok.com/tiktokstudio/upload", vec![]),
        ("write", "naver") => ("https://blog.naver.com/GoBlogWrite.naver", vec![]),
        ("write", "disquiet") => ("https://disquiet.io/", vec![]),
        ("write", "geeknews") => ("https://news.hada.io/submit", vec![]),
        ("write", "showhn") => ("https://news.ycombinator.com/submit", vec![]),
        ("write", "producthunt") => ("https://www.producthunt.com/posts/new", vec![]),
        ("write", "indiehackers") => ("https://www.indiehackers.com/new-post", vec![]),
        _ => return None,
    };
    let mut url = url::Url::parse(base).ok()?;
    if !query.is_empty() {
        url.query_pairs_mut().extend_pairs(query);
    }
    Some(url.into())
}

/// Where a post of the person's own is: the address they gave, if it is one of
/// that place, or the page with what people wrote to them.
pub fn own_post(place: &str, address: &str) -> Option<String> {
    let hosts: &[&str] = match place {
        "threads" => &["threads.net", "threads.com"],
        "x" => &["x.com", "twitter.com"],
        "instagram" => &["instagram.com"],
        "youtube" => &["youtube.com", "youtu.be"],
        "tiktok" => &["tiktok.com"],
        "naver" => &["blog.naver.com"],
        _ => &[],
    };
    let good = url::Url::parse(address).is_ok_and(|u| {
        let host = u.host_str().unwrap_or_default();
        u.scheme() == "https"
            && u.username().is_empty()
            && u.password().is_none()
            && u.port().is_none()
            && hosts.iter().any(|h| {
                host == *h
                    || host
                        .strip_suffix(h)
                        .is_some_and(|sub| matches!(sub, "www." | "m." | "vm." | "vt."))
            })
    });
    if good {
        return Some(address.into());
    }
    page(place, "replies", "").or_else(|| page(place, "write", ""))
}

/// True only for the two intent pages, with nothing but text in the query.
pub fn intent_ok(address: &str) -> bool {
    let Ok(url) = url::Url::parse(address) else {
        return false;
    };
    let host = match url.host_str() {
        Some("x.com") => Channel::X,
        Some("www.threads.net") => Channel::Threads,
        _ => return false,
    };
    url.scheme() == "https"
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url.fragment().is_none()
        && url.path() == "/intent/post"
        && url.query_pairs().all(|(k, _)| k == "text")
        && url.query_pairs().count() == 1
        && intent(
            host,
            &url.query_pairs().next().map(|p| p.1).unwrap_or_default(),
        ) == address
}

/// True only for an https page on the partner's own host.
pub fn consent_ok(address: &str) -> bool {
    let Ok(url) = url::Url::parse(address) else {
        return false;
    };
    url.scheme() == "https"
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url.host_str().is_some_and(|h| CONSENT_HOSTS.contains(&h))
        && address.len() <= 2048
}

const ACCOUNT_STATES: [&str; 5] = [
    "none",
    "linked",
    "needs_reconnect",
    "testers_only",
    "unavailable",
];
const POST_STATES: [&str; 6] = [
    "queued",
    "scheduled",
    "publishing",
    "published",
    "failed",
    "cancelled",
];
const LINK_STATES: [&str; 5] = ["pending", "awaiting_confirm", "linked", "failed", "expired"];

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SnsAccount {
    #[serde(default)]
    pub binding: String,
    #[serde(default)]
    pub linked_at: i64,
    pub channel: Channel,
    pub state: String,
    #[serde(default)]
    pub handle: String,
    #[serde(default)]
    pub used_today: u32,
    #[serde(default)]
    pub daily_limit: u32,
    /// The account takes a picture with a post.
    #[serde(default)]
    pub media: bool,
}

#[derive(Deserialize)]
struct WireAccount {
    #[serde(default)]
    binding: Option<String>,
    #[serde(default)]
    linked_at: Option<i64>,
    channel: Channel,
    state: String,
    #[serde(default)]
    handle: Option<String>,
    #[serde(default)]
    used_today: u32,
    #[serde(default)]
    daily_limit: u32,
    #[serde(default)]
    media: bool,
}

fn handle(raw: Option<String>) -> String {
    raw.map(|h| h.trim().trim_start_matches('@').to_owned())
        .filter(|h| {
            (1..=40).contains(&h.len())
                && h.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._".contains(&b))
        })
        .unwrap_or_default()
}

impl WireAccount {
    fn check(self) -> Result<SnsAccount, Failure> {
        if !ACCOUNT_STATES.contains(&self.state.as_str()) {
            return Err(Failure::Offline);
        }
        Ok(SnsAccount {
            binding: self
                .binding
                .filter(|b| b.len() == 32 && b.bytes().all(|c| c.is_ascii_hexdigit()))
                .unwrap_or_default(),
            linked_at: self.linked_at.unwrap_or_default(),
            channel: self.channel,
            state: self.state,
            handle: handle(self.handle),
            used_today: self.used_today.min(10_000),
            daily_limit: self.daily_limit.min(10_000),
            media: self.media,
        })
    }
}

/// What the network said about a post one day or seven days after it went up.
/// A number it did not give is absent, never zero.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Reading {
    pub day: u8,
    pub checked_at: i64,
    pub values: std::collections::BTreeMap<String, u64>,
}
const METRICS: [&str; 8] = [
    "views", "reach", "likes", "replies", "reposts", "quotes", "shares", "saves",
];

/// Only the readings this app understands; anything else is left out, so a
/// newer server never hides the list of posts.
fn readings(value: &Value) -> Vec<Reading> {
    let mut all: Vec<Reading> = value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| {
            let day = r["day"].as_u64().filter(|d| matches!(d, 1 | 7))? as u8;
            let values: std::collections::BTreeMap<String, u64> = METRICS
                .iter()
                .filter_map(|m| Some((m.to_string(), r["values"][*m].as_u64()?)))
                .collect();
            (!values.is_empty()).then(|| Reading {
                day,
                checked_at: r["checked_at"].as_i64().unwrap_or_default().max(0),
                values,
            })
        })
        .collect();
    all.sort_by_key(|r| r.day);
    all.dedup_by_key(|r| r.day);
    all
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Post {
    #[serde(default)]
    pub draft_ref: String,
    pub id: String,
    pub request_id: String,
    pub channel: Channel,
    pub state: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub error: String,
    #[serde(default)]
    pub scheduled_at: i64,
    #[serde(default)]
    pub published_at: i64,
    /// The title picture went up with the words.
    #[serde(default)]
    pub picture: bool,
    #[serde(default)]
    pub results: Vec<Reading>,
}

impl Post {
    /// Out, or on its way out. One that was refused or called off is neither.
    pub fn counts(&self) -> bool {
        !matches!(self.state.as_str(), "failed" | "cancelled")
    }
}

#[derive(Deserialize)]
struct WirePost {
    #[serde(default)]
    draft_ref: Option<String>,
    id: String,
    request_id: String,
    channel: Channel,
    state: String,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    scheduled_at: Option<i64>,
    #[serde(default)]
    published_at: Option<i64>,
    #[serde(default)]
    picture: bool,
    #[serde(default)]
    results: Value,
}

fn post_link(channel: Channel, url: Option<String>) -> String {
    let hosts: &[&str] = match channel {
        Channel::X => &["x.com", "twitter.com"],
        Channel::Threads => &[
            "www.threads.net",
            "threads.net",
            "www.threads.com",
            "threads.com",
        ],
        Channel::Instagram => &["www.instagram.com", "instagram.com"],
    };
    url.filter(|u| {
        url::Url::parse(u).is_ok_and(|p| {
            p.scheme() == "https"
                && p.username().is_empty()
                && p.password().is_none()
                && p.host_str().is_some_and(|h| hosts.contains(&h))
        }) && u.len() <= 512
    })
    .unwrap_or_default()
}

impl WirePost {
    fn check(self) -> Result<Post, Failure> {
        let id_ok = |s: &str| {
            (1..=64).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        };
        if !POST_STATES.contains(&self.state.as_str())
            || !id_ok(&self.id)
            || !id_ok(&self.request_id)
        {
            return Err(Failure::Offline);
        }
        Ok(Post {
            draft_ref: self.draft_ref.unwrap_or_default(),
            url: post_link(self.channel, self.url),
            error: self
                .error
                .map(|e| e.chars().take(160).collect())
                .unwrap_or_default(),
            scheduled_at: self.scheduled_at.unwrap_or_default().max(0),
            published_at: self.published_at.unwrap_or_default().max(0),
            picture: self.picture,
            results: readings(&self.results),
            id: self.id,
            request_id: self.request_id,
            channel: self.channel,
            state: self.state,
        })
    }
}

/// A link the person started. The confirm token stays in memory only.
#[derive(Clone)]
pub struct Link {
    pub id: String,
    pub url: String,
    pub channel: Channel,
    confirm: zeroize::Zeroizing<String>,
}

impl std::fmt::Debug for Link {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Link({}, {})", self.id, self.channel.name())
    }
}

/// The title picture of a post, drawn on this computer: a PNG in base64 and
/// what it says, for people who cannot see it.
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Picture {
    pub png: String,
    pub alt: String,
}

impl std::fmt::Debug for Picture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Picture({} characters)", self.png.len())
    }
}

impl Picture {
    /// The largest picture the server takes, in base64.
    pub const MOST: usize = 1_700_000 / 3 * 4 + 4;

    /// Refuses what the server would refuse, before anything is sent.
    pub fn new(png: &str, alt: &str) -> Result<Self, String> {
        use base64::{engine::general_purpose::STANDARD, Engine};
        let bad = || {
            String::from(tr(
                "The picture didn't come out right, so nothing was posted. Try again.",
            ))
        };
        let alt: String = alt.split_whitespace().collect::<Vec<_>>().join(" ");
        let alt: String = alt.chars().take(120).collect();
        if png.len() > Self::MOST || alt.is_empty() {
            return Err(bad());
        }
        let bytes = STANDARD.decode(png).map_err(|_| bad())?;
        if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            return Err(bad());
        }
        Ok(Self {
            png: png.into(),
            alt,
        })
    }
}

/// A finished file by what is in it, as the service keeps it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct File {
    pub sha256: String,
    pub size: u64,
    #[serde(rename = "type")]
    pub kind: &'static str,
}
impl File {
    /// The largest video, and the largest picture, the service takes.
    pub const MOST: [u64; 2] = [50_000_000, 8_000_000];
    /// Nothing when it is not a file the service would take.
    pub fn of(name: &std::path::Path, data: &[u8]) -> Option<Self> {
        use sha2::{Digest, Sha256};
        let (kind, most) = match name.extension()?.to_str()? {
            "mp4" => ("video/mp4", Self::MOST[0]),
            "jpg" => ("image/jpeg", Self::MOST[1]),
            _ => return None,
        };
        let size = data.len() as u64;
        (size > 0 && size <= most).then(|| Self {
            sha256: hex::encode(Sha256::digest(data)),
            size,
            kind,
        })
    }
}
/// A file that goes out with a post, and what it shows in words.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Shown {
    pub sha256: String,
    pub alt: String,
}

/// One approved post. The request id is made once, when the person approves,
/// and sent again unchanged on every retry so the server posts it once.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Publish {
    pub request_id: String,
    pub channel: Channel,
    pub text: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub draft_ref: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scheduled_at: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<Picture>,
    /// In their order. Never together with a picture.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<Shown>,
}

impl Publish {
    pub fn new(channel: Channel, text: &str, draft_ref: &str, scheduled_at: Option<i64>) -> Self {
        Self {
            request_id: uuid::Uuid::new_v4().to_string(),
            channel,
            text: text.into(),
            draft_ref: draft_ref.into(),
            scheduled_at,
            picture: None,
            files: Vec::new(),
        }
    }
    pub fn with(mut self, picture: Option<Picture>) -> Self {
        self.picture = picture;
        self
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Claim {
    pub code: String,
    pub expires_at: i64,
}

/// What a refused call means. Status 0 is no usable answer at all.
fn refusal((status, code): (u16, String)) -> Failure {
    if status == 0 {
        Failure::Offline
    } else {
        Failure::from_reply(status, Some(&code))
    }
}

/// Calls to the Vibemon server as the signed-in person.
pub struct Api<'a> {
    config: &'a Config,
    access: &'a str,
    device: &'a str,
    http: reqwest::blocking::Client,
}

impl<'a> Api<'a> {
    pub fn new(config: &'a Config, access: &'a str, device: &'a str) -> Self {
        Self {
            config,
            access,
            device,
            http: http(),
        }
    }
    fn call(
        &self,
        method: reqwest::Method,
        path: &str,
        body: Option<Value>,
    ) -> Result<Value, Failure> {
        self.ask(method, path, body).map_err(refusal)
    }
    /// One call. A refusal is its status and the short code the service gave
    /// with it; status 0 means there was no usable answer at all.
    pub(crate) fn ask(
        &self,
        method: reqwest::Method,
        path: &str,
        body: Option<Value>,
    ) -> Result<Value, (u16, String)> {
        self.send(method, &format!("{BASE}{path}"), body, "error", None)
    }
    /// One function of the database, as the signed-in person. A refusal is its
    /// status and the word the function stopped with.
    pub(crate) fn rpc(&self, name: &str, args: Value) -> Result<Value, (u16, String)> {
        let path = format!("/rest/v1/rpc/{name}");
        self.send(reqwest::Method::POST, &path, Some(args), "message", None)
    }
    fn send(
        &self,
        method: reqwest::Method,
        path: &str,
        body: Option<Value>,
        word: &str,
        wait: Option<Duration>,
    ) -> Result<Value, (u16, String)> {
        let none = || (0, String::new());
        let mut request = self
            .http
            .request(method, self.config.at(path))
            .header("apikey", self.config.anon())
            .bearer_auth(self.access);
        if !self.device.is_empty() {
            request = request.header("x-vibemon-device", self.device);
        }
        if let Some(body) = body {
            request = request.json(&body);
        }
        if let Some(wait) = wait {
            request = request.timeout(wait);
        }
        let reply = request.send().map_err(|_| none())?;
        let status = reply.status().as_u16();
        if reply.status().is_server_error() {
            crate::diagnostics::handled(crate::diagnostics::Operation::SocialServer(status));
        }
        if !(200..300).contains(&status) {
            // The short code picks the sentence; a body that is not JSON
            // leaves the status alone to decide.
            let body: Value = reply.json().unwrap_or(Value::Null);
            return Err((status, body[word].as_str().unwrap_or_default().into()));
        }
        if status == 204 {
            return Ok(Value::Null);
        }
        reply
            .json()
            .inspect_err(|_| {
                crate::diagnostics::handled(crate::diagnostics::Operation::SocialResponse)
            })
            .map_err(|_| none())
    }
    fn get(&self, path: &str) -> Result<Value, Failure> {
        self.call(reqwest::Method::GET, path, None)
    }
    fn take<T: serde::de::DeserializeOwned>(value: &Value, key: &str) -> Result<T, Failure> {
        serde_json::from_value(value[key].clone())
            .inspect_err(|_| {
                crate::diagnostics::handled(crate::diagnostics::Operation::SocialResponse)
            })
            .map_err(|_| Failure::Offline)
    }

    /// A list with the rows of networks this version does not know left out.
    fn rows<T: serde::de::DeserializeOwned>(value: &Value, key: &str) -> Result<Vec<T>, Failure> {
        let mut all: Vec<Value> = Self::take(value, key)?;
        all.retain(|r| {
            r["channel"]
                .as_str()
                .is_some_and(|c| Channel::parse(c).is_some())
        });
        Self::take(&json!({ "all": all }), "all")
    }

    /// The service tells of Instagram only when it is asked to.
    pub fn accounts(&self) -> Result<Vec<SnsAccount>, Failure> {
        let list: Vec<WireAccount> =
            Self::rows(&self.get("/sns/accounts?with=instagram")?, "accounts")?;
        list.into_iter().map(WireAccount::check).collect()
    }
    /// Starts a link and checks the consent page address before anyone opens it.
    pub fn link(&self, channel: Channel) -> Result<Link, Failure> {
        let reply = self.call(
            reqwest::Method::POST,
            "/sns/link",
            Some(json!({ "channel": channel.name() })),
        )?;
        let id: String = Self::take(&reply, "link_id")?;
        let url: String = Self::take(&reply, "url")?;
        let confirm: String = Self::take(&reply, "confirm_token")?;
        if !consent_ok(&url)
            || id.is_empty()
            || id.len() > 64
            || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            || confirm.is_empty()
        {
            return Err(Failure::Refused(
                tr("Can't open the link the server sent.").into(),
            ));
        }
        Ok(Link {
            id,
            url,
            channel,
            confirm: zeroize::Zeroizing::new(confirm),
        })
    }
    /// The link's state and, once linked, the handle.
    pub fn link_state(&self, link: &Link) -> Result<(String, String), Failure> {
        let reply = self.get(&format!("/sns/link/{}", link.id))?;
        let state: String = Self::take(&reply, "state")?;
        if !LINK_STATES.contains(&state.as_str()) {
            return Err(Failure::Offline);
        }
        Ok((state, handle(reply["handle"].as_str().map(String::from))))
    }
    pub fn confirm(&self, link: &Link) -> Result<SnsAccount, Failure> {
        let reply = self.call(
            reqwest::Method::POST,
            &format!("/sns/link/{}/confirm", link.id),
            Some(json!({ "confirm_token": link.confirm.as_str() })),
        )?;
        Self::take::<WireAccount>(&reply, "account")?.check()
    }
    pub fn unlink(&self, channel: Channel) -> Result<(), Failure> {
        self.call(
            reqwest::Method::DELETE,
            &format!("/sns/accounts/{}", channel.name()),
            None,
        )
        .map(|_| ())
    }
    /// Sends an approved post. When the answer is lost, asks by request id
    /// before reporting a failure, and never makes a new request id.
    pub fn publish(&self, post: &Publish) -> Result<Post, Failure> {
        let body = serde_json::to_value(post).map_err(|_| Failure::Offline)?;
        let wait = post.picture.is_some().then_some(PICTURE_WAIT);
        let path = format!("{BASE}/sns/posts");
        match self
            .send(reqwest::Method::POST, &path, Some(body), "error", wait)
            .map_err(refusal)
        {
            Ok(reply) => Self::take::<WirePost>(&reply, "post")?.check(),
            Err(Failure::Offline) => self.find(&post.request_id)?.ok_or(Failure::Offline),
            Err(other) => Err(other),
        }
    }
    pub fn find(&self, request_id: &str) -> Result<Option<Post>, Failure> {
        let path = format!("/sns/posts?request_id={request_id}&with=instagram");
        let list: Vec<WirePost> = Self::rows(&self.get(&path)?, "posts")?;
        Ok(list
            .into_iter()
            .filter_map(|p| p.check().ok())
            .find(|p| p.request_id == request_id))
    }
    pub fn posts(&self) -> Result<Vec<Post>, Failure> {
        let list: Vec<WirePost> =
            Self::rows(&self.get("/sns/posts?limit=50&with=instagram")?, "posts")?;
        Ok(list
            .into_iter()
            .filter_map(|p| p.check().ok())
            .take(50)
            .collect())
    }
    pub fn cancel(&self, id: &str) -> Result<Post, Failure> {
        let reply = self.call(reqwest::Method::DELETE, &format!("/sns/posts/{id}"), None)?;
        Self::take::<WirePost>(&reply, "post")?.check()
    }
    pub fn claim(&self) -> Result<Claim, Failure> {
        let reply = self.call(reqwest::Method::POST, "/sns/claim-code", Some(json!({})))?;
        let code: String = Self::take(&reply, "code")?;
        if !(4..=40).contains(&code.len())
            || !code.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        {
            return Err(Failure::Offline);
        }
        Ok(Claim {
            code,
            expires_at: Self::take(&reply, "expires_at")?,
        })
    }
    /// Registers this computer for sync. Returns the device id.
    pub fn register(&self, name: &str, platform: &str) -> Result<String, Failure> {
        let reply = self.call(
            reqwest::Method::POST,
            "/devices",
            Some(json!({ "name": name, "platform": platform })),
        )?;
        let id: String = Self::take(&reply, "device_id")?;
        if id.is_empty() || id.len() > 64 || !id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
        {
            return Err(Failure::Offline);
        }
        Ok(id)
    }
    /// Stops syncing this computer. Used when signing out.
    pub fn forget(&self, device: &str) -> Result<(), Failure> {
        self.call(reqwest::Method::DELETE, &format!("/devices/{device}"), None)
            .map(|_| ())
    }
    pub fn snapshot(&self, device: &str, body: &impl Serialize) -> Result<(), Failure> {
        let body = serde_json::to_value(body).map_err(|_| Failure::Offline)?;
        self.call(
            reqwest::Method::PUT,
            &format!("/devices/{device}/snapshot"),
            Some(body),
        )
        .map(|_| ())
    }
    /// Hands over the week of each product and answers with what the person
    /// said on the phone. Nothing when the service does not take weeks yet.
    pub fn weeks(
        &self,
        device: &str,
        body: &impl Serialize,
    ) -> Result<Option<Vec<buddy::weeks::Mark>>, Failure> {
        let body = serde_json::to_value(body).map_err(|_| Failure::Offline)?;
        match self.ask(
            reqwest::Method::PUT,
            &format!("/devices/{device}/weeks"),
            Some(body),
        ) {
            Ok(mut value) => serde_json::from_value(value["marks"].take())
                .map(Some)
                .map_err(|_| Failure::Offline),
            Err((404, code)) if code != "device_not_found" => Ok(None),
            Err((503, code)) if code == "not_ready" => Ok(None),
            Err((0, _)) => Err(Failure::Offline),
            Err((status, code)) => Err(Failure::from_reply(status, Some(&code))),
        }
    }
    /// Hands over this week's proposals and the pieces. Answers with the files
    /// the service does not have and what was decided on the phone. Nothing
    /// when the service does not take them yet.
    pub fn contents(
        &self,
        device: &str,
        body: &impl Serialize,
    ) -> Carried<(Vec<String>, Vec<buddy::carry::Mark>)> {
        let body = serde_json::to_value(body).map_err(|_| Failure::Offline)?;
        let path = format!("/devices/{device}/contents");
        let reply = self.carried(reqwest::Method::PUT, &path, Some(body))?;
        reply
            .map(|v| Ok((Self::take(&v, "need")?, Self::take(&v, "marks")?)))
            .transpose()
    }
    /// Sees to it that the service has a finished file. The bytes go straight
    /// to its storage, at an address it gives for this one file.
    pub fn file(&self, device: &str, file: &File, data: &[u8]) -> Result<(), Failure> {
        let path = format!("/devices/{device}/files");
        let about = serde_json::to_value(file).map_err(|_| Failure::Offline)?;
        for _ in 0..3 {
            let place = self.call(reqwest::Method::POST, &path, Some(about.clone()))?;
            if place["held"] == true {
                return Ok(());
            }
            let url: String = Self::take(&place, "url")?;
            // Only the storage of the same service, never an address elsewhere.
            if !url.starts_with(&self.config.at("/storage/")) {
                return Err(Failure::Offline);
            }
            let mut put = self
                .http
                .put(url)
                .header("apikey", self.config.anon())
                .timeout(FILE_WAIT)
                .body(data.to_vec());
            for name in ["content-type", "x-upsert"] {
                if let Some(value) = place["headers"][name].as_str() {
                    put = put.header(name, value)
                }
            }
            // Whether it arrived is what the next question answers.
            let _ = put.send();
        }
        Err(Failure::Offline)
    }
    /// Sends what an app the person made has to tell their phone, and the
    /// dated ones to ring later. False when the service cannot do it yet.
    pub fn bells(&self, device: &str, body: &impl Serialize) -> Result<bool, Failure> {
        let body = serde_json::to_value(body).map_err(|_| Failure::Offline)?;
        match self.ask(
            reqwest::Method::PUT,
            &format!("/devices/{device}/bells"),
            Some(body),
        ) {
            Ok(_) => Ok(true),
            Err((404, code)) if code != "device_not_found" => Ok(false),
            Err((503, code)) if code == "not_ready" => Ok(false),
            Err((0, _)) => Err(Failure::Offline),
            Err((status, code)) => Err(Failure::from_reply(status, Some(&code))),
        }
    }
    /// The authenticated capability probe sends no project data. 0 means
    /// the server predates /now, 1 the original schema, 2 linked records.
    /// The second value is whether it also takes how the look for content stands.
    pub fn record_version(&self, device: &str) -> Result<(i8, bool), Failure> {
        let mut request = self
            .http
            .get(self.config.at(&format!("{BASE}/devices/{device}/now")))
            .header("apikey", self.config.anon())
            .bearer_auth(self.access);
        if !self.device.is_empty() {
            request = request.header("x-vibemon-device", self.device);
        }
        let reply = request.send().map_err(|_| Failure::Offline)?;
        let status = reply.status().as_u16();
        if reply.status().is_server_error() {
            crate::diagnostics::handled(crate::diagnostics::Operation::SocialServer(status));
        }
        let body: Value = reply.json().unwrap_or(Value::Null);
        match status {
            200..=299 if body["now"] == 1 => {
                let version = if body["records"] == 2 && body["studio"] == 1 {
                    3
                } else if body["records"] == 2 {
                    2
                } else {
                    1
                };
                Ok((version, body["finding"] == 1))
            }
            200..=299 | 404 => Ok((0, false)),
            _ => Err(Failure::from_reply(status, body["error"].as_str())),
        }
    }
    /// Replaces what the service holds about this computer's open sessions.
    /// Answers with how many apps were changed on the phone and wait here, and
    /// how many decisions about content.
    pub fn now(&self, device: &str, body: &impl Serialize) -> Result<[u64; 2], Failure> {
        let body = serde_json::to_value(body).map_err(|_| Failure::Offline)?;
        self.call(
            reqwest::Method::PUT,
            &format!("/devices/{device}/now"),
            Some(body),
        )
        .map(|v| ["apps", "contents"].map(|key| v[key].as_u64().unwrap_or(0)))
    }
    /// The apps the person made, for their own phone. Nothing when the
    /// service does not carry them yet.
    fn carried(&self, method: reqwest::Method, path: &str, body: Option<Value>) -> Carried<Value> {
        match self.ask(method, path, body) {
            Ok(value) => Ok(Some(value)),
            Err((404, code)) if !matches!(code.as_str(), "device_not_found" | "app_not_found") => {
                Ok(None)
            }
            Err((503, code)) if code == "not_ready" => Ok(None),
            Err((0, _)) => Err(Failure::Offline),
            Err((status, code)) => Err(Failure::from_reply(status, Some(&code))),
        }
    }
    /// What was changed on the phone and is not on this computer yet.
    pub fn strokes(&self, device: &str) -> Carried<Vec<Stroke>> {
        let path = format!("/devices/{device}/apps/edits");
        let reply = self.carried(reqwest::Method::GET, &path, None)?;
        reply.map(|v| Self::take(&v, "edits")).transpose()
    }
    /// Replaces the list of apps. Answers with the ones whose page the
    /// service has not seen, and the changes that still wait.
    pub fn apps(&self, device: &str, body: Value) -> Carried<(Vec<String>, Vec<Stroke>)> {
        let path = format!("/devices/{device}/apps");
        let reply = self.carried(reqwest::Method::PUT, &path, Some(body))?;
        reply
            .map(|v| Ok((Self::take(&v, "need")?, Self::take(&v, "edits")?)))
            .transpose()
    }
    pub fn app_page(
        &self,
        device: &str,
        app: &str,
        stamp: &str,
        page: &str,
    ) -> Result<(), Failure> {
        self.call(
            reqwest::Method::PUT,
            &format!("/devices/{device}/apps/{app}/page"),
            Some(json!({ "stamp": stamp, "page": page })),
        )
        .map(|_| ())
    }
}
type Carried<T> = Result<Option<T>, Failure>;

/// Follows a link until it is linked, failed or out of time. `wait` sleeps
/// between questions; `stop` lets the person give up.
pub fn follow(
    api: &Api,
    link: &Link,
    limit: Duration,
    wait: impl Fn(Duration),
    stop: impl Fn() -> bool,
) -> Result<SnsAccount, Failure> {
    let end = Instant::now() + limit;
    let mut misses = 0;
    loop {
        if stop() {
            return Err(Failure::Refused(tr("Stopped connecting.").into()));
        }
        if Instant::now() >= end {
            return Err(Failure::Refused(
                tr("Connecting timed out. Try again.").into(),
            ));
        }
        match api.link_state(link) {
            Ok((state, handle)) => {
                misses = 0;
                match state.as_str() {
                    "awaiting_confirm" => return api.confirm(link),
                    "linked" => {
                        return Ok(SnsAccount {
                            binding: String::new(),
                            linked_at: 0,
                            channel: link.channel,
                            state: "linked".into(),
                            handle,
                            used_today: 0,
                            daily_limit: 0,
                            media: false,
                        })
                    }
                    "failed" => {
                        return Err(Failure::Refused(
                            tr("Couldn't finish connecting the account.").into(),
                        ))
                    }
                    "expired" => {
                        return Err(Failure::Refused(
                            tr("Connecting timed out. Try again.").into(),
                        ))
                    }
                    _ => (),
                }
            }
            Err(Failure::Offline) if misses < 5 => misses += 1,
            Err(other) => return Err(other),
        }
        wait(POLL);
    }
}

/// The SNS part of what the screens show.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct SocialView {
    #[serde(default)]
    pub studio: std::collections::BTreeMap<String, serde_json::Value>,
    #[serde(default)]
    pub locked: bool,
    /// This build has no account service, so the app opens without one.
    #[serde(default)]
    pub open: bool,
    pub account: crate::account::AccountView,
    /// The six digits to type on the phone, while this computer waits for it.
    #[serde(default)]
    pub number: Option<SignNumber>,
    /// "ok", "offline", "closed" or "login": how the last call went.
    pub server: String,
    pub accounts: Vec<SnsAccount>,
    pub posts: Vec<Post>,
    /// The network a link is waiting on, or empty.
    pub linking: String,
    /// The draft being sent right now, as "<project>:<slot>", or empty.
    pub sending: String,
    pub message: String,
    pub teams: crate::teams::Teams,
    pub assistant: crate::assistant::Assistant,
    pub near: crate::near::Near,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SignNumber {
    pub code: String,
    /// On this computer's clock. 0 when the phone said no or time ran out.
    pub until: i64,
}

impl SocialView {
    pub fn note(&mut self, failure: &Failure) {
        self.server = match failure {
            Failure::Login => "login",
            Failure::Closed => "closed",
            Failure::Offline => "offline",
            Failure::Refused(_) => "ok",
        }
        .into();
        self.message = failure.message();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        collections::HashMap,
        io::{Read, Write},
        net::TcpListener,
        sync::{Arc, Mutex},
    };

    #[test]
    fn a_page_is_one_of_the_fixed_addresses() {
        assert_eq!(
            page("x", "search", " a&b=c#d ").unwrap(),
            "https://x.com/search?q=a%26b%3Dc%23d&f=live"
        );
        assert!(page("naver", "search", "x").unwrap().ends_with("query=x"));
        assert_eq!(
            page("threads", "replies", "").unwrap(),
            "https://www.threads.net/activity"
        );
        for place in [
            "instagram",
            "youtube",
            "tiktok",
            "naver",
            "disquiet",
            "geeknews",
            "showhn",
            "producthunt",
            "indiehackers",
        ] {
            assert!(page(place, "write", "").is_some(), "{place}");
        }
        for (place, to, words) in [
            ("x", "search", "  "),
            ("https://evil.example", "write", ""),
            ("x", "elsewhere", "a"),
        ] {
            assert!(page(place, to, words).is_none(), "{place} {to}");
        }
        assert!(page("x", "search", &"a".repeat(61)).is_none());
    }

    #[test]
    fn intents_open_only_the_two_compose_pages() {
        let x = intent(Channel::X, "오늘 렌더링 시간을 줄였어요 #dev & more");
        assert!(x.starts_with("https://x.com/intent/post?text="));
        let t = intent(Channel::Threads, "짧은 글");
        assert!(t.starts_with("https://www.threads.net/intent/post?text="));
        assert!(intent_ok(&x) && intent_ok(&t));
        for bad in [
            "http://x.com/intent/post?text=a",
            "https://x.com.evil.example/intent/post?text=a",
            "https://evil.example/intent/post?text=a",
            "https://x.com/intent/post?text=a&url=https://evil.example",
            "https://x.com/home?text=a",
            "https://user@x.com/intent/post?text=a",
            "https://x.com:444/intent/post?text=a",
            "https://www.threads.net/intent/post?text=a#x",
            "javascript:alert(1)",
        ] {
            assert!(!intent_ok(bad), "{bad}");
        }
    }

    #[test]
    fn only_the_partner_consent_page_can_be_opened() {
        assert!(consent_ok(
            "https://tellscene.com/connect/partner#ticket=abc"
        ));
        assert!(consent_ok("https://www.tellscene.com/partners/connect?t=1"));
        for bad in [
            "http://tellscene.com/connect",
            "https://tellscene.com.evil.example/connect",
            "https://evil.example/?u=tellscene.com",
            "https://user@tellscene.com/connect",
            "https://tellscene.com:8443/connect",
            "file:///etc/passwd",
        ] {
            assert!(!consent_ok(bad), "{bad}");
        }
    }

    /// A tiny stand-in for the Vibemon server. It answers from a table and
    /// records every request it saw.
    #[derive(Default)]
    struct Fake {
        seen: Vec<(String, String, String)>,
        polls: u32,
        posts: HashMap<String, Value>,
        drop_next_publish: bool,
        deny: Option<u16>,
        /// Files that arrived, and how often the first try is lost.
        held: Vec<String>,
        lose: u32,
        host: String,
    }

    fn serve(fake: Arc<Mutex<Fake>>) -> u16 {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let mut data = Vec::new();
                let mut buf = [0u8; 4096];
                loop {
                    let n = stream.read(&mut buf).unwrap_or(0);
                    data.extend_from_slice(&buf[..n]);
                    let text = String::from_utf8_lossy(&data).to_string();
                    if let Some(head) = text.find("\r\n\r\n") {
                        let length = text[..head]
                            .lines()
                            .find_map(|l| {
                                l.to_ascii_lowercase()
                                    .strip_prefix("content-length:")
                                    .map(|v| v.trim().parse::<usize>().unwrap_or(0))
                            })
                            .unwrap_or(0);
                        if data.len() >= head + 4 + length || n == 0 {
                            break;
                        }
                    }
                    if n == 0 {
                        break;
                    }
                }
                let text = String::from_utf8_lossy(&data).to_string();
                let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
                let mut first = head.lines().next().unwrap_or("").split(' ');
                let method = first.next().unwrap_or("").to_string();
                let path = first.next().unwrap_or("").to_string();
                let auth = head
                    .lines()
                    .find_map(|l| l.strip_prefix("authorization: "))
                    .unwrap_or("")
                    .to_string();
                let device = head.lines().any(|l| l == "x-vibemon-device: dev-1");
                let mut f = fake.lock().unwrap();
                f.seen
                    .push((method.clone(), path.clone(), body.to_string()));
                let body: Value = serde_json::from_str(body).unwrap_or(Value::Null);
                let (status, reply) = if let Some(code) = f.deny {
                    (code, json!({}))
                } else if path.starts_with("/storage/v1/") {
                    // The address itself is the permission for this one file.
                    if f.lose > 0 {
                        f.lose -= 1;
                        (500, json!({}))
                    } else {
                        let sha = path.rsplit('/').next().unwrap_or("").to_string();
                        f.held.push(sha);
                        (200, json!({}))
                    }
                } else if auth != "Bearer access-1" || !device {
                    (401, json!({}))
                } else {
                    match (method.as_str(), path.as_str()) {
                        ("GET", "/functions/v1/api/buddy/v1/sns/accounts?with=instagram") => (
                            200,
                            json!({"accounts": [
                            {"channel": "threads", "state": "linked", "handle": "@sample_dev", "used_today": 2, "daily_limit": 10},
                            {"channel": "x", "state": "testers_only", "used_today": 0, "daily_limit": 0},
                            {"channel": "later", "state": "linked", "a_new_field": 1}]}),
                        ),
                        ("POST", "/functions/v1/api/buddy/v1/sns/link") => (
                            200,
                            json!({
                            "link_id": "link-1", "url": "https://tellscene.com/connect/partner#ticket=t1", "confirm_token": "confirm-secret"}),
                        ),
                        ("GET", "/functions/v1/api/buddy/v1/sns/link/link-1") => {
                            f.polls += 1;
                            (
                                200,
                                json!({"state": if f.polls < 3 { "pending" } else { "awaiting_confirm" }}),
                            )
                        }
                        ("POST", "/functions/v1/api/buddy/v1/sns/link/link-1/confirm") => {
                            if body["confirm_token"] == "confirm-secret" {
                                (
                                    200,
                                    json!({"account": {"channel": "threads", "state": "linked", "handle": "sample_dev", "used_today": 0, "daily_limit": 10}}),
                                )
                            } else {
                                (403, json!({}))
                            }
                        }
                        ("POST", "/functions/v1/api/buddy/v1/sns/posts") => {
                            let id = body["request_id"].as_str().unwrap_or("").to_string();
                            let post = f.posts.entry(id.clone()).or_insert_with(|| json!({
                                "id": format!("post-{}", &id[..8]), "request_id": id, "channel": body["channel"],
                                "state": if body["scheduled_at"].is_number() { "scheduled" } else { "queued" },
                                "scheduled_at": body["scheduled_at"]})).clone();
                            if std::mem::take(&mut f.drop_next_publish) {
                                drop(f);
                                drop(stream);
                                continue;
                            }
                            (200, json!({"post": post}))
                        }
                        ("GET", p)
                            if p.starts_with(
                                "/functions/v1/api/buddy/v1/sns/posts?request_id=",
                            ) =>
                        {
                            let id = p.split("request_id=").nth(1).unwrap_or("");
                            let id = id.split('&').next().unwrap_or("");
                            (
                                200,
                                json!({"posts": f.posts.get(id).cloned().into_iter().collect::<Vec<_>>()}),
                            )
                        }
                        ("GET", "/functions/v1/api/buddy/v1/sns/posts?limit=50&with=instagram") => {
                            (
                                200,
                                json!({"posts": f.posts.values().cloned().collect::<Vec<_>>()}),
                            )
                        }
                        ("DELETE", "/functions/v1/api/buddy/v1/sns/accounts/threads") => {
                            (200, json!({"ok": true}))
                        }
                        ("POST", "/functions/v1/api/buddy/v1/sns/claim-code") => (
                            200,
                            json!({"code": "ABCD-1234", "expires_at": 1_800_000_000}),
                        ),
                        ("POST", "/functions/v1/api/buddy/v1/devices") => (
                            201,
                            json!({"device_id": "0f4a2c1e-0000-4000-8000-000000000001"}),
                        ),
                        ("PUT", "/functions/v1/api/buddy/v1/devices/dev-1/snapshot") => {
                            (200, json!({"ok": true}))
                        }
                        ("GET", "/functions/v1/api/buddy/v1/devices/dev-1/now") => {
                            (200, json!({"now": 1, "sessions": 40, "notice": 60}))
                        }
                        ("GET", "/functions/v1/api/buddy/v1/devices/dev-3/now") => {
                            (200, json!({"now": 1, "records": 2, "finding": 1}))
                        }
                        ("PUT", "/functions/v1/api/buddy/v1/devices/dev-1/weeks") => (
                            200,
                            json!({"weeks": 0, "marks": [{"id": "m1", "local_id": "p1", "what": "sent", "idea": "i1", "place": "x", "at": 5}]}),
                        ),
                        ("PUT", "/functions/v1/api/buddy/v1/devices/dev-1/contents") => (
                            200,
                            json!({"contents": 1, "need": ["aa"],
                                "marks": [{"id": "m1", "content_id": "c1", "what": "pick", "body": "", "at": 5}]}),
                        ),
                        ("POST", "/functions/v1/api/buddy/v1/devices/dev-1/files") => {
                            let sha = body["sha256"].as_str().unwrap_or("").to_string();
                            let url = format!("{}/storage/v1/put/{sha}", f.host);
                            if f.held.contains(&sha) {
                                (200, json!({"held": true}))
                            } else {
                                (
                                    200,
                                    json!({"held": false, "url": url, "headers": {"content-type": body["type"], "x-upsert": "true"}}),
                                )
                            }
                        }
                        ("PUT", "/functions/v1/api/buddy/v1/devices/dev-3/weeks") => {
                            (404, json!({"error": "device_not_found"}))
                        }
                        ("PUT", "/functions/v1/api/buddy/v1/devices/dev-1/now") => (
                            200,
                            json!({"sessions": 1, "waiting": 1, "told": 0, "apps": 1, "contents": 2}),
                        ),
                        ("GET", "/functions/v1/api/buddy/v1/devices/dev-1/apps/edits") => (
                            200,
                            json!({"edits": [{"app": "my-1", "rev": 41, "base": null, "kept": {"n": 1}}]}),
                        ),
                        ("PUT", "/functions/v1/api/buddy/v1/devices/dev-1/apps") => {
                            (200, json!({"apps": 1, "need": ["my-1"], "edits": []}))
                        }
                        ("PUT", "/functions/v1/api/buddy/v1/devices/dev-1/apps/my-1/page") => {
                            if body["stamp"] == "aa" {
                                (200, json!({"ok": true}))
                            } else {
                                (409, json!({"error": "stale"}))
                            }
                        }
                        ("GET", "/functions/v1/api/buddy/v1/near") => (
                            200,
                            json!({"me": {"shown": "country", "on": true, "name": "me", "country": "KR", "zone": ""},
                                "greetings": [{"id": "u1", "name": "a", "country": "KR", "zone": "Asia/Seoul", "tool": "claude", "seen": 9, "now": true, "at": 8}],
                                "talks": [{"id": "u2", "name": "b", "open": true, "unread": 2, "text": "hi", "at": 7}],
                                "people": [], "hidden": []}),
                        ),
                        ("GET", "/functions/v1/api/buddy/v1/near/u2?before=7.25") => (
                            200,
                            json!({"who": {"id": "u2", "name": "b"}, "state": "talk", "met": 5,
                                "items": [{"id": "m1", "text": "hi", "mine": false, "at": 6.5}],
                                "more": false, "days": ["2026-12-20"], "together": 1}),
                        ),
                        ("GET", "/functions/v1/api/buddy/v1/near/u9") => {
                            (404, json!({"error": "gone"}))
                        }
                        ("POST", "/functions/v1/api/buddy/v1/near/show")
                        | ("POST", "/functions/v1/api/buddy/v1/near/u1/greet") => {
                            (200, json!({"ok": true}))
                        }
                        ("POST", "/functions/v1/api/buddy/v1/near/u1/send") => {
                            (409, json!({"error": "not_open"}))
                        }
                        ("POST", "/rest/v1/rpc/assistant_mine") => (
                            200,
                            json!({"links": [{"app": "claude", "at": 7}], "week": 2,
                                "projects": [
                                    {"device": "dev-1", "computer": "Mac", "local": "p1", "name": "site", "on": true},
                                    {"device": "dev-2", "computer": "PC", "local": "p2", "name": "shop", "on": false}],
                                "told": [{"app": "claude", "what": "waiting", "n": 1, "project": "site", "at": 9}]}),
                        ),
                        ("POST", "/rest/v1/rpc/assistant_allow") => {
                            if body["p_local"] == "p1" {
                                (204, Value::Null)
                            } else {
                                (
                                    400,
                                    json!({"code": "P0001", "message": "project_not_found"}),
                                )
                            }
                        }
                        ("POST", "/rest/v1/rpc/assistant_leave") => (
                            404,
                            json!({"code": "PGRST202", "message": "Could not find the function"}),
                        ),
                        ("GET", "/functions/v1/api/buddy/v1/devices/dev-3/apps/edits") => {
                            (404, json!({"error": "device_not_found"}))
                        }
                        ("GET", "/functions/v1/api/buddy/v1/devices/dev-4/apps/edits") => {
                            (503, json!({"error": "not_ready"}))
                        }
                        _ => (404, json!({})),
                    }
                };
                drop(f);
                let text = reply.to_string();
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}",
                    text.len()
                );
            }
        });
        port
    }

    fn setup() -> (Arc<Mutex<Fake>>, Config) {
        let fake = Arc::new(Mutex::new(Fake::default()));
        let port = serve(fake.clone());
        (
            fake,
            Config::new(&format!("http://127.0.0.1:{port}"), "anon-key").unwrap(),
        )
    }

    #[test]
    fn accounts_are_read_and_checked() {
        let (_fake, config) = setup();
        let api = Api::new(&config, "access-1", "dev-1");
        let list = api.accounts().unwrap();
        assert_eq!(list[0].handle, "sample_dev");
        assert_eq!(list[0].daily_limit, 10);
        assert_eq!(list[1].state, "testers_only");
        let stranger = Api::new(&config, "wrong", "dev-1");
        assert_eq!(stranger.accounts().unwrap_err(), Failure::Login);
    }

    #[test]
    fn people_are_read_greeted_and_talked_with_as_the_person() {
        use crate::near::Trouble;
        let (fake, config) = setup();
        let api = Api::new(&config, "access-1", "dev-1");
        let near = api.near_list().unwrap();
        assert_eq!((near.state.as_str(), near.me.on), ("ok", true));
        assert_eq!(near.greetings[0].who.zone, "Asia/Seoul");
        assert_eq!(
            (near.talks[0].who.id.as_str(), near.talks[0].unread),
            ("u2", 2)
        );
        let open = api.near_talk("u2", 7.25).unwrap();
        assert_eq!((open.items[0].at, open.together), (6.5, 1));
        assert_eq!(api.near_talk("u9", 0.0).unwrap_err(), Trouble::Gone);
        assert_eq!(api.near_show("city", "Asia/Seoul", "KR"), Ok(()));
        let line = json!({"line": "hello"});
        assert_eq!(api.near_change("u1", "greet", line), Ok(()));
        let refused = api.near_change("u1", "send", json!({"text": "hi"}));
        assert!(matches!(refused, Err(Trouble::Other(Failure::Refused(_)))));
        // A service without these routes answers without a code.
        assert_eq!(api.near_talk("u3", 0.0).unwrap_err(), Trouble::None);
        let stranger = Api::new(&config, "wrong", "dev-1");
        assert_eq!(
            stranger.near_list().unwrap_err(),
            Trouble::Other(Failure::Login)
        );
        let f = fake.lock().unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&f.seen[3].2).unwrap(),
            json!({"shown": "city", "zone": "Asia/Seoul", "country": "KR"})
        );
        assert_eq!(f.seen[4].2, r#"{"line":"hello"}"#);
    }

    #[test]
    fn what_claude_may_know_is_read_and_changed_as_the_person() {
        use crate::assistant::Trouble;
        let (fake, config) = setup();
        let api = Api::new(&config, "access-1", "dev-1");
        let mine = api.assistant("dev-1", 1_797_778_800).unwrap();
        assert_eq!((mine.state.as_str(), mine.week), ("ok", 2));
        assert_eq!(mine.links[0].app, "claude");
        assert!(mine.projects[0].here && mine.projects[0].on);
        assert!(!mine.projects[1].here && !mine.projects[1].on);
        assert_eq!(mine.told[0].project, "site");
        assert_eq!(api.assistant_allow("dev-1", "p1", true), Ok(()));
        assert_eq!(
            api.assistant_allow("dev-1", "p9", true),
            Err(Trouble::Unknown)
        );
        assert_eq!(api.assistant_leave(), Err(Trouble::None));
        let stranger = Api::new(&config, "wrong", "dev-1");
        assert_eq!(
            stranger.assistant("dev-1", 0).unwrap_err(),
            Trouble::Other(Failure::Login)
        );
        let f = fake.lock().unwrap();
        assert_eq!(f.seen[0].2, r#"{"p_since":"2026-12-20T15:00:00Z"}"#);
        assert_eq!(
            serde_json::from_str::<Value>(&f.seen[1].2).unwrap(),
            json!({"p_device": "dev-1", "p_local": "p1", "p_on": true})
        );
    }

    #[test]
    fn a_link_is_polled_then_confirmed_with_the_token_kept_in_memory() {
        let (fake, config) = setup();
        let api = Api::new(&config, "access-1", "dev-1");
        let link = api.link(Channel::Threads).unwrap();
        assert!(consent_ok(&link.url));
        assert!(!format!("{link:?}").contains("confirm-secret"));
        let waits = Mutex::new(0);
        let account = follow(
            &api,
            &link,
            Duration::from_secs(10),
            |_| *waits.lock().unwrap() += 1,
            || false,
        )
        .unwrap();
        assert_eq!(account.handle, "sample_dev");
        assert_eq!(*waits.lock().unwrap(), 2);
        let f = fake.lock().unwrap();
        assert_eq!(f.polls, 3);
        assert!(f.seen.iter().any(|(m, p, b)| m == "POST"
            && p.ends_with("/confirm")
            && b.contains("confirm-secret")));
        drop(f);
        assert!(follow(&api, &link, Duration::from_secs(10), |_| (), || true).is_err());
    }

    #[test]
    fn a_lost_publish_answer_is_found_by_request_id_and_never_sent_twice_as_new() {
        let (fake, config) = setup();
        let api = Api::new(&config, "access-1", "dev-1");
        let post = Publish::new(
            Channel::Threads,
            "오늘 렌더링 시간을 줄였어요.",
            "p1:1",
            None,
        );
        fake.lock().unwrap().drop_next_publish = true;
        let first = api.publish(&post).unwrap();
        assert_eq!(first.request_id, post.request_id);
        let again = api.publish(&post).unwrap();
        assert_eq!(again.id, first.id);
        let f = fake.lock().unwrap();
        assert_eq!(f.posts.len(), 1);
        let sent: Vec<&String> = f
            .seen
            .iter()
            .filter(|(m, p, _)| m == "POST" && p.ends_with("/sns/posts"))
            .map(|(_, _, b)| b)
            .collect();
        assert_eq!(sent.len(), 2);
        assert!(sent.iter().all(|b| b.contains(&post.request_id)));
        drop(f);
        let scheduled = api
            .publish(&Publish::new(
                Channel::X,
                "예약 글",
                "",
                Some(1_800_000_000),
            ))
            .unwrap();
        assert_eq!(
            (scheduled.state.as_str(), scheduled.scheduled_at),
            ("scheduled", 1_800_000_000)
        );
        assert_eq!(api.posts().unwrap().len(), 2);
    }

    #[test]
    fn a_picture_goes_with_the_words_and_a_broken_one_stops_the_post() {
        use base64::{engine::general_purpose::STANDARD, Engine};
        let png = STANDARD.encode(b"\x89PNG\r\n\x1a\nthe rest");
        let picture = Picture::new(&png, "  한 글자 고치고\n100초를 기다리던 문제 ").unwrap();
        assert_eq!(picture.alt, "한 글자 고치고 100초를 기다리던 문제");
        assert_eq!(
            Picture::new(&png, &"가".repeat(300))
                .unwrap()
                .alt
                .chars()
                .count(),
            120
        );
        assert!(
            !format!("{picture:?}").contains(&png),
            "the picture stays out of messages"
        );
        for (bad, alt) in [
            ("", "a"),
            ("not base64!", "a"),
            (STANDARD.encode(b"GIF89a").as_str(), "a"),
            (png.as_str(), "  "),
            ("A".repeat(Picture::MOST + 4).as_str(), "a"),
        ] {
            assert!(Picture::new(bad, alt).is_err());
        }
        let (fake, config) = setup();
        let api = Api::new(&config, "access-1", "dev-1");
        let words = Publish::new(Channel::Threads, "글만 올려요.", "p1:1", None);
        api.publish(&words).unwrap();
        api.publish(&words.clone().with(Some(picture))).unwrap();
        let f = fake.lock().unwrap();
        let sent: Vec<Value> = f
            .seen
            .iter()
            .filter(|(m, p, _)| m == "POST" && p.ends_with("/sns/posts"))
            .map(|(_, _, b)| serde_json::from_str(b).unwrap())
            .collect();
        assert!(
            sent[0].get("picture").is_none(),
            "words alone name no picture"
        );
        assert_eq!(sent[1]["picture"]["png"], png);
        assert_eq!(
            sent[1]["picture"]["alt"],
            "한 글자 고치고 100초를 기다리던 문제"
        );
    }

    #[test]
    fn results_keep_only_the_numbers_the_network_gave() {
        let post = |results: Value| {
            serde_json::from_value::<WirePost>(json!({
                "id": "post-1", "request_id": "r-1", "channel": "threads", "state": "published",
                "picture": true, "results": results}))
            .unwrap()
            .check()
            .unwrap()
        };
        let p = post(json!([
            {"day": 7, "checked_at": 20, "values": {"views": 900}},
            {"day": 1, "checked_at": 10, "values": {"views": 0, "likes": 3, "replies": -1, "mood": 5}},
            {"day": 3, "checked_at": 10, "values": {"views": 1}},
            {"day": 1, "checked_at": 11, "values": {}}]));
        assert!(p.picture);
        assert_eq!(p.results.iter().map(|r| r.day).collect::<Vec<_>>(), [1, 7]);
        assert_eq!(
            serde_json::to_value(&p.results[0]).unwrap(),
            json!({"day": 1, "checkedAt": 10, "values": {"views": 0, "likes": 3}}),
            "a zero stays, a missing number stays missing"
        );
        assert!(post(json!("later")).results.is_empty());
        assert!(post(Value::Null).results.is_empty());
    }

    #[test]
    fn other_routes_and_failures_map_to_one_sentence_each() {
        buddy::i18n::pin(buddy::i18n::Lang::Ko);
        let (fake, config) = setup();
        let api = Api::new(&config, "access-1", "dev-1");
        api.unlink(Channel::Threads).unwrap();
        assert_eq!(api.claim().unwrap().code, "ABCD-1234");
        assert_eq!(api.register("Studio Mac", "macos").unwrap().len(), 36);
        api.snapshot("dev-1", &json!({"projects": []})).unwrap();
        assert_eq!(api.unlink(Channel::X).unwrap_err(), Failure::Offline);
        fake.lock().unwrap().deny = Some(403);
        assert_eq!(
            api.accounts().unwrap_err().message(),
            "이 계정은 아직 열리지 않았어요."
        );
        fake.lock().unwrap().deny = Some(503);
        assert_eq!(api.accounts().unwrap_err(), Failure::Offline);
        let gone = Config::new("http://127.0.0.1:9", "anon").unwrap();
        assert_eq!(
            Api::new(&gone, "a", "").accounts().unwrap_err(),
            Failure::Offline
        );
        let mut view = SocialView::default();
        view.note(&Failure::Login);
        assert_eq!(view.server, "login");
    }

    #[test]
    fn linked_records_require_explicit_server_support() {
        let (_fake, config) = setup();
        assert_eq!(
            Api::new(&config, "access-1", "dev-1")
                .record_version("dev-3")
                .unwrap(),
            (2, true)
        );
    }

    #[test]
    fn the_open_sessions_go_only_to_a_service_that_takes_them() {
        let (fake, config) = setup();
        let api = Api::new(&config, "access-1", "dev-1");
        assert_eq!(api.record_version("dev-1").unwrap(), (1, false));
        // A service that does not know the route yet: asked, and nothing sent.
        assert_eq!(api.record_version("dev-2").unwrap(), (0, false));
        let stranger = Api::new(&config, "wrong", "dev-1");
        assert_eq!(
            stranger.record_version("dev-1").unwrap_err(),
            Failure::Login
        );
        let body = json!({"watching": true, "beat": 120, "sessions": [], "others": {"waiting": 0, "working": 0}, "rested": 0});
        assert_eq!(
            api.now("dev-1", &body).unwrap(),
            [1, 2],
            "an app and two decisions"
        );
        let f = fake.lock().unwrap();
        let asked: Vec<&(String, String, String)> = f
            .seen
            .iter()
            .filter(|(_, p, _)| p.ends_with("/now"))
            .collect();
        assert_eq!(asked.len(), 4);
        assert!(asked[..3]
            .iter()
            .all(|(m, _, b)| m == "GET" && b.is_empty()));
        assert_eq!(asked[3].0, "PUT");
        assert_eq!(serde_json::from_str::<Value>(&asked[3].2).unwrap(), body);
    }

    #[test]
    fn a_file_goes_to_the_storage_of_the_service_once() {
        let (fake, config) = setup();
        let api = Api::new(&config, "access-1", "dev-1");
        let at = |name: &str| std::path::PathBuf::from(name);
        let file = File::of(&at("made/video.mp4"), b"film").unwrap();
        assert_eq!(
            (file.kind, file.size, file.sha256.len()),
            ("video/mp4", 4, 64)
        );
        assert!(File::of(&at("made/video.mov"), b"film").is_none());
        assert!(File::of(&at("made/1.jpg"), b"").is_none());
        let large = vec![0; File::MOST[1] as usize + 1];
        assert!(File::of(&at("made/1.jpg"), &large).is_none());

        // An address of somebody else's gets nothing.
        fake.lock().unwrap().host = "https://elsewhere.example".into();
        assert_eq!(
            api.file("dev-1", &file, b"film").unwrap_err(),
            Failure::Offline
        );
        {
            let mut f = fake.lock().unwrap();
            f.host = config.at("");
            f.lose = 1;
            f.seen.clear();
        }
        // One that was lost on the way is sent again, and only then.
        api.file("dev-1", &file, b"film").unwrap();
        api.file("dev-1", &file, b"film").unwrap();
        let f = fake.lock().unwrap();
        let sent: Vec<&str> = f.seen.iter().map(|(m, _, _)| m.as_str()).collect();
        assert_eq!(sent, ["POST", "PUT", "POST", "PUT", "POST", "POST"]);
        assert_eq!(f.held, [file.sha256]);
    }

    #[test]
    fn content_goes_only_to_a_service_that_takes_it() {
        let (_fake, config) = setup();
        let api = Api::new(&config, "access-1", "dev-1");
        let body = json!({"contents": [], "done": []});
        let (need, marks) = api.contents("dev-1", &body).unwrap().unwrap();
        assert_eq!(need, ["aa"]);
        assert_eq!(
            (marks[0].what.as_str(), marks[0].content_id.as_str()),
            ("pick", "c1")
        );
        assert_eq!(api.contents("dev-2", &body).unwrap(), None);
        // A network this version does not know does not hide the others.
        assert_eq!(api.accounts().unwrap().len(), 2);
    }

    #[test]
    fn a_week_goes_only_to_a_service_that_takes_it() {
        let (fake, config) = setup();
        let api = Api::new(&config, "access-1", "dev-1");
        let body = json!({"weeks": [], "done": ["m0"]});
        let marks = api.weeks("dev-1", &body).unwrap().unwrap();
        assert_eq!((marks[0].what.as_str(), marks[0].at), ("sent", 5));
        assert_eq!(marks[0].body, "", "a part that is missing reads as empty");
        assert_eq!(api.weeks("dev-2", &body).unwrap(), None);
        assert!(api.weeks("dev-3", &body).is_err(), "a computer signed out");
        let stranger = Api::new(&config, "wrong", "dev-1");
        assert_eq!(stranger.weeks("dev-1", &body).unwrap_err(), Failure::Login);
        let f = fake.lock().unwrap();
        let first = f
            .seen
            .iter()
            .find(|(_, p, _)| p.ends_with("/weeks"))
            .unwrap();
        assert_eq!(serde_json::from_str::<Value>(&first.2).unwrap(), body);
    }

    #[test]
    fn apps_go_only_to_a_service_that_carries_them() {
        let (fake, config) = setup();
        let api = Api::new(&config, "access-1", "dev-1");
        let waiting = api.strokes("dev-1").unwrap().unwrap();
        assert_eq!((waiting[0].app.as_str(), waiting[0].rev), ("my-1", 41));
        assert_eq!(waiting[0].kept["n"], 1);
        let (need, left) = api.apps("dev-1", json!({"apps": []})).unwrap().unwrap();
        assert_eq!((need, left.len()), (vec!["my-1".to_owned()], 0));
        api.app_page("dev-1", "my-1", "aa", "<p>").unwrap();
        assert!(api.app_page("dev-1", "my-1", "bb", "<p>").is_err());
        // Two ways a service can be without it, and a computer signed out.
        assert_eq!(api.strokes("dev-2").unwrap(), None);
        assert_eq!(api.strokes("dev-4").unwrap(), None);
        assert!(api.strokes("dev-3").is_err());
        assert_eq!(api.apps("dev-2", json!({"apps": []})).unwrap(), None);
        let f = fake.lock().unwrap();
        let page = f.seen.iter().find(|(_, p, _)| p.ends_with("/page"));
        assert!(page.unwrap().2.contains("<p>"));
    }

    #[test]
    fn a_persons_own_post_opens_at_its_place_or_not_at_all() {
        for good in [
            ("youtube", "https://www.youtube.com/shorts/abc"),
            ("youtube", "https://youtu.be/abc"),
            ("tiktok", "https://vm.tiktok.com/abc/"),
            ("threads", "https://www.threads.com/@a/post/b"),
        ] {
            assert_eq!(own_post(good.0, good.1).as_deref(), Some(good.1));
        }
        for bad in [
            ("instagram", ""),
            ("instagram", "https://instagram.com.evil.example/p/1"),
            ("instagram", "https://evilinstagram.com/p/1"),
            ("instagram", "https://a@instagram.com/p/1"),
            ("instagram", "http://instagram.com/p/1"),
        ] {
            let opened = own_post(bad.0, bad.1);
            assert_eq!(opened.as_deref(), Some("https://www.instagram.com/"))
        }
        assert!(own_post("threads", "").unwrap().contains("/activity"));
        assert!(own_post("nowhere", "https://x.com/a").is_none());
    }
    #[test]
    fn a_post_link_must_point_at_its_own_network() {
        assert_eq!(
            post_link(Channel::X, Some("https://x.com/u/status/1".into())),
            "https://x.com/u/status/1"
        );
        assert_eq!(
            post_link(Channel::X, Some("https://evil.example/".into())),
            ""
        );
        assert_eq!(
            post_link(Channel::Threads, Some("javascript:alert(1)".into())),
            ""
        );
        assert_eq!(handle(Some("@good_name".into())), "good_name");
        assert_eq!(handle(Some("<b>".into())), "");
    }
}
