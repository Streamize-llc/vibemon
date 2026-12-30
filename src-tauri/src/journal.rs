//! Local, bounded diagnostics. The persisted entry type has no string, command,
//! path, account, user-provided identifier, or arbitrary JSON field.
use crate::workspace::{clock, Mode, Runtime};
use crew_core::{Provider, Result};
use crew_providers::cli;
use serde::{Deserialize, Serialize};
use std::time::Instant;

const MAX: usize = 80;
const WEEK: i64 = 7 * 86_400_000;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Step {
    OpenWorkspace,
    Discover,
    ChooseApp,
    CheckLogin,
    SignIn,
    Recheck,
    Reader,
    AddProject,
    RecentProjects,
    CreateHandoff,
    CheckHooks,
    PreviewHooks,
    ApplyHooks,
    ListSessions,
    SelectSessions,
    Sync,
    ImportUsage,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Outcome {
    Done,
    Failed,
    Cancelled,
    Missing,
    Detected,
    Verified,
    Saved,
    SignedOut,
    Unsupported,
    VersionUnavailable,
    VersionTimeout,
    VersionFormat,
    LoginTimeout,
    SignInTimeout,
    SignInFailed,
    LoginFormat,
    AccountUnavailable,
    LoginUnavailable,
    AccountChanged,
    Managed,
    ExistingCollector,
    Disabled,
    Conflict,
    NeedsReview,
    Configured,
    Reviewed,
}
impl Outcome {
    fn from_probe(probe: &cli::Probe) -> Self {
        match probe.state.as_str() {
            "detected" => Self::Detected,
            "verifyToResume" if probe.installed => Self::Saved,
            "verifyToResume" | "missing" => Self::Missing,
            "connected" if probe.signed_in => Self::Verified,
            "managed" if probe.signed_in => Self::Managed,
            "signedOut" => Self::SignedOut,
            "versionUnavailable" => Self::VersionUnavailable,
            "versionTimeout" => Self::VersionTimeout,
            "versionFormat" => Self::VersionFormat,
            "unsupported" => Self::Unsupported,
            "accountUnavailable" => Self::AccountUnavailable,
            "loginTimeout" => Self::LoginTimeout,
            "loginFormat" => Self::LoginFormat,
            "checkLogin" | "managedUnverified" => Self::LoginUnavailable,
            _ => Self::Failed,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Entry {
    pub at: i64,
    pub step: Step,
    pub tool: Option<Provider>,
    pub outcome: Outcome,
    pub version: Option<[u32; 3]>,
    pub ms: u32,
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Journal {
    pub disabled: bool,
    pub entries: Vec<Entry>,
    #[serde(skip)]
    pub pending: bool,
}
impl Journal {
    fn prune(&mut self, now: i64) {
        self.entries
            .retain(|row| !self.disabled && row.at <= now && row.at > now.saturating_sub(WEEK));
        self.entries.truncate(MAX);
    }
    pub fn visible(&self, now: i64) -> Self {
        let mut view = self.clone();
        view.prune(now);
        view
    }
}

#[derive(Clone, Copy)]
pub struct Attempt {
    pub step: Step,
    pub tool: Option<Provider>,
    start: Instant,
    generation: u64,
    epoch: u64,
}
impl Attempt {
    pub fn since(mut self, start: Instant) -> Self {
        self.start = start;
        self
    }
}
impl Runtime {
    pub fn attempt(&self, step: Step, tool: Option<Provider>) -> Attempt {
        Attempt {
            step,
            tool,
            start: Instant::now(),
            generation: self.generation,
            epoch: self.log_epoch,
        }
    }
    pub fn record(&mut self, attempt: Attempt, outcome: Outcome) {
        if self.mode != Mode::Local
            || self.smoke
            || self.journal.disabled
            || attempt.generation != self.generation
            || attempt.epoch != self.log_epoch
        {
            return;
        }
        let now = clock().0;
        let probe = attempt.tool.and_then(|tool| self.probes.get(&tool));
        let version = probe.and_then(|p| p.version.as_ref()).and_then(|s| {
            let mut parts = s.split('.');
            let triple = [
                parts.next()?.parse().ok()?,
                parts.next()?.parse().ok()?,
                parts.next()?.parse().ok()?,
            ];
            parts.next().is_none().then_some(triple)
        });
        let entry = Entry {
            at: now,
            step: attempt.step,
            tool: attempt.tool,
            outcome,
            version,
            ms: u32::try_from(attempt.start.elapsed().as_millis()).unwrap_or(u32::MAX),
        };
        self.journal.entries.insert(0, entry);
        self.journal.prune(now);
        self.journal.pending = self
            .vault
            .as_mut()
            .is_none_or(|v| v.save_journal(&self.journal).is_err());
        self.sequence += 1;
    }
    pub fn record_probe(&mut self, attempt: Attempt) {
        let outcome = attempt
            .tool
            .and_then(|t| self.probes.get(&t))
            .map(Outcome::from_probe)
            .unwrap_or(Outcome::Missing);
        self.record(attempt, outcome);
    }
    pub fn reset_log(&mut self, disabled: bool) -> Result<()> {
        self.require_live()?;
        let clean = Journal {
            disabled,
            ..Default::default()
        };
        let v = self.vault.as_mut().ok_or("Unlock your workspace first")?;
        v.save_journal(&clean)
            .map_err(|_| "Could not clear the log. Check free space and try again.")?;
        let _ = v.checkpoint();
        self.journal = clean;
        self.log_epoch = self.log_epoch.wrapping_add(1);
        self.sequence += 1;
        Ok(())
    }
    pub fn forget_log(&mut self, tool: Provider) {
        self.log_epoch = self.log_epoch.wrapping_add(1);
        self.journal.entries.retain(|e| e.tool != Some(tool));
        self.journal.pending = self
            .vault
            .as_mut()
            .is_none_or(|v| v.save_journal(&self.journal).is_err());
    }
    /// File metadata only. Never run a binary on workspace open.
    pub fn discover_local(&mut self) -> Result<()> {
        self.require_live()?;
        for tool in [Provider::Codex, Provider::Claude] {
            let start = self.attempt(Step::Discover, Some(tool));
            self.probes
                .entry(tool)
                .or_insert_with(|| cli::detect(tool, None));
            self.record_probe(start);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn age_limit_is_enforced_on_read_and_prune() {
        let now = WEEK * 2;
        let mut j = Journal::default();
        for at in [now + 1, now, now - WEEK + 1, now - WEEK, 0, i64::MIN] {
            j.entries.push(Entry {
                at,
                step: Step::Discover,
                tool: None,
                outcome: Outcome::Detected,
                version: None,
                ms: 1,
            })
        }
        assert_eq!(j.visible(now).entries.len(), 2);
        j.prune(now + 100);
        assert_eq!(j.entries.len(), 2);
        j.disabled = true;
        assert!(j.visible(now).entries.is_empty());
    }
}
