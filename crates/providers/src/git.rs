//! Read-only local Git proof. Never run repository scripts, CI, filters or tests.
use crate::cli;
use crew_core::{digest, key, require, Evidence, Proof, Result, Topic};
use crew_platform::{canonical, exact, inside, read_file};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Revision {
    pub sha: String,
    pub topic: Topic,
    pub branch_id: String,
    pub committed: i64,
    pub changes: u32,
    pub counts: ChangeCounts,
}
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ChangeCounts {
    pub added: u32,
    pub modified: u32,
    pub deleted: u32,
    pub other: u32,
}
impl ChangeCounts {
    fn parse(rows: &str) -> Self {
        let mut summary = Self::default();
        for (status, _) in rows.lines().filter_map(|line| line.split_once('\t')) {
            match status {
                "A" => summary.added += 1,
                "M" => summary.modified += 1,
                "D" => summary.deleted += 1,
                _ => summary.other += 1,
            }
        }
        summary
    }
    fn total(self) -> u32 {
        self.added + self.modified + self.deleted + self.other
    }
    pub fn summary(self) -> String {
        [
            (self.added, "added"),
            (self.modified, "modified"),
            (self.deleted, "deleted"),
            (self.other, "other"),
        ]
        .into_iter()
        .filter(|(n, _)| *n > 0)
        .map(|(n, label)| format!("{n} {label}"))
        .collect::<Vec<_>>()
        .join(" · ")
    }
}
async fn git(path: &Path, args: &[&str]) -> Result<String> {
    require(exact(path, path), "Project moved")?;
    let binary = cli::locate("git", None)?;
    let mut command = cli::command(&binary)?;
    command
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env(
            "GIT_CONFIG_GLOBAL",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
        )
        .args([
            "--no-pager",
            "--no-replace-objects",
            "-c",
            "core.fsmonitor=false",
            "-c",
            "core.hooksPath=",
            "-c",
            "protocol.allow=never",
            "-c",
            "log.showSignature=false",
            "-C",
        ])
        .arg(path)
        .args(args);
    let result = cli::output(&mut command, None, 131_072, 5).await?;
    let text = std::str::from_utf8(&result).map_err(|_| "Git output unavailable")?;
    require(exact(path, path), "Project moved")?;
    Ok(text.trim().to_owned())
}
pub async fn revision(root: &Path) -> Result<Revision> {
    require(
        exact(root, root)
            && root
                .join(".git")
                .symlink_metadata()
                .is_ok_and(|m| !crew_platform::is_link(&m)),
        "Choose the Git worktree root",
    )?;
    let top = git(root, &["rev-parse", "--show-toplevel"]).await?;
    require(exact(root, Path::new(&top)), "Unexpected Git root")?;
    let head = git(
        root,
        &[
            "log",
            "-1",
            "--no-patch",
            "--no-notes",
            "--no-ext-diff",
            "--no-textconv",
            "--format=%H%x00%ct%x00%s",
            "HEAD",
            "--",
        ],
    )
    .await?;
    let mut parts = head.splitn(3, '\0');
    let sha = parts.next().unwrap_or_default().to_string();
    require(
        matches!(sha.len(), 40 | 64) && sha.bytes().all(|c| c.is_ascii_hexdigit()),
        "Missing Git revision",
    )?;
    let committed = parts
        .next()
        .and_then(|s| s.parse::<i64>().ok())
        .and_then(|n| n.checked_mul(1000))
        .ok_or("Missing commit time")?;
    let title = parts.next().unwrap_or_default();
    let topic = if title.to_lowercase().starts_with("revert") {
        Topic::General
    } else {
        Topic::classify(title)
    };
    let branch_id = digest(git(root, &["rev-parse", "--abbrev-ref", "HEAD"]).await?);
    let rows = git(
        root,
        &[
            "diff-tree",
            "--root",
            "--no-commit-id",
            "--no-ext-diff",
            "--no-textconv",
            "--no-renames",
            "--name-status",
            "-r",
            &sha,
            "--",
        ],
    )
    .await?;
    let counts = ChangeCounts::parse(&rows);
    let changes = counts.total();
    let latest = git(root, &["rev-parse", "HEAD"]).await?;
    require(latest == sha, "Revision changed while reading")?;
    Ok(Revision {
        sha,
        topic,
        branch_id,
        committed,
        changes,
        counts,
    })
}
/// Recheck earlier, already linked changes for a copy-only weekly recap.
/// A merge, rewritten history, a detached HEAD or a new edit to a touched
/// path cuts the chain. We keep only approved commit IDs, never filenames.
pub async fn recap_commits(
    root: &Path,
    current: &Revision,
    wanted: &BTreeSet<String>,
) -> Result<BTreeSet<String>> {
    if wanted.iter().all(|id| id == &current.sha) || current.branch_id == digest("HEAD") {
        return Ok(BTreeSet::new());
    }
    let lineage = git(
        root,
        &[
            "rev-list",
            "--first-parent",
            "--parents",
            "--max-count=25",
            &current.sha,
            "--",
        ],
    )
    .await?;
    let mut chain = Vec::new();
    let mut expected = current.sha.as_str();
    for line in lineage.lines() {
        let mut fields = line.split_ascii_whitespace();
        let Some(id) = fields.next() else { break };
        let parent = fields.next();
        if fields.next().is_some()
            || id != expected
            || id.len() != current.sha.len()
            || !id.bytes().all(|c| c.is_ascii_hexdigit())
        {
            break;
        }
        chain.push(id);
        let Some(p) = parent else { break };
        expected = p;
    }
    let Some(last) = chain
        .iter()
        .rposition(|id| wanted.contains(*id))
        .filter(|n| *n > 0)
    else {
        return Ok(BTreeSet::new());
    };
    // The NUL-delimited status/path pairs allow embedded tabs, newlines and
    // commit-shaped names. A malformed or truncated response is unusable.
    let changes = git(
        root,
        &[
            "log",
            "--first-parent",
            "--no-notes",
            "--no-color",
            "--no-ext-diff",
            "--no-textconv",
            "--no-renames",
            "--name-status",
            "-z",
            "--format=%H",
            &format!("--max-count={}", last + 1),
            &current.sha,
            "--",
        ],
    )
    .await?;
    let valid = independent(&changes, &chain[..=last], wanted)?;
    require(
        git(root, &["rev-parse", "HEAD"]).await? == current.sha
            && digest(git(root, &["rev-parse", "--abbrev-ref", "HEAD"]).await?)
                == current.branch_id,
        "Revision moved during recap",
    )?;
    Ok(valid)
}
fn independent(
    changes: &str,
    chain: &[&str],
    wanted: &BTreeSet<String>,
) -> Result<BTreeSet<String>> {
    let invalid = "Cannot verify previous local changes";
    require(changes.ends_with('\0'), invalid)?;
    let mut parts = changes.split_terminator('\0').peekable();
    let mut latest = BTreeSet::new();
    let mut kept = BTreeSet::new();
    for (index, &id) in chain.iter().enumerate() {
        require(parts.next() == Some(id), invalid)?;
        let mut paths = BTreeSet::new();
        while let Some(status) = parts.peek().copied() {
            if chain.get(index + 1) == Some(&status) {
                break;
            }
            let op = parts
                .next()
                .ok_or(invalid)?
                .trim_start_matches(['\n', '\r']);
            require(matches!(op, "A" | "D" | "M" | "T"), invalid)?;
            let name = parts
                .next()
                .filter(|name| !name.is_empty())
                .ok_or(invalid)?;
            paths.insert(digest(name.to_lowercase()));
        }
        if index > 0 && !paths.is_empty() && wanted.contains(id) && paths.is_disjoint(&latest) {
            kept.insert(id.to_owned());
        }
        latest.extend(paths);
    }
    require(parts.next().is_none(), invalid)?;
    Ok(kept)
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Report {
    schema: u32,
    commit: String,
    result: Proof,
}
pub fn read_report(root: &Path, file: &Path, rev: &Revision) -> Result<(Proof, String)> {
    report_for(root, file, &rev.sha)
}
fn report_for(root: &Path, file: &Path, revision: &str) -> Result<(Proof, String)> {
    require(
        inside(root, file) && file.extension().is_some_and(|x| x == "json"),
        "Choose a JSON report in the selected project",
    )?;
    let bytes = read_file(file, 65536).map_err(|_| "Cannot read report")?;
    require(inside(root, file), "Report location changed")?;
    let r: Report =
        serde_json::from_slice(&bytes).map_err(|_| "Use the Crew local report format")?;
    require(
        r.schema == 1 && r.commit == revision,
        "Report and commit differ",
    )?;
    require(
        r.result.valid() && matches!(r.result, Proof::Checks { .. } | Proof::Timing { .. }),
        "Only local measurements and test results are allowed",
    )?;
    Ok((r.result, digest(bytes)))
}
pub fn associated(rev: &Revision, item: &Evidence) -> bool {
    item.valid
        && item.proof == Proof::Conversation
        && item.topic == rev.topic
        && rev.topic != Topic::General
        && rev.committed.abs_diff(item.at) < 3_600_000
        && rev.changes > 0
}
pub fn proof(
    project: &str,
    session: &str,
    rev: &Revision,
    report: Option<(Proof, String)>,
    now: i64,
) -> Result<Evidence> {
    require(
        rev.committed <= now + 30_000 && rev.changes > 0,
        "Check the local revision",
    )?;
    let (proof, source, at) = if let Some((p, source)) = report {
        (p, source, now)
    } else {
        (Proof::Commit, key(&[project, &rev.sha]), rev.committed)
    };
    Evidence::new(
        project,
        session,
        Some(rev.sha.clone()),
        rev.topic,
        at,
        proof,
        &source,
    )
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Watch {
    pub project: String,
    pub input: Option<PathBuf>,
    pub evidence: String,
    pub hash: String,
    pub revision: String,
    #[serde(default)]
    pub branch: Option<String>,
    #[serde(default)]
    pub counts: Option<ChangeCounts>,
}
impl Watch {
    pub fn recap_only(&self, root: &Path, current: &Revision, prior: &BTreeSet<String>) -> bool {
        prior.contains(&self.revision)
            && self.branch.as_ref() == Some(&current.branch_id)
            && self.input.as_ref().is_none_or(|file| {
                report_for(root, file, &self.revision).is_ok_and(|(_, h)| h == self.hash)
            })
    }
    pub fn current(&self, root: &Path, rev: &Revision) -> bool {
        canonical(root).is_ok_and(|p| p == root)
            && self.revision == rev.sha
            && self.branch.as_ref().is_some_and(|b| *b == rev.branch_id)
            && self.counts == Some(rev.counts)
            && self
                .input
                .as_ref()
                .is_none_or(|p| read_report(root, p, rev).is_ok_and(|(_, h)| h == self.hash))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;
    #[test]
    fn recap_paths_are_delimited_and_never_interpreted_as_commit_ids() {
        let first = "aaaa";
        let second = "bbbb";
        let third = "cccc";
        let wanted = BTreeSet::from([second.into(), third.into()]);
        let chain = [first, second, third];
        let safe = "aaaa\0\nA\0bbbb\0M\0one\nfile\0bbbb\0\nM\0a\tb\0cccc\0\nA\0something\0";
        assert_eq!(independent(safe, &chain, &wanted).unwrap(), wanted);
        let overlap = safe.replace("something", "One\nFile");
        assert_eq!(
            independent(&overlap, &chain, &wanted).unwrap(),
            [second.to_owned()].into()
        );
        for broken in [
            safe.replace("M\0one", "?\0one"),
            safe.replace("\0cccc", "\0ffff"),
            safe.trim_end_matches('\0').to_string(),
        ] {
            assert!(independent(&broken, &chain, &wanted).is_err());
        }
    }
    #[tokio::test]
    async fn commit_bound_evidence() {
        let t = tempfile::tempdir().unwrap();
        let root = canonical(t.path()).unwrap();
        let invoke = |args: &[&str]| {
            assert!(Command::new("git")
                .current_dir(&root)
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .env(
                    "GIT_CONFIG_GLOBAL",
                    if cfg!(windows) { "NUL" } else { "/dev/null" }
                )
                .args([
                    "-c",
                    "user.name=Example",
                    "-c",
                    "user.email=demo@example.invalid",
                    "-c",
                    "commit.gpgSign=false",
                    "-c",
                    "core.hooksPath="
                ])
                .args(args)
                .output()
                .unwrap()
                .status
                .success())
        };
        invoke(&["init", "-q"]);
        std::fs::write(root.join("one"), "A").unwrap();
        invoke(&["add", "one"]);
        invoke(&["commit", "-qm", "Improve search for sample users"]);
        let rev = revision(&root).await.unwrap();
        assert_eq!(rev.topic, Topic::Search);
        assert_eq!(rev.changes, 1);
        let file = root.join("report.json");
        let write = |ref_id: &str, result: Proof| {
            std::fs::write(
                &file,
                serde_json::to_string(
                    &serde_json::json!({"schema":1,"commit":ref_id,"result":result}),
                )
                .unwrap(),
            )
            .unwrap()
        };
        write(
            &"f".repeat(40),
            Proof::Checks {
                passed: 28,
                failed: 0,
            },
        );
        assert!(read_report(&root, &file, &rev).is_err());
        write(&rev.sha, Proof::Released);
        assert!(read_report(&root, &file, &rev).is_err());
        write(
            &rev.sha,
            Proof::Timing {
                before: 50,
                after: 30,
            },
        );
        let (_, hash) = read_report(&root, &file, &rev).unwrap();
        let w = Watch {
            project: digest("sample"),
            evidence: digest("proof"),
            input: Some(file.clone()),
            hash,
            revision: rev.sha.clone(),
            branch: Some(rev.branch_id.clone()),
            counts: Some(rev.counts),
        };
        assert!(w.current(&root, &rev));
        assert_eq!(rev.counts.summary(), "1 added");
        invoke(&["checkout", "-q", "-b", "fictional-private-branch"]);
        let moved = revision(&root).await.unwrap();
        assert_eq!(rev.sha, moved.sha);
        assert!(!w.current(&root, &moved));
        assert!(!serde_json::to_string(&moved)
            .unwrap()
            .contains("fictional-private-branch"));
        invoke(&["checkout", "-q", "-"]);
        std::fs::write(root.join("independent"), "B").unwrap();
        invoke(&["add", "independent"]);
        invoke(&["commit", "-qm", "Improve file previews"]);
        let later = revision(&root).await.unwrap();
        let wanted = BTreeSet::from([rev.sha.clone()]);
        let confirmed = recap_commits(&root, &later, &wanted).await.unwrap();
        assert_eq!(confirmed, wanted);
        assert!(w.recap_only(&root, &later, &confirmed));
        assert!(!w.current(&root, &later));
        assert!(!w.recap_only(&root, &moved, &confirmed));
        write(
            &rev.sha,
            Proof::Timing {
                before: 50,
                after: 32,
            },
        );
        assert!(!w.current(&root, &rev));
        assert!(!w.recap_only(&root, &later, &confirmed));
        std::fs::remove_file(file).unwrap();
        assert!(!w.recap_only(&root, &later, &confirmed));
        assert!(!w.current(&root, &rev));
        std::fs::write(root.join("one"), "B").unwrap();
        invoke(&["add", "one"]);
        invoke(&["commit", "-qm", "Revert search"]);
        let next = revision(&root).await.unwrap();
        assert_ne!(next.sha, rev.sha);
        assert_eq!(next.topic, Topic::General);
        assert!(!w.current(&root, &next));
        assert!(recap_commits(&root, &next, &wanted)
            .await
            .unwrap()
            .is_empty());
        assert_eq!(next.counts.summary(), "1 modified");
        invoke(&["rm", "-q", "one"]);
        std::fs::write(root.join("hidden.name"), "C").unwrap();
        invoke(&["add", "hidden.name"]);
        invoke(&["commit", "-qm", "Improve the preview"]);
        let last = revision(&root).await.unwrap();
        assert_eq!(last.counts.summary(), "1 added · 1 deleted");
        assert!(!serde_json::to_string(&last)
            .unwrap()
            .contains("hidden.name"));
        println!(
            "GIT_FACTS added=1 modified=1 deleted=1 branch_change_same_commit_denied=1 filenames=0"
        );
    }
}
