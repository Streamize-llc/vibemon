//! Checks for different providers run concurrently. Only a short state update
//! runs under the workspace mutex. No process or browser is awaited there.
use crate::{
    journal::{Attempt, Outcome, Step},
    workspace::{clock, Runtime},
};
use crew_core::{require, Provider, Result};
use crew_providers::cli;
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
};
use tokio::sync::oneshot;
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Phase {
    Checking,
    SigningIn,
    Confirming,
    SignInFailed,
    SignInTimeout,
    SaveFailed,
}
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Status {
    pub phase: Phase,
    pub since: i64,
}

struct Running {
    id: Uuid,
    stop: oneshot::Sender<()>,
    attempt: Attempt,
}
#[derive(Default)]
pub struct Pairing {
    running: BTreeMap<Provider, Running>,
    visible: BTreeMap<Provider, Status>,
    revisions: BTreeMap<Provider, u64>,
}
impl Pairing {
    pub fn status(&self) -> BTreeMap<Provider, Status> {
        self.visible.clone()
    }
    pub fn busy(&self, tool: Provider) -> bool {
        self.running.contains_key(&tool)
    }
    pub fn revision(&self, tool: Provider) -> u64 {
        self.revisions.get(&tool).copied().unwrap_or_default()
    }
    fn advance(&mut self, tool: Provider) {
        self.revisions
            .insert(tool, self.revision(tool).wrapping_add(1));
    }
}

pub struct Job {
    id: Uuid,
    generation: u64,
    tool: Provider,
    interactive: bool,
    path: PathBuf,
    stopped: oneshot::Receiver<()>,
}

pub enum ResultOfCheck {
    Checked(cli::Probe),
    CouldNotSignIn(cli::SignInError),
    Cancelled,
}

impl Job {
    pub fn tool(&self) -> Provider {
        self.tool
    }

    /// The login process is optional. A fresh, identifiable status response
    /// is mandatory even after the official login process exited successfully.
    pub async fn run(&mut self, confirming: impl FnOnce(&Self) -> bool) -> ResultOfCheck {
        if self.interactive {
            let login = tokio::select! {
                biased;
                _ = &mut self.stopped => return ResultOfCheck::Cancelled,
                status = cli::sign_in(self.tool, &self.path) => status,
            };
            if let Err(error) = login {
                return ResultOfCheck::CouldNotSignIn(error);
            }
            if !confirming(self) {
                return ResultOfCheck::Cancelled;
            }
        }
        tokio::select! {
            biased;
            _ = &mut self.stopped => ResultOfCheck::Cancelled,
            probe = cli::probe(self.tool, Some(&self.path), true) => ResultOfCheck::Checked(probe),
        }
    }
}

impl Runtime {
    pub fn start_checks(&mut self, tools: BTreeSet<Provider>) -> Result<Vec<Job>> {
        self.begin_pair(tools, false)
    }
    pub fn start_sign_in(&mut self, tool: Provider) -> Result<Job> {
        self.begin_pair([tool].into(), true)?
            .pop()
            .ok_or("Choose a tool".into())
    }
    fn begin_pair(&mut self, tools: BTreeSet<Provider>, interactive: bool) -> Result<Vec<Job>> {
        self.require_live()?;
        require(!tools.is_empty(), "Select a coding tool")?;
        let mut plans = Vec::with_capacity(tools.len());
        // Validate every requested path before starting any of them. The WebView
        // can supply only a provider enum, never a path or arguments.
        for tool in tools {
            require(!self.pairing.busy(tool), "This tool is already checking")?;
            let p = self.probes.get(&tool).ok_or("Find your tool first")?;
            require(p.installed && p.tool == tool, "Find your tool first")?;
            if interactive {
                require(
                    p.supported
                        && !p.signed_in
                        && p.state == "signedOut"
                        && !self.checked.contains(&tool),
                    "Check the current login before signing in",
                )?;
                require(
                    !self
                        .pairing
                        .running
                        .values()
                        .any(|r| r.attempt.step == Step::SignIn),
                    "Finish the other sign-in first",
                )?;
            }
            let path = p.location.as_ref().ok_or("Find your tool first")?;
            plans.push((tool, PathBuf::from(path)));
        }
        let mut jobs = Vec::with_capacity(plans.len());
        let since = clock().0;
        for (tool, path) in plans {
            let (stop, stopped) = oneshot::channel();
            let id = Uuid::new_v4();
            let (step, phase) = if interactive {
                (Step::SignIn, Phase::SigningIn)
            } else {
                (Step::CheckLogin, Phase::Checking)
            };
            let attempt = self.attempt(step, Some(tool));
            self.pairing.advance(tool);
            self.pairing
                .running
                .insert(tool, Running { id, stop, attempt });
            self.pairing.visible.insert(tool, Status { phase, since });
            jobs.push(Job {
                id,
                generation: self.generation,
                tool,
                path,
                interactive,
                stopped,
            });
        }
        self.sequence += 1;
        Ok(jobs)
    }

    fn owns_job(&self, job: &Job) -> bool {
        self.generation == job.generation
            && self
                .pairing
                .running
                .get(&job.tool)
                .is_some_and(|r| r.id == job.id)
    }
    fn same_path(&self, job: &Job) -> bool {
        self.probes
            .get(&job.tool)
            .and_then(|p| p.location.as_deref())
            == job.path.to_str()
    }

    pub fn confirming(&mut self, job: &Job) -> bool {
        if !job.interactive || !self.owns_job(job) || !self.same_path(job) {
            return false;
        }
        self.pairing.visible.insert(
            job.tool,
            Status {
                phase: Phase::Confirming,
                since: clock().0,
            },
        );
        self.sequence += 1;
        true
    }

    pub fn cancel_pair(&mut self, tool: Provider) {
        self.pairing.advance(tool);
        if self.pairing.visible.remove(&tool).is_some() {
            self.sequence += 1;
        }
        if let Some(row) = self.pairing.running.remove(&tool) {
            let _ = row.stop.send(());
            self.record(row.attempt, Outcome::Cancelled);
        }
    }

    pub fn finish_pair(&mut self, job: Job, result: ResultOfCheck) -> Result<()> {
        // A stale response cannot clear a newer job for the same provider.
        if !self.owns_job(&job) {
            return Ok(());
        }
        let tool = job.tool;
        if !self.same_path(&job) || matches!(result, ResultOfCheck::Cancelled) {
            self.cancel_pair(tool);
            return Ok(());
        }
        let Some(row) = self.pairing.running.remove(&tool) else {
            return Ok(());
        };
        self.pairing.visible.remove(&tool);
        self.sequence += 1;
        match result {
            ResultOfCheck::CouldNotSignIn(error) => {
                let (phase, outcome) = match error {
                    cli::SignInError::Timeout => (Phase::SignInTimeout, Outcome::SignInTimeout),
                    cli::SignInError::Failed => (Phase::SignInFailed, Outcome::SignInFailed),
                };
                self.pairing.visible.insert(
                    tool,
                    Status {
                        phase,
                        since: clock().0,
                    },
                );
                self.record(row.attempt, outcome);
            }
            ResultOfCheck::Checked(probe) => {
                require(
                    probe.tool == tool
                        && (!probe.installed || probe.location.as_deref() == job.path.to_str()),
                    "Selection changed",
                )?;
                if let Err(error) = self.tool_status(probe, true) {
                    if self.generation == job.generation {
                        self.pairing.visible.insert(
                            tool,
                            Status {
                                phase: Phase::SaveFailed,
                                since: clock().0,
                            },
                        );
                        self.record(row.attempt, Outcome::Failed);
                    }
                    return Err(error);
                }
                self.record_probe(row.attempt);
            }
            ResultOfCheck::Cancelled => {}
        }
        Ok(())
    }
}
