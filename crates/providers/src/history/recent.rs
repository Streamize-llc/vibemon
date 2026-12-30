//! Explicit local project suggestions. This type never crosses the webview
//! boundary. Even a list-only response can include prompts and account data.
use super::*;
use std::collections::BTreeMap;

#[derive(Clone, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct RecentSession {
    pub cwd: PathBuf,
    pub id: String,
    pub last: i64,
}
impl RecentSession {
    pub fn valid(&self) -> bool {
        self.id.len() == 36
            && Uuid::parse_str(&self.id).is_ok()
            && self.cwd.is_absolute()
            && self
                .cwd
                .to_str()
                .is_some_and(|s| s.len() <= 4096 && !crew_platform::network_path(s))
            && self.last > 0
    }
    pub fn for_project(&self, project: String, tool: Provider, account: String) -> Bound {
        Bound {
            project,
            tool,
            account,
            path: self.cwd.clone(),
            selected: BTreeSet::from([self.id.clone()]),
            seen: BTreeMap::new(),
        }
    }
    fn selection(&self, b: &Bound, t: Provider) -> Result<Selection> {
        require(
            self.valid()
                && b.path == self.cwd
                && b.tool == t
                && b.eligible(&self.id)
                && b.selected.len() == 1
                && b.seen.is_empty()
                && b.allows(Some(&b.account)),
            SCOPE,
        )?;
        Ok(Selection {
            id: self.id.clone(),
            session: key(&["pick", &self.id]),
            last: self.last,
            archived: false,
        })
    }
    fn from_thread(row: &Value) -> Option<Self> {
        if row["ephemeral"] == true || row.get("parentThreadId").is_some_and(|x| !x.is_null()) {
            return None;
        }
        let r = Self {
            cwd: PathBuf::from(row["cwd"].as_str()?),
            id: row["id"].as_str()?.to_owned(),
            last: row["updatedAt"].as_i64()?.checked_mul(1000)?,
        };
        r.valid().then_some(r)
    }
}

const CHANGED: &str = "The latest session changed. Refresh recent projects or add the folder only.";
const MISSING: &str =
    "This session has no readable messages. Add the folder only or choose another project.";

impl Codex {
    // Preserve the SDK's interactive set and include desktop app-server sessions.
    async fn recent_page(
        &mut self,
        cursor: Option<&str>,
        cwd: Option<&Path>,
        index: bool,
    ) -> Result<(Vec<RecentSession>, Option<String>)> {
        let mut params = json!({"currentAccountOnly":true,"archived":false,"sortDirection":"desc",
            "sortKey":"updated_at","limit":25,"cursor":cursor,"useStateDbOnly":index,
            "sourceKinds":["cli","vscode","appServer"]});
        if let Some(path) = cwd {
            params["cwd"] = json!(path);
        }
        let result = self.call("thread/list", params).await?;
        let data = result["data"]
            .as_array()
            .filter(|v| v.len() <= 25)
            .ok_or("Unsupported Codex list")?;
        let items = data.iter().filter_map(RecentSession::from_thread).collect();
        let cursor = result["nextCursor"]
            .as_str()
            .filter(|c| !c.is_empty() && c.len() <= 8192)
            .map(str::to_owned);
        Ok((items, cursor))
    }
    pub(super) async fn recent_local(&mut self) -> Result<Vec<RecentSession>> {
        let mut out = Vec::new();
        let mut cursor = None::<String>;
        let mut indexed = true;
        for page in 0..4 {
            let (mut rows, mut next) = self.recent_page(cursor.as_deref(), None, indexed).await?;
            // A new/empty local index may need the normal CLI listing path.
            if page == 0 && rows.is_empty() && next.is_none() {
                indexed = false;
                (rows, next) = self.recent_page(None, None, indexed).await?;
            }
            out.append(&mut rows);
            if next.is_none() || cursor == next {
                break;
            }
            cursor = next;
        }
        Ok(out)
    }
    pub async fn recent(&mut self, account: &str) -> Result<Vec<RecentSession>> {
        require(
            crew_core::opaque(account) && self.identity().await?.as_deref() == Some(account),
            SCOPE,
        )?;
        let rows = self.recent_local().await?;
        require(self.identity().await?.as_deref() == Some(account), SCOPE)?;
        Ok(rows)
    }
    async fn check_choice(&mut self, item: &RecentSession) -> Result<()> {
        require(exact(&item.cwd, &item.cwd), SCOPE)?;
        let (rows, _) = self.recent_page(None, Some(&item.cwd), false).await?;
        let latest = rows
            .iter()
            .filter(|x| x.cwd == item.cwd)
            .min_by(|a, b| b.last.cmp(&a.last).then(a.id.cmp(&b.id)));
        require(latest == Some(item), CHANGED)
    }
    pub(super) async fn once_local(&mut self, b: &Bound, item: &RecentSession) -> Result<Capture> {
        let choice = item.selection(b, Provider::Codex)?;
        self.check_choice(item).await?;
        let result = self
            .selected_local(b, &choice, &mut Cursor::default())
            .await?
            .ok_or(MISSING)?;
        self.check_choice(item).await?;
        Ok(result)
    }
    pub async fn once(&mut self, b: &Bound, item: &RecentSession) -> Result<Capture> {
        require(b.allows(self.identity().await?.as_deref()), SCOPE)?;
        let capture = self.once_local(b, item).await?;
        require(b.allows(self.identity().await?.as_deref()), SCOPE)?;
        Ok(capture)
    }
}

impl ClaudeReader {
    pub(super) async fn recent_local(&self) -> Result<Vec<RecentSession>> {
        let rows: Vec<RecentSession> =
            serde_json::from_value(self.send(json!({"recent":true})).await?)
                .map_err(|_| "Unsupported Claude session list")?;
        require(rows.len() <= 100, SCOPE)?;
        Ok(rows.into_iter().filter(RecentSession::valid).collect())
    }
    pub async fn recent(&self, account: &str) -> Result<Vec<RecentSession>> {
        require(
            crew_core::opaque(account) && cli::claude_identity(&self.cli).await? == account,
            SCOPE,
        )?;
        let rows = self.recent_local().await?;
        require(cli::claude_identity(&self.cli).await? == account, SCOPE)?;
        Ok(rows)
    }
    pub(super) async fn once_local(&self, b: &Bound, item: &RecentSession) -> Result<Capture> {
        let choice = item.selection(b, Provider::Claude)?;
        let raw=self.send(json!({"dir":item.cwd,"session":item.id,"offset":0,"archived":false,"once":item.last})).await.map_err(|_|CHANGED)?;
        let page: Page =
            serde_json::from_value(raw).map_err(|_| "Unsupported Claude message format")?;
        require(exact(&item.cwd, &item.cwd), SCOPE)?;
        claude_capture(b, &choice, &mut Cursor::default(), page)?.ok_or_else(|| MISSING.into())
    }
    pub async fn once(&self, b: &Bound, item: &RecentSession) -> Result<Capture> {
        require(
            b.allows(Some(&cli::claude_identity(&self.cli).await?)),
            SCOPE,
        )?;
        let capture = self.once_local(b, item).await?;
        require(
            b.allows(Some(&cli::claude_identity(&self.cli).await?)),
            SCOPE,
        )?;
        Ok(capture)
    }
}
