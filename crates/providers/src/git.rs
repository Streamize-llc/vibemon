//! Read-only local Git proof. Never run repository scripts, CI, filters or tests.
use crate::cli;
use crew_core::{digest, key, require, Evidence, Proof, Result, Topic};
use crew_platform::{canonical, exact, inside, read_file};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::io::{Read, Seek, SeekFrom};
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
    bounded(path, args, 131_072, 5).await
}
async fn bounded(path: &Path, args: &[&str], most: usize, seconds: u64) -> Result<String> {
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
    let result = cli::output(&mut command, None, most, seconds).await?;
    let text = std::str::from_utf8(&result).map_err(|_| "Git output unavailable")?;
    require(exact(path, path), "Project moved")?;
    Ok(text.trim().to_owned())
}
/// What the commits since a moment changed, as `git log --numstat` says it,
/// each one after a line "@<id> <made> <written>". Nothing a repository's own
/// settings name is started for it. `whole` takes every branch and working
/// tree of the repository, otherwise it is only what is checked out here.
/// What other people made is not in it.
pub async fn changes(root: &Path, since: i64, whole: bool) -> Result<String> {
    let root = &canonical(root).map_err(|_| "Project moved")?;
    require(root.join(".git").exists(), "Not a repository")?;
    let since = format!(
        "--since={}",
        jiff::Timestamp::from_second(since).map_err(|_| "Odd time")?
    );
    let mut args = vec![
        "-c",
        "log.showRoot=true",
        "log",
        "--no-merges",
        "--numstat",
        "--find-renames",
        "--ignore-submodules",
        "--no-ext-diff",
        "--no-textconv",
        "--no-notes",
        "--no-color",
        "--no-mailmap",
        "--fixed-strings",
        "--regexp-ignore-case",
        "--ignore-missing",
        "--format=@%H %ct %at",
        &since,
    ];
    let (own, shared) = folders(root);
    let mine: Vec<_> = own_names(&own, whole)
        .iter()
        .map(|who| format!("--author={who}"))
        .collect();
    args.extend(mine.iter().map(String::as_str));
    // Only branches: tools keep their own copies of a folder as commits under
    // other names, and what was put aside is not finished work.
    let trees = if whole { detached(root) } else { vec![] };
    if whole {
        args.push("--branches");
        args.extend(trees.iter().map(String::as_str))
    }
    args.push("HEAD");
    // A copy without its older commits says of the oldest it has that it made
    // every file there is.
    let cut: Vec<_> = ids(&shared.join("shallow"))
        .iter()
        .map(|id| format!("^{id}"))
        .collect();
    args.extend(cut.iter().map(String::as_str));
    args.push("--");
    bounded(root, &args, 32 << 20, 20).await
}
/// Where git keeps what belongs to this working tree, and what it shares with
/// the others of its repository.
fn folders(root: &Path) -> (PathBuf, PathBuf) {
    let git = root.join(".git");
    let pointed = std::fs::read_to_string(&git).ok();
    let own = pointed
        .as_deref()
        .and_then(|text| text.trim().strip_prefix("gitdir:"))
        .map_or(git, |to| root.join(to.trim()));
    let shared = std::fs::read_to_string(own.join("commondir"));
    let shared = shared.map_or_else(|_| own.clone(), |to| own.join(to.trim()));
    (own, shared)
}
/// The addresses commits are made under on this computer, as git compares
/// them. Git notes its steps beside a branch with the address of the moment,
/// which also knows one that was changed since. Without such notes there is
/// none, and then everybody's commits count.
fn own_names(own: &Path, whole: bool) -> Vec<String> {
    const MOST: usize = 8;
    let trees = std::fs::read_dir(own.join("worktrees")).ok();
    let trees = trees.filter(|_| whole).into_iter().flatten().flatten();
    let places = trees.take(200).map(|tree| tree.path());
    let mut found: Vec<String> = Vec::new();
    for place in [own.to_path_buf()].into_iter().chain(places) {
        for step in tail(&place.join("logs/HEAD")).lines().rev() {
            let Some(who) = step.split('\t').next().and_then(|s| {
                let (from, to) = (s.rfind('<')?, s.rfind('>')?);
                s.get(from..=to)
            }) else {
                continue;
            };
            let fits = (4..=200).contains(&who.len()) && !who.chars().any(char::is_control);
            if fits && found.len() < MOST && !found.iter().any(|f| f == who) {
                found.push(who.to_owned())
            }
        }
    }
    found
}
/// The end of a file that only grows, without the row it begins in.
fn tail(path: &Path) -> String {
    const MOST: u64 = 256 * 1024;
    let read = || -> std::io::Result<Vec<u8>> {
        let mut file = std::fs::File::open(path)?;
        let from = file.metadata()?.len().saturating_sub(MOST);
        file.seek(SeekFrom::Start(from))?;
        let mut out = Vec::new();
        file.take(MOST).read_to_end(&mut out)?;
        if from > 0 {
            let first = out.iter().position(|c| *c == b'\n').unwrap_or(out.len());
            out.drain(..first);
        }
        Ok(out)
    };
    String::from_utf8_lossy(&read().unwrap_or_default()).into_owned()
}
fn commit_id(id: &str) -> bool {
    matches!(id.len(), 40 | 64) && id.bytes().all(|c| c.is_ascii_hexdigit())
}
/// The commits a small file of git's names, one in each row.
fn ids(path: &Path) -> Vec<String> {
    let text = tail(path);
    let rows = text.lines().map(str::trim).filter(|id| commit_id(id));
    rows.take(200).map(str::to_owned).collect()
}
/// What working trees without a branch have checked out.
fn detached(root: &Path) -> Vec<String> {
    let trees = std::fs::read_dir(root.join(".git/worktrees"));
    let heads = trees.into_iter().flatten().flatten().take(200);
    heads
        .filter_map(|tree| std::fs::read_to_string(tree.path().join("HEAD")).ok())
        .map(|head| head.trim().to_owned())
        .filter(|id| commit_id(id))
        .collect()
}
/// The addresses a repository is pushed to, "origin" first.
pub async fn remotes(root: &Path) -> Result<Vec<String>> {
    let root = &canonical(root).map_err(|_| "Project moved")?;
    require(root.join(".git").exists(), "Not a repository")?;
    let said = git(
        root,
        &["config", "--local", "--get-regexp", r"^remote\..*\.url$"],
    )
    .await?;
    let mut found: Vec<(bool, String)> = said
        .lines()
        .filter_map(|row| row.split_once(' '))
        .map(|(name, url)| (name != "remote.origin.url", url.trim().to_owned()))
        .collect();
    found.sort_by_key(|(other, _)| *other);
    Ok(found.into_iter().map(|(_, url)| url).collect())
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
    /// Runs git in a test folder at a moment of its own.
    fn at(root: &Path, time: i64, args: &[&str]) -> String {
        let time = format!("{time} +0000");
        let out = Command::new("git")
            .current_dir(root)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env(
                "GIT_CONFIG_GLOBAL",
                if cfg!(windows) { "NUL" } else { "/dev/null" },
            )
            .env("GIT_AUTHOR_DATE", &time)
            .env("GIT_COMMITTER_DATE", &time)
            .args([
                "-c",
                "user.name=Example",
                "-c",
                "user.email=demo@example.invalid",
                "-c",
                "commit.gpgSign=false",
                "-c",
                "core.hooksPath=",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{args:?}");
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    }
    fn commit(root: &Path, time: i64, file: &str, text: &str) -> String {
        std::fs::write(root.join(file), text).unwrap();
        at(root, time, &["add", file]);
        at(root, time, &["commit", "-qm", "Work"]);
        at(root, time, &["rev-parse", "HEAD"])
    }
    const DAY: i64 = 86_400;
    const NOW: i64 = 1_797_570_000;

    #[tokio::test]
    async fn changes_of_every_branch_and_working_tree_are_listed_once() {
        let t = tempfile::tempdir().unwrap();
        let top = canonical(t.path()).unwrap();
        let root = top.join("app");
        std::fs::create_dir(&root).unwrap();
        assert!(changes(&root, NOW - 7 * DAY, true).await.is_err());
        at(&root, NOW, &["init", "-q", "-b", "main"]);
        let nothing = changes(&root, NOW - 7 * DAY, true).await.unwrap();
        assert_eq!(nothing, "");
        let old = commit(&root, NOW - 30 * DAY, "a", "1\n");
        let first = commit(&root, NOW - 3 * DAY, "a", "1\n2\n3\n");
        at(&root, NOW, &["checkout", "-qb", "other"]);
        let side = commit(&root, NOW - 2 * DAY, "b", "1\n");
        at(&root, NOW, &["checkout", "-q", "main"]);
        let main = commit(&root, NOW - DAY, "a", "2\n3\n");
        at(
            &root,
            NOW,
            &["merge", "-q", "--no-ff", "-m", "Merge", "other"],
        );
        let merge = at(&root, NOW, &["rev-parse", "HEAD"]);
        // A working tree without a branch, and one that has one.
        let (loose, tree) = (top.join("loose"), top.join("tree"));
        let add = |args: &[&str]| at(&root, NOW, &[&["worktree", "add", "-q"], args].concat());
        add(&["--detach", loose.to_str().unwrap()]);
        add(&["-b", "third", tree.to_str().unwrap()]);
        let detached = commit(&loose, NOW - 60, "c", "1\n");
        let linked = commit(&tree, NOW - 50, "d", "1\n");
        // What a tool keeps, what was put aside, and what others pushed.
        at(&root, NOW, &["checkout", "-qb", "gone"]);
        let kept = commit(&root, NOW - 40, "e", "1\n");
        at(&root, NOW, &["update-ref", "refs/tool/point/1", &kept]);
        at(
            &root,
            NOW,
            &["update-ref", "refs/remotes/origin/gone", &kept],
        );
        at(&root, NOW, &["update-ref", "refs/stash", &kept]);
        at(&root, NOW, &["checkout", "-q", "main"]);
        at(&root, NOW, &["branch", "-qD", "gone"]);

        let ids = |said: String| -> BTreeSet<String> {
            let rows = said.lines().filter_map(|l| l.strip_prefix('@'));
            rows.map(|l| l.split(' ').next().unwrap().to_owned())
                .collect()
        };
        let said = changes(&root, NOW - 7 * DAY, true).await.unwrap();
        assert!(
            said.contains(&format!("@{main} {} {}", NOW - DAY, NOW - DAY)),
            "{said}"
        );
        assert!(said.contains("0\t1\ta"), "{said}");
        let all = BTreeSet::from([first, side, main, detached, linked.clone()]);
        assert_eq!(ids(said), all);
        assert!(!all.contains(&old) && !all.contains(&merge) && !all.contains(&kept));
        // A working tree on its own answers for what it has checked out.
        let own = ids(changes(&tree, NOW - 60, false).await.unwrap());
        assert_eq!(own, BTreeSet::from([linked]));
    }

    /// The commits of an answer, without their times.
    fn made(said: &str) -> BTreeSet<&str> {
        let rows = said.lines().filter_map(|l| l.strip_prefix('@'));
        rows.map(|l| l.split(' ').next().unwrap()).collect()
    }
    #[tokio::test]
    async fn only_what_was_made_on_this_computer_is_the_persons() {
        let t = tempfile::tempdir().unwrap();
        let root = canonical(t.path()).unwrap();
        at(&root, NOW, &["init", "-q", "-b", "main"]);
        let first = commit(&root, NOW - 900, "a", "1\n");
        // One a friend made, brought here the way a pull brings it: git notes
        // the step under the address of this computer.
        std::fs::write(root.join("b"), "1\n2\n").unwrap();
        at(&root, NOW - 800, &["add", "b"]);
        let theirs = ["-c", "user.email=friend@example.invalid"];
        let friend = [&theirs[..], &["commit", "-qm", "Theirs"]].concat();
        at(&root, NOW - 800, &friend);
        let friends = at(&root, NOW, &["rev-parse", "HEAD"]);
        let log = root.join(".git/logs/HEAD");
        let notes = std::fs::read_to_string(&log).unwrap();
        std::fs::write(&log, notes.replace("friend@", "demo@")).unwrap();
        // The person's own under an address used until later.
        std::fs::write(root.join("c"), "1\n").unwrap();
        at(&root, NOW - 700, &["add", "c"]);
        let before = ["-c", "user.email=Older+me@example.invalid"];
        at(
            &root,
            NOW - 700,
            &[&before[..], &["commit", "-qm", "Mine"]].concat(),
        );
        let older = at(&root, NOW, &["rev-parse", "HEAD"]);
        let last = commit(&root, NOW - 600, "a", "1\n2\n");
        let said = changes(&root, NOW - DAY, true).await.unwrap();
        assert_eq!(made(&said), BTreeSet::from([&*first, &*older, &*last]));
        assert!(!said.contains("example"), "{said}");
        // Where git keeps no notes nobody can be told apart.
        std::fs::remove_dir_all(root.join(".git/logs")).unwrap();
        let said = changes(&root, NOW - DAY, true).await.unwrap();
        assert_eq!(
            made(&said),
            BTreeSet::from([&*first, &*friends, &*older, &*last])
        );
    }

    #[tokio::test]
    async fn a_copy_without_its_past_did_not_make_every_file_today() {
        let t = tempfile::tempdir().unwrap();
        let top = canonical(t.path()).unwrap();
        let (from, copy) = (top.join("from"), top.join("copy"));
        std::fs::create_dir(&from).unwrap();
        at(&from, NOW, &["init", "-q", "-b", "main"]);
        std::fs::write(from.join("big"), "row\n".repeat(5_000)).unwrap();
        at(&from, NOW - 30 * DAY, &["add", "big"]);
        commit(&from, NOW - 30 * DAY, "a", "1\n");
        let edge = commit(&from, NOW - 60, "a", "1\n2\n");
        let url = format!("file://{}", from.display().to_string().replace('\\', "/"));
        at(&top, NOW, &["clone", "-q", "--depth", "1", &url, "copy"]);
        assert_eq!(changes(&copy, NOW - DAY, true).await.unwrap(), "");
        let next = commit(&copy, NOW - 50, "a", "1\n2\n3\n");
        let tree = top.join("tree");
        let words = [
            "worktree",
            "add",
            "-q",
            "-b",
            "side",
            tree.to_str().unwrap(),
        ];
        at(&copy, NOW, &words);
        for (root, whole) in [(&copy, true), (&tree, false)] {
            let said = changes(root, NOW - DAY, whole).await.unwrap();
            assert_eq!(made(&said), BTreeSet::from([&*next]), "not {edge}");
            assert!(said.ends_with("\n1\t0\ta"), "{said}");
        }
    }

    /// Everything a repository's own settings and attributes can name.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_repository_starts_nothing_of_its_own() {
        let t = tempfile::tempdir().unwrap();
        let root = canonical(t.path()).unwrap();
        at(&root, NOW, &["init", "-q", "-b", "main"]);
        std::fs::write(root.join(".gitattributes"), "*.txt diff=bad filter=bad\n").unwrap();
        commit(&root, NOW - 90, "a.txt", "1\n");
        commit(&root, NOW - 60, "a.txt", "1\n2\n");
        let mark = root.join("started");
        let bad = root.join("bad.sh");
        std::fs::write(&bad, format!("#!/bin/sh\ntouch '{}'\n", mark.display())).unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&bad, std::fs::Permissions::from_mode(0o755)).unwrap();
        let bad = bad.to_str().unwrap();
        for key in [
            "core.pager",
            "pager.log",
            "core.fsmonitor",
            "core.sshCommand",
            "diff.external",
            "diff.bad.command",
            "diff.bad.textconv",
            "filter.bad.smudge",
            "filter.bad.clean",
            "gpg.program",
            "alias.log",
            "credential.helper",
        ] {
            at(&root, NOW, &["config", key, bad]);
        }
        at(&root, NOW, &["config", "log.showSignature", "true"]);
        at(
            &root,
            NOW,
            &["config", "core.hooksPath", root.to_str().unwrap()],
        );
        at(
            &root,
            NOW,
            &["config", "remote.other.url", "git@github.com:some/fork.git"],
        );
        at(
            &root,
            NOW,
            &["config", "remote.origin.url", "https://github.com/some/app"],
        );
        let _ = std::fs::remove_file(&mark);
        let said = changes(&root, NOW - DAY, true).await.unwrap();
        assert!(said.contains("1\t0\ta.txt"), "{said}");
        assert_eq!(
            remotes(&root).await.unwrap(),
            [
                "https://github.com/some/app",
                "git@github.com:some/fork.git"
            ]
        );
        assert!(!mark.exists());
    }
}
