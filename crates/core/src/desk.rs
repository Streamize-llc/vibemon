use crate::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Deserialize, Serialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Consent {
    pub tools: BTreeSet<Provider>,
    pub history: bool,
    pub hooks: bool,
    pub usage: bool,
    pub otel: bool,
    pub git: bool,
    pub model: bool,
    pub metrics: bool,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub id: String,
    pub alias: String,
    pub consent: Consent,
    pub brand: Brand,
    pub since: i64,
    pub paused: bool,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Handoff {
    pub session: String,
    #[serde(default)]
    pub revision: String,
    pub goal: String,
    pub change: String,
    pub result: String,
    pub risk: String,
    pub next: String,
    pub source: Option<String>,
    pub edited: bool,
}
impl Handoff {
    pub fn from(session: &Session, proof: Option<&Evidence>) -> Self {
        let subject = proof.map(|e| e.topic.label()).unwrap_or("the current task");
        let change = match session.last_kind {
            EventKind::ToolOk => "Last recorded tool finished successfully.",
            EventKind::ToolFailed => "A tool reported an error.",
            EventKind::End => "The session ended.",
            EventKind::Imported => {
                "A saved conversation is available. File changes haven’t been verified."
            }
            EventKind::Stop => "The agent returned to idle.",
            EventKind::Permission => "A permission request is waiting.",
            EventKind::Resolved => "The prompt closed. The decision is unknown.",
            _ => "Check the last recorded activity.",
        };
        let risk = match session.phase {
            Phase::Review => "Review the request in the original terminal.",
            Phase::Unknown => "The last signal may be stale. Check the original session.",
            Phase::Failed => "Resolve the failed step before continuing.",
            Phase::Stopped => "This turn was interrupted.",
            _ => "Local work does not confirm a production release.",
        };
        let next = match session.phase {
            Phase::Review => "Open the waiting session and decide there.",
            Phase::Failed => "Read the failure and rerun the smallest relevant check.",
            _ if session.last_kind == EventKind::Imported
                && proof.is_some_and(|p| p.proof == Proof::Conversation) =>
            {
                match proof.map(|e| e.topic).unwrap_or(Topic::General) {
                    Topic::Auth => "Try the sign-in flow and check the first step that fails.",
                    Topic::Tests => "Open the latest test output and rerun the first failing case.",
                    Topic::Sync => "Check the same item on both sides before retrying sync.",
                    Topic::Startup | Topic::Performance => {
                        "Repeat the slow action and measure the elapsed time."
                    }
                    Topic::Packaging => "Check the installation on a clean profile.",
                    Topic::Preview => "Open a sample file and check its preview.",
                    Topic::Accessibility | Topic::Interface => {
                        "Walk through the updated screen using the keyboard."
                    }
                    Topic::Export => "Export a sample and check the resulting file.",
                    Topic::Search => "Try a known query and compare the returned items.",
                    Topic::Bugfix => "Reproduce the original failure and check what still breaks.",
                    Topic::Storage => {
                        "Reopen the workspace and check that the saved state returns."
                    }
                    Topic::Publishing => {
                        "Review the draft and confirm its evidence before sharing."
                    }
                    Topic::Monitoring => {
                        "Compare the last recorded activity with the original session."
                    }
                    Topic::Handoff => {
                        "Open the previous handoff and confirm the next unfinished task."
                    }
                    Topic::Editor => "Reopen the edited item and check whether changes were saved.",
                    Topic::General => {
                        "Open the original conversation and confirm the next unfinished step."
                    }
                }
            }
            _ if proof.is_some_and(|p| matches!(p.proof, Proof::Commit)) => {
                "Verify the revision with a local test report."
            }
            _ => "Check the latest revision and resume the next unfinished step.",
        };
        Self {
            session: session.id.clone(),
            revision: String::new(),
            goal: format!("Continue work on {subject}."),
            change: change.into(),
            result: proof
                .map(|p| p.proof.label())
                .unwrap_or_else(|| "No outcome confirmed.".into()),
            risk: risk.into(),
            next: next.into(),
            source: proof.map(|p| p.id.clone()),
            edited: false,
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Connection {
    pub id: String,
    pub channel: Channel,
    pub version: u64,
    pub display: String,
    pub writable: bool,
    pub media: bool,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Attachment {
    pub sha256: String,
    pub alt: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Approval {
    pub request_id: String,
    pub channel: Channel,
    pub connection_id: String,
    pub connection_version: u64,
    pub draft_id: String,
    pub draft_version: u64,
    pub body: String,
    pub content_hash: String,
    pub attachment: Option<Attachment>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Delivery {
    Pending,
    Unknown,
    Confirmed,
    LinkPending,
    Failed,
    Cancelled,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MetricsAt {
    pub day: u8,
    pub checked_at: i64,
    pub values: BTreeMap<String, u64>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Outbox {
    pub approval: Approval,
    pub created: i64,
    pub status: Delivery,
    pub remote_id: Option<String>,
    pub url: Option<String>,
    pub job: Option<String>,
    pub published_at: Option<i64>,
    pub metrics: BTreeMap<String, u64>,
    #[serde(default)]
    pub snapshots: Vec<MetricsAt>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Draft {
    pub id: String,
    pub project: String,
    pub evidence: String,
    pub group: String,
    pub day: String,
    pub copy: Versions,
    pub edited: BTreeSet<Channel>,
    pub revision: u64,
    pub at: i64,
    pub rejection: Option<String>,
    pub stale: bool,
    pub attachment: Option<Attachment>,
    pub tone: Voice,
}
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Preferences {
    pub quiet: bool,
    pub notifications: bool,
    pub hour: Option<u8>,
    pub reduced_motion: bool,
    pub weekly_goal: u8,
}
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Desk {
    pub projects: BTreeMap<String, Project>,
    pub ledger: Ledger,
    pub evidence: BTreeMap<String, Evidence>,
    #[serde(deserialize_with = "crate::handoff::load")]
    pub handoffs: BTreeMap<String, SavedHandoff>,
    pub drafts: BTreeMap<String, Draft>,
    pub pins: Vec<String>,
    pub connections: BTreeMap<String, Connection>,
    pub posts: BTreeMap<String, Outbox>,
    #[serde(default)]
    pub reviews: BTreeMap<String, ReviewSlot>,
    pub preferences: Preferences,
    pub notified: BTreeSet<String>,
    pub last_suggestion: Option<i64>,
    pub exclusions: BTreeMap<String, String>,
    pub issued: BTreeMap<String, BTreeSet<String>>,
    pub selected: Option<String>,
    pub selected_draft: Option<String>,
    pub channel: Channel,
    #[serde(
        default,
        rename = "cursors",
        skip_serializing_if = "BTreeMap::is_empty"
    )]
    pub legacy_cursors: BTreeMap<String, usize>,
    #[serde(default)]
    pub channel_cursors: BTreeMap<String, BTreeMap<Channel, usize>>,
}
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionView {
    #[serde(flatten)]
    pub session: Session,
    pub title: String,
    pub alias: String,
    pub pinned: bool,
    pub handoff: Handoff,
}
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftView {
    #[serde(flatten)]
    pub draft: Draft,
    pub claim: String,
    pub source: String,
    pub title: String,
    pub why: String,
    pub audience: String,
    pub kind: String,
    pub revision_label: Option<String>,
}
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Receipt {
    pub request_id: String,
    pub draft_id: String,
    pub channel: Channel,
    pub status: Delivery,
    pub url: Option<String>,
    pub published_at: Option<i64>,
    pub metrics: BTreeMap<String, u64>,
    pub snapshots: Vec<MetricsAt>,
    pub has_id: bool,
}
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub projects: Vec<Project>,
    pub sessions: Vec<SessionView>,
    pub drafts: Vec<DraftView>,
    pub pins: Vec<String>,
    pub connections: Vec<Connection>,
    pub posts: Vec<Receipt>,
    pub preferences: Preferences,
    pub reviews: Vec<ReviewSlot>,
    pub roundups: Vec<Roundup>,
    pub selected: Option<String>,
    pub selected_draft: Option<String>,
    pub channel: Channel,
    pub exclusions: Vec<String>,
    pub cursors: BTreeMap<String, usize>,
}
pub fn fingerprint(body: &str, attachment: Option<&Attachment>) -> String {
    // Canonical JSON array, also used by both server validators.
    digest(
        serde_json::to_vec(&(
            body,
            attachment.map(|a| a.sha256.as_str()),
            attachment.map(|a| a.alt.as_str()),
        ))
        .expect("string array"),
    )
}
pub fn day_key(now: i64, offset: i32) -> String {
    let moment = jiff::Timestamp::from_millisecond(
        now.saturating_add(offset.clamp(-840, 840) as i64 * 60_000),
    )
    .unwrap_or(jiff::Timestamp::UNIX_EPOCH);
    jiff::tz::Offset::UTC.to_datetime(moment).date().to_string()
}
pub struct DraftEdit<'a> {
    pub id: &'a str,
    pub revision: u64,
    pub channel: Channel,
    pub text: String,
    pub caret: usize,
    pub asset: Option<Attachment>,
}

pub struct PostReview<'a> {
    pub id: &'a str,
    pub revision: u64,
    pub account: &'a str,
    pub version: u64,
    pub channel: Channel,
    pub visible: &'a str,
    pub asset: Option<&'a Attachment>,
}

impl Desk {
    pub fn add_project(&mut self, p: Project) -> Result<()> {
        require(
            opaque(&p.id)
                && !p.alias.trim().is_empty()
                && p.alias.len() <= 80
                && !sensitive(&p.alias),
            "Choose a short project alias",
        )?;
        p.brand.validate()?;
        if let Some(prev) = self.projects.get(&p.id).cloned() {
            if !p.consent.metrics && prev.consent.metrics {
                for receipt in self.posts.values_mut().filter(|r| {
                    self.drafts
                        .get(&r.approval.draft_id)
                        .is_some_and(|d| d.project == p.id)
                }) {
                    receipt.metrics.clear();
                    receipt.snapshots.clear();
                }
            }
            if prev.brand != p.brand || prev.consent != p.consent || prev.paused != p.paused {
                let ids = self
                    .drafts
                    .values()
                    .filter(|d| d.project == p.id)
                    .map(|d| d.id.clone())
                    .collect::<Vec<_>>();
                for id in ids {
                    self.cancel_unsent(&id);
                    let d = self.drafts.get_mut(&id).unwrap();
                    if prev.brand != p.brand || !p.brand.public {
                        d.stale = true;
                        if !d.edited.contains(&Channel::X) {
                            d.copy.x.clear();
                        }
                        if !d.edited.contains(&Channel::Threads) {
                            d.copy.threads.clear();
                        }
                    }
                }
            }
        }
        self.projects.insert(p.id.clone(), p);
        self.prune_usage();
        Ok(())
    }
    fn prune_usage(&mut self) {
        let mut derived = BTreeSet::new();
        self.ledger.0.retain(|_, s| {
            let Some(usage) = &s.usage else { return true };
            let enabled = self.projects.get(&s.project).is_some_and(|p| {
                p.consent.usage
                    && p.consent.tools.contains(&s.source)
                    && (usage.basis != Basis::Otel || p.consent.otel)
            });
            if s.imported_usage() {
                if enabled {
                    derived.insert(s.session_key());
                }
                return enabled;
            }
            if !enabled {
                s.usage = None;
            }
            true
        });
        if derived.is_empty() {
            return;
        }
        for s in self.ledger.0.values().filter(|s| !s.imported_usage()) {
            derived.remove(&s.session_key());
        }
        self.ledger
            .0
            .retain(|_, s| !s.imported_usage() || !derived.contains(&s.session_key()));
    }
    /// Withdraw a history grant without deleting the user's CLI files or
    /// independently collected hooks for a session with the same UUID.
    pub fn retain_history(&mut self, allowed: &BTreeSet<String>) {
        let mut withdrawn = BTreeSet::new();
        self.ledger.0.retain(|_, s| {
            if s.kind != EventKind::Imported || allowed.contains(&s.session_key()) {
                return true;
            }
            withdrawn.insert(s.session_key());
            false
        });
        self.evidence.retain(|_, e| {
            if e.proof != Proof::Conversation {
                return true;
            }
            withdrawn.extend(e.sessions.difference(allowed).cloned());
            e.sessions.retain(|s| allowed.contains(s));
            !e.sessions.is_empty()
        });
        self.prune_usage();
        if withdrawn.is_empty() {
            return;
        }
        let mut stale = Vec::new();
        for e in self.evidence.values_mut() {
            if !e.sessions.is_disjoint(&withdrawn) {
                e.sessions.retain(|s| !withdrawn.contains(s));
                if e.sessions.is_empty() {
                    stale.push(e.id.clone());
                }
            }
        }
        for id in stale {
            self.invalidate(&id);
        }
        let remaining: BTreeSet<_> = self.ledger.0.values().map(Signal::session_key).collect();
        self.handoffs.retain(|s, _| remaining.contains(s));
        self.pins.retain(|s| remaining.contains(s));
        self.sweep();
    }
    pub fn remove_project(&mut self, id: &str) {
        self.projects.remove(id);
        let sessions: BTreeSet<_> = self
            .ledger
            .0
            .values()
            .filter(|e| e.project == id)
            .map(Signal::session_key)
            .collect();
        self.ledger.0.retain(|_, e| e.project != id);
        self.pins.retain(|s| !sessions.contains(s));
        self.handoffs.retain(|k, _| !sessions.contains(k));
        self.evidence.retain(|_, e| e.project != id);
        self.drafts.retain(|_, d| d.project != id);
        self.sweep();
    }
    fn sweep(&mut self) {
        self.posts
            .retain(|_, p| self.drafts.contains_key(&p.approval.draft_id));
        self.exclusions
            .retain(|id, _| self.evidence.contains_key(id));
        self.reviews.retain(|id, _| self.drafts.contains_key(id));
        self.legacy_cursors
            .retain(|id, _| self.drafts.contains_key(id));
        self.channel_cursors
            .retain(|id, _| self.drafts.contains_key(id));
        if self
            .selected
            .as_ref()
            .is_some_and(|id| !self.ledger.0.values().any(|v| &v.session_key() == id))
        {
            self.selected = None;
        }
        if self
            .selected_draft
            .as_ref()
            .is_some_and(|id| !self.drafts.contains_key(id))
        {
            self.selected_draft = None;
        }
    }
    pub fn expire(&mut self, now: i64) {
        self.ledger.expire(now);
        self.prune_usage();
        self.reviews
            .retain(|_, s| now.saturating_sub(s.due) < 86_400_000);
        let ids: BTreeSet<_> = self.ledger.0.values().map(Signal::session_key).collect();
        self.handoffs.retain(|s, _| ids.contains(s));
        self.pins.retain(|s| ids.contains(s));
        self.evidence.retain(|_, e| now - e.at < 30 * 86_400_000);
        self.drafts
            .retain(|_, d| now - d.at < 30 * 86_400_000 && self.evidence.contains_key(&d.evidence));
        self.notified.retain(|id| {
            !id.starts_with("story-") || id[6..] >= day_key(now - 32 * 86_400_000, 0)[..]
        });
        self.issued
            .retain(|day, _| day >= &day_key(now - 32 * 86_400_000, 0));
        self.sweep();
    }
    /// One explicitly selected conversation in a newly created project. This
    /// does not enable polling, general history access, or hook collection.
    pub fn receive_once(&mut self, s: Signal, now: i64) -> Result<bool> {
        let project = self.projects.get(&s.project).ok_or("Choose a project")?;
        require(
            !project.paused
                && project.since == now
                && !project.consent.history
                && project.consent.tools.contains(&s.source)
                && s.kind == EventKind::Imported
                && s.usage.is_none()
                && s.request.is_none()
                && s.correlation.is_none()
                && s.at >= now.saturating_sub(7 * 86_400_000)
                && s.at <= now + 30_000
                && !self.ledger.0.values().any(|r| r.project == s.project),
            "Choose one recent conversation for a new project",
        )?;
        self.ledger.ingest(s, now, false)
    }
    pub fn receive(&mut self, mut s: Signal, now: i64, history: bool) -> Result<bool> {
        let project = self
            .projects
            .get(&s.project)
            .ok_or("Project is not allowed")?;
        require(
            !project.paused
                && project.consent.tools.contains(&s.source)
                && if history {
                    project.consent.history && s.at >= project.since.saturating_sub(7 * 86_400_000)
                } else {
                    project.consent.hooks && s.at >= project.since
                },
            "Capture is off for this source",
        )?;
        if !project.consent.usage {
            s.usage = None;
        }
        self.ledger.ingest(s, now, project.consent.otel)
    }
    pub fn record(&mut self, e: Evidence) -> Result<bool> {
        let p = self.projects.get(&e.project).ok_or("Unknown project")?;
        require(
            !p.paused && (e.proof == Proof::Conversation || p.consent.git),
            "Evidence is disabled",
        )?;
        require(
            e.sessions.iter().all(|id| {
                self.ledger
                    .0
                    .values()
                    .any(|s| s.project == p.id && &s.session_key() == id)
            }),
            "Unrelated session",
        )?;
        if let Some(old) = self.evidence.get_mut(&e.id) {
            old.sessions.extend(e.sessions);
            // Evidence must be explicitly reconfirmed after a withdrawal.
            return Ok(false);
        }
        self.evidence.insert(e.id.clone(), e);
        Ok(true)
    }
    /// Only the explicit re-link action may restore a withdrawn proof.
    /// Never restore its old approval, image or reminder.
    pub fn reconfirm(&mut self, e: Evidence, now: i64) -> Result<()> {
        let id = e.id.clone();
        let old = self.evidence.get(&id).ok_or("Source unavailable")?;
        require(
            !old.valid
                && e.valid
                && e.project == old.project
                && e.commit == old.commit
                && e.proof == old.proof
                && e.topic == old.topic,
            "Check this result again",
        )?;
        require(
            e.at <= now + 30_000 && now.saturating_sub(e.at) <= 7 * 86_400_000,
            "Use a recent result",
        )?;
        let brand = self
            .projects
            .get(&e.project)
            .ok_or("Project unavailable")?
            .brand
            .clone();
        let group = e.group();
        let draft_id = key(&[&group, &id, &digest(serde_json::to_vec(&brand).unwrap())]);
        let reusable = self
            .drafts
            .get(&draft_id)
            .filter(|d| d.stale && d.rejection.is_none())
            .filter(|_| !self.drafts.values().any(|d| d.group == group && !d.stale))
            .filter(|_| {
                !self.posts.values().any(|p| {
                    p.approval.draft_id == draft_id
                        && !matches!(p.status, Delivery::Cancelled | Delivery::Failed)
                })
            })
            .and_then(|d| templates(&e, &brand, d.tone).ok());
        // Validate the currently granted project and session before mutating.
        self.record(e.clone())?;
        self.evidence.insert(id, e);
        if let Some(copy) = reusable {
            self.cancel_unsent(&draft_id);
            let d = self.drafts.get_mut(&draft_id).unwrap();
            for ch in [Channel::X, Channel::Threads] {
                if !d.edited.contains(&ch) {
                    d.copy.set(ch, copy.get(ch).to_owned());
                }
            }
            d.revision += 1;
            d.attachment = None;
            d.stale = false;
            d.at = now;
        }
        Ok(())
    }
    pub fn invalidate(&mut self, id: &str) {
        if let Some(e) = self.evidence.get_mut(id) {
            e.valid = false
        }
        let ids: Vec<_> = self
            .drafts
            .values()
            .filter(|d| d.evidence == id)
            .map(|d| d.id.clone())
            .collect();
        for id in ids {
            self.cancel_unsent(&id);
            let d = self.drafts.get_mut(&id).unwrap();
            d.stale = true;
            d.attachment = None;
            // A withdrawn result cannot survive as copyable generated text.
            if !d.edited.contains(&Channel::X) {
                d.copy.x.clear()
            }
            if !d.edited.contains(&Channel::Threads) {
                d.copy.threads.clear()
            }
        }
    }
    pub fn rank(&mut self, now: i64, offset: i32) {
        let day = day_key(now, offset);
        let mut list: Vec<_> = self.evidence.values().cloned().collect();
        list.sort_by_cached_key(|e| {
            (
                std::cmp::Reverse(e.proof.score()),
                std::cmp::Reverse(self.prior(e).weight()),
                std::cmp::Reverse(e.at),
                e.id.clone(),
            )
        });
        let mut groups = BTreeSet::new();
        self.exclusions.clear();
        for e in list {
            let Some(p) = self.projects.get(&e.project) else {
                continue;
            };
            let b = &p.brand;
            let group = e.group();
            let id = key(&[&group, &e.id, &digest(serde_json::to_vec(b).unwrap())]);
            let existing = self.drafts.get(&id);
            let prior = self
                .drafts
                .values()
                .find(|d| d.group == group && !d.stale && d.id != id);
            let rejected = if p.paused || !b.public || !p.consent.git {
                Some("Private or paused")
            } else if !e.valid || e.proof.score() == 0 || e.topic == Topic::General {
                Some("Needs verifiable evidence")
            } else if e.at > now + 30_000 || now.saturating_sub(e.at) > 7 * 86_400_000 {
                Some("Outside this week")
            } else if !groups.insert(group.clone()) {
                Some("Duplicate work")
            } else if self.posts.values().any(|o| {
                self.drafts
                    .get(&o.approval.draft_id)
                    .is_some_and(|d| d.group == group)
                    && matches!(o.status, Delivery::Confirmed | Delivery::LinkPending)
            }) {
                Some("Already shared")
            } else if self
                .drafts
                .values()
                .any(|d| d.evidence == e.id && d.rejection.is_some())
            {
                Some("Dismissed")
            } else if existing.is_some_and(|d| d.stale) {
                Some("Recheck the earlier source")
            } else if existing.is_some() {
                continue;
            } else if prior.is_some_and(|d| {
                !d.edited.is_empty() || self.posts.values().any(|p| p.approval.draft_id == d.id)
            }) {
                Some("An edited version is in review")
            } else if self
                .issued
                .get(&day)
                .is_some_and(|s| !s.contains(&group) && s.len() >= 3)
            {
                Some("Daily limit reached")
            } else {
                None
            };
            if let Some(reason) = rejected {
                self.exclusions.insert(e.id.clone(), reason.into());
                continue;
            }
            let feedback = self.prior(&e);
            let tone = if feedback.tone == Some(b.voice()) {
                if b.voice() == Voice::Compact {
                    Voice::Plain
                } else {
                    Voice::Compact
                }
            } else {
                b.voice()
            };
            let Ok(copy) = templates(&e, b, tone) else {
                self.exclusions
                    .insert(e.id.clone(), "Restricted text".into());
                continue;
            };
            if self.drafts.values().any(|d| {
                !d.stale
                    && d.project == e.project
                    && (d.copy.x == copy.x || d.copy.threads == copy.threads)
            }) {
                self.exclusions
                    .insert(e.id.clone(), "Repeated wording".into());
                continue;
            }
            if let Some(previous) = prior.map(|d| d.id.clone()) {
                self.cancel_unsent(&previous);
                self.drafts.get_mut(&previous).unwrap().stale = true;
            }
            let d = Draft {
                id: id.clone(),
                project: e.project.clone(),
                evidence: e.id.clone(),
                group: group.clone(),
                day: day.clone(),
                copy,
                edited: BTreeSet::new(),
                revision: 1,
                at: now,
                rejection: None,
                stale: false,
                attachment: None,
                tone,
            };
            self.drafts.insert(id, d);
            self.issued.entry(day.clone()).or_default().insert(group);
        }
    }
    fn generated_handoff(&self, id: &str, now: i64) -> Result<Handoff> {
        let s = self
            .ledger
            .sessions(now)
            .into_iter()
            .find(|s| s.id == id)
            .ok_or("Session has expired")?;
        let best = self
            .evidence
            .values()
            .filter(|e| e.valid && e.sessions.contains(id))
            .max_by_key(|e| (e.at, e.proof.score()));
        Ok(Handoff::from(&s, best))
    }
    pub fn handoff(&self, id: &str, now: i64) -> Result<Handoff> {
        Ok(self
            .generated_handoff(id, now)?
            .apply(self.handoffs.get(id)))
    }
    pub fn save_handoff(&mut self, h: Handoff, now: i64) -> Result<()> {
        let generated = self.generated_handoff(&h.session, now)?;
        let previous = generated.clone().apply(self.handoffs.get(&h.session));
        require(
            h.source == previous.source && h.revision == previous.revision,
            "The handoff changed. Check the current session before saving.",
        )?;
        require(
            [&h.goal, &h.change, &h.result, &h.risk, &h.next]
                .iter()
                .all(|s| s.len() <= 1500),
            "Keep each handoff field within 1,500 UTF-8 bytes.",
        )?;
        require(
            [&h.goal, &h.change, &h.result, &h.risk, &h.next]
                .iter()
                .all(|s| !sensitive(s)),
            "Keep private credentials and paths out of handoffs",
        )?;
        let id = h.session.clone();
        let edit = SavedHandoff::edits(h, &generated);
        if edit == SavedHandoff::default() {
            self.handoffs.remove(&id);
        } else {
            self.handoffs.insert(id, edit);
        }
        Ok(())
    }
    pub fn toggle_pin(&mut self, session: &str) -> Result<()> {
        require(
            self.ledger.0.values().any(|s| s.session_key() == session),
            "Session not found",
        )?;
        if self.pins.iter().any(|id| id == session) {
            self.pins.retain(|id| id != session)
        } else {
            require(self.pins.len() < 3, "Unpin a session first")?;
            self.pins.push(session.to_owned())
        }
        Ok(())
    }
    pub fn cancel_unsent(&mut self, id: &str) {
        self.reviews.remove(id);
        for out in self
            .posts
            .values_mut()
            .filter(|p| p.approval.draft_id == id && p.status == Delivery::Pending)
        {
            out.status = Delivery::Cancelled;
        }
    }
    // Older vaults had one position per draft. Only the last open channel
    // inherits it. Never apply an X offset to the independent Threads copy.
    pub fn migrate_cursors(&mut self) {
        for (id, offset) in std::mem::take(&mut self.legacy_cursors) {
            if let Some(d) = self.drafts.get(&id) {
                let count = d.copy.get(self.channel).encode_utf16().count();
                self.channel_cursors
                    .entry(id)
                    .or_default()
                    .entry(self.channel)
                    .or_insert(offset.min(count));
            }
        }
    }
    pub fn caret(&self, id: &str, channel: Channel) -> usize {
        self.channel_cursors
            .get(id)
            .and_then(|m| m.get(&channel))
            .copied()
            .unwrap_or_default()
    }
    pub fn revise(&mut self, review: DraftEdit<'_>, now: i64) -> Result<()> {
        let DraftEdit {
            id,
            revision,
            channel,
            text,
            caret,
            asset,
        } = review;
        let d = self.drafts.get(id).ok_or("Draft not found")?;
        require(
            !d.stale && d.revision == revision && d.rejection.is_none(),
            "Reopen the latest draft",
        )?;
        require(
            text.len() <= 4_096 && !sensitive(&text),
            "Remove private information before saving",
        )?;
        if let Some(a) = &asset {
            require(
                opaque(&a.sha256)
                    && !a.alt.trim().is_empty()
                    && a.alt.len() <= 800
                    && !sensitive(&a.alt),
                "Check attachment and alt text",
            )?;
            let b = &self
                .projects
                .get(&d.project)
                .ok_or("Project unavailable")?
                .brand;
            require(
                !b.blocked
                    .iter()
                    .any(|word| a.alt.to_lowercase().contains(&word.to_lowercase())),
                "Review image description",
            )?;
        }
        self.channel_cursors
            .entry(id.to_owned())
            .or_default()
            .insert(channel, caret.min(text.encode_utf16().count()));
        if d.copy.get(channel) == text && d.attachment == asset {
            return Ok(());
        }
        self.cancel_unsent(id);
        let d = self.drafts.get_mut(id).unwrap();
        if d.copy.get(channel) != text {
            d.edited.insert(channel);
            d.copy.set(channel, text);
        }
        d.attachment = asset;
        d.at = now;
        d.revision += 1;
        Ok(())
    }
    pub fn reject(&mut self, id: &str, reason: &str) -> Result<()> {
        require(
            ["not_news", "private", "wrong", "tone", "later"].contains(&reason),
            "Choose a reason",
        )?;
        self.cancel_unsent(id);
        let d = self.drafts.get_mut(id).ok_or("Draft not found")?;
        d.rejection = Some(reason.to_owned());
        d.revision += 1;
        Ok(())
    }
    pub fn set_connection(&mut self, conn: Connection) {
        self.reviews.retain(|_, s| {
            s.account
                .as_ref()
                .is_none_or(|(id, v)| id != &conn.id || (*v == conn.version && conn.writable))
        });
        for o in self
            .posts
            .values_mut()
            .filter(|o| o.approval.connection_id == conn.id && o.status == Delivery::Pending)
        {
            if o.approval.connection_version != conn.version || !conn.writable {
                o.status = Delivery::Cancelled;
            }
        }
        self.connections.insert(conn.id.clone(), conn);
    }
    pub fn revoke(&mut self, id: &str) {
        self.connections.remove(id);
        self.reviews
            .retain(|_, s| s.account.as_ref().is_none_or(|(key, _)| key != id));
        for o in self
            .posts
            .values_mut()
            .filter(|o| o.approval.connection_id == id && o.status == Delivery::Pending)
        {
            o.status = Delivery::Cancelled;
        }
    }
    pub fn approve(&mut self, review: PostReview<'_>, now: i64) -> Result<Approval> {
        let PostReview {
            id,
            revision,
            account,
            version,
            channel,
            visible,
            asset,
        } = review;
        let d = self.drafts.get(id).ok_or("Draft not found")?;
        let b = self.projects.get(&d.project).ok_or("Project unavailable")?;
        let conn = self
            .connections
            .get(account)
            .ok_or("Connect via Tellscene first")?;
        require(
            conn.version == version && conn.channel == channel && conn.writable,
            "Reconnect this account",
        )?;
        require(
            asset.is_none() || conn.media,
            "This connection only supports text",
        )?;
        require(
            b.consent.git
                && !b.paused
                && d.revision == revision
                && !d.stale
                && d.rejection.is_none()
                && d.copy.get(channel) == visible
                && d.attachment.as_ref() == asset,
            "Review the latest version",
        )?;
        require(
            self.evidence.get(&d.evidence).is_some_and(|e| {
                e.valid
                    && e.project == d.project
                    && e.proof.score() > 0
                    && now - e.at <= 7 * 86_400_000
            }),
            "Recheck this change",
        )?;
        b.brand.check(channel, visible)?;
        let hash = fingerprint(visible, asset);
        // The same content, revision and connection on two devices must be
        // recoverable without another send. The server also enforces this.
        let request_id = key(&[
            "post-v1",
            account,
            &version.to_string(),
            id,
            &revision.to_string(),
            channel.label(),
            &hash,
        ]);
        let a = Approval {
            request_id: request_id.clone(),
            channel,
            connection_id: account.to_owned(),
            connection_version: version,
            draft_id: id.to_owned(),
            draft_version: revision,
            body: visible.to_owned(),
            content_hash: hash,
            attachment: asset.cloned(),
        };
        require(
            !self.posts.values().any(|p| {
                p.approval.draft_id == id
                    && p.approval.channel == channel
                    && !matches!(p.status, Delivery::Cancelled | Delivery::Failed)
            }),
            "Check the original request first",
        )?;
        require(
            !self.posts.contains_key(&request_id),
            "Review the failed post before retrying",
        )?;
        self.reviews.remove(id);
        self.posts.insert(
            request_id,
            Outbox {
                approval: a.clone(),
                status: Delivery::Pending,
                created: now,
                remote_id: None,
                url: None,
                job: None,
                published_at: None,
                metrics: BTreeMap::new(),
                snapshots: Vec::new(),
            },
        );
        Ok(a)
    }
    pub fn take_for_send(&mut self, id: &str) -> Result<Approval> {
        let row = self.posts.get_mut(id).ok_or("Unknown approval")?;
        require(
            row.status == Delivery::Pending
                && self
                    .drafts
                    .get(&row.approval.draft_id)
                    .is_some_and(|d| d.revision == row.approval.draft_version && !d.stale)
                && self
                    .connections
                    .get(&row.approval.connection_id)
                    .is_some_and(|c| c.version == row.approval.connection_version && c.writable),
            "This approval has expired",
        )?;
        // Persist Unknown *before* leaving the device. Recovery only performs a lookup.
        row.status = Delivery::Unknown;
        Ok(row.approval.clone())
    }
    pub fn snapshot(&self, now: i64) -> Snapshot {
        let sessions = self
            .ledger
            .sessions(now)
            .into_iter()
            .filter_map(|s| {
                let p = self.projects.get(&s.project)?;
                let best = self
                    .evidence
                    .values()
                    .filter(|e| e.valid && e.sessions.contains(&s.id))
                    .max_by_key(|e| (e.at, e.proof.score()));
                let handoff = Handoff::from(&s, best).apply(self.handoffs.get(&s.id));
                let title = best
                    .map(|e| e.topic.label().to_owned())
                    .unwrap_or_else(|| format!("Session {}", &s.id[..6]));
                Some(SessionView {
                    title,
                    alias: p.alias.clone(),
                    pinned: self.pins.contains(&s.id),
                    session: s,
                    handoff,
                })
            })
            .collect();
        let mut drafts:Vec<_>=self.drafts.values().filter(|d|d.rejection.is_none() && !d.stale).filter_map(|d|{
            let e=self.evidence.get(&d.evidence)?;
            let p=self.projects.get(&d.project)?;
            if !e.valid || !p.brand.public || !p.consent.git || p.paused || now.saturating_sub(e.at)>7*86_400_000{return None}
            let (kind,why)=match e.proof {
                Proof::Timing{..}=>("Before & after","A measured change makes the difference concrete."),
                Proof::Checks{failed,..} if failed>0=>("Lesson","The failure gives you a specific question to ask."),
                Proof::Checks{..}=>("Test result","A local report backs the result."),
                Proof::Commit=>("Build log","This change has a matching local revision."),
                Proof::Released=>("Release","There is a verified deployment record."),Proof::Conversation=>return None,
            };
            let prior=self.prior(e);
            let (kind,why)=if prior.replied{("Follow-up","A prior post on this topic received a reply. This change has fresh evidence.")}
            else if prior.related{("Follow-up","There’s a new result on a topic you shared.")}
            else if prior.tone.is_some(){(kind,"A fresh result, with a different opening after your last review.")}
            else{(kind,why)};
            Some(DraftView{draft:d.clone(),claim:e.claim(&p.brand),source:e.proof.label(),title:e.topic.label().into(),why:why.into(),
                audience:p.brand.audience.clone(),kind:kind.into(),revision_label:e.commit.as_ref().map(|c|c[..7].to_owned())})
        }).collect();
        drafts.sort_by_key(|d| {
            (
                std::cmp::Reverse(d.draft.day.clone()),
                std::cmp::Reverse(self.evidence[&d.draft.evidence].proof.score()),
                std::cmp::Reverse(d.draft.at),
            )
        });
        let posts = self
            .posts
            .values()
            .map(|p| Receipt {
                request_id: p.approval.request_id.clone(),
                draft_id: p.approval.draft_id.clone(),
                channel: p.approval.channel,
                status: p.status.clone(),
                url: p.url.clone(),
                published_at: p.published_at,
                metrics: p.metrics.clone(),
                snapshots: p.snapshots.clone(),
                has_id: p.remote_id.is_some(),
            })
            .collect();
        Snapshot {
            reviews: self
                .reviews
                .values()
                .filter(|s| self.slot_current(s))
                .cloned()
                .collect(),
            roundups: self.roundups(now),
            projects: self.projects.values().cloned().collect(),
            sessions,
            drafts,
            pins: self.pins.clone(),
            connections: self.connections.values().cloned().collect(),
            posts,
            preferences: self.preferences.clone(),
            selected: self.selected.clone(),
            selected_draft: self.selected_draft.clone(),
            channel: self.channel,
            exclusions: self.exclusions.values().cloned().collect(),
            cursors: self
                .channel_cursors
                .iter()
                .filter_map(|(id, by_channel)| {
                    let p = by_channel.get(&self.channel)?;
                    let d = self.drafts.get(id)?;
                    Some((
                        id.clone(),
                        (*p).min(d.copy.get(self.channel).encode_utf16().count()),
                    ))
                })
                .collect(),
        }
    }
    pub fn reminder(&mut self, now: i64, offset: i32, focused: bool) -> Option<String> {
        if !self.preferences.notifications || self.preferences.quiet || focused {
            return None;
        }
        let sessions = self.ledger.sessions(now);
        if let Some(wait) = sessions.iter().find(|s| s.phase == Phase::Review) {
            let prompt = key(&["review", &wait.id, &wait.turn]);
            return self
                .notified
                .insert(prompt)
                .then(|| "A session needs your review.".into());
        }
        let local = now + offset.clamp(-840, 840) as i64 * 60_000;
        let hour = (local.div_euclid(3_600_000).rem_euclid(24)) as u8;
        if !(8..22).contains(&hour)
            || self.preferences.hour.is_some_and(|h| h != hour)
            || sessions
                .iter()
                .any(|s| s.phase == Phase::Working || now.saturating_sub(s.last_activity) < 120_000)
            || self
                .last_suggestion
                .is_some_and(|t| now.saturating_sub(t) < 20 * 3_600_000)
        {
            return None;
        }
        let day = day_key(now, offset);
        if self.notified.contains(&format!("story-{day}")) {
            return None;
        }
        if self.review_due(now) {
            self.notified.insert(format!("story-{day}"));
            self.last_suggestion = Some(now);
            return Some("Your saved draft is ready to review.".into());
        }
        if self.drafts.values().any(|d| {
            !self.reviews.contains_key(&d.id)
                && d.day == day
                && d.rejection.is_none()
                && !d.stale
                && !self.posts.values().any(|p| p.approval.draft_id == d.id)
        }) && self.notified.insert(format!("story-{day}"))
        {
            self.last_suggestion = Some(now);
            return Some("A draft is ready for review.".into());
        }
        None
    }
}
