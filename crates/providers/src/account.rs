//! VibeMon sign-in via Supabase Auth and the system browser. No webview OAuth,
//! provider cookies or local coding-tool authentication files.
use base64::{engine::general_purpose::URL_SAFE_NO_PAD as URL, Engine};
use crew_core::{require, Result};
use rand::{rngs::OsRng, RngCore};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{net::Ipv4Addr, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    time::timeout,
};
use url::Url;
use zeroize::{Zeroize, Zeroizing};
pub const OFF: &str = "Social accounts are off in this build";
pub const AUTH: &str = "Sign in to VibeMon again";
const AUTH_TIMEOUT: u64 = 180;
pub(crate) fn random() -> String {
    let mut bytes = [0; 32];
    OsRng.fill_bytes(&mut bytes);
    hex::encode(bytes)
}
#[derive(Clone)]
pub struct Config {
    pub(crate) supabase: Url,
    pub(crate) tellscene: Url,
    pub(crate) publishable: String,
}
fn origin(raw: &str) -> Result<Url> {
    let u = Url::parse(raw).map_err(|_| OFF)?;
    require(
        u.scheme() == "https"
            && u.has_host()
            && u.username().is_empty()
            && u.password().is_none()
            && u.path() == "/"
            && u.port().is_none()
            && u.query().is_none()
            && u.fragment().is_none(),
        OFF,
    )?;
    Ok(u)
}
impl Config {
    pub fn enabled() -> bool {
        Self::read().is_ok()
    }
    pub fn read() -> Result<Self> {
        let supabase = origin(option_env!("CREW_SUPABASE_ORIGIN").ok_or(OFF)?)?;
        let tellscene = origin(option_env!("CREW_TELLSCENE_ORIGIN").ok_or(OFF)?)?;
        let publishable = option_env!("CREW_SUPABASE_PUBLISHABLE_KEY")
            .ok_or(OFF)?
            .to_string();
        require(
            publishable.starts_with("sb_publishable_")
                && publishable.len() >= 24
                && publishable.len() < 512
                && publishable
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
                && supabase != tellscene,
            OFF,
        )?;
        Ok(Self {
            supabase,
            tellscene,
            publishable,
        })
    }
    pub fn consent_url(&self, value: &str) -> Result<Url> {
        let u = Url::parse(value).map_err(|_| "Reopen Tellscene")?;
        require(
            u.origin() == self.tellscene.origin()
                && u.username().is_empty()
                && u.password().is_none()
                && u.path() == "/vibemon/connect"
                && u.query().is_none()
                && u.fragment().is_some_and(crew_core::opaque),
            "Unexpected consent destination",
        )?;
        Ok(u)
    }
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Login {
    pub(crate) access: String,
    refresh: String,
    pub expires: i64,
    pub(crate) device: String,
    pub subject: String,
}
impl Drop for Login {
    fn drop(&mut self) {
        self.access.zeroize();
        self.refresh.zeroize();
        self.device.zeroize();
        self.subject.zeroize()
    }
}
#[derive(Deserialize)]
struct SessionReply {
    access_token: String,
    refresh_token: String,
    expires_in: i64,
    user: User,
}
#[derive(Deserialize)]
struct User {
    id: String,
}
pub(crate) fn client() -> Result<reqwest::Client> {
    reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(50))
        .build()
        .map_err(|_| "Secure connection unavailable".into())
}
pub(crate) async fn json<T: DeserializeOwned>(
    mut response: reqwest::Response,
    max: usize,
) -> Result<T> {
    let msg = "Check the service response";
    require(response.content_length().unwrap_or(0) <= max as u64, msg)?;
    let mut bytes = Zeroizing::new(Vec::new());
    while let Some(chunk) = response.chunk().await.map_err(|_| msg)? {
        require(bytes.len() + chunk.len() <= max, msg)?;
        bytes.extend_from_slice(&chunk)
    }
    serde_json::from_slice(&bytes).map_err(|_| msg.into())
}
pub struct Authorization {
    listener: TcpListener,
    nonce: String,
    port: u16,
    verifier: Zeroizing<String>,
}
impl Authorization {
    pub async fn begin(config: &Config) -> Result<(Self, Url)> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .await
            .map_err(|_| "Check local browser access")?;
        let port = listener.local_addr().map_err(|_| AUTH)?.port();
        let nonce = random();
        let mut secret = [0; 48];
        OsRng.fill_bytes(&mut secret);
        let verifier = Zeroizing::new(URL.encode(secret));
        secret.zeroize();
        let challenge = URL.encode(Sha256::digest(verifier.as_bytes()));
        let redirect = format!("http://127.0.0.1:{port}/auth/callback/{nonce}");
        let mut browser = config
            .supabase
            .join("/auth/v1/authorize")
            .map_err(|_| OFF)?;
        browser
            .query_pairs_mut()
            .append_pair("provider", "google")
            .append_pair("redirect_to", &redirect)
            .append_pair("code_challenge", &challenge)
            .append_pair("code_challenge_method", "s256");
        Ok((
            Self {
                listener,
                nonce,
                port,
                verifier,
            },
            browser,
        ))
    }
    async fn receive(&self, stream: &mut TcpStream) -> Result<String> {
        let mut raw = Zeroizing::new(vec![0; 8192]);
        let mut pos = 0;
        loop {
            let count = stream.read(&mut raw[pos..]).await.map_err(|_| AUTH)?;
            require(count != 0, AUTH)?;
            pos += count;
            if raw[..pos].windows(4).any(|v| v == b"\r\n\r\n") {
                break;
            }
            require(pos < 8192, AUTH)?;
        }
        let text = std::str::from_utf8(&raw[..pos]).map_err(|_| AUTH)?;
        let code = parse_request(text, self.port, &self.nonce)?;
        let body = "The code was returned to VibeMon. Go back to the app to check your sign-in.";
        let reply=format!("HTTP/1.1 200 OK\r\nCache-Control: no-store\r\nConnection: close\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Security-Policy: default-src 'none'\r\nReferrer-Policy: no-referrer\r\nContent-Length: {}\r\n\r\n{body}",body.len());
        let _ = stream.write_all(reply.as_bytes()).await;
        Ok(code)
    }
    async fn receive_once(self) -> Result<(Zeroizing<String>, Zeroizing<String>)> {
        let code = timeout(Duration::from_secs(AUTH_TIMEOUT), async {
            for _ in 0..16 {
                let (mut stream, remote) = self.listener.accept().await.map_err(|_| AUTH)?;
                if remote.ip().is_loopback() {
                    if let Ok(Ok(auth)) =
                        timeout(Duration::from_secs(2), self.receive(&mut stream)).await
                    {
                        return Ok::<_, String>(Zeroizing::new(auth));
                    }
                }
            }
            Err(AUTH.into())
        })
        .await
        .map_err(|_| "Sign-in timed out")??;
        // Do not leave the callback port open during the remote exchange.
        drop(self.listener);
        Ok((code, self.verifier))
    }
    pub async fn finish(self, config: &Config) -> Result<Login> {
        let (code, verifier) = self.receive_once().await?;
        let body = serde_json::json!({"auth_code":code.as_str(),"code_verifier":verifier.as_str()});
        exchange(config, "pkce", body, random()).await
    }
}
fn parse_request(text: &str, port: u16, nonce: &str) -> Result<String> {
    let mut lines = text.split("\r\n");
    let request = lines
        .next()
        .and_then(|s| s.strip_prefix("GET "))
        .and_then(|s| s.strip_suffix(" HTTP/1.1"))
        .ok_or(AUTH)?;
    require(
        request.starts_with(&format!("/auth/callback/{nonce}?")) && !request.contains('#'),
        AUTH,
    )?;
    let hosts = lines
        .take_while(|s| !s.is_empty())
        .filter_map(|s| s.split_once(':'))
        .filter(|(k, _)| k.eq_ignore_ascii_case("host"))
        .map(|(_, v)| v.trim())
        .collect::<Vec<_>>();
    require(
        hosts.len() == 1 && hosts[0] == format!("127.0.0.1:{port}"),
        AUTH,
    )?;
    let query = request.split_once('?').ok_or(AUTH)?.1;
    let params: Vec<_> = url::form_urlencoded::parse(query.as_bytes()).collect();
    require(
        params.len() == 1
            && params[0].0 == "code"
            && (16..=512).contains(&params[0].1.len())
            && params[0]
                .1
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_' | b'.')),
        AUTH,
    )?;
    Ok(params[0].1.to_string())
}
async fn exchange(
    config: &Config,
    grant: &str,
    body: serde_json::Value,
    device: String,
) -> Result<Login> {
    let res = client()?
        .post(config.supabase.join("/auth/v1/token").map_err(|_| OFF)?)
        .query(&[("grant_type", grant)])
        .header("apikey", &config.publishable)
        .json(&body)
        .send()
        .await
        .map_err(|_| AUTH)?;
    require(res.status().is_success(), AUTH)?;
    let payload: SessionReply = json(res, 65536).await?;
    let uid = uuid::Uuid::parse_str(&payload.user.id).map_err(|_| AUTH)?;
    require(
        (60..=86400).contains(&payload.expires_in)
            && payload.access_token.len() <= 8192
            && !payload.refresh_token.is_empty(),
        AUTH,
    )?;
    Ok(Login {
        access: payload.access_token,
        refresh: payload.refresh_token,
        device,
        expires: jiff::Timestamp::now().as_millisecond() + payload.expires_in * 1000,
        subject: crew_core::key(&["workspace", uid.as_hyphenated().to_string().as_str()]),
    })
}
impl Login {
    pub async fn renew(&self, cfg: &Config) -> Result<Self> {
        let next = exchange(
            cfg,
            "refresh_token",
            serde_json::json!({"refresh_token":&self.refresh}),
            self.device.clone(),
        )
        .await?;
        require(next.subject == self.subject, AUTH)?;
        Ok(next)
    }
    pub async fn logout(&self, cfg: &Config) -> Result<()> {
        let res = client()?
            .post(
                cfg.supabase
                    .join("/auth/v1/logout?scope=local")
                    .map_err(|_| OFF)?,
            )
            .header("apikey", &cfg.publishable)
            .bearer_auth(&self.access)
            .send()
            .await
            .map_err(|_| AUTH)?;
        require(res.status().is_success(), AUTH)
    }
    pub fn same(&self, other: &Self) -> bool {
        self.device == other.device && self.subject == other.subject
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn loopback_is_one_time_local_and_bound() {
        let cfg = Config {
            supabase: origin("https://example.invalid").unwrap(),
            tellscene: origin("https://consent.invalid").unwrap(),
            publishable: "test".into(),
        };
        let (attempt, url) = Authorization::begin(&cfg).await.unwrap();
        assert!(
            url.as_str().contains("code_challenge_method=s256")
                && !url.as_str().contains(attempt.verifier.as_str())
        );
        let path = format!("/auth/callback/{}?code=0123456789abcdef", &attempt.nonce);
        let host = format!("127.0.0.1:{}", attempt.port);
        let req = format!("GET {path} HTTP/1.1\r\nHost: {host}\r\n\r\n");
        let parse = |r: &str| parse_request(r, attempt.port, &attempt.nonce);
        for bad in [
            req.replace("GET", "POST"),
            req.replace(&host, "foreign.invalid"),
            req.replace(&attempt.nonce, "wrong"),
            req.replace("0123456789abcdef", "abcdef&code=test"),
            req.replace("Host:", &format!("Host: {host}\r\nHost:")),
        ] {
            assert!(parse(&bad).is_err())
        }
        let mut client = TcpStream::connect(&host).await.unwrap();
        client.write_all(req.as_bytes()).await.unwrap();
        let (code, _) = attempt.receive_once().await.unwrap();
        assert_eq!(code.as_str(), "0123456789abcdef");
        let mut reply = String::new();
        client.read_to_string(&mut reply).await.unwrap();
        assert!(reply.starts_with("HTTP/1.1 200 OK") && !reply.contains(code.as_str()));
        drop(client);
        // A queued TCP handshake does not mean another code was accepted.
        // Assert the actual application result, including a close/reset race.
        let replay = timeout(Duration::from_secs(2), async {
            let mut duplicate = match TcpStream::connect(&host).await {
                Ok(stream) => stream,
                Err(_) => return false,
            };
            if duplicate.write_all(req.as_bytes()).await.is_err() {
                return false;
            }
            let mut buf = [0u8; 128];
            matches!(duplicate.read(&mut buf).await,Ok(n) if n>0)
        })
        .await
        // A connect that is still waiting after 2 s was not answered either:
        // on Windows a refused loopback connect takes about that long.
        .unwrap_or(false);
        assert!(!replay, "A second callback was answered");
        assert!(cfg
            .consent_url(&format!(
                "https://consent.invalid/vibemon/connect#{}",
                random()
            ))
            .is_ok());
        assert!(cfg
            .consent_url(&format!(
                "https://foreign.invalid/vibemon/connect#{}",
                random()
            ))
            .is_err());
        assert!(cfg
            .consent_url("https://consent.invalid/vibemon/connect?redirect=bad")
            .is_err());
    }
}
