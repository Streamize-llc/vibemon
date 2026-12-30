//! Private persisted state. Only Report and Snapshot can cross the webview boundary.
use crate::{card, journal::Journal};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use crew_core::experiments::{Event, Issue, Study, StudyAction, Summary};
use crew_core::*;
use crew_platform as os;
use crew_providers::{cli, git, history, hooks, models};
use crew_storage::Vault;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

pub fn clock() -> (i64, i32) {
    let now = jiff::ZonedDateTime::now();
    (
        now.timestamp().as_millisecond(),
        now.offset().seconds() / 60,
    )
}
#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    #[default]
    Welcome,
    Demo,
    Local,
}
#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Private {
    pub desk: Desk,
    pub directories: BTreeMap<String, PathBuf>,
    pub executables: BTreeMap<Provider, PathBuf>,
    pub bindings: BTreeMap<String, history::Bound>,
    // No provider session id, cursor or automatic read grant for one-time handoffs.
    pub one_time: BTreeMap<String, crate::recent::OneTime>,
    pub watches: BTreeMap<String, git::Watch>,
    pub recap_watches: BTreeMap<String, git::Watch>,
    pub listening: BTreeSet<Provider>,
    pub sdk: Option<PathBuf>,
    pub paused: bool,
    pub active_accounts: BTreeMap<Channel, String>,
    pub pricing: BTreeMap<Provider, [u64; 3]>,
    pub selected_accounts: BTreeMap<Provider, String>,
    pub last_grant: i64,
    pub login: Option<crew_providers::account::Login>,
    pub pending_link: Option<crew_providers::api::Pending>,
    pub owner: Option<String>,
    pub model_usage: models::Book,
    pub pilot: Option<Study>,
    pub incident: Option<Issue>,
}
#[derive(Default, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Diagnostics {
    pub sources: BTreeMap<String, LiveSource>,
    pub received: u64,
    pub rejected: u64,
    pub replays: u64,
    pub recovered: u64,
    pub dropped: u64,
    pub buffer_failures: u64,
    pub max_lag_ms: u64,
    pub history_records: u64,
    pub boundaries: u64,
    pub listener: bool,
    pub last_sync: Option<i64>,
    pub warning: Option<String>,
}
/// Volatile health information. A settings check is never proof that an
/// event arrived. Clear this scope on lock, sign-out or a grant change.
#[derive(Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LiveSource {
    pub inspection: Option<hooks::Inspection>,
    pub inspected_at: Option<i64>,
    pub received: u64,
    pub recovered: u64,
    pub last_at: Option<i64>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryChoice {
    pub key: String,
    pub last: i64,
    pub selected: bool,
    pub archived: bool,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryOptions {
    pub project: String,
    pub tool: Provider,
    pub sessions: Vec<HistoryChoice>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Fact {
    pub id: String,
    pub project: String,
    pub source: String,
    pub label: String,
    pub at: i64,
    pub sessions: Vec<String>,
    pub sha: Option<String>,
    pub worktree: Option<String>,
    pub valid: bool,
    pub shareable: bool,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceView {
    pub ready: bool,
    pub signed_in: bool,
    pub pending: Option<LinkView>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkView {
    pub attempt_id: String,
    pub expires_at: i64,
    pub display: Option<String>,
    pub channel: Option<Channel>,
    pub media: bool,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub pairing: BTreeMap<Provider, crate::pairing::Status>,
    pub recent: Option<crate::recent::List>,
    pub one_time: BTreeMap<String, crate::recent::OneTime>,
    pub journal: Journal,
    pub log_temporary: bool,
    pub app_version: &'static str,
    #[serde(flatten)]
    pub view: Snapshot,
    pub mode: Mode,
    pub sequence: u64,
    pub paused: bool,
    pub diagnostics: Diagnostics,
    pub tools: Vec<cli::Probe>,
    pub listening: Vec<Provider>,
    pub sdk_ready: bool,
    pub preview: Option<hooks::Preview>,
    pub selections: Option<HistoryOptions>,
    pub history_counts: BTreeMap<String, usize>,
    pub active_accounts: BTreeMap<Channel, String>,
    pub pricing: BTreeMap<Provider, [u64; 3]>,
    pub facts: Vec<Fact>,
    pub autostart: bool,
    pub shortcut: bool,
    pub pilot: Option<Summary>,
    pub incident: Option<Issue>,
    pub model_usage: Vec<models::Attempt>,
    pub style_inputs: BTreeMap<String, models::Input>,
    pub updates_enabled: bool,
    pub offer: Option<crate::updates::Offer>,
    pub work: bool,
    pub platform: String,
    pub smoke: bool,
    pub smoke_flow: bool,
    pub now: i64,
    pub service: ServiceView,
}
#[derive(Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Action {
    PlanReview {
        id: String,
        revision: u64,
        channel: Channel,
        due: Option<i64>,
    },
    Study {
        action: StudyAction,
    },
    Read {},
    ClearLog {},
    SetLogging {
        enabled: bool,
    },
    Demo {},
    Leave {},
    Unlock {},
    OpenWork {},
    Lock {},
    Erase {
        confirmation: String,
    },
    Select {
        session: String,
    },
    Pin {
        session: String,
    },
    Draft {
        id: String,
    },
    Channel {
        channel: Channel,
    },
    Edit {
        id: String,
        revision: u64,
        channel: Channel,
        body: String,
        caret: usize,
    },
    Card {
        id: String,
        revision: u64,
        attach: bool,
    },
    Retone {
        id: String,
        revision: u64,
        voice: Voice,
    },
    Dismiss {
        id: String,
        reason: String,
    },
    Handoff {
        note: Handoff,
    },
    Preferences {
        settings: Preferences,
    },
    Price {
        tool: Provider,
        rates: Option<[u64; 3]>,
    },
    Pause {
        paused: bool,
    },
    Project {
        id: String,
        alias: String,
        consent: Consent,
        brand: Brand,
        paused: bool,
    },
    RemoveImport {
        project: String,
    },
    Remove {
        project: String,
    },
    ForgetTool {
        tool: Provider,
    },
    Account {
        id: String,
    },
}
pub struct Runtime {
    pub pairing: crate::pairing::Pairing,
    pub recent: Option<crate::recent::Search>,
    pub journal: Journal,
    pub log_epoch: u64,
    pub data: Private,
    pub mode: Mode,
    pub vault: Option<Vault>,
    pub directory: Option<PathBuf>,
    pub diagnostics: Diagnostics,
    pub probes: BTreeMap<Provider, cli::Probe>,
    pub preview: Option<hooks::Preview>,
    pub picks: Option<(String, Provider, Vec<history::Selection>)>,
    pub autostart: bool,
    pub shortcut: bool,
    pub smoke: bool,
    pub sequence: u64,
    pub update: Option<crate::updates::Pending>,
    pub checked: BTreeSet<Provider>,
    pub work: bool,
    pub generation: u64,
}
impl Default for Runtime {
    fn default() -> Self {
        Self {
            pairing: Default::default(),
            data: Private::default(),
            journal: Journal::default(),
            log_epoch: 0,
            mode: Mode::Welcome,
            vault: None,
            directory: None,
            diagnostics: Diagnostics::default(),
            probes: BTreeMap::new(),
            preview: None,
            picks: None,
            recent: None,
            autostart: false,
            shortcut: false,
            smoke: false,
            sequence: 0,
            update: None,
            checked: BTreeSet::new(),
            work: false,
            generation: 0,
        }
    }
}
impl Private {
    pub fn mark(&mut self, event: Event, now: i64) {
        if self.incident.is_none() {
            if let Some(study) = self.pilot.as_mut() {
                study.mark(event, now)
            }
        }
    }
    pub fn outgoing(&self) -> Result<()> {
        require(
            self.incident.is_none(),
            "Sharing and paid model calls are disabled after a safety stop.",
        )
    }
    fn study(&mut self, action: StudyAction, now: i64, offset: i32) -> Result<()> {
        match action {
            StudyAction::Start {
                channels,
                consent,
                api,
            } => {
                self.outgoing()?;
                require(self.pilot.is_none(), "A study is already running")?;
                self.pilot = Some(Study::begin(
                    now, offset, channels, consent, api, &self.desk,
                )?)
            }
            StudyAction::Safety { issue } => {
                self.incident = Some(issue);
                self.paused = true;
                self.last_grant = now;
                self.pending_link = None;
                self.active_accounts.clear();
                self.desk.reviews.clear();
                for row in self
                    .desk
                    .posts
                    .values_mut()
                    .filter(|p| p.status == Delivery::Pending)
                {
                    row.status = Delivery::Cancelled
                }
            }
            StudyAction::Forget {} => self.pilot = None,
            _ => {
                self.outgoing()?;
                let study = self.pilot.as_mut().ok_or("Start a study first")?;
                require(study.left.is_none(), "This study has ended")?;
                match action {
                    StudyAction::Day { index, value } => study.check(index, value, now)?,
                    StudyAction::Stop { reason } => study.left = Some(reason),
                    StudyAction::Survey { answer } => study.survey = Some(answer.validated()?),
                    StudyAction::Mark { event } => {
                        require(
                            matches!(
                                event,
                                Event::Copied
                                    | Event::DraftOpened
                                    | Event::Reviewed
                                    | Event::InstallFailed
                                    | Event::RecoveryFailed
                            ),
                            "This event must be measured",
                        )?;
                        study.mark(event, now)
                    }
                    _ => return Err("Invalid action".into()),
                }
            }
        }
        Ok(())
    }
    pub fn grants(&self, checked: &BTreeSet<Provider>) -> os::Map {
        let mut grants = Vec::new();
        for p in self
            .desk
            .projects
            .values()
            .filter(|p| !self.paused && !p.paused && p.consent.hooks)
        {
            let Some(dir) = self.directories.get(&p.id) else {
                continue;
            };
            if !os::exact(dir, dir) {
                continue;
            }
            let Ok(folder) = os::path_tag(dir) else {
                continue;
            };
            for &tool in p.consent.tools.intersection(&self.listening) {
                if !checked.contains(&tool)
                    || crew_providers::hooks::conflicts(dir, tool).unwrap_or(true)
                {
                    continue;
                }
                grants.push(os::Grant {
                    folder: folder.clone(),
                    project: p.id.clone(),
                    tool,
                    usage: p.consent.usage,
                    since: p.since.max(self.last_grant),
                });
            }
        }
        os::Map::build(grants)
    }
    pub fn remove(&mut self, id: &str) {
        self.desk.remove_project(id);
        self.directories.remove(id);
        self.one_time.remove(id);
        self.bindings.retain(|_, b| b.project != id);
        self.watches.retain(|_, w| w.project != id);
        self.recap_watches.retain(|_, w| w.project != id);
    }
    pub fn weekly(&self, now: i64) -> Vec<Roundup> {
        if self.paused || self.incident.is_some() {
            return vec![];
        }
        self.desk
            .weekly(now, &self.recap_watches.keys().cloned().collect())
    }
    pub fn maintain(&mut self, now: i64, offset: i32) {
        self.desk.expire(now);
        self.one_time.retain(|_, r| {
            self.desk
                .ledger
                .0
                .values()
                .any(|s| s.kind == EventKind::Imported && s.session_key() == r.session)
        });
        self.recap_watches.retain(|id, w| {
            self.desk.evidence.get(id).is_some_and(|e| {
                !e.valid
                    && !e.sessions.is_empty()
                    && e.project == w.project
                    && now.saturating_sub(e.at) < 7 * 86_400_000
                    && self
                        .desk
                        .projects
                        .get(&w.project)
                        .is_some_and(|p| p.brand.public && p.consent.git)
            })
        });
        self.watches
            .retain(|id, _| self.desk.evidence.get(id).is_some_and(|e| e.valid));
        if !self.paused {
            self.desk.rank(now, offset)
        }
        let desk = &mut self.desk;
        let view = desk.snapshot(now);
        if !view
            .sessions
            .iter()
            .any(|s| Some(&s.session.id) == desk.selected.as_ref())
        {
            desk.selected = view.sessions.first().map(|s| s.session.id.clone());
        }
        if !view
            .drafts
            .iter()
            .any(|d| Some(&d.draft.id) == desk.selected_draft.as_ref())
        {
            desk.selected_draft = view.drafts.first().map(|d| d.draft.id.clone());
        }
    }
    pub fn project(&mut self, p: Project) -> Result<()> {
        require(
            !p.consent.tools.is_empty() && p.consent.tools.len() <= 2,
            "Choose a coding tool",
        )?;
        require(
            !p.consent.otel || (p.consent.usage && p.consent.tools.contains(&Provider::Claude)),
            "Choose Claude and usage first",
        )?;
        let id = p.id.clone();
        self.desk.preferences.weekly_goal = p.brand.days;
        if let Some(before) = self.desk.projects.get(&id) {
            if before.consent.history && !p.consent.history {
                self.one_time.remove(&id);
            }
            if p.brand != before.brand || p.consent != before.consent {
                self.recap_watches.retain(|_, w| w.project != id);
            }
            if p.consent != before.consent || p.paused != before.paused {
                self.last_grant = clock().0;
            }
        }
        self.desk.add_project(p)?;
        self.prune_history();
        Ok(())
    }
    pub fn prune_history(&mut self) {
        self.bindings.retain(|_, b| {
            self.directories.get(&b.project) == Some(&b.path)
                && self.selected_accounts.get(&b.tool) == Some(&b.account)
                && self
                    .desk
                    .projects
                    .get(&b.project)
                    .is_some_and(|p| p.consent.history && p.consent.tools.contains(&b.tool))
        });
        self.one_time.retain(|id, row| {
            self.desk
                .projects
                .get(id)
                .is_some_and(|p| p.consent.tools.contains(&row.tool))
        });
        let allowed = self
            .bindings
            .values()
            .flat_map(history::Bound::sessions)
            .chain(self.one_time.values().map(|s| s.session.clone()))
            .collect();
        self.desk.retain_history(&allowed);
    }
    pub fn binding(project: &str, tool: Provider) -> String {
        format!("{}-{}", project, tool.name())
    }
    pub fn ensure_source(&self, project: &str, tool: Provider) -> Result<(&Project, &Path)> {
        let p = self.desk.projects.get(project).ok_or("Choose a project")?;
        require(
            !self.paused && !p.paused && p.consent.tools.contains(&tool),
            "This source is paused",
        )?;
        let dir = self
            .directories
            .get(project)
            .ok_or("Select the project again")?;
        require(os::exact(dir, dir), "Select the project again")?;
        Ok((p, dir))
    }
    pub fn visible(&self, id: &str, rev: u64) -> Result<(&Draft, &Evidence, &Project)> {
        let d = self.desk.drafts.get(id).ok_or("Draft unavailable")?;
        let e = self
            .desk
            .evidence
            .get(&d.evidence)
            .ok_or("Source unavailable")?;
        let p = self
            .desk
            .projects
            .get(&d.project)
            .ok_or("Project missing")?;
        require(
            !self.paused
                && !d.stale
                && d.revision == rev
                && d.rejection.is_none()
                && e.valid
                && p.brand.public
                && p.consent.git
                && !p.paused,
            "Review the current version",
        )?;
        Ok((d, e, p))
    }
    pub fn style_input(&self, id: &str, revision: u64) -> Result<models::Input> {
        self.outgoing()?;
        let (d, e, p) = self.visible(id, revision)?;
        require(
            p.consent.model && d.edited.is_empty(),
            "Enable model access for an unedited draft first",
        )?;
        require(self.watches.contains_key(&e.id), "Check your source again")?;
        require(
            self.desk.selected_draft.as_deref() == Some(id),
            "Select this draft first",
        )?;
        models::Input::new(e, &p.brand, d.tone)
    }
    pub fn restyle(&mut self, id: &str, revision: u64, voice: Voice, now: i64) -> Result<()> {
        let (d, e, project) = self.visible(id, revision)?;
        require(
            d.edited.is_empty(),
            "Your edits are protected. Keep this version.",
        )?;
        let copy = templates(e, &project.brand, voice)?;
        if copy == d.copy {
            return Ok(());
        }
        self.desk.cancel_unsent(id);
        let d = self.desk.drafts.get_mut(id).ok_or("Draft unavailable")?;
        d.copy = copy;
        d.revision += 1;
        d.at = now;
        d.tone = voice;
        Ok(())
    }
    pub fn render(&self, id: &str, rev: u64) -> Result<(Attachment, Vec<u8>)> {
        let (_, e, _) = self.visible(id, rev)?;
        card::generate(&e.proof)
    }
}
impl Runtime {
    pub fn smoke_flow(&self) -> bool {
        self.smoke
            && self.mode == Mode::Demo
            && std::env::var_os("CREW_SMOKE_FLOW").is_some_and(|s| s == "1")
    }
    /// Enter the outbox only after the caller has rechecked identity and
    /// current evidence. A lost response remains unknown until a status lookup.
    pub fn dispatch_review(
        &mut self,
        selection: PostReview<'_>,
    ) -> Result<(Approval, Option<String>)> {
        let mut data = self.data.clone();
        data.outgoing()?;
        data.visible(selection.id, selection.revision)?;
        require(
            data.active_accounts
                .get(&selection.channel)
                .map(String::as_str)
                == Some(selection.account)
                && data.desk.channel == selection.channel
                && data.desk.selected_draft.as_deref() == Some(selection.id),
            "Review the selected account and draft",
        )?;
        let image = if let Some(expected) = selection.asset {
            let (metadata, bytes) = data.render(selection.id, selection.revision)?;
            require(expected == &metadata, "The approved image changed")?;
            Some(B64.encode(bytes))
        } else {
            None
        };
        let (n, o) = clock();
        data.mark(Event::Reviewed, n);
        let approved = data.desk.approve(selection, n)?;
        self.commit(data, n, o, false)?;
        let mut next = self.data.clone();
        let approved = next.desk.take_for_send(&approved.request_id)?;
        self.commit(next, n, o, false)?;
        Ok((approved, image))
    }
    pub fn require_live(&self) -> Result<()> {
        require(
            self.mode == Mode::Local && self.vault.is_some() && !self.smoke,
            "Open your local workspace first",
        )
    }
    pub fn check(&self) -> Result<()> {
        require(self.mode != Mode::Welcome, "Open a workspace first")
    }
    pub fn report(&self, now: i64) -> Report {
        let data = &self.data;
        let facts = data
            .desk
            .evidence
            .values()
            .map(|e| Fact {
                id: e.id.clone(),
                project: e.project.clone(),
                source: e.proof.label(),
                label: e.topic.label().into(),
                at: e.at,
                sessions: e.sessions.iter().cloned().collect(),
                sha: e.commit.as_ref().map(|c| c[..7].to_owned()),
                worktree: data.watches.get(&e.id).and_then(|w| {
                    if !e.valid {
                        return None;
                    }
                    let branch = w.branch.as_deref()?;
                    let id = key(&[&e.project, branch]);
                    Some(format!("Branch {} · {}", &id[..7], w.counts?.summary()))
                }),
                valid: e.valid,
                shareable: e.valid
                    && e.proof.score() > 0
                    && data
                        .desk
                        .projects
                        .get(&e.project)
                        .is_some_and(|p| p.brand.public && !p.paused && p.consent.git),
            })
            .collect();
        let selections = self.picks.as_ref().map(|(project, tool, items)| {
            let b = data.bindings.get(&Private::binding(project, *tool));
            HistoryOptions {
                project: project.clone(),
                tool: *tool,
                sessions: items
                    .iter()
                    .map(|x| HistoryChoice {
                        key: x.session.clone(),
                        last: x.last,
                        archived: x.archived,
                        selected: b.is_some_and(|b| b.selected.contains(&x.id)),
                    })
                    .collect(),
            }
        });
        let style_inputs = data
            .desk
            .selected_draft
            .iter()
            .filter_map(|id| {
                let d = data.desk.drafts.get(id)?;
                data.style_input(id, d.revision)
                    .ok()
                    .map(|item| (id.clone(), item))
            })
            .collect();
        Report {
            pairing: self.pairing.status(),
            recent: self.recent_list(now),
            one_time: self.data.one_time.clone(),
            pilot: data
                .pilot
                .as_ref()
                .map(|s| s.summary(&data.desk, now, data.incident.is_some())),
            incident: data.incident,
            model_usage: data.model_usage.recent(now),
            style_inputs,
            view: {
                let mut snapshot = data.desk.snapshot(now);
                if !data.recap_watches.is_empty() || data.paused || data.incident.is_some() {
                    snapshot.roundups = data.weekly(now);
                }
                snapshot
            },
            mode: self.mode,
            sequence: self.sequence,
            paused: data.paused,
            tools: self.probes.values().cloned().collect(),
            listening: data.listening.iter().copied().collect(),
            sdk_ready: data.sdk.is_some(),
            preview: self.preview.clone(),
            selections,
            history_counts: data
                .bindings
                .iter()
                .map(|(k, b)| (k.clone(), b.selected.len()))
                .collect(),
            active_accounts: data.active_accounts.clone(),
            pricing: data.pricing.clone(),
            facts,
            diagnostics: self.diagnostics.clone(),
            journal: self.journal.visible(now),
            log_temporary: self.journal.pending,
            app_version: env!("CARGO_PKG_VERSION"),
            autostart: self.autostart,
            shortcut: self.shortcut,
            updates_enabled: crate::updates::Source::config().is_ok() && self.mode == Mode::Local,
            offer: self.update.as_ref().map(|u| u.offer.clone()),
            work: self.work,
            platform: std::env::consts::OS.into(),
            smoke: self.smoke,
            smoke_flow: self.smoke_flow(),
            now,
            service: ServiceView {
                ready: self.mode == Mode::Local && crew_providers::account::Config::enabled(),
                signed_in: data.login.is_some(),
                pending: data
                    .pending_link
                    .as_ref()
                    .filter(|l| l.expires_at > now)
                    .map(|l| LinkView {
                        attempt_id: l.attempt_id.clone(),
                        expires_at: l.expires_at,
                        display: l.display.clone(),
                        channel: l.channel,
                        media: l.media,
                    }),
            },
        }
    }
    pub fn map(&self) -> os::Map {
        self.data.grants(&self.checked)
    }
    pub fn refresh_map(&self) -> Result<()> {
        if let Some(root) = self.directory.as_deref() {
            self.map()
                .write(root)
                .map_err(|_| "Capture settings could not be saved")?;
        }
        Ok(())
    }
    pub fn disable_capture(&mut self) -> Result<()> {
        self.diagnostics.sources.clear();
        self.diagnostics.dropped = 0;
        self.diagnostics.buffer_failures = 0;
        if let Some(root) = self.directory.as_deref() {
            os::Map::build(vec![])
                .write(root)
                .map_err(|_| "Disable the local relay first")?;
            os::queue::clear(root).map_err(|_| "Could not remove pending signals")?
        }
        Ok(())
    }
    fn reset(&mut self) {
        let flags = (
            self.smoke,
            self.shortcut,
            self.autostart,
            self.sequence,
            self.diagnostics.listener,
        );
        let generation = self.generation.wrapping_add(1);
        *self = Self::default();
        self.generation = generation;
        (
            self.smoke,
            self.shortcut,
            self.autostart,
            self.sequence,
            self.diagnostics.listener,
        ) = flags;
        self.sequence += 1;
    }
    pub fn lock(&mut self) -> Result<()> {
        self.disable_capture()?;
        if let Some(v) = &self.vault {
            let _ = v.checkpoint();
        }
        self.reset();
        Ok(())
    }
    pub fn commit(&mut self, mut next: Private, now: i64, offset: i32, rank: bool) -> Result<()> {
        self.check()?;
        if rank {
            next.maintain(now, offset)
        }
        if next.incident.is_none() {
            if let Some(study) = next.pilot.as_mut() {
                study.observe(&next.desk, now);
            }
        }
        next.model_usage.0.retain(|a| a.at > now - 30 * models::DAY);
        if self.mode == Mode::Local {
            let prev = self.map();
            let after = next.grants(&self.checked);
            let change = prev.epoch != after.epoch;
            if change {
                self.disable_capture()?
            }
            self.vault
                .as_mut()
                .ok_or("Unlock local storage")?
                .save(&next)
                .map_err(|_| "Could not save. The previous version is still on disk.")?;
            self.data = next;
            if change {
                self.refresh_map()?
            }
        } else {
            self.data = next
        }
        self.sequence += 1;
        Ok(())
    }
    pub fn asset(&self, id: &str, rev: u64) -> Result<String> {
        self.check()?;
        let d = self.data.visible(id, rev)?.0;
        let (attachment, bytes) = self.data.render(id, rev)?;
        require(
            d.attachment.as_ref() == Some(&attachment),
            "The image has changed. Attach it again.",
        )?;
        Ok(format!("data:image/png;base64,{}", B64.encode(bytes)))
    }
    pub fn restore(&mut self, v: Vault, dir: PathBuf, work: bool) -> Result<()> {
        require(
            self.mode == Mode::Welcome && !self.smoke,
            "Close the active workspace first",
        )?;
        let (now, offset) = clock();
        let mut next: Private = v
            .load()
            .map_err(|_| "Workspace is unavailable. Original data preserved.")?;
        next.desk.migrate_cursors();
        for p in next
            .desk
            .posts
            .values_mut()
            .filter(|o| o.status == Delivery::Pending)
        {
            p.status = Delivery::Cancelled
        }
        self.reset();
        self.journal = v.journal().unwrap_or_else(|_| Journal {
            disabled: true,
            pending: true,
            ..Default::default()
        });
        self.journal = self.journal.visible(now);
        self.vault = Some(v);
        self.mode = Mode::Local;
        self.directory = Some(dir);
        self.work = work;
        next.prune_history();
        // Never restart a CLI process or grant a socket feed on unlock.
        // An explicit verification is necessary before new collection.
        for (&tool, path) in &next.executables {
            self.probes.insert(
                tool,
                cli::Probe {
                    tool,
                    version: None,
                    location: Some(path.to_string_lossy().to_string()),
                    installed: path.is_file(),
                    supported: false,
                    signed_in: false,
                    state: "verifyToResume".into(),
                    account: None,
                },
            );
        }
        if let Err(error) = self
            .commit(next, now, offset, true)
            .and_then(|_| self.refresh_map())
        {
            self.reset();
            return Err(error);
        }
        Ok(())
    }
    pub fn act(&mut self, action: Action) -> Result<()> {
        use Action::*;
        let (now, offset) = clock();
        match action {
            Read {} => return Ok(()),
            ClearLog {} => return self.reset_log(self.journal.disabled),
            SetLogging { enabled } => {
                self.require_live()?;
                if self.journal.disabled == enabled {
                    self.reset_log(!enabled)?;
                }
                return Ok(());
            }
            Demo {} => {
                require(
                    self.mode == Mode::Welcome,
                    "Close the current workspace first",
                )?;
                self.reset();
                self.mode = Mode::Demo;
                self.data.desk = demo::sample(now, offset);
                self.data.desk.channel = crew_core::Channel::X;
                self.data.maintain(now, offset);
                return Ok(());
            }
            Leave {} | Lock {} => return self.lock(),
            Unlock {} | OpenWork {} => {
                let work = matches!(action, OpenWork {});
                require(
                    self.mode == Mode::Welcome && !self.smoke,
                    "Exit the demo first",
                )?;
                let dir = os::root().map_err(|_| "User directory unavailable")?;
                os::ensure_private(&dir).map_err(|_| "Local data unavailable")?;
                let store = if work {
                    dir.join("profile-work")
                } else {
                    dir.clone()
                };
                let v = Vault::unlock(&store)
                    .map_err(|_| "Workspace is locked. Check your OS key store.")?;
                return self.restore(v, dir, work);
            }
            Erase { confirmation } => {
                self.require_live()?;
                require(confirmation == "DELETE", "Type DELETE to erase local data")?;
                self.disable_capture()?;
                let deletion = self.vault.take().ok_or("Storage unavailable")?.erase();
                self.reset();
                return deletion.map_err(|_| "Could not fully erase local data".into());
            }
            _ => self.check()?,
        }
        let mut next = self.data.clone();
        let forget = if let ForgetTool { tool } = &action {
            Some(*tool)
        } else {
            None
        };
        let mut rank = false;
        let desk = &mut next.desk;
        match action {
            Study { action } => next.study(action, now, offset)?,
            PlanReview {
                id,
                revision,
                channel,
                due,
            } => {
                if let Some(due) = due {
                    next.visible(&id, revision)?;
                    let account = next
                        .active_accounts
                        .get(&channel)
                        .and_then(|key| next.desk.connections.get(key))
                        .map(|c| (c.id.clone(), c.version));
                    next.desk
                        .save_slot(&id, revision, channel, due, account, now)?;
                    next.mark(Event::Reviewed, now);
                } else {
                    next.desk.reviews.remove(&id);
                }
            }
            Select { session } => {
                desk.handoff(&session, now)?;
                desk.selected = Some(session)
            }
            Pin { session } => desk.toggle_pin(&session)?,
            Draft { id } => {
                require(
                    desk.snapshot(now).drafts.iter().any(|d| d.draft.id == id),
                    "Choose an available draft",
                )?;
                desk.selected_draft = Some(id);
                next.mark(Event::DraftOpened, now);
            }
            Channel { channel } => desk.channel = channel,
            Edit {
                id,
                revision,
                channel,
                body,
                caret,
            } => {
                let a = next.visible(&id, revision)?.0.attachment.clone();
                next.desk.revise(
                    crew_core::DraftEdit {
                        id: &id,
                        revision,
                        channel,
                        text: body,
                        caret,
                        asset: a,
                    },
                    now,
                )?;
                if next
                    .desk
                    .drafts
                    .get(&id)
                    .is_some_and(|d| d.revision != revision)
                {
                    next.mark(Event::Edited, now);
                    next.mark(Event::Reviewed, now)
                }
            }
            Card {
                id,
                revision,
                attach,
            } => {
                let d = next.visible(&id, revision)?.0;
                let ch = next.desk.channel;
                let body = d.copy.get(ch).to_owned();
                let a = if attach {
                    Some(next.render(&id, revision)?.0)
                } else {
                    None
                };
                let caret = next.desk.caret(&id, ch);
                next.desk.revise(
                    crew_core::DraftEdit {
                        id: &id,
                        revision,
                        channel: ch,
                        text: body,
                        caret,
                        asset: a,
                    },
                    now,
                )?;
            }
            Retone {
                id,
                revision,
                voice,
            } => {
                next.restyle(&id, revision, voice, now)?;
            }
            Dismiss { id, reason } => {
                desk.reject(&id, &reason)?;
                next.mark(Event::Reviewed, now);
                next.mark(Event::Rejected, now);
                rank = true;
            }
            Handoff { note } => desk.save_handoff(note, now)?,
            Preferences { settings } => {
                require(
                    settings.hour.is_none_or(|v| v < 24) && settings.weekly_goal <= 7,
                    "Check suggestion settings",
                )?;
                let turned_off = desk.preferences.notifications && !settings.notifications;
                desk.preferences = settings;
                if turned_off {
                    next.mark(Event::NotificationsOff, now)
                }
            }
            Price { tool, rates } => {
                if let Some(r) = rates {
                    require(r.iter().all(|v| *v < 1_000_000_000_000), "Check prices")?;
                    next.pricing.insert(tool, r);
                } else {
                    next.pricing.remove(&tool);
                }
            }
            Pause { paused } => {
                self.discard_recent(None);
                next.paused = paused;
                next.last_grant = now;
                for row in next
                    .desk
                    .posts
                    .values_mut()
                    .filter(|p| p.status == Delivery::Pending)
                {
                    row.status = Delivery::Cancelled
                }
                rank = !paused;
                self.picks = None;
            }
            Project {
                id,
                alias,
                consent,
                brand,
                paused,
            } => {
                let original = desk.projects.get(&id).ok_or("Choose an existing project")?;
                if self.mode == Mode::Local {
                    require(
                        consent
                            .tools
                            .difference(&original.consent.tools)
                            .all(|t| self.checked.contains(t)),
                        "Check the new tool login before granting access",
                    )?;
                }
                let since = original.since;
                next.project(crew_core::Project {
                    id,
                    alias,
                    consent,
                    brand,
                    paused,
                    since,
                })?;
                rank = true;
                self.picks = None;
            }
            RemoveImport { project } => {
                self.require_live()?;
                require(
                    next.one_time.remove(&project).is_some(),
                    "This one-time import is no longer available",
                )?;
                next.prune_history();
                rank = true;
            }
            Remove { project } => {
                next.remove(&project);
                self.picks = None;
                rank = true
            }
            ForgetTool { tool } => {
                self.discard_recent(None);
                self.cancel_pair(tool);
                self.probes.remove(&tool);
                self.picks = None;
                self.checked.remove(&tool);
                next.executables.remove(&tool);
                // Retain the one-way ownership binding until the associated workspace
                // is empty. Revoking one reader cannot transfer its historical work.
                if next.desk.projects.is_empty() {
                    next.selected_accounts.remove(&tool);
                }
                next.listening.remove(&tool);
                next.bindings.retain(|_, b| b.tool != tool);
                next.recap_watches.retain(|_, w| {
                    !next
                        .desk
                        .projects
                        .get(&w.project)
                        .is_some_and(|p| p.consent.tools.contains(&tool))
                });
                for p in next
                    .desk
                    .projects
                    .values_mut()
                    .filter(|p| p.consent.tools.contains(&tool))
                {
                    p.consent.tools.remove(&tool);
                    if p.consent.tools.is_empty() {
                        p.paused = true
                    }
                    if tool == Provider::Claude {
                        p.consent.otel = false
                    }
                }
                next.prune_history();
                if tool == Provider::Claude {
                    next.sdk = None
                }
                rank = true;
            }
            Account { id } => {
                let channel = desk
                    .connections
                    .get(&id)
                    .ok_or("Choose a connected account")?
                    .channel;
                if next.active_accounts.get(&channel) != Some(&id) {
                    desk.reviews.retain(|_, s| s.channel != channel);
                    for o in desk
                        .posts
                        .values_mut()
                        .filter(|p| p.status == Delivery::Pending && p.approval.channel == channel)
                    {
                        o.status = Delivery::Cancelled
                    }
                    next.active_accounts.insert(channel, id);
                }
            }
            _ => return Err("Unknown action".into()),
        }
        self.commit(next, now, offset, rank)?;
        if let Some(tool) = forget {
            self.forget_log(tool);
        }
        Ok(())
    }
}
