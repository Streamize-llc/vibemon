//! Narrow read-only history integration. Hidden model data and tool IO are
//! never returned to the window. Account bindings live in encrypted storage.
mod recent;
use crate::cli;
use crew_core::{key, require, EventKind, Provider, Result, Signal, Topic};
use crew_platform::{canonical, exact};
pub use recent::RecentSession;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStdin, ChildStdout},
    time::timeout,
};
use uuid::Uuid;
const LIMIT: u64 = 4 * 1024 * 1024;
const SCOPE: &str = "Confirm the current tool account and project again";
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Selection {
    pub id: String,
    pub session: String,
    pub last: i64,
    pub archived: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Cursor {
    pub ids: BTreeSet<String>,
    // Only a successful scan of the active and archived lists can mark a
    // session present. Absence cannot be treated as deletion of a CLI file.
    #[serde(default)]
    pub present: bool,
    pub offset: usize,
    pub last: i64,
    pub boundary: bool,
}
#[derive(Debug, PartialEq, Eq)]
pub struct Capture {
    pub signal: Signal,
    pub topic: Topic,
    pub source_id: String,
    pub fresh: usize,
    pub boundary: bool,
}
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Bound {
    pub project: String,
    pub path: PathBuf,
    pub tool: Provider,
    pub account: String,
    pub selected: BTreeSet<String>,
    pub seen: std::collections::BTreeMap<String, Cursor>,
}
impl Bound {
    pub fn allows(&self, account: Option<&str>) -> bool {
        crew_core::opaque(&self.account)
            && self.account == account.unwrap_or_default()
            && exact(&self.path, &self.path)
    }
    fn signal_id(&self, raw: &str) -> String {
        key(&[&self.project, self.tool.name(), raw])
    }
    /// Identifiers shown in the workspace include the tool and project even
    /// when two tools happen to store the same upstream UUID.
    pub fn sessions(&self) -> impl Iterator<Item = String> + '_ {
        self.selected
            .iter()
            .filter(|raw| self.eligible(raw))
            .map(|raw| key(&[&self.project, self.tool.name(), &self.signal_id(raw)]))
    }
    pub fn observed(&self, id: &str) -> bool {
        self.selected.iter().any(|raw| {
            self.eligible(raw)
                && self.seen.get(raw).is_some_and(|cur| cur.present)
                && key(&[&self.project, self.tool.name(), &self.signal_id(raw)]) == id
        })
    }
    pub fn accepts(&self, capture: &Capture) -> bool {
        let s = &capture.signal;
        s.project == self.project
            && s.source == self.tool
            && s.kind == EventKind::Imported
            && s.usage.is_none()
            && s.request.is_none()
            && s.correlation.is_none()
            && capture.fresh > 0
            && s.turn == capture.source_id
            && s.id == key(&["history", &capture.source_id])
            && self.observed(&s.session_key())
    }
    fn eligible(&self, id: &str) -> bool {
        Uuid::parse_str(id).is_ok() && self.selected.contains(id)
    }
}
pub struct Codex {
    child: Child,
    stdin: Option<ChildStdin>,
    stdout: BufReader<ChildStdout>,
    next: u64,
}
impl Codex {
    pub async fn open(path: &Path) -> Result<Self> {
        let child = cli::command(path)?
            .args(["app-server", "--listen", "stdio://"])
            .spawn()
            .map_err(|_| "Codex App Server unavailable")?;
        Self::initialize(child).await
    }
    async fn initialize(mut child: Child) -> Result<Self> {
        let stdin = child.stdin.take().ok_or("Codex input unavailable")?;
        let stdout = BufReader::new(child.stdout.take().ok_or("Codex output unavailable")?);
        let mut rpc = Self {
            child,
            stdin: Some(stdin),
            stdout,
            next: 1,
        };
        rpc.call("initialize",json!({"clientInfo":{"name":"vibemon_desktop","version":env!("CARGO_PKG_VERSION")},"capabilities":{"experimentalApi":false}})).await?;
        rpc.write(json!({"method":"initialized"})).await?;
        Ok(rpc)
    }
    async fn write(&mut self, v: Value) -> Result<()> {
        let mut buf = serde_json::to_vec(&v).map_err(|_| "Invalid request")?;
        buf.push(b'\n');
        let stdin = self.stdin.as_mut().ok_or("Codex input closed")?;
        stdin
            .write_all(&buf)
            .await
            .map_err(|_| "Codex input closed")?;
        stdin.flush().await.map_err(|_| "Codex unavailable".into())
    }
    async fn call(&mut self, method: &'static str, params: Value) -> Result<Value> {
        require(
            matches!(
                method,
                "initialize"
                    | "account/read"
                    | "hooks/list"
                    | "thread/list"
                    | "thread/read"
                    | "thread/turns/list"
            ),
            "This reader does not perform writes",
        )?;
        let id = self.next;
        self.next += 1;
        timeout(Duration::from_secs(10), async {
            self.write(json!({"id":id,"method":method,"params":params}))
                .await?;
            for _ in 0..100 {
                let mut bytes = zeroize::Zeroizing::new(Vec::new());
                let count = (&mut self.stdout)
                    .take(LIMIT + 1)
                    .read_until(b'\n', &mut bytes)
                    .await
                    .map_err(|_| "Codex read failed")?;
                require(
                    count > 0 && count <= LIMIT as usize,
                    "Local response unavailable or too large",
                )?;
                let mut v: Value =
                    serde_json::from_slice(&bytes).map_err(|_| "Codex schema changed")?;
                if v["id"] != id || v.get("method").is_some() {
                    continue;
                }
                if v.get("error").is_some() {
                    return Err("This Codex version does not support the requested read".into());
                }
                return v
                    .get_mut("result")
                    .map(Value::take)
                    .ok_or("Empty RPC result".into());
            }
            Err("Too many unrelated App Server events".into())
        })
        .await
        .map_err(|_| "Codex read timed out".to_owned())?
    }
    pub async fn identity(&mut self) -> Result<Option<String>> {
        let raw = self
            .call("account/read", json!({"refreshToken":false}))
            .await?;
        cli::classify_codex(&raw)
    }
    /// Interactive diagnostics for an exact, opted-in project. No command,
    /// plugin metadata or third-party hook definitions cross this boundary.
    pub async fn hook_status(
        &mut self,
        path: &Path,
        relay: &Path,
    ) -> Result<crate::hooks::Inspection> {
        require(exact(path, path), SCOPE)?;
        let raw = self.call("hooks/list", json!({"cwds":[path]})).await?;
        require(exact(path, path), SCOPE)?;
        let settings = crate::hooks::settings(&cli::home()?, Provider::Codex);
        crate::hooks::codex_status(path, &settings, relay, &raw)
    }
    pub async fn close(&mut self) {
        // The child must observe EOF before we wait for a graceful exit.
        drop(self.stdin.take());
        if timeout(Duration::from_secs(1), self.child.wait())
            .await
            .is_err()
        {
            let _ = self.child.kill().await;
        }
    }
    async fn list_local(&mut self, path: &Path, archived: bool) -> Result<Vec<Selection>> {
        let cwd = canonical(path).map_err(|_| SCOPE)?;
        require(cwd == path, SCOPE)?;
        let mut rows = Vec::new();
        let mut cursor = None::<String>;
        for _ in 0..4 {
            let v=self.call("thread/list",json!({"cwd":cwd,"archived":archived,"currentAccountOnly":true,"cursor":cursor,"limit":25})).await?;
            for item in v["data"].as_array().ok_or("Unsupported thread list")? {
                let Some(id) = item["id"].as_str().filter(|id| Uuid::parse_str(id).is_ok()) else {
                    continue;
                };
                if !item["cwd"]
                    .as_str()
                    .is_some_and(|p| exact(path, Path::new(p)))
                {
                    continue;
                }
                let last = item["updatedAt"].as_i64().unwrap_or(0).saturating_mul(1000);
                rows.push(Selection {
                    id: id.into(),
                    session: key(&["pick", id]),
                    last,
                    archived,
                });
            }
            cursor = v["nextCursor"]
                .as_str()
                .filter(|s| !s.is_empty() && s.len() < 8192)
                .map(str::to_owned);
            if cursor.is_none() {
                break;
            }
        }
        Ok(rows)
    }
    pub async fn list(&mut self, b: &Bound, archived: bool) -> Result<Vec<Selection>> {
        require(
            b.tool == Provider::Codex && b.allows(self.identity().await?.as_deref()),
            SCOPE,
        )?;
        let list = self.list_local(&b.path, archived).await?;
        require(b.allows(self.identity().await?.as_deref()), SCOPE)?;
        Ok(list)
    }
    // Never call thread/read on an arbitrary ID supplied by the UI.
    async fn selected_local(
        &mut self,
        b: &Bound,
        item: &Selection,
        cursor: &mut Cursor,
    ) -> Result<Option<Capture>> {
        require(b.eligible(&item.id) && exact(&b.path, &b.path), SCOPE)?;
        let detail = self
            .call(
                "thread/read",
                json!({"threadId":item.id,"includeTurns":false}),
            )
            .await?;
        require(
            detail["thread"]["id"] == item.id
                && detail["thread"]["cwd"]
                    .as_str()
                    .is_some_and(|v| exact(&b.path, Path::new(v))),
            SCOPE,
        )?;
        let mut page = None::<String>;
        let mut rows = Vec::new();
        let mut boundary = false;
        for _ in 0..8 {
            let v=self.call("thread/turns/list",json!({"threadId":item.id,"limit":8,"cursor":page,"itemsView":"full","sortDirection":"desc"})).await?;
            let mut known = false;
            for t in v["data"].as_array().ok_or("Unsupported turn list")? {
                let Some(turn) = t["id"].as_str() else {
                    continue;
                };
                for (n, part) in t["items"]
                    .as_array()
                    .ok_or("Missing visible items")?
                    .iter()
                    .enumerate()
                    .rev()
                {
                    let text = match part["type"].as_str() {
                        Some("agentMessage") => part["text"]
                            .as_str()
                            .unwrap_or("")
                            .chars()
                            .take(4096)
                            .collect::<String>(),
                        Some("userMessage") => part["content"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter(|p| p["type"] == "text")
                            .filter_map(|p| p["text"].as_str())
                            .take(8)
                            .flat_map(|s| s.chars().take(1024))
                            .collect(),
                        Some("contextCompaction") => {
                            boundary = true;
                            continue;
                        }
                        _ => continue,
                    };
                    if text.trim().is_empty() {
                        continue;
                    }
                    let id = key(&[
                        turn,
                        part["id"].as_str().unwrap_or(""),
                        &n.to_string(),
                        &crew_core::digest(&text),
                    ]);
                    if cursor.ids.contains(&id) {
                        known = true;
                        continue;
                    }
                    if rows.len() < 256 {
                        rows.push((id, Topic::classify(&text)))
                    }
                }
            }
            page = v["nextCursor"]
                .as_str()
                .filter(|s| !s.is_empty() && s.len() < 8192)
                .map(str::to_owned);
            if page.is_none() || known {
                break;
            }
        }
        Ok(finish(b, item, cursor, rows, boundary))
    }
    pub async fn scan(&mut self, b: &mut Bound, archived: bool) -> Result<Vec<Capture>> {
        let allowed = self.list(b, archived).await?;
        let mut next = b.seen.clone();
        let mut result = Vec::new();
        for item in allowed.into_iter().filter(|i| b.eligible(&i.id)).take(24) {
            require(b.allows(self.identity().await?.as_deref()), SCOPE)?;
            if let Some(c) = self
                .selected_local(b, &item, next.entry(item.id.clone()).or_default())
                .await?
            {
                result.push(c);
            }
        }
        require(b.allows(self.identity().await?.as_deref()), SCOPE)?;
        b.seen = next;
        Ok(result)
    }
}
fn finish(
    b: &Bound,
    item: &Selection,
    cursor: &mut Cursor,
    rows: Vec<(String, Topic)>,
    boundary: bool,
) -> Option<Capture> {
    cursor.present = true;
    let added: Vec<_> = rows
        .into_iter()
        .filter(|(id, _)| cursor.ids.insert(id.clone()))
        .collect();
    let (first, _) = added.first()?;
    cursor.last = item.last;
    cursor.boundary = boundary;
    let topic = added
        .iter()
        .find(|(_, t)| *t != Topic::General)
        .map(|(_, t)| *t)
        .unwrap_or(Topic::General);
    let session = b.signal_id(&item.id);
    let source_id = key(&[&session, first]);
    let signal = Signal {
        correlation: None,
        id: key(&["history", &source_id]),
        source: b.tool,
        project: b.project.clone(),
        session,
        turn: source_id.clone(),
        at: item.last,
        kind: EventKind::Imported,
        request: None,
        usage: None,
    };
    Some(Capture {
        signal,
        topic,
        source_id,
        fresh: added.len(),
        boundary,
    })
}

#[derive(Clone)]
pub struct ClaudeReader {
    pub node: PathBuf,
    pub reader: PathBuf,
    pub sdk: PathBuf,
    pub cli: PathBuf,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Page {
    session_id: String,
    offset: usize,
    boundary: bool,
    items: Vec<Visible>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Visible {
    uuid: String,
    text: String,
}
fn claude_capture(
    b: &Bound,
    item: &Selection,
    cur: &mut Cursor,
    page: Page,
) -> Result<Option<Capture>> {
    require(b.eligible(&item.id) && page.session_id == item.id, SCOPE)?;
    cur.offset = page.offset;
    let rows = page
        .items
        .into_iter()
        .rev()
        .filter(|x| Uuid::parse_str(&x.uuid).is_ok())
        .map(|x| (key(&[&item.id, &x.uuid]), Topic::classify(&x.text)))
        .collect();
    Ok(finish(b, item, cur, rows, page.boundary))
}
impl ClaudeReader {
    async fn request(
        &self,
        path: &Path,
        pick: Option<(&str, usize)>,
        archive: bool,
    ) -> Result<Value> {
        require(exact(path, path), SCOPE)?;
        let request = json!({"dir":path,"session":pick.map(|p|p.0),"offset":pick.map(|p|p.1).unwrap_or(0),"archived":archive});
        self.send(request).await
    }
    async fn send(&self, request: Value) -> Result<Value> {
        let mut cmd = cli::command(&self.node)?;
        let input = serde_json::to_vec(&request).map_err(|_| "Settings unavailable")?;
        let out = cli::output(
            cmd.arg(&self.reader).arg(&self.sdk),
            Some(&input),
            2_097_152,
            16,
        )
        .await?;
        serde_json::from_slice(&out).map_err(|_| "Check the installed Claude reader".into())
    }
    pub async fn list(&self, b: &Bound, archived: bool) -> Result<Vec<Selection>> {
        require(
            b.tool == Provider::Claude && b.allows(Some(&cli::claude_identity(&self.cli).await?)),
            SCOPE,
        )?;
        let rows = serde_json::from_value(self.request(&b.path, None, archived).await?)
            .map_err(|_| "Unsupported Claude session format")?;
        require(
            b.allows(Some(&cli::claude_identity(&self.cli).await?)),
            SCOPE,
        )?;
        Ok(rows)
    }
    pub async fn scan(&self, b: &mut Bound, archived: bool) -> Result<Vec<Capture>> {
        let allowed = self.list(b, archived).await?;
        let mut next = b.seen.clone();
        let mut result = Vec::new();
        for item in allowed.into_iter().filter(|i| b.eligible(&i.id)).take(24) {
            let cur = next.entry(item.id.clone()).or_default();
            cur.present = true;
            if cur.last == item.last && cur.offset > 0 {
                continue;
            }
            let data = self
                .request(&b.path, Some((&item.id, cur.offset)), archived)
                .await?;
            let page: Page =
                serde_json::from_value(data).map_err(|_| "Unsupported Claude message format")?;
            if let Some(c) = claude_capture(b, &item, cur, page)? {
                result.push(c)
            }
        }
        require(
            b.allows(Some(&cli::claude_identity(&self.cli).await?)),
            SCOPE,
        )?;
        b.seen = next;
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn account_disambiguation() {
        for tool in [Provider::Codex, Provider::Claude] {
            let account = |n| {
                if tool == Provider::Codex {
                    json!({"account":{"type":"chatgpt","accountId":n}})
                } else {
                    json!({"loggedIn":true,"email":n,"orgId":"test"})
                }
            };
            assert_ne!(
                cli::identity(tool, &account("alpha")),
                cli::identity(tool, &account("beta"))
            );
            assert!(cli::identity(tool, &json!({"loggedIn":false,"account":null})).is_none());
            assert!(
                cli::identity(tool, &json!({"loggedIn":true,"account":{"type":"apiKey"}}))
                    .is_none()
            );
        }
    }
    #[tokio::test]
    #[ignore = "Requires the isolated synthetic home created by scripts/test-real-readers.mjs"]
    async fn real_readers() {
        let home = cli::home().unwrap();
        assert!(home.join(".synthetic-crew-test").is_file());
        let folder = home.join("project with spaces");
        let other = home.join("excluded");
        let expected = std::fs::read_to_string(home.join("allowed-id")).unwrap();
        let denied = std::fs::read_to_string(home.join("denied-id")).unwrap();
        let mut b = Bound {
            project: key(&["id"]),
            path: folder.clone(),
            tool: Provider::Codex,
            account: key(&["synthetic"]),
            selected: [expected.clone()].into_iter().collect(),
            seen: Default::default(),
        };
        let codex = cli::locate("codex", None).unwrap();
        let mut rpc = Codex::open(&codex).await.unwrap();
        assert!(rpc.identity().await.unwrap().is_none());
        assert!(rpc.scan(&mut b, false).await.is_err());
        assert!(b.seen.is_empty());
        assert!(rpc.recent(&b.account).await.is_err());
        let rows = rpc.recent_local().await.unwrap();
        assert_eq!(rows.len(), 2);
        let pick = rows.iter().find(|x| x.cwd == folder).unwrap();
        assert_eq!(pick.id, expected);
        assert!(rpc.once(&b, pick).await.is_err());
        let once = rpc.once_local(&b, pick).await.unwrap();
        assert_eq!(once.topic, Topic::Preview);
        assert_eq!(once.fresh, 2);
        let mut stale = pick.clone();
        stale.last -= 1;
        assert!(rpc.once_local(&b, &stale).await.is_err());
        let before = rpc.next;
        assert!(rpc
            .once_local(&b, rows.iter().find(|x| x.cwd == other).unwrap())
            .await
            .is_err());
        assert_eq!(before, rpc.next);
        let allowed = rpc.list_local(&folder, false).await.unwrap();
        assert_eq!(allowed.len(), 1);
        assert_eq!(allowed[0].id, expected);
        let excluded = rpc.list_local(&other, false).await.unwrap();
        assert_eq!(excluded[0].id, denied);
        let before = rpc.next;
        let mut cursor = Cursor::default();
        assert!(rpc
            .selected_local(&b, &excluded[0], &mut cursor)
            .await
            .is_err());
        assert_eq!(before, rpc.next, "No access by unchecked ID");
        let got = rpc
            .selected_local(&b, &allowed[0], &mut cursor)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(got.topic, Topic::Preview);
        assert_eq!(got.fresh, 2);
        assert!(rpc
            .selected_local(&b, &allowed[0], &mut cursor)
            .await
            .unwrap()
            .is_none());
        rpc.close().await;
        let desktop = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .canonicalize()
            .unwrap();
        let reader = ClaudeReader {
            node: cli::locate("node", None).unwrap(),
            cli: cli::locate("claude", None).unwrap(),
            reader: desktop.join("readers/claude/reader.mjs"),
            sdk: desktop.join("node_modules/@anthropic-ai/claude-agent-sdk"),
        };
        b.tool = Provider::Claude;
        assert!(reader.scan(&mut b, false).await.is_err());
        let recent = reader.recent_local().await.unwrap();
        assert_eq!(recent.len(), 2);
        let pick = recent.iter().find(|x| x.cwd == folder).unwrap();
        assert_eq!(pick.id, expected);
        let one = reader.once_local(&b, pick).await.unwrap();
        assert_eq!(one.topic, Topic::Preview);
        assert_eq!(one.fresh, 2);
        let mut stale = pick.clone();
        stale.last -= 1;
        assert!(reader.once_local(&b, &stale).await.is_err());
        assert!(reader
            .once_local(&b, recent.iter().find(|x| x.cwd == other).unwrap())
            .await
            .is_err());
        println!(
            "RECENT_READERS codex=2 claude=2 selected=2 stale_denied=2 other_folders_denied=2"
        );
        let picks: Vec<Selection> =
            serde_json::from_value(reader.request(&folder, None, false).await.unwrap()).unwrap();
        assert_eq!(picks.len(), 1);
        assert_eq!(picks[0].id, expected);
        assert!(reader
            .request(&folder, Some((&denied, 0)), false)
            .await
            .is_err());
        let raw = reader
            .request(&folder, Some((&expected, 0)), false)
            .await
            .unwrap();
        assert!(!raw.to_string().contains("EXCLUDED"));
        let data: Page = serde_json::from_value(raw).unwrap();
        assert_eq!(data.items.len(), 2);
        assert!(data
            .items
            .iter()
            .any(|item| Topic::classify(&item.text) == Topic::Preview));
        assert!(data.items.iter().all(|v| !v.text.contains("SECRET")));
        let mut cc = Cursor::default();
        let claude = claude_capture(&b, &picks[0], &mut cc, data)
            .unwrap()
            .unwrap();
        assert_eq!(claude.topic, Topic::Preview);
        assert_eq!(claude.fresh, 2);
        assert_ne!(got.signal.session_key(), claude.signal.session_key());
        // Test-only handoff to the desktop integration binary. Captures
        // contain typed classifications and identifiers, never raw messages.
        let encode = |c: &Capture, item: &Selection, seen: &Cursor| {
            json!({
                "pick":item,"cursor":seen, "signal":c.signal, "topic":c.topic,
                "source":c.source_id,"fresh":c.fresh,"boundary":c.boundary
            })
        };
        let rows = [
            encode(&got, &allowed[0], &cursor),
            encode(&claude, &picks[0], &cc),
        ];
        let file = std::fs::File::create_new(home.join("reader-signals.json")).unwrap();
        serde_json::to_writer(file, &rows).unwrap();
        println!("READERS Codex=2 Claude=2 unchecked_id_rpc=0 signed_out_denied=2 repeated_codex_messages=0 other_folder_items=0");
    }
}
