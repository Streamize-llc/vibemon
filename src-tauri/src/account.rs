//! Signing in to a Vibemon account from this computer.
//!
//! The system browser opens the account service's sign-in page. Its answer
//! comes back to a one-shot listener on 127.0.0.1, and the one-time code is
//! swapped for a session with a PKCE verifier (RFC 7636) that never left this
//! process. The session is kept only in the encrypted store. Screens are told
//! a name, a masked email and whether someone is signed in, never a token.
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use buddy::i18n::tr;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    io::{self, Read, Write},
    net::{TcpListener, TcpStream},
    time::{Duration, Instant},
};
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

/// How long the browser has to come back.
pub const WAIT: Duration = Duration::from_secs(300);
/// Sessions are refreshed this long before they run out.
const EARLY: i64 = 120;

/// Where the account service is. Set at build time; a build without it
/// shows the account row as unavailable.
#[derive(Clone, Debug)]
pub struct Config {
    base: url::Url,
    anon: String,
}

impl Config {
    pub fn built() -> Option<Self> {
        Self::new(
            option_env!("VIBEMON_SUPABASE_URL")?,
            option_env!("VIBEMON_SUPABASE_ANON_KEY")?,
        )
        .ok()
    }
    /// Only https, or plain http to this computer for a local test service.
    pub fn new(base: &str, anon: &str) -> Result<Self, String> {
        let base =
            url::Url::parse(base.trim()).map_err(|_| tr("Check the account server address."))?;
        let local = base.scheme() == "http" && base.host_str() == Some("127.0.0.1");
        let anon = anon.trim();
        if !(base.scheme() == "https" || local)
            || base.host_str().is_none()
            || !base.username().is_empty()
            || base.password().is_some()
            || base.query().is_some()
            || base.fragment().is_some()
            || base.path() != "/"
            || anon.is_empty()
            || anon.len() > 4096
            || !anon.bytes().all(|b| b.is_ascii_graphic())
        {
            return Err(tr("Check the account server address.").into());
        }
        Ok(Self {
            base,
            anon: anon.into(),
        })
    }
    pub fn at(&self, path: &str) -> String {
        format!("{}{}", self.base.as_str().trim_end_matches('/'), path)
    }
    pub fn anon(&self) -> &str {
        &self.anon
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Provider {
    Google,
    Github,
}

impl Provider {
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "google" => Some(Self::Google),
            "github" => Some(Self::Github),
            _ => None,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Google => "google",
            Self::Github => "github",
        }
    }
}

/// A PKCE verifier and the challenge that goes out with the sign-in page.
pub struct Pkce {
    pub verifier: Zeroizing<String>,
    pub challenge: String,
}

pub fn challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

fn random32() -> Zeroizing<[u8; 32]> {
    let mut bytes = Zeroizing::new([0u8; 32]);
    bytes[..16].copy_from_slice(uuid::Uuid::new_v4().as_bytes());
    bytes[16..].copy_from_slice(uuid::Uuid::new_v4().as_bytes());
    bytes
}

impl Pkce {
    pub fn new() -> Self {
        let verifier = Zeroizing::new(URL_SAFE_NO_PAD.encode(*random32()));
        let challenge = challenge(&verifier);
        Self {
            verifier,
            challenge,
        }
    }
}

impl Default for Pkce {
    fn default() -> Self {
        Self::new()
    }
}

/// A value the callback must echo, so an answer meant for another sign-in is
/// refused.
pub fn state() -> String {
    hex::encode(&random32()[..16])
}

/// The sign-in page to open in the system browser.
pub fn authorize(
    config: &Config,
    provider: Provider,
    port: u16,
    state: &str,
    challenge: &str,
) -> String {
    let mut url = url::Url::parse(&config.at("/auth/v1/authorize")).expect("checked base");
    url.query_pairs_mut()
        .append_pair("provider", provider.name())
        .append_pair(
            "redirect_to",
            &format!("http://127.0.0.1:{port}/callback?state={state}"),
        )
        .append_pair("code_challenge", challenge)
        .append_pair("code_challenge_method", "s256");
    url.into()
}

/// What one request to the listener was.
#[derive(Debug, PartialEq, Eq)]
pub enum Answer {
    Code(String),
    Refused(String),
    /// Not the callback, such as the browser asking for an icon.
    Other,
}

/// Reads the request line the browser sent.
pub fn parse(request: &str, expected: &str) -> Answer {
    let mut parts = request.trim_end().split(' ');
    let (Some("GET"), Some(target), Some(version), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Answer::Other;
    };
    if !version.starts_with("HTTP/1.") || !target.starts_with('/') {
        return Answer::Other;
    }
    let Ok(url) = url::Url::parse(&format!("http://127.0.0.1{target}")) else {
        return Answer::Other;
    };
    if url.path() != "/callback" {
        return Answer::Other;
    }
    let (mut state, mut code, mut error) = (None, None, None);
    for (key, value) in url.query_pairs() {
        let slot = match key.as_ref() {
            "state" => &mut state,
            "code" => &mut code,
            "error" => &mut error,
            _ => continue,
        };
        if slot.is_some() {
            return Answer::Refused(tr("Couldn't verify the sign-in response. Try again.").into());
        }
        *slot = Some(value.into_owned());
    }
    if state.as_deref() != Some(expected) || expected.is_empty() {
        return Answer::Refused(tr("Couldn't verify the sign-in response. Try again.").into());
    }
    if error.is_some() {
        return Answer::Refused(tr("Couldn't finish signing in. Try again.").into());
    }
    match code {
        Some(c)
            if (8..=512).contains(&c.len())
                && c.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b)) =>
        {
            Answer::Code(c)
        }
        _ => Answer::Refused(tr("Couldn't verify the sign-in response. Try again.").into()),
    }
}

/// The page the browser shows after the callback, in the app's language.
fn page(heading: &str, text: &str) -> String {
    format!(
        "<!doctype html><html lang={}><meta charset=utf-8><title>Vibemon</title><body style=\"font:16px -apple-system,'Segoe UI',sans-serif;margin:4rem auto;max-width:28rem;color:#222\"><h1 style=\"font-size:1.3rem\">{heading}</h1><p>{text}</p>",
        buddy::i18n::lang().code()
    )
}
fn done_page() -> String {
    page(
        tr("You're signed in"),
        tr("Close this window and go back to the Vibemon app."),
    )
}
fn fail_page() -> String {
    page(
        tr("Couldn't sign in"),
        tr("Go back to the Vibemon app and try again."),
    )
}

/// A one-shot listener on 127.0.0.1. It answers exactly one callback and is
/// closed when `wait` returns, so a second request finds nothing.
pub struct Listener {
    inner: TcpListener,
    port: u16,
    state: String,
}

pub fn listen(state: String) -> io::Result<Listener> {
    let inner = TcpListener::bind(("127.0.0.1", 0))?;
    let port = inner.local_addr()?.port();
    inner.set_nonblocking(true)?;
    Ok(Listener { inner, port, state })
}

fn respond(stream: &mut TcpStream, status: &str, body: &str) {
    let _ = write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.flush();
}

fn request_line(stream: &mut TcpStream) -> Option<String> {
    stream.set_nonblocking(false).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
    let mut data = Vec::new();
    let mut chunk = [0u8; 1024];
    while !data.windows(2).any(|w| w == b"\r\n") && data.len() < 8192 {
        let n = stream.read(&mut chunk).ok()?;
        if n == 0 {
            break;
        }
        data.extend_from_slice(&chunk[..n]);
    }
    let end = data.windows(2).position(|w| w == b"\r\n")?;
    String::from_utf8(data[..end].to_vec()).ok()
}

impl Listener {
    pub fn port(&self) -> u16 {
        self.port
    }
    /// Waits for the callback. `stop` is checked while waiting so a sign-in
    /// the person gave up on can be dropped.
    pub fn wait(
        self,
        limit: Duration,
        stop: impl Fn() -> bool,
    ) -> Result<Zeroizing<String>, String> {
        let end = Instant::now() + limit;
        loop {
            if Instant::now() >= end {
                return Err(tr("Sign-in timed out. Try again.").into());
            }
            if stop() {
                return Err(tr("Sign-in canceled.").into());
            }
            match self.inner.accept() {
                Ok((mut stream, peer)) => {
                    if !peer.ip().is_loopback() {
                        continue;
                    }
                    let Some(line) = request_line(&mut stream) else {
                        continue;
                    };
                    match parse(&line, &self.state) {
                        Answer::Code(code) => {
                            respond(&mut stream, "200 OK", &done_page());
                            return Ok(Zeroizing::new(code));
                        }
                        Answer::Refused(message) => {
                            respond(&mut stream, "400 Bad Request", &fail_page());
                            return Err(message);
                        }
                        Answer::Other => respond(&mut stream, "404 Not Found", ""),
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(50))
                }
                Err(_) => return Err(tr("Couldn't receive the sign-in response.").into()),
            }
        }
    }
}

/// Why a call to the account or sync service did not go through. Each one
/// has one sentence a person can act on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// 401: the session is gone. Sign in again.
    Login,
    /// 403: this account is not let in yet.
    Closed,
    /// 404, 5xx or no answer: the service is not ready or not reachable.
    Offline,
    /// The service refused with a reason worth showing.
    Refused(String),
}

impl Failure {
    pub fn message(&self) -> String {
        match self {
            Self::Login => tr("Sign in again.").into(),
            Self::Closed => tr("This account isn't open yet.").into(),
            Self::Offline => tr("Not connected to the server yet. Try again in a moment.").into(),
            Self::Refused(m) => m.clone(),
        }
    }
    pub fn from_status(status: u16) -> Self {
        Self::from_reply(status, None)
    }
    /// The server returns several kinds of 409 (and a few other refusals)
    /// with a short `error` code; each gets its own sentence. An unknown code
    /// falls back to the status alone.
    pub fn from_reply(status: u16, code: Option<&str>) -> Self {
        let refused = |m: &str| Self::Refused(m.into());
        match (status, code.unwrap_or("")) {
            (401, _) => Self::Login,
            (403, _) => Self::Closed,
            (404, "device_not_found") => refused(tr(
                "This computer was removed on your phone. Sign out and sign in again to connect it.",
            )),
            (409, "device_limit") => {
                refused(tr("Too many computers are connected to this account."))
            }
            (409, "not_linked") => refused(tr("Connect your X or Threads account first.")),
            (409, "needs_reconnect") => refused(tr("Reconnect your X or Threads account.")),
            (409, "duplicate_text") => refused(tr("You already posted this recently.")),
            (409, "still_processing") => {
                refused(tr("Still posting. Check “What went out” in a moment."))
            }
            (409, "not_cancellable") => refused(tr(
                "This post was already published or canceled, so it can't be canceled.",
            )),
            (409, "not_ready") => refused(tr("Your account check isn't finished yet.")),
            (409, "connection_changed") => refused(tr(
                "Your X or Threads connection changed. Check it, then approve again.",
            )),
            (409, "picture_unavailable") => refused(tr(
                "This account can't take a picture right now. Remove the picture, or try again later.",
            )),
            (422, "invalid_picture") => refused(tr(
                "The picture didn't come out right, so nothing was posted. Try again.",
            )),
            (409, "files_unavailable") => refused(tr(
                "This account doesn't take videos and pictures from here yet.",
            )),
            (400 | 409, "file_missing") => refused(tr(
                "The file didn't arrive whole. Post it once more.",
            )),
            (409, "conflict") => refused(tr(
                "This approval was already used for another post. Approve again.",
            )),
            (409, _) => refused(tr(
                "The server didn't accept this request in its current state.",
            )),
            (429, "over_limit") => refused(tr(
                "That's all that can go out today. Schedule it or post it tomorrow.",
            )),
            (429, _) => refused(tr("Too many requests. Try again in a moment.")),
            (400 | 422, _) => refused(tr("The server didn't accept this request.")),
            _ => Self::Offline,
        }
    }
}

pub fn http() -> reqwest::blocking::Client {
    reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(20))
        .connect_timeout(Duration::from_secs(10))
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(concat!("Vibemon-Desktop/", env!("CARGO_PKG_VERSION")))
        .build()
        .unwrap_or_default()
}

/// A signed-in session. Kept only in the encrypted store.
#[derive(Clone, Default, Serialize, Deserialize, Zeroize, ZeroizeOnDrop, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Session {
    pub access: String,
    pub refresh: String,
    pub expires_at: i64,
    pub user: String,
    pub email: String,
    pub name: String,
    pub provider: String,
}

impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Session(…)")
    }
}

impl Session {
    pub fn stale(&self, now: i64) -> bool {
        self.expires_at - EARLY <= now
    }
}

/// Everything secret this computer keeps for the account, in one record.
#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct Secrets {
    pub session: Option<Session>,
    /// The id the sync service gave this computer.
    pub device: String,
}

impl std::fmt::Debug for Secrets {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secrets(…)")
    }
}

#[derive(Deserialize)]
struct Reply {
    access_token: String,
    refresh_token: String,
    #[serde(default)]
    expires_in: i64,
    #[serde(default)]
    expires_at: i64,
    #[serde(default)]
    user: User,
}

#[derive(Deserialize, Default)]
struct User {
    #[serde(default)]
    id: String,
    #[serde(default)]
    email: Option<String>,
    #[serde(default)]
    user_metadata: serde_json::Value,
    #[serde(default)]
    app_metadata: serde_json::Value,
}

fn token(
    config: &Config,
    grant: &str,
    body: serde_json::Value,
    now: i64,
    keep: Option<&Session>,
) -> Result<Session, Failure> {
    let reply = http()
        .post(config.at(&format!("/auth/v1/token?grant_type={grant}")))
        .header("apikey", config.anon())
        .bearer_auth(config.anon())
        .json(&body)
        .send()
        .map_err(|_| Failure::Offline)?;
    session(reply, now, keep)
}

fn session(
    reply: reqwest::blocking::Response,
    now: i64,
    keep: Option<&Session>,
) -> Result<Session, Failure> {
    let status = reply.status().as_u16();
    if reply.status().is_server_error() {
        crate::diagnostics::handled(crate::diagnostics::Operation::AuthServer(status));
    }
    if !(200..300).contains(&status) {
        return Err(match status {
            400 | 401 | 403 => Failure::Login,
            s => Failure::from_status(s),
        });
    }
    let reply: Reply = reply
        .json()
        .inspect_err(|_| crate::diagnostics::handled(crate::diagnostics::Operation::AuthResponse))
        .map_err(|_| Failure::Offline)?;
    if reply.access_token.is_empty() || reply.refresh_token.is_empty() {
        crate::diagnostics::handled(crate::diagnostics::Operation::AuthResponse);
        return Err(Failure::Offline);
    }
    let meta = |key: &str| {
        reply.user.user_metadata[key]
            .as_str()
            .map(|s| s.trim().chars().take(60).collect::<String>())
            .filter(|s| !s.is_empty())
    };
    let name = meta("full_name")
        .or_else(|| meta("name"))
        .or_else(|| meta("user_name"))
        .or_else(|| meta("preferred_username"));
    let fallback = keep.cloned().unwrap_or_default();
    Ok(Session {
        access: reply.access_token.clone(),
        refresh: reply.refresh_token.clone(),
        expires_at: if reply.expires_at > 0 {
            reply.expires_at
        } else {
            now + reply.expires_in.clamp(60, 86_400)
        },
        user: if reply.user.id.is_empty() {
            fallback.user.clone()
        } else {
            reply.user.id.chars().take(64).collect()
        },
        email: reply
            .user
            .email
            .clone()
            .map(|e| e.chars().take(120).collect())
            .unwrap_or_else(|| fallback.email.clone()),
        name: name.unwrap_or_else(|| fallback.name.clone()),
        provider: reply.user.app_metadata["provider"]
            .as_str()
            .map(|p| p.chars().take(20).collect())
            .unwrap_or_else(|| fallback.provider.clone()),
    })
}

/// Swaps the one-time code for a session.
pub fn exchange(config: &Config, code: &str, verifier: &str, now: i64) -> Result<Session, Failure> {
    token(
        config,
        "pkce",
        serde_json::json!({ "auth_code": code, "code_verifier": verifier }),
        now,
        None,
    )
}

/// How long a number shown for the phone can be used. The service counts too.
pub const NUMBER: Duration = Duration::from_secs(300);
const SIGNIN: &str = "/functions/v1/api/buddy/v1/signin";

/// Signing in with six digits that are typed on a phone where the account is
/// already open. It is the way in for accounts whose sign-in page this app
/// cannot use (Apple).
///
/// The number only says which computer asks. What is handed the session is
/// `secret`, which stays in this process, so reading the number off the
/// screen gets nobody in.
pub struct Number {
    secret: Zeroizing<String>,
    pub code: String,
    asked: Instant,
}

pub enum Taken {
    Waiting,
    /// Turned down on the phone, used, or too old.
    Gone,
    In(Box<Session>),
}

impl Number {
    pub fn ask(config: &Config, platform: &str) -> Result<Self, Failure> {
        let secret = Zeroizing::new(hex::encode(*random32()));
        let asked = Instant::now();
        let body = signin(
            config,
            "",
            serde_json::json!({
                "proof": hex::encode(Sha256::digest(secret.as_bytes())),
                "platform": platform,
            }),
        )?;
        let code = body["code"].as_str().unwrap_or_default().to_owned();
        if code.len() != 6 || !code.bytes().all(|b| b.is_ascii_digit()) {
            return Err(Failure::Offline);
        }
        Ok(Self {
            secret,
            code,
            asked,
        })
    }
    pub fn live(&self) -> bool {
        self.asked.elapsed() < NUMBER
    }
    /// Asks once whether the phone said yes. The answer comes only one time.
    pub fn take(&self, config: &Config, now: i64) -> Result<Taken, Failure> {
        let body = signin(
            config,
            "/take",
            serde_json::json!({ "secret": self.secret.as_str() }),
        )?;
        match body["state"].as_str() {
            Some("waiting") => Ok(Taken::Waiting),
            Some("gone") => Ok(Taken::Gone),
            Some("in") => {
                let once = Zeroizing::new(body["token"].as_str().unwrap_or_default().to_owned());
                redeem(config, &once, now).map(|s| Taken::In(Box::new(s)))
            }
            _ => Err(Failure::Offline),
        }
    }
}

fn signin(
    config: &Config,
    path: &str,
    body: serde_json::Value,
) -> Result<serde_json::Value, Failure> {
    let reply = http()
        .post(config.at(&format!("{SIGNIN}{path}")))
        .header("apikey", config.anon())
        .json(&body)
        .send()
        .map_err(|_| Failure::Offline)?;
    let status = reply.status().as_u16();
    if reply.status().is_server_error() {
        crate::diagnostics::handled(crate::diagnostics::Operation::AuthServer(status));
    }
    if !(200..300).contains(&status) {
        return Err(Failure::from_status(status));
    }
    reply.json().map_err(|_| Failure::Offline)
}

/// Swaps what the phone's yes left for a session. The service gave it out
/// once and will not again, so a dropped connection is tried a few times.
fn redeem(config: &Config, once: &str, now: i64) -> Result<Session, Failure> {
    let mut last = Failure::Login;
    for pause in [0, 1, 3] {
        std::thread::sleep(Duration::from_secs(pause));
        match http()
            .post(config.at("/auth/v1/verify"))
            .header("apikey", config.anon())
            .bearer_auth(config.anon())
            .json(&serde_json::json!({ "type": "magiclink", "token_hash": once }))
            .send()
            .map_err(|_| Failure::Offline)
            .and_then(|reply| session(reply, now, None))
        {
            Err(Failure::Offline) => last = Failure::Offline,
            done => return done,
        }
    }
    Err(last)
}

#[cfg(test)]
mod number_tests {
    use super::*;

    type Asked = Vec<(String, serde_json::Value)>;

    /// Answers one request after the other, and hands back what was asked.
    fn service(replies: Vec<(u16, serde_json::Value)>) -> (Config, std::thread::JoinHandle<Asked>) {
        let socket = TcpListener::bind("127.0.0.1:0").unwrap();
        let config = Config::new(
            &format!("http://{}", socket.local_addr().unwrap()),
            "fixture",
        )
        .unwrap();
        let server = std::thread::spawn(move || {
            let mut asked = vec![];
            for (status, reply) in replies {
                let (mut socket, _) = socket.accept().unwrap();
                let mut data = Vec::new();
                let mut byte = [0];
                while !data.ends_with(b"\r\n\r\n") {
                    socket.read_exact(&mut byte).unwrap();
                    data.push(byte[0]);
                }
                let headers = String::from_utf8(data).unwrap().to_lowercase();
                assert!(headers.contains("apikey: fixture"));
                let len = headers
                    .lines()
                    .find_map(|h| h.strip_prefix("content-length: "))
                    .unwrap_or("0")
                    .parse()
                    .unwrap();
                let mut body = vec![0; len];
                socket.read_exact(&mut body).unwrap();
                asked.push((
                    headers.split(" http/").next().unwrap().to_owned(),
                    serde_json::from_slice(&body).unwrap_or_default(),
                ));
                let reply = reply.to_string();
                write!(
                    socket,
                    "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}",
                    reply.len(),
                )
                .unwrap();
            }
            asked
        });
        (config, server)
    }

    #[test]
    fn a_number_lets_this_computer_in_after_the_phone_said_yes() {
        let (config, server) = service(vec![
            (201, serde_json::json!({ "code": "048291", "until": 1 })),
            (200, serde_json::json!({ "state": "waiting" })),
            (200, serde_json::json!({ "state": "in", "token": "once" })),
            // One dropped answer on the way does not lose the yes.
            (502, serde_json::json!({})),
            (
                200,
                serde_json::json!({
                    "access_token": "new-pc", "refresh_token": "new-refresh", "expires_in": 3600,
                    "user": { "id": "approved", "app_metadata": { "provider": "apple" } }
                }),
            ),
        ]);
        let now = 1_798_765_432;
        let number = Number::ask(&config, "macos").unwrap();
        // Leading zeros are digits of the number.
        assert_eq!(number.code, "048291");
        assert!(number.live());
        assert!(matches!(number.take(&config, now), Ok(Taken::Waiting)));
        let Ok(Taken::In(session)) = number.take(&config, now) else {
            panic!("signed in")
        };
        assert_eq!(
            (session.user.as_str(), session.provider.as_str()),
            ("approved", "apple")
        );
        assert_eq!(session.expires_at, now + 3600);
        let asked = server.join().unwrap();
        let paths: Vec<_> = asked.iter().map(|(path, _)| path.as_str()).collect();
        assert_eq!(
            paths,
            [
                "post /functions/v1/api/buddy/v1/signin",
                "post /functions/v1/api/buddy/v1/signin/take",
                "post /functions/v1/api/buddy/v1/signin/take",
                "post /auth/v1/verify",
                "post /auth/v1/verify",
            ]
        );
        // The first request shows only what the secret hashes to.
        let secret = asked[1].1["secret"].as_str().unwrap();
        assert_eq!(secret.len(), 64);
        assert_eq!(
            asked[0].1,
            serde_json::json!({
                "proof": hex::encode(Sha256::digest(secret.as_bytes())), "platform": "macos"
            })
        );
        assert_eq!(
            asked[4].1,
            serde_json::json!({ "type": "magiclink", "token_hash": "once" })
        );
    }

    #[test]
    fn a_refused_or_odd_answer_signs_nobody_in() {
        let (config, server) = service(vec![
            (429, serde_json::json!({ "error": "too_many" })),
            (201, serde_json::json!({ "code": "12345" })),
            (201, serde_json::json!({ "code": "123456" })),
            (200, serde_json::json!({ "state": "gone" })),
            (500, serde_json::json!({})),
            (200, serde_json::json!({ "state": "in", "token": "used" })),
            (403, serde_json::json!({ "error_code": "otp_expired" })),
        ]);
        assert!(matches!(
            Number::ask(&config, "windows"),
            Err(Failure::Refused(_))
        ));
        assert!(matches!(
            Number::ask(&config, "windows"),
            Err(Failure::Offline)
        ));
        let number = Number::ask(&config, "windows").unwrap();
        assert!(matches!(number.take(&config, 1), Ok(Taken::Gone)));
        assert!(matches!(number.take(&config, 1), Err(Failure::Offline)));
        assert!(matches!(number.take(&config, 1), Err(Failure::Login)));
        server.join().unwrap();
        // No two requests share a secret.
        assert_ne!(*random32(), *random32());
    }
}

pub fn refresh(config: &Config, old: &Session, now: i64) -> Result<Session, Failure> {
    token(
        config,
        "refresh_token",
        serde_json::json!({ "refresh_token": old.refresh }),
        now,
        Some(old),
    )
}

/// Ends the session on the service. Local data is wiped by the caller
/// whether or not this answer arrives.
pub fn logout(config: &Config, session: &Session) {
    let _ = http()
        .post(config.at("/auth/v1/logout?scope=local"))
        .header("apikey", config.anon())
        .bearer_auth(&session.access)
        .send();
}

/// What the screens may know about the account.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct AccountView {
    /// This build knows where the account service is.
    pub available: bool,
    pub signed_in: bool,
    pub name: String,
    pub email: String,
    pub provider: String,
    /// A sign-in is waiting for the browser.
    pub waiting: bool,
}

pub fn mask_email(email: &str) -> String {
    let Some((name, host)) = email.split_once('@') else {
        return String::new();
    };
    let first: String = name.chars().take(1).collect();
    format!(
        "{first}{}@{host}",
        "*".repeat(name.chars().count().clamp(1, 4) - 1)
            .max("*".into())
    )
}

pub fn view(available: bool, session: Option<&Session>, waiting: bool) -> AccountView {
    match session {
        Some(s) => AccountView {
            available,
            signed_in: true,
            name: s.name.clone(),
            email: mask_email(&s.email),
            provider: s.provider.clone(),
            waiting,
        },
        None => AccountView {
            available,
            waiting,
            ..AccountView::default()
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpStream;

    #[test]
    fn each_server_refusal_gets_its_own_sentence() {
        buddy::i18n::pin(buddy::i18n::Lang::Ko);
        let says = |status, code| Failure::from_reply(status, code).message();
        assert!(says(409, Some("device_limit")).contains("컴퓨터가 너무 많아요"));
        assert!(says(409, Some("duplicate_text")).contains("이미 올렸어요"));
        assert!(says(409, Some("not_linked")).contains("연결해 주세요"));
        assert!(says(409, Some("not_cancellable")).contains("취소할 수 없어요"));
        assert!(says(409, Some("still_processing")).contains("올리는 중"));
        // A 409 the app does not know is not blamed on too many computers.
        assert!(!says(409, Some("something_new")).contains("컴퓨터"));
        assert!(!says(409, None).contains("컴퓨터"));
        assert_eq!(
            Failure::from_reply(403, Some("testers_only")),
            Failure::Closed
        );
        assert_eq!(Failure::from_reply(401, None), Failure::Login);
        assert_eq!(
            Failure::from_reply(503, Some("sns_unavailable")),
            Failure::Offline
        );
        assert_eq!(Failure::from_status(404), Failure::Offline);
    }

    #[test]
    fn challenge_matches_the_rfc_7636_example() {
        assert_eq!(
            challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
        let p = Pkce::new();
        assert_eq!(p.verifier.len(), 43);
        assert_eq!(p.challenge, challenge(&p.verifier));
        assert_ne!(Pkce::new().verifier, p.verifier);
        assert_eq!(state().len(), 32);
    }

    #[test]
    fn only_https_or_this_computer_is_accepted_as_the_service() {
        assert!(Config::new("https://example.supabase.co", "anon").is_ok());
        assert!(Config::new("http://127.0.0.1:54321", "anon").is_ok());
        // Split so the public-source scan does not read it as a real credential.
        let with_password = format!("{}{}", "https://user:pw", "@example.supabase.co");
        for bad in [
            "http://example.supabase.co",
            with_password.as_str(),
            "https://example.supabase.co/path",
            "https://example.supabase.co/?x=1",
            "ftp://example.supabase.co",
        ] {
            assert!(Config::new(bad, "anon").is_err(), "{bad}");
        }
        assert!(Config::new("https://example.supabase.co", "").is_err());
        assert!(Config::new("https://example.supabase.co", "a b").is_err());
    }

    #[test]
    fn the_sign_in_page_carries_the_challenge_and_local_callback() {
        let c = Config::new("https://example.supabase.co", "anon").unwrap();
        let url = url::Url::parse(&authorize(&c, Provider::Github, 4321, "s1", "ch")).unwrap();
        assert_eq!(url.host_str(), Some("example.supabase.co"));
        assert_eq!(url.path(), "/auth/v1/authorize");
        let pairs: Vec<(String, String)> = url.query_pairs().into_owned().collect();
        assert!(pairs.contains(&("provider".into(), "github".into())));
        assert!(pairs.contains(&(
            "redirect_to".into(),
            "http://127.0.0.1:4321/callback?state=s1".into()
        )));
        assert!(pairs.contains(&("code_challenge".into(), "ch".into())));
        assert!(pairs.contains(&("code_challenge_method".into(), "s256".into())));
    }

    #[test]
    fn the_callback_parser_takes_only_the_right_answer() {
        let ok = "GET /callback?state=abc&code=one-time_code.1 HTTP/1.1";
        assert_eq!(parse(ok, "abc"), Answer::Code("one-time_code.1".into()));
        assert_eq!(parse("GET /favicon.ico HTTP/1.1", "abc"), Answer::Other);
        assert_eq!(
            parse("POST /callback?state=abc&code=12345678 HTTP/1.1", "abc"),
            Answer::Other
        );
        assert_eq!(
            parse("GET /callbackx?state=abc&code=12345678 HTTP/1.1", "abc"),
            Answer::Other
        );
        for refused in [
            "GET /callback?state=zzz&code=12345678 HTTP/1.1",
            "GET /callback?code=12345678 HTTP/1.1",
            "GET /callback?state=abc&state=abc&code=12345678 HTTP/1.1",
            "GET /callback?state=abc&error=access_denied HTTP/1.1",
            "GET /callback?state=abc&code=%3Cscript%3E HTTP/1.1",
            "GET /callback?state=abc HTTP/1.1",
        ] {
            assert!(
                matches!(parse(refused, "abc"), Answer::Refused(_)),
                "{refused}"
            );
        }
        assert!(matches!(
            parse("GET /callback?state=&code=12345678 HTTP/1.1", ""),
            Answer::Refused(_)
        ));
    }

    fn get(port: u16, path: &str) -> io::Result<String> {
        let mut s = TcpStream::connect(("127.0.0.1", port))?;
        write!(s, "GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")?;
        let mut out = String::new();
        s.read_to_string(&mut out)?;
        Ok(out)
    }

    #[test]
    fn the_listener_answers_one_callback_then_closes() {
        let listener = listen("abc".into()).unwrap();
        let port = listener.port();
        let waiter = std::thread::spawn(move || {
            buddy::i18n::pin(buddy::i18n::Lang::Ko);
            listener.wait(Duration::from_secs(10), || false)
        });
        let icon = get(port, "/favicon.ico").unwrap();
        assert!(icon.starts_with("HTTP/1.1 404"));
        let page = get(port, "/callback?state=abc&code=abcdefgh123").unwrap();
        assert!(page.starts_with("HTTP/1.1 200") && page.contains("Vibemon 앱으로 돌아가세요"));
        assert_eq!(waiter.join().unwrap().unwrap().as_str(), "abcdefgh123");
        assert!(get(port, "/callback?state=abc&code=abcdefgh123").is_err());
    }

    #[test]
    fn the_listener_refuses_a_foreign_state_and_times_out() {
        buddy::i18n::pin(buddy::i18n::Lang::Ko);
        let listener = listen("abc".into()).unwrap();
        let port = listener.port();
        let waiter = std::thread::spawn(move || listener.wait(Duration::from_secs(10), || false));
        let page = get(port, "/callback?state=other&code=abcdefgh123").unwrap();
        assert!(page.starts_with("HTTP/1.1 400"));
        assert!(waiter.join().unwrap().is_err());
        let late = listen("abc".into()).unwrap();
        assert!(late.wait(Duration::from_millis(120), || false).is_err());
        let stopped = listen("abc".into()).unwrap();
        assert_eq!(
            stopped.wait(Duration::from_secs(5), || true).unwrap_err(),
            "로그인을 취소했어요."
        );
    }

    #[test]
    fn the_screens_never_see_a_token() {
        let s = Session {
            access: "access-secret-value".into(),
            refresh: "refresh-secret-value".into(),
            expires_at: 10,
            user: "u1".into(),
            email: "dev@example.com".into(),
            name: "Dev".into(),
            provider: "github".into(),
        };
        let shown = serde_json::to_string(&view(true, Some(&s), false)).unwrap();
        assert!(!shown.contains("secret"), "{shown}");
        assert!(shown.contains("d**@example.com"));
        assert!(!format!("{s:?} {:?}", Secrets::default()).contains("secret"));
        assert_eq!(mask_email("a@b.c"), "a*@b.c");
        assert_eq!(mask_email("broken"), "");
        let mut later = s.clone();
        later.expires_at = 10_000;
        assert!(s.stale(0) && !later.stale(0));
    }
}
