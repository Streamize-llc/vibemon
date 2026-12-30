//! A short-lived, consent-driven picker. Provider identifiers and full local
//! paths are resolved here, never accepted from UI messages. A chosen handoff
//! commits with its project or not at all. It creates no polling binding.
use crate::{
    journal::{Attempt, Outcome, Step},
    sources::{component, verify_sdk},
    workspace::{clock, Runtime},
};
use crew_core::*;
use crew_platform::{self as os, FolderId};
use crew_providers::{
    cli,
    history::{Capture, ClaudeReader, Codex, RecentSession},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Component, Path, PathBuf},
    time::Duration,
};
use tokio::sync::oneshot;

#[cfg(test)]
mod tests;

const WEEK: i64 = 7 * 86_400_000;
const TTL: i64 = 3 * 60_000;
const CHANGED: &str = "This list changed. Find recent projects again.";
const ACCOUNT: &str = "Check the current tool login and try again.";
const FOLDER: &str = "Choose a different local project folder.";
const READER: &str = "Choose a supported Claude history reader in Coding tools.";

#[derive(Clone, Serialize, Deserialize)]
pub struct OneTime {
    pub tool: Provider,
    pub session: String,
}

#[derive(Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Issue {
    Reader,
    Unavailable,
    Timeout,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    pub key: String,
    pub name: String,
    pub folder: String,
    pub tools: BTreeSet<Provider>,
    pub latest: Provider,
    pub last: i64,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct List {
    pub id: String,
    pub expires: i64,
    pub waiting: Vec<Provider>,
    pub issues: BTreeMap<Provider, Issue>,
    pub rows: Vec<Row>,
    pub saved: usize,
    pub saving: bool,
}

fn local_id() -> String {
    digest(uuid::Uuid::new_v4().as_bytes())
}
fn readable(s: &str) -> bool {
    !s.trim().is_empty()
        && !sensitive(s)
        && !s
            .chars()
            .any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'))
}
fn segment(path: &Path) -> Option<&str> {
    path.file_name()?.to_str().filter(|s| readable(s))
}
fn auto_name(dir: &Path, distinct: bool) -> String {
    let suffix = || {
        format!(
            "Project {}",
            &key(&["private-name", &dir.to_string_lossy()])[..6]
        )
    };
    let Some(s) = segment(dir) else {
        return suffix();
    };
    let label = if distinct {
        dir.parent()
            .and_then(segment)
            .map(|p| format!("{s} · {p}"))
            .unwrap_or_else(suffix)
    } else {
        s.to_owned()
    };
    if label.len() <= 80 && readable(&label) {
        label
    } else {
        suffix()
    }
}
fn display_path(dir: &Path, home: &Path) -> String {
    let (prefix, tail) = match dir.strip_prefix(home) {
        Ok(rel) => ("~".to_owned(), rel),
        Err(_) => (String::new(), dir),
    };
    let mut hint = PathBuf::from(prefix);
    for part in tail.components() {
        if let Component::Normal(s) = part {
            let t = s.to_string_lossy();
            hint.push(if readable(&t) { &*t } else { "…" });
        } else {
            hint.push(part)
        }
    }
    hint.to_string_lossy().into_owned()
}

#[derive(Clone)]
struct Scope {
    home: PathBuf,
    excluded: Vec<PathBuf>,
}
impl Scope {
    fn new(r: &Runtime) -> Result<Self> {
        let home = cli::home()?;
        let mut excluded = vec![
            home.join(".claude"),
            home.join(".codex"),
            home.join(".ssh"),
            home.join(".gnupg"),
        ];
        for name in ["CLAUDE_CONFIG_DIR", "CODEX_HOME"] {
            if let Some(p) = std::env::var_os(name) {
                let p = PathBuf::from(p);
                if !p.as_os_str().is_empty() {
                    excluded.push(home.join(p))
                }
            }
        }
        excluded.extend(r.directory.clone());
        excluded.extend(os::root().ok());
        let resolved: Vec<_> = excluded
            .iter()
            .filter_map(|p| os::canonical(p).ok())
            .collect();
        excluded.extend(resolved);
        Ok(Self { home, excluded })
    }
    fn identify(&self, dir: &Path) -> Option<FolderId> {
        let private = dir.components().any(|p| {
            let Component::Normal(part) = p else {
                return false;
            };
            [".git", ".ssh", ".codex", ".claude", ".gnupg"]
                .iter()
                .any(|n| part.eq_ignore_ascii_case(n))
        });
        if private || self.home.starts_with(dir) || self.excluded.iter().any(|e| dir.starts_with(e))
        {
            return None;
        }
        FolderId::check(dir).ok()
    }
    fn candidates(&self, items: Vec<RecentSession>, now: i64) -> Vec<(FolderId, RecentSession)> {
        items
            .into_iter()
            .take(100)
            .filter(|r| r.valid() && (now - WEEK..=now + 30_000).contains(&r.last))
            .filter_map(|item| Some((self.identify(&item.cwd)?, item)))
            .collect()
    }
}

#[derive(Clone, PartialEq, Eq)]
struct Source {
    tool: Provider,
    exe: PathBuf,
    account: String,
    revision: u64,
    sdk: Option<PathBuf>,
    helper: Option<PathBuf>,
}
impl Source {
    fn checked(r: &Runtime, t: Provider, helper: Option<PathBuf>) -> Result<Self> {
        require(r.checked.contains(&t) && !r.pairing.busy(t), ACCOUNT)?;
        let account = r
            .data
            .selected_accounts
            .get(&t)
            .filter(|s| opaque(s))
            .ok_or(ACCOUNT)?
            .clone();
        let exe = r.data.executables.get(&t).ok_or(ACCOUNT)?.clone();
        Ok(Self {
            tool: t,
            exe,
            account,
            revision: r.pairing.revision(t),
            sdk: if t == Provider::Claude {
                r.data.sdk.clone()
            } else {
                None
            },
            helper: if t == Provider::Claude { helper } else { None },
        })
    }
    fn matches(&self, r: &Runtime) -> bool {
        Self::checked(r, self.tool, self.helper.clone()).as_ref() == Ok(self)
    }
    fn reader(&self) -> Result<ClaudeReader> {
        let reader = self.helper.as_ref().ok_or(READER)?;
        component(reader, env!("CREW_READER_DIGEST"), 65536)?;
        let node = cli::locate("node", None)?;
        let sdk = if let Some(explicit) = self.sdk.clone() {
            explicit
        } else {
            // Global npm locations only. Never search project-controlled directories.
            let bin = node.parent().ok_or(READER)?;
            let mut roots = Vec::new();
            if cfg!(windows) {
                roots.push(bin.to_path_buf());
                if let Some(roaming) = std::env::var_os("APPDATA") {
                    roots.push(PathBuf::from(roaming).join("npm"));
                }
            } else if let Some(prefix) = bin.parent() {
                roots.push(prefix.join("lib"));
            }
            roots
                .into_iter()
                .map(|dir| dir.join("node_modules/@anthropic-ai/claude-agent-sdk"))
                .find(|p| verify_sdk(p).is_ok())
                .ok_or(READER)?
        };
        verify_sdk(&sdk)?;
        Ok(ClaudeReader {
            node,
            reader: reader.clone(),
            sdk,
            cli: self.exe.clone(),
        })
    }
}

struct Pending {
    _cancel: oneshot::Sender<()>,
    attempt: Attempt,
}
pub struct Search {
    id: String,
    generation: u64,
    expires: i64,
    sources: BTreeMap<Provider, Source>,
    pending: BTreeMap<Provider, Pending>,
    issues: BTreeMap<Provider, Issue>,
    entries: BTreeMap<FolderId, Candidate>,
    saved: BTreeSet<FolderId>,
    saving: Option<oneshot::Sender<()>>,
}
struct Candidate {
    row: Row,
    session: RecentSession,
}
pub struct Job {
    search: String,
    source: Source,
    scope: Scope,
    stopped: Option<oneshot::Receiver<()>>,
}
pub struct Results(std::result::Result<Vec<(FolderId, RecentSession)>, Issue>);
impl Job {
    async fn query(&self) -> std::result::Result<Vec<(FolderId, RecentSession)>, Issue> {
        let items = match self.source.tool {
            Provider::Codex => {
                let mut rpc = Codex::open(&self.source.exe)
                    .await
                    .map_err(|_| Issue::Unavailable)?;
                let rows = rpc.recent(&self.source.account).await;
                rpc.close().await;
                rows
            }
            Provider::Claude => {
                let r = self.source.reader().map_err(|_| Issue::Reader)?;
                r.recent(&self.source.account).await
            }
        }
        .map_err(|_| Issue::Unavailable)?;
        Ok(self.scope.candidates(items, clock().0))
    }
    pub async fn run(mut self) -> (Self, Results) {
        let Some(mut cancel) = self.stopped.take() else {
            return (self, Results(Err(Issue::Unavailable)));
        };
        let data = tokio::select! {
            biased;
            _=&mut cancel=>Err(Issue::Unavailable),
            v=tokio::time::timeout(Duration::from_secs(48),self.query())=>v.unwrap_or(Err(Issue::Timeout))
        };
        (self, Results(data))
    }
}

impl Search {
    fn valid(&self, r: &Runtime, now: i64) -> bool {
        r.generation == self.generation
            && !r.data.paused
            && now < self.expires
            && now >= self.expires - TTL - 30_000
            && self.sources.values().all(|s| s.matches(r))
    }
    fn list(&self) -> List {
        let mut rows: Vec<_> = self.entries.values().map(|c| c.row.clone()).collect();
        rows.sort_by(|a, b| b.last.cmp(&a.last).then(a.folder.cmp(&b.folder)));
        List {
            id: self.id.clone(),
            expires: self.expires,
            waiting: self.pending.keys().copied().collect(),
            issues: self.issues.clone(),
            rows,
            saved: self.saved.len(),
            saving: self.saving.is_some(),
        }
    }
    fn merge(
        &mut self,
        home: &Path,
        registered: &BTreeSet<FolderId>,
        t: Provider,
        items: Vec<(FolderId, RecentSession)>,
    ) {
        for (id, session) in items {
            if registered.contains(&id) {
                self.saved.insert(id);
                continue;
            }
            if let Some(old) = self.entries.get_mut(&id) {
                if old.session.cwd != session.cwd {
                    continue;
                }
                old.row.tools.insert(t);
                if (std::cmp::Reverse(session.last), t, &session.id)
                    < (
                        std::cmp::Reverse(old.session.last),
                        old.row.latest,
                        &old.session.id,
                    )
                {
                    // If another source returns a newer message, never reuse an old
                    // authorization key for a different conversation.
                    old.row.key = local_id();
                    old.row.latest = t;
                    old.row.last = session.last;
                    old.session = session;
                }
                continue;
            }
            let row = Row {
                key: local_id(),
                name: auto_name(&session.cwd, false),
                folder: display_path(&session.cwd, home),
                tools: BTreeSet::from([t]),
                latest: t,
                last: session.last,
            };
            self.entries.insert(id, Candidate { session, row });
        }
    }
}

impl Runtime {
    pub fn recent_list(&self, now: i64) -> Option<List> {
        self.recent
            .as_ref()
            .filter(|s| s.valid(self, now))
            .map(Search::list)
    }
    pub fn expire_recent(&mut self) {
        if self
            .recent
            .as_ref()
            .is_some_and(|s| !s.valid(self, clock().0))
        {
            self.discard_recent(None)
        }
    }
    pub fn discard_recent(&mut self, id: Option<&str>) {
        if self
            .recent
            .as_ref()
            .is_some_and(|s| id.is_none_or(|token| s.id == token))
        {
            if let Some(search) = self.recent.take() {
                for pending in search.pending.into_values() {
                    self.record(pending.attempt, Outcome::Cancelled)
                }
            }
            self.sequence += 1;
        }
    }
    pub fn find_recent(
        &mut self,
        tools: BTreeSet<Provider>,
        reader: Option<PathBuf>,
    ) -> Result<Vec<Job>> {
        self.require_live()?;
        require(
            !self.data.paused,
            "Resume the workspace before finding projects.",
        )?;
        require(!tools.is_empty() && tools.is_subset(&self.checked), ACCOUNT)?;
        require(
            self.data.directories.len() < 48,
            "Remove a project before adding another.",
        )?;
        let scope = Scope::new(self)?;
        let mut search = Search {
            id: local_id(),
            expires: clock().0 + TTL,
            generation: self.generation,
            sources: BTreeMap::new(),
            pending: BTreeMap::new(),
            issues: BTreeMap::new(),
            entries: BTreeMap::new(),
            saved: BTreeSet::new(),
            saving: None,
        };
        let mut jobs = Vec::new();
        for t in tools {
            let source = Source::checked(self, t, reader.clone())?;
            let (stop, stopped) = oneshot::channel();
            search.sources.insert(t, source.clone());
            search.pending.insert(
                t,
                Pending {
                    _cancel: stop,
                    attempt: self.attempt(Step::RecentProjects, Some(t)),
                },
            );
            jobs.push(Job {
                search: search.id.clone(),
                source,
                scope: scope.clone(),
                stopped: Some(stopped),
            });
        }
        self.discard_recent(None);
        self.recent = Some(search);
        self.sequence += 1;
        Ok(jobs)
    }
    pub fn found_recent(&mut self, job: Job, result: Results) -> bool {
        self.expire_recent();
        let Some(search) = self
            .recent
            .as_mut()
            .filter(|s| s.id == job.search && s.saving.is_none())
        else {
            return false;
        };
        let t = job.source.tool;
        let Some(pending) = search.pending.remove(&t) else {
            return false;
        };
        let outcome = match result.0 {
            Ok(rows) => {
                let registered = self
                    .data
                    .directories
                    .values()
                    .filter_map(|d| FolderId::check(d).ok())
                    .collect();
                let any = !rows.is_empty();
                search.merge(&job.scope.home, &registered, t, rows);
                if any {
                    Outcome::Detected
                } else {
                    Outcome::Done
                }
            }
            Err(problem) => {
                search.issues.insert(t, problem);
                if problem == Issue::Reader {
                    Outcome::Missing
                } else {
                    Outcome::Failed
                }
            }
        };
        self.record(pending.attempt, outcome);
        self.sequence += 1;
        true
    }
    pub fn validate_folder(&self, path: &Path) -> Result<FolderId> {
        let id = Scope::new(self)?.identify(path).ok_or(FOLDER)?;
        require(
            self.data.directories.len() < 48
                && !self
                    .data
                    .directories
                    .values()
                    .any(|p| p == path || FolderId::check(p).ok() == Some(id)),
            FOLDER,
        )?;
        Ok(id)
    }
    pub fn project_name(&self, path: &Path) -> String {
        let first = auto_name(path, false);
        let exists = |name: &str| self.data.desk.projects.values().any(|p| p.alias == name);
        if !exists(&first) {
            return first;
        }
        let second = auto_name(path, true);
        if !exists(&second) {
            return second;
        }
        format!("Project {}", &local_id()[..6])
    }
    pub fn begin_recent(
        &mut self,
        search_id: &str,
        choice: &str,
        handoff: bool,
    ) -> Result<ApprovalJob> {
        self.require_live()?;
        self.expire_recent();
        let search = self
            .recent
            .as_ref()
            .filter(|s| s.id == search_id && s.saving.is_none())
            .ok_or(CHANGED)?;
        let (id, entry) = search
            .entries
            .iter()
            .find(|(_, e)| e.row.key == choice)
            .ok_or(CHANGED)?;
        require(self.validate_folder(&entry.session.cwd)? == *id, CHANGED)?;
        let source = search
            .sources
            .get(&entry.row.latest)
            .ok_or(CHANGED)?
            .clone();
        let (stop, cancel) = oneshot::channel();
        let job = ApprovalJob {
            search: search.id.clone(),
            folder: *id,
            choice: entry.row.key.clone(),
            source,
            session: entry.session.clone(),
            project: local_id(),
            handoff,
            cancel: Some(cancel),
        };
        let search = self.recent.as_mut().ok_or(CHANGED)?;
        search.saving = Some(stop);
        for p in std::mem::take(&mut search.pending).into_values() {
            self.record(p.attempt, Outcome::Cancelled)
        }
        self.sequence += 1;
        Ok(job)
    }
    pub fn finish_recent(&mut self, job: ApprovalJob, read: Result<Option<Capture>>) -> Result<()> {
        self.require_live()?;
        self.expire_recent();
        let search = self
            .recent
            .as_mut()
            .filter(|s| s.id == job.search && s.saving.is_some())
            .ok_or(CHANGED)?;
        search.saving = None;
        self.sequence += 1;
        let row = search
            .entries
            .get(&job.folder)
            .filter(|r| r.row.key == job.choice && r.session == job.session)
            .ok_or(CHANGED)?
            .row
            .clone();
        let capture = read?;
        let dir = &job.session.cwd;
        require(
            self.validate_folder(dir)? == job.folder
                && job.source.matches(self)
                && row.tools.is_subset(&self.checked)
                && job.handoff == capture.is_some(),
            CHANGED,
        )?;
        let (now, offset) = clock();
        require(
            (now - WEEK..=now + 30_000).contains(&job.session.last),
            CHANGED,
        )?;
        let mut next = self.data.clone();
        let id = job.project.clone();
        let alias = self.project_name(dir);
        next.project(Project {
            id: id.clone(),
            alias,
            consent: Consent {
                tools: row.tools,
                ..Consent::default()
            },
            brand: Brand {
                days: match next.desk.preferences.weekly_goal {
                    days @ 1..=7 => days,
                    _ => Brand::default().days,
                },
                ..Default::default()
            },
            since: now,
            paused: false,
        })?;
        next.directories.insert(id.clone(), dir.clone());
        let mut imported = 0;
        if let Some(c) = capture {
            let s = &c.signal;
            let tool = job.source.tool;
            let session = s.session_key();
            let bound = job
                .session
                .for_project(id.clone(), tool, job.source.account);
            require(
                bound.sessions().any(|x| x == session)
                    && s.project == id
                    && s.source == tool
                    && s.at == job.session.last
                    && s.kind == EventKind::Imported
                    && s.turn == c.source_id
                    && s.id == key(&["history", &c.source_id])
                    && c.fresh > 0,
                CHANGED,
            )?;
            let record = Evidence::new(
                &id,
                &session,
                None,
                c.topic,
                s.at,
                Proof::Conversation,
                &c.source_id,
            )?;
            require(next.desk.receive_once(c.signal, now)?, CHANGED)?;
            require(next.desk.record(record)?, CHANGED)?;
            next.desk.selected = Some(session.clone());
            next.one_time.insert(id, OneTime { tool, session });
            imported = c.fresh as u64;
        }
        self.commit(next, now, offset, true)?;
        self.diagnostics.history_records += imported;
        self.discard_recent(None);
        Ok(())
    }
}

pub struct ApprovalJob {
    search: String,
    folder: FolderId,
    choice: String,
    source: Source,
    session: RecentSession,
    project: String,
    handoff: bool,
    cancel: Option<oneshot::Receiver<()>>,
}
impl ApprovalJob {
    pub async fn read(&mut self) -> Result<Option<Capture>> {
        let mut stop = self.cancel.take().ok_or(CHANGED)?;
        tokio::select! {
            biased;
            _=&mut stop=>Err(CHANGED.into()),
            result=tokio::time::timeout(Duration::from_secs(58),self.read_inner())=>
                result.map_err(|_|"The tool took too long. Try again or add the project only.")?
        }
    }
    async fn read_inner(&self) -> Result<Option<Capture>> {
        if !self.handoff {
            return Ok(None);
        }
        let src = &self.source;
        let b = self
            .session
            .for_project(self.project.clone(), src.tool, src.account.clone());
        let got = match src.tool {
            Provider::Codex => {
                let mut rpc = Codex::open(&src.exe).await?;
                let result = rpc.once(&b, &self.session).await;
                rpc.close().await;
                result?
            }
            Provider::Claude => src.reader()?.once(&b, &self.session).await?,
        };
        Ok(Some(got))
    }
}
