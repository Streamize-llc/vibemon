//! OS-chosen inputs, explicit grants and revalidation. Never accept a path or a
//! shell command string from web content.
use crate::workspace::{clock, Mode, Private, Runtime};
use crew_core::*;
use crew_platform::{self as os, Packet};
use crew_providers::{
    cli, git,
    history::{self, Bound, Capture, ClaudeReader, Codex},
    hooks,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

const REVIEW: &str = "Check the tool login and project permissions again";
#[derive(Clone, PartialEq, Eq)]
pub struct InspectScope {
    pub project: String,
    pub tool: Provider,
    pub root: PathBuf,
    pub exe: PathBuf,
    pub account: String,
    generation: u64,
    epoch: String,
}
impl InspectScope {
    /// Read status only within the verified project scope. Do not return
    /// raw definitions, commands, other plugins or their file names.
    pub async fn status(&self, relay: &Path) -> Result<hooks::Inspection> {
        let root = &self.root;
        require(os::exact(root, root), REVIEW)?;
        let profile = Some(self.account.as_str());
        match self.tool {
            Provider::Codex => {
                let mut rpc = Codex::open(&self.exe).await?;
                let result = async {
                    require(rpc.identity().await?.as_deref() == profile, REVIEW)?;
                    let summary = rpc.hook_status(root, relay).await?;
                    require(rpc.identity().await?.as_deref() == profile, REVIEW)?;
                    Ok(summary)
                }
                .await;
                rpc.close().await;
                result
            }
            Provider::Claude => {
                require(
                    cli::claude_identity(&self.exe).await? == self.account,
                    REVIEW,
                )?;
                let config = hooks::settings(&cli::home()?, self.tool);
                let summary = hooks::claude_status(root, &config, relay)?;
                require(
                    cli::claude_identity(&self.exe).await? == self.account,
                    REVIEW,
                )?;
                Ok(summary)
            }
        }
    }
}
impl Runtime {
    pub fn new_project(
        &mut self,
        chosen: &Path,
        alias: String,
        consent: Consent,
        brand: Brand,
    ) -> Result<()> {
        self.require_live()?;
        let dir = os::canonical(chosen).map_err(|_| "Choose a local project directory")?;
        self.validate_folder(&dir)?;
        let alias = if alias.trim().is_empty() {
            self.project_name(&dir)
        } else {
            alias
        };
        require(consent.tools.is_subset(&self.checked), REVIEW)?;
        let id = digest(uuid::Uuid::new_v4().as_bytes());
        let (now, offset) = clock();
        let mut next = self.data.clone();
        next.project(Project {
            id: id.clone(),
            alias,
            consent,
            brand,
            paused: false,
            since: now,
        })?;
        next.directories.insert(id, dir);
        self.commit(next, now, offset, true)
    }
    pub fn tool_status(&mut self, probe: cli::Probe, verified: bool) -> Result<()> {
        self.require_live()?;
        let tool = probe.tool;
        let (now, offset) = clock();
        let account = probe.account.clone();
        require(
            !verified
                || (probe.signed_in == account.is_some()
                    && (!probe.signed_in
                        || (probe.installed && probe.supported && probe.location.is_some()))),
            REVIEW,
        )?;
        // A metadata-only search must never enable or revoke a verified feed
        // when it finds the same path. A changed path always needs a new check.
        if !verified
            && probe.installed
            && self.probes.get(&tool).is_some_and(|p| {
                p.installed
                    && p.location == probe.location
                    && self.checked.contains(&tool)
                    && p.signed_in
            })
        {
            return Ok(());
        }
        if verified
            && probe.signed_in
            && account.is_some()
            && self.checked.contains(&tool)
            && self.data.selected_accounts.get(&tool) == account.as_ref()
            && self.data.executables.get(&tool).and_then(|p| p.to_str())
                == probe.location.as_deref()
        {
            self.probes.insert(tool, probe);
            self.sequence += 1;
            return Ok(());
        }
        let mut pending = probe.clone();
        pending.signed_in = false;
        if probe.signed_in {
            pending.state = "checkLogin".into();
        }
        self.probes.insert(tool, pending);
        self.picks = None;
        if self.checked.remove(&tool) {
            self.disable_capture()?;
        }
        self.refresh_map()?;
        if !verified {
            self.sequence += 1;
            return Ok(());
        }
        let mut next = self.data.clone();
        if let Some(account) = account {
            if next
                .selected_accounts
                .get(&tool)
                .is_some_and(|old| old != &account)
            {
                let attempt = self.attempt(crate::journal::Step::CheckLogin, Some(tool));
                self.record(attempt, crate::journal::Outcome::AccountChanged);
                self.lock()?;
                return Err("Account changed. This workspace was locked. Open a different workspace or restore your CLI login.".into());
            }
            next.selected_accounts.insert(tool, account);
            next.executables
                .insert(tool, probe.location.as_deref().ok_or(REVIEW)?.into());
        }
        self.commit(next, now, offset, false)?;
        if probe.signed_in {
            self.checked.insert(tool);
            if let Err(e) = self.refresh_map() {
                self.checked.remove(&tool);
                return Err(e);
            }
        }
        self.probes.insert(tool, probe);
        Ok(())
    }
    pub fn inspect_scope(&self, project: &str, tool: Provider) -> Result<InspectScope> {
        self.require_live()?;
        let (p, path) = self.data.ensure_source(project, tool)?;
        require(
            p.consent.hooks && self.checked.contains(&tool) && self.data.listening.contains(&tool),
            REVIEW,
        )?;
        Ok(InspectScope {
            project: project.into(),
            tool,
            root: path.into(),
            generation: self.generation,
            epoch: self.map().epoch,
            exe: self.data.executables.get(&tool).ok_or(REVIEW)?.clone(),
            account: self
                .data
                .selected_accounts
                .get(&tool)
                .ok_or(REVIEW)?
                .clone(),
        })
    }
    pub fn show_inspection(
        &mut self,
        scope: &InspectScope,
        receipt: Option<hooks::Inspection>,
    ) -> Result<()> {
        require(
            self.inspect_scope(&scope.project, scope.tool).as_ref() == Ok(scope),
            REVIEW,
        )?;
        let live = self
            .diagnostics
            .sources
            .entry(Private::binding(&scope.project, scope.tool))
            .or_default();
        live.inspected_at = receipt.as_ref().map(|_| clock().0);
        live.inspection = receipt;
        self.sequence += 1;
        Ok(())
    }
    pub fn relay_preview(&mut self, exe: &Path, tool: Provider, remove: bool) -> Result<()> {
        self.require_live()?;
        require(remove || self.checked.contains(&tool), REVIEW)?;
        let path = hooks::settings(&cli::home()?, tool);
        let mut preview = hooks::preview(&path, exe, tool, remove)?;
        if !remove {
            for p in self
                .data
                .desk
                .projects
                .values()
                .filter(|p| p.consent.tools.contains(&tool))
            {
                if let Some(root) = self.data.directories.get(&p.id) {
                    if hooks::conflicts(root, tool)? {
                        preview.state = "existingCollector".into();
                        preview.needs_review = false;
                        break;
                    }
                }
            }
        }
        self.preview = Some(preview);
        self.sequence += 1;
        Ok(())
    }
    pub fn apply_relay(&mut self, exe: &Path, plan: &str) -> Result<()> {
        self.require_live()?;
        let previous = self
            .preview
            .as_ref()
            .ok_or("Review the settings diff")?
            .clone();
        let t = previous.tool;
        self.relay_preview(exe, t, previous.remove)?;
        let reviewed = self.preview.as_ref().unwrap();
        require(
            plan == previous.plan && plan == reviewed.plan && reviewed.state != "existingCollector",
            "Existing collector or new settings detected. Use history only.",
        )?;
        let path = hooks::settings(&cli::home()?, t);
        let mut next = self.data.clone();
        let (now, offset) = clock();
        let after = hooks::apply(&path, exe, t, previous.remove, plan)?;
        if previous.remove {
            next.listening.remove(&t);
        } else {
            next.listening.insert(t);
        }
        next.last_grant = now;
        self.preview = Some(after);
        self.commit(next, now, offset, false)
    }
    pub fn failed_buffer(&mut self, packet: &Packet) {
        if self.mode == Mode::Local && self.map().allows(packet, clock().0) {
            self.diagnostics.buffer_failures = self.diagnostics.buffer_failures.saturating_add(1);
            self.diagnostics.warning = Some(
                "Some activity could not be saved. Check available storage and your local queue."
                    .into(),
            );
        }
    }
    /// A burst of terminal events becomes one durable write and one repaint.
    /// Failed writes leave in-memory state unchanged for bounded queue replay.
    pub fn accept_batch(&mut self, batch: &[Packet], recovered: bool) -> bool {
        let (now, offset) = clock();
        if self.mode != Mode::Local || self.data.paused {
            self.diagnostics.rejected += batch.len() as u64;
            return true;
        }
        let grants = self.map();
        let mut next = self.data.clone();
        let mut live = self.diagnostics.sources.clone();
        let (mut received, mut replays, mut rejected, mut max_lag) = (0, 0, 0, 0);
        for packet in batch {
            if !grants.allows(packet, now) {
                rejected += 1;
                continue;
            }
            match next.desk.receive(packet.signal.clone(), now, false) {
                Ok(true) => {
                    received += 1;
                    let signal = &packet.signal;
                    let record = live
                        .entry(Private::binding(&signal.project, signal.source))
                        .or_default();
                    record.received = record.received.saturating_add(1);
                    if recovered {
                        record.recovered = record.recovered.saturating_add(1);
                    }
                    record.last_at = Some(record.last_at.unwrap_or_default().max(signal.at));
                    max_lag = max_lag.max(now.saturating_sub(packet.signal.at).max(0) as u64)
                }
                Ok(false) => replays += 1,
                Err(_) => rejected += 1,
            }
        }
        if received > 0 {
            if next.desk.ledger.0.len() > 10_000 {
                next.desk.expire(now)
            }
            if self.commit(next, now, offset, false).is_err() {
                self.diagnostics.warning = Some(
                    "Protected storage unavailable. Check free space and capture diagnostics."
                        .into(),
                );
                return false;
            }
        }
        let d = &mut self.diagnostics;
        if received > 0 {
            d.sources = live;
        }
        d.received += received;
        d.recovered += if recovered { received } else { 0 };
        d.rejected += rejected;
        d.replays += replays;
        d.max_lag_ms = d.max_lag_ms.max(max_lag);
        true
    }
    pub fn accept(&mut self, packet: Packet, recovered: bool) -> bool {
        self.accept_batch(&[packet], recovered)
    }
    pub fn drain(&mut self) -> usize {
        let Some(dir) = self.directory.clone() else {
            return 0;
        };
        if self.checked.is_empty() {
            return 0;
        }
        self.diagnostics.dropped = os::queue::discarded(&dir, &self.map().epoch);
        // After an abrupt stop the queue may have the saved two-tool epoch.
        // A user verifies one login at a time. Do not discard the shared batch
        // on the first timer tick, and never lower the epoch check to read it.
        let mut deferred = None;
        os::queue::drain(&dir, |p| {
            let wait_for = deferred.get_or_insert_with(|| {
                let saved: BTreeSet<_> = self.data.selected_accounts.keys().copied().collect();
                if self.checked.is_superset(&saved) {
                    return None;
                }
                let saved = self.data.grants(&saved);
                (saved.epoch != self.map().epoch).then_some(saved)
            });
            if wait_for
                .as_ref()
                .is_some_and(|map| map.allows(&p, jiff::Timestamp::now().as_millisecond()))
            {
                return false;
            }
            self.accept(p, true)
        })
        .unwrap_or_default()
    }
    pub fn prepare(&self, project: &str, tool: Provider) -> Result<Bound> {
        self.require_live()?;
        let (p, path) = self.data.ensure_source(project, tool)?;
        require(self.checked.contains(&tool) && p.consent.history, REVIEW)?;
        let account = self.data.selected_accounts.get(&tool).ok_or(REVIEW)?;
        let id = Private::binding(project, tool);
        let b = self
            .data
            .bindings
            .get(&id)
            .cloned()
            .unwrap_or_else(|| Bound {
                project: project.into(),
                path: path.to_path_buf(),
                account: account.clone(),
                tool,
                selected: BTreeSet::new(),
                seen: BTreeMap::new(),
            });
        require(path == b.path && b.allows(Some(account)), REVIEW)?;
        Ok(b)
    }
    pub fn verify_scope(&self, b: &Bound) -> Result<()> {
        let current = self.prepare(&b.project, b.tool)?;
        require(
            b.account == current.account && b.path == current.path,
            REVIEW,
        )
    }
    pub fn selection(&mut self, project: &str, t: Provider, keys: &[String]) -> Result<()> {
        let mut b = self.prepare(project, t)?;
        let (scope, tool, allowed) = self.picks.as_ref().ok_or(REVIEW)?;
        require(scope == project && *tool == t && keys.len() <= 24, REVIEW)?;
        let mut ids = b.selected.clone();
        for row in allowed {
            ids.remove(&row.id);
        }
        for k in keys {
            let row = allowed
                .iter()
                .find(|r| &r.session == k)
                .ok_or("Choose a listed session")?;
            ids.insert(row.id.clone());
        }
        require(ids.len() <= 24, "Choose up to 24 sessions")?;
        b.selected = ids;
        b.seen.retain(|id, _| b.selected.contains(id));
        let mut next = self.data.clone();
        if next
            .one_time
            .get(project)
            .is_some_and(|row| row.tool == t && b.sessions().any(|s| s == row.session))
        {
            next.one_time.remove(project);
        }
        next.bindings.insert(Private::binding(project, t), b);
        next.prune_history();
        let (now, offset) = clock();
        self.commit(next, now, offset, true)?;
        self.picks = None;
        Ok(())
    }
    pub fn finish_history(&mut self, finish: CompletedRead) -> Result<()> {
        let CompletedRead {
            scope,
            after,
            records,
        } = finish;
        let current = self.prepare(&scope.project, scope.tool)?;
        require(
            current == scope
                && after.project == scope.project
                && after.path == scope.path
                && after.tool == scope.tool
                && after.account == scope.account
                && after.selected == scope.selected
                && after.seen.keys().all(|id| scope.selected.contains(id))
                && scope.seen.keys().all(|id| after.seen.contains_key(id))
                && records.iter().all(|capture| after.accepts(capture)),
            REVIEW,
        )?;
        let mut next = self.data.clone();
        let (now, offset) = clock();
        let mut read = 0;
        let mut boundary = 0;
        for capture in records {
            let s = capture.signal;
            if s.at < now - 7 * 86_400_000 || s.at > now + 30_000 {
                continue;
            }
            let record = Evidence::new(
                &scope.project,
                &s.session_key(),
                None,
                capture.topic,
                s.at,
                Proof::Conversation,
                &capture.source_id,
            )?;
            if next.desk.receive(s, now, true)? {
                next.desk.record(record)?;
                read += capture.fresh;
                boundary += usize::from(capture.boundary)
            }
        }
        next.bindings
            .insert(Private::binding(&scope.project, scope.tool), after);
        self.commit(next, now, offset, true)?;
        self.diagnostics.history_records += read as u64;
        self.diagnostics.boundaries += boundary as u64;
        self.diagnostics.last_sync = Some(now);
        Ok(())
    }
    pub fn revision_scope(&self, project: &str) -> Result<PathBuf> {
        self.require_live()?;
        let p = self.data.desk.projects.get(project).ok_or(REVIEW)?;
        require(!self.data.paused && p.consent.git && !p.paused, REVIEW)?;
        self.data
            .directories
            .get(project)
            .cloned()
            .ok_or(REVIEW.into())
    }
    pub fn recap_revisions(&self, project: &str) -> BTreeSet<String> {
        let now = clock().0;
        self.data
            .watches
            .values()
            .chain(self.data.recap_watches.values())
            .filter(|w| {
                w.project == project
                    && self.data.desk.evidence.get(&w.evidence).is_some_and(|e| {
                        e.at <= now && now - e.at < 7 * 86_400_000 && !e.sessions.is_empty()
                    })
            })
            .map(|w| w.revision.clone())
            .collect()
    }
    pub fn recap_scope(&self, ids: &[String]) -> Result<(String, PathBuf)> {
        self.require_live()?;
        self.data.outgoing()?;
        require(
            (2..=3).contains(&ids.len())
                && self
                    .data
                    .weekly(clock().0)
                    .iter()
                    .any(|r| r.evidence == ids)
                && ids.iter().all(|id| {
                    self.data.watches.contains_key(id) || self.data.recap_watches.contains_key(id)
                }),
            "The weekly recap has changed. Check the selected work again.",
        )?;
        let project = &self.data.desk.evidence.get(&ids[0]).ok_or(REVIEW)?.project;
        Ok((project.clone(), self.revision_scope(project)?))
    }
    pub fn withdraw_missing(&mut self, project: &str, root: &Path) -> Result<()> {
        require(self.revision_scope(project)? == root, REVIEW)?;
        let ids = self
            .data
            .watches
            .values()
            .filter(|w| w.project == project)
            .map(|w| w.evidence.clone())
            .collect::<Vec<_>>();
        if ids.is_empty()
            && !self
                .data
                .recap_watches
                .values()
                .any(|w| w.project == project)
        {
            return Ok(());
        }
        let mut next = self.data.clone();
        next.recap_watches.retain(|_, w| w.project != project);
        for id in ids {
            next.desk.invalidate(&id);
        }
        let (now, offset) = clock();
        self.commit(next, now, offset, true)?;
        self.diagnostics.warning =
            Some("Revision unavailable. Recheck the project before sharing.".into());
        Ok(())
    }
    pub fn update_evidence(&mut self, check: CheckedRevision, choice: Option<&str>) -> Result<()> {
        self.reconcile_revision(check, choice, true)
    }
    /// Copy, post and paid review can withdraw outdated evidence but must
    /// never create a new association. Use the same path if a scan failed.
    pub fn revalidate(&mut self, check: CheckedRevision) -> Result<()> {
        self.reconcile_revision(check, None, false)
    }
    fn reconcile_revision(
        &mut self,
        check: CheckedRevision,
        choice: Option<&str>,
        associate: bool,
    ) -> Result<()> {
        let CheckedRevision {
            project,
            root,
            revision,
            report,
            prior,
        } = check;
        require(self.revision_scope(&project)? == root, REVIEW)?;
        let (now, offset) = clock();
        let mut next = self.data.clone();
        next.recap_watches
            .retain(|_, w| w.project != project || w.recap_only(&root, &revision, &prior));
        for watch in next.watches.values().filter(|w| w.project == project) {
            if !watch.current(&root, &revision) {
                if watch.recap_only(&root, &revision, &prior)
                    && next.desk.drafts.values().any(|d| {
                        d.evidence == watch.evidence
                            && !d.stale
                            && d.edited.is_empty()
                            && d.rejection.is_none()
                    })
                {
                    next.recap_watches
                        .insert(watch.evidence.clone(), watch.clone());
                }
                next.desk.invalidate(&watch.evidence)
            }
        }
        let mut sessions = BTreeSet::new();
        if let Some(id) = choice {
            require(
                next.desk.ledger.0.values().any(|s| {
                    s.project == project
                        && s.session_key() == id
                        && self.checked.contains(&s.source)
                        && next.desk.projects[&project]
                            .consent
                            .tools
                            .contains(&s.source)
                }),
                "Choose a session from this project",
            )?;
            sessions.insert(id.into());
        } else if associate {
            for item in next
                .desk
                .evidence
                .values()
                .filter(|e| e.project == project && git::associated(&revision, e))
            {
                sessions.extend(item.sessions.clone());
            }
            // A cached conversation may remain visible offline. Do not
            // derive new work from it until the current tool is verified.
            // Never turn two matches into one by dropping an unchecked tool.
            if sessions.len() != 1
                || !next
                    .bindings
                    .values()
                    .filter(|b| b.project == project && self.checked.contains(&b.tool))
                    .filter(|b| {
                        self.prepare(&project, b.tool)
                            .is_ok_and(|current| current == **b)
                    })
                    .any(|b| sessions.iter().any(|id| b.observed(id)))
            {
                sessions.clear()
            }
        }
        for session in sessions {
            let sample = report.as_ref().map(|(_, e)| e.clone());
            let input = report.as_ref().map(|(file, _)| file.clone());
            let fact = git::proof(&project, &session, &revision, sample, now)?;
            let id = fact.id.clone();
            let watch = git::Watch {
                project: project.clone(),
                evidence: id.clone(),
                hash: fact.source_id.clone(),
                input,
                revision: revision.sha.clone(),
                branch: Some(revision.branch_id.clone()),
                counts: Some(revision.counts),
            };
            require(
                watch.current(&root, &revision),
                "Report changed. Recheck the result.",
            )?;
            if choice.is_some() && next.desk.evidence.get(&id).is_some_and(|e| !e.valid) {
                next.desk.reconfirm(fact, now)?;
            } else {
                next.desk.record(fact)?;
            }
            next.watches.insert(id, watch);
        }
        self.commit(next, now, offset, true)?;
        self.diagnostics.last_sync = Some(now);
        Ok(())
    }
}
pub fn reader(data: &Private, path: &Path) -> Result<ClaudeReader> {
    let sdk = data
        .sdk
        .clone()
        .ok_or("Choose a Claude SDK installation in Coding tools")?;
    verify_sdk(&sdk)?;
    Ok(ClaudeReader {
        node: cli::locate("node", None)?,
        reader: path.to_path_buf(),
        sdk,
        cli: data
            .executables
            .get(&Provider::Claude)
            .ok_or(REVIEW)?
            .clone(),
    })
}
pub fn component(path: &Path, expected: &str, maximum: usize) -> Result<()> {
    let bytes = os::read_file(path, maximum).map_err(|_| "Component is missing or inaccessible")?;
    require(
        crew_core::digest(bytes) == expected,
        "Component has changed. Reinstall from a trusted source.",
    )
}
pub fn verify_sdk(sdk: &Path) -> Result<()> {
    let msg = "Choose the installed @anthropic-ai/claude-agent-sdk 0.3.351 folder";
    require(
        os::exact(sdk, sdk)
            && os::inside(sdk, &sdk.join("sdk.mjs"))
            && os::inside(sdk, &sdk.join("package.json")),
        msg,
    )?;
    let bytes = os::read_file(&sdk.join("package.json"), 65536).map_err(|_| msg)?;
    let pkg: serde_json::Value = serde_json::from_slice(&bytes).map_err(|_| msg)?;
    require(
        pkg["name"] == "@anthropic-ai/claude-agent-sdk" && pkg["version"] == "0.3.351",
        msg,
    )?;
    // Entry point for the separately installed, lockfile-pinned SDK.
    component(
        &sdk.join("sdk.mjs"),
        "e60f1e16e30d29b8c50f69eca5e4d03e8f6d15d5040d158722c422d64462a84d",
        2 * 1024 * 1024,
    )
}
pub async fn list(
    data: &Private,
    b: &Bound,
    archived: bool,
    path: &Path,
) -> Result<Vec<history::Selection>> {
    let mut rows = match b.tool {
        Provider::Claude => reader(data, path)?.list(b, archived).await?,
        Provider::Codex => {
            let mut reader =
                Codex::open(data.executables.get(&Provider::Codex).ok_or(REVIEW)?).await?;
            let result = reader.list(b, archived).await;
            reader.close().await;
            result?
        }
    };
    let now = clock().0;
    rows.retain(|r| r.last >= now - 7 * 86_400_000 && r.last <= now + 30_000);
    Ok(rows)
}
pub struct CompletedRead {
    pub scope: Bound,
    pub after: Bound,
    pub records: Vec<Capture>,
}
pub async fn scan(data: &Private, scope: Bound, path: &Path) -> Result<CompletedRead> {
    let mut after = scope.clone();
    for cur in after.seen.values_mut() {
        cur.present = false;
    }
    let mut records = Vec::new();
    match scope.tool {
        Provider::Claude => {
            let r = reader(data, path)?;
            for archived in [false, true] {
                records.extend(r.scan(&mut after, archived).await?)
            }
        }
        Provider::Codex => {
            let mut r = Codex::open(data.executables.get(&Provider::Codex).ok_or(REVIEW)?).await?;
            let result: Result<()> = async {
                for archived in [false, true] {
                    records.extend(r.scan(&mut after, archived).await?)
                }
                Ok(())
            }
            .await;
            r.close().await;
            result?;
        }
    }
    Ok(CompletedRead {
        scope,
        after,
        records,
    })
}
pub struct CheckedRevision {
    project: String,
    root: PathBuf,
    revision: git::Revision,
    report: Option<(PathBuf, (Proof, String))>,
    prior: BTreeSet<String>,
}
impl CheckedRevision {
    pub async fn with_recap(mut self, wanted: &BTreeSet<String>) -> Result<Self> {
        self.prior = git::recap_commits(&self.root, &self.revision, wanted).await?;
        Ok(self)
    }
}
pub async fn checked(
    project: &str,
    root: PathBuf,
    report: Option<PathBuf>,
) -> Result<CheckedRevision> {
    let revision = git::revision(&root).await?;
    let report = report
        .map(|p| git::read_report(&root, &p, &revision).map(|sample| (p, sample)))
        .transpose()?;
    Ok(CheckedRevision {
        project: project.into(),
        root,
        revision,
        report,
        prior: BTreeSet::new(),
    })
}
