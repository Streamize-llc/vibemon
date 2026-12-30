//! A saved handoff is a set of private field edits. The current source,
//! label, tool outcome and risk are resolved afresh on each read.
use crate::{key, Handoff};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SavedHandoff {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub goal: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub change: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub risk: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
}

impl SavedHandoff {
    pub(crate) fn edits(h: Handoff, generated: &Handoff) -> Self {
        let changed = |field: String, auto: &str| (field != auto).then_some(field);
        Self {
            goal: changed(h.goal, &generated.goal),
            change: changed(h.change, &generated.change),
            result: changed(h.result, &generated.result),
            risk: changed(h.risk, &generated.risk),
            next: changed(h.next, &generated.next),
        }
    }

    // The first internal build saved whole templates with no per-field flags.
    // Recognize only its exact, closed vocabulary. Unrecognized user text stays.
    fn legacy(h: Handoff) -> Self {
        use regex::Regex;
        use std::sync::OnceLock;
        static GOAL: OnceLock<Regex> = OnceLock::new();
        static PROOF: OnceLock<Regex> = OnceLock::new();
        let goal=GOAL.get_or_init(||Regex::new(r"\AContinue work on (?:the current task|startup time|file previews|search|sync|tests|accessibility|sign-in|session handoffs|session status|file export|the editor|performance|local storage|installation|post review|the interface|a bug fix|a local change)\.\z").unwrap());
        let result=PROOF.get_or_init(||Regex::new(r"\A(?:No outcome confirmed\.|Git commit · local only|Conversation only · needs proof|Release confirmed|Local benchmark · [0-9]+ ms → [0-9]+ ms|Local tests · [0-9]+ passed, [0-9]+ failed)\z").unwrap());
        Self {
            goal: (!goal.is_match(&h.goal)).then_some(h.goal),
            change: (!matches!(
                h.change.as_str(),
                "Last recorded tool finished successfully."
                    | "A tool reported an error."
                    | "The session ended."
                    | "The agent returned to idle."
                    | "A permission request is waiting."
                    | "The prompt closed. The decision is unknown."
                    | "Check the last recorded activity."
            ))
            .then_some(h.change),
            result: (!result.is_match(&h.result)).then_some(h.result),
            risk: (!matches!(
                h.risk.as_str(),
                "Review the request in the original terminal."
                    | "The last signal may be stale. Check the original session."
                    | "Resolve the failed step before continuing."
                    | "This turn was interrupted."
                    | "Local work does not confirm a production release."
            ))
            .then_some(h.risk),
            next: (!matches!(
                h.next.as_str(),
                "Open the waiting session and decide there."
                    | "Read the failure and rerun the smallest relevant check."
                    | "Verify the revision with a local test report."
                    | "Check the latest revision and resume the next unfinished step."
            ))
            .then_some(h.next),
        }
    }
}
pub(crate) fn load<'de, D: serde::Deserializer<'de>>(
    de: D,
) -> Result<BTreeMap<String, SavedHandoff>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Row {
        Edits(SavedHandoff),
        Whole(Handoff),
    }
    let mut out = BTreeMap::new();
    for (id, saved) in BTreeMap::<String, Row>::deserialize(de)? {
        let edit = match saved {
            Row::Edits(e) => e,
            Row::Whole(h) if h.session == id => SavedHandoff::legacy(h),
            Row::Whole(_) => return Err(serde::de::Error::custom("Handoff scope mismatch")),
        };
        if edit != SavedHandoff::default() {
            out.insert(id, edit);
        }
    }
    Ok(out)
}

impl Handoff {
    pub(crate) fn apply(mut self, edits: Option<&SavedHandoff>) -> Self {
        if let Some(e) = edits {
            for (value, manual) in [
                (&mut self.goal, &e.goal),
                (&mut self.change, &e.change),
                (&mut self.result, &e.result),
                (&mut self.risk, &e.risk),
                (&mut self.next, &e.next),
            ] {
                if let Some(text) = manual {
                    value.clone_from(text);
                }
            }
            self.edited = true;
        }
        self.revision = key(&[
            "handoff-v1",
            &self.session,
            self.source.as_deref().unwrap_or(""),
            &self.goal,
            &self.change,
            &self.result,
            &self.risk,
            &self.next,
        ]);
        self
    }
}
