//! Local-only editorial planning. A saved review carries no publication authority.
use crate::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
const DAY: i64 = 86_400_000;
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReviewSlot {
    pub draft: String,
    pub revision: u64,
    pub channel: Channel,
    pub due: i64,
    pub content_hash: String,
    pub account: Option<(String, u64)>,
    pub reminded: bool,
}
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Roundup {
    pub product: String,
    pub copy: String,
    pub evidence: Vec<String>,
}
#[derive(Default)]
pub(crate) struct Prior {
    pub replied: bool,
    pub related: bool,
    pub dislikes: u8,
    pub tone: Option<Voice>,
}
impl Prior {
    pub(crate) fn weight(&self) -> i16 {
        2 * i16::from(self.replied) + i16::from(self.related) - 2 * i16::from(self.dislikes.min(3))
    }
}
impl Desk {
    pub(crate) fn prior(&self, e: &Evidence) -> Prior {
        let mut feedback = Prior::default();
        let opt_in = self
            .projects
            .get(&e.project)
            .is_some_and(|p| p.consent.metrics);
        for d in self
            .drafts
            .values()
            .filter(|d| d.project == e.project && d.evidence != e.id)
        {
            if !self
                .evidence
                .get(&d.evidence)
                .is_some_and(|old| old.topic == e.topic && old.at < e.at)
            {
                continue;
            }
            if let Some(why) = d.rejection.as_deref() {
                feedback.dislikes = feedback.dislikes.saturating_add(1);
                if why == "tone" {
                    feedback.tone = Some(d.tone);
                }
            }
            for post in self.posts.values().filter(|p| {
                p.approval.draft_id == d.id
                    && p.remote_id.is_some()
                    && p.published_at.is_some_and(|t| t < e.at)
                    && matches!(p.status, Delivery::Confirmed | Delivery::LinkPending)
            }) {
                feedback.related = true;
                if opt_in
                    && post
                        .snapshots
                        .iter()
                        .any(|s| s.values.get("replies").is_some_and(|n| *n > 0))
                {
                    feedback.replied = true;
                }
            }
        }
        feedback
    }
    pub fn roundups(&self, now: i64) -> Vec<Roundup> {
        self.weekly(now, &BTreeSet::new())
    }
    /// Historical evidence is admitted only to this copy-only view. It
    /// cannot make a stale draft eligible for a card, approval or posting.
    pub fn weekly(&self, now: i64, archived: &BTreeSet<String>) -> Vec<Roundup> {
        let mut grouped: BTreeMap<&str, Vec<&Evidence>> = BTreeMap::new();
        for d in self
            .drafts
            .values()
            .filter(|d| d.rejection.is_none() && d.edited.is_empty())
        {
            let Some(e) = self.evidence.get(&d.evidence).filter(|e| {
                ((!d.stale && e.valid) || (d.stale && !e.valid && archived.contains(&e.id)))
                    && !e.sessions.is_empty()
                    && e.at <= now
                    && now - e.at < 7 * DAY
                    && e.proof.score() > 0
                    && e.proof.valid()
            }) else {
                continue;
            };
            grouped.entry(&e.project).or_default().push(e);
        }
        let mut result = vec![];
        for (id, mut facts) in grouped {
            let Some(p) = self
                .projects
                .get(id)
                .filter(|p| p.brand.public && !p.paused && p.consent.git)
            else {
                continue;
            };
            facts.sort_by_key(|e| std::cmp::Reverse(e.at));
            let mut chosen = BTreeSet::new();
            let mut copy = if p.brand.language == "ko" {
                "이번 주 작업 기록".to_owned()
            } else {
                "This week’s build log".to_owned()
            };
            let mut evidence = vec![];
            for fact in facts {
                let line = if archived.contains(&fact.id) && fact.proof == Proof::Commit {
                    if p.brand.language == "ko" {
                        format!(
                            "{}의 {} 작업을 로컬에서 진행했어요.",
                            p.brand.name,
                            fact.topic.ko()
                        )
                    } else {
                        format!(
                            "I worked on {} locally in {}.",
                            fact.topic.label(),
                            p.brand.name
                        )
                    }
                } else {
                    fact.claim(&p.brand)
                };
                if line.is_empty() || !chosen.insert(line.clone()) {
                    continue;
                }
                let candidate = format!("{copy}\n\n{line}");
                if p.brand.check(Channel::Threads, &candidate).is_ok() {
                    copy = candidate;
                    evidence.push(fact.id.clone())
                }
                if evidence.len() == 3 {
                    break;
                }
            }
            if evidence.len() >= 2 {
                result.push(Roundup {
                    product: p.brand.name.clone(),
                    copy,
                    evidence,
                })
            }
        }
        result
    }
    pub fn save_slot(
        &mut self,
        id: &str,
        revision: u64,
        channel: Channel,
        due: i64,
        account: Option<(String, u64)>,
        now: i64,
    ) -> Result<()> {
        let d = self.drafts.get(id).ok_or("Choose a draft")?;
        require(
            !d.stale && d.revision == revision && d.rejection.is_none(),
            "Draft changed",
        )?;
        let e = self
            .evidence
            .get(&d.evidence)
            .ok_or("Check the source again")?;
        require(
            e.valid
                && e.proof.score() > 0
                && due >= now.saturating_add(60_000)
                && due <= now.saturating_add(7 * DAY)
                && due <= e.at.saturating_add(7 * DAY),
            "Choose a time within the evidence window",
        )?;
        require(
            !self.posts.values().any(|o| {
                o.approval.draft_id == id
                    && o.approval.channel == channel
                    && !matches!(o.status, Delivery::Cancelled | Delivery::Failed)
            }),
            "Check the existing post first",
        )?;
        if let Some((ref account, v)) = account {
            require(
                self.connections
                    .get(account)
                    .is_some_and(|c| c.channel == channel && c.version == v && c.writable),
                "Account changed",
            )?;
        }
        let project = self.projects.get(&d.project).ok_or("Select a project")?;
        require(!project.paused && project.consent.git, "Project paused")?;
        project.brand.check(channel, d.copy.get(channel))?;
        let slot = ReviewSlot {
            draft: id.into(),
            revision,
            channel,
            due,
            content_hash: fingerprint(d.copy.get(channel), d.attachment.as_ref()),
            account,
            reminded: false,
        };
        self.reviews.insert(id.into(), slot);
        Ok(())
    }
    pub fn slot_current(&self, s: &ReviewSlot) -> bool {
        if let Some((id, v)) = &s.account {
            if !self
                .connections
                .get(id)
                .is_some_and(|c| c.version == *v && c.channel == s.channel && c.writable)
            {
                return false;
            }
        }
        self.drafts.get(&s.draft).is_some_and(|d| {
            d.revision == s.revision
                && !d.stale
                && d.rejection.is_none()
                && fingerprint(d.copy.get(s.channel), d.attachment.as_ref()) == s.content_hash
                && self.evidence.get(&d.evidence).is_some_and(|e| e.valid)
                && self
                    .projects
                    .get(&d.project)
                    .is_some_and(|p| p.brand.public && !p.paused && p.consent.git)
        })
    }
    pub(crate) fn review_due(&mut self, now: i64) -> bool {
        let key = self
            .reviews
            .iter()
            .filter(|(_, s)| {
                !s.reminded && s.due <= now && now - s.due < DAY && self.slot_current(s)
            })
            .min_by_key(|(_, s)| s.due)
            .map(|(id, _)| id.clone());
        if let Some(key) = key {
            self.reviews.get_mut(&key).expect("existing slot").reminded = true;
            return true;
        }
        false
    }
}
