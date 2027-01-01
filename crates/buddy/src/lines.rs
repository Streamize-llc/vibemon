//! Lines changed, from what git itself says about the commits of the last
//! seven days. Only counts leave this module: no path, no name and no words
//! of a commit.
use crate::readings::Edited;
use regex::Regex;
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    path::{Path, PathBuf},
    sync::LazyLock,
};

/// Changes with every commit made in a repository, or in one of its working
/// trees when `whole`: git writes a line for each beside the branches. So git
/// itself is only run when there is something new to say.
pub fn stamp(root: &Path, whole: bool) -> u64 {
    let Some(git) = folder(root) else {
        return 0;
    };
    let mut places: Vec<PathBuf> = ["logs/HEAD", "HEAD", "packed-refs", "refs/heads"]
        .iter()
        .map(|name| git.join(name))
        .collect();
    if whole {
        let trees = fs::read_dir(git.join("worktrees"));
        let mut trees: Vec<_> = trees.into_iter().flatten().flatten().collect();
        trees.sort_by_key(|t| t.file_name());
        places.extend(trees.iter().map(|t| t.path().join("logs/HEAD")));
    }
    let mut sum = DefaultHasher::new();
    for place in places {
        let meta = fs::metadata(place).ok();
        meta.map(|m| (m.len(), m.modified().ok())).hash(&mut sum)
    }
    sum.finish()
}
/// Where git keeps what it knows about a working tree.
fn folder(root: &Path) -> Option<PathBuf> {
    let git = root.join(".git");
    if git.is_dir() {
        return Some(git);
    }
    let pointer = fs::read_to_string(git).ok()?;
    Some(root.join(pointer.trim().strip_prefix("gitdir:")?.trim()))
}

/// How far back git is asked, in seconds: the seven days, and one more for a
/// time zone that changes before it is asked again.
pub const BACK: i64 = 8 * 86_400;

/// Files a program writes, so their lines are nobody's work.
static WRITTEN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)(lock\.(json|yaml)|\.lockb?|go\.sum|\.min\.\w+|\.map|\.svg|\.snap|\.jsonl?|\.csv)$|(^|/)(dist|build|vendor|node_modules)/",
    )
    .expect("fixed names")
});
/// The name a file has now: "a/{old => new}/b" and "old => new" name both. A
/// name with letters git writes as numbers stands in quotes.
fn now_named(path: &str) -> String {
    let Some((before, after)) = path.split_once(" => ") else {
        return path.trim_matches('"').to_owned();
    };
    match (before.rsplit_once('{'), after.split_once('}')) {
        (Some((head, _)), Some((new, tail))) => format!("{head}{new}{tail}").replace("//", "/"),
        _ => after.trim_matches('"').to_owned(),
    }
}

/// What is kept of one commit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Commit {
    id: String,
    /// When it was made here, and when it was written first.
    at: i64,
    written: i64,
    added: u32,
    removed: u32,
}
/// Reads what git said: one line for each commit, then one for each file in
/// it.
pub fn read(said: &str) -> Vec<Commit> {
    let mut out = Vec::new();
    let mut rows = said.split('\n').peekable();
    while let Some(row) = rows.next() {
        let mut head = row.strip_prefix('@').unwrap_or_default().split(' ');
        let id = head.next().unwrap_or_default().to_owned();
        let mut time = || head.next().and_then(|n| n.trim_end().parse::<i64>().ok());
        let (Some(at), Some(written)) = (time(), time()) else {
            continue;
        };
        let (mut added, mut removed) = (0u32, 0u32);
        while let Some(file) = rows.next_if(|r| !r.starts_with('@')) {
            let mut parts = file.trim_end_matches('\r').splitn(3, '\t');
            // A picture has "-" where a text has its lines.
            let mut lines = || parts.next().and_then(|n| n.parse::<u32>().ok());
            let (Some(more), Some(fewer)) = (lines(), lines()) else {
                continue;
            };
            if !WRITTEN.is_match(&now_named(parts.next().unwrap_or_default())) {
                added = added.saturating_add(more);
                removed = removed.saturating_add(fewer)
            }
        }
        out.push(Commit {
            id,
            at,
            written,
            added,
            removed,
        })
    }
    out
}

/// Adds up the seven days that end with local day `today`, counted from 1970.
/// `offset` is how many minutes the clock here is ahead of UTC. A commit
/// counts once, for the first project that has it.
pub fn count(today: i64, offset: i32, said: &[(u64, &[Commit])]) -> Vec<Edited> {
    let mut seen = HashSet::new();
    // One that was taken over to another branch has another name there, but it
    // was written at the same moment and changes the same.
    let mut taken = HashSet::new();
    let mut rows: BTreeMap<u64, Edited> = BTreeMap::new();
    for (project, commits) in said {
        let row = rows.entry(*project).or_insert_with(|| Edited {
            project: *project,
            ..Edited::default()
        });
        for c in *commits {
            let day = (c.at + i64::from(offset) * 60).div_euclid(86_400) - (today - 6);
            if !(0..7).contains(&day)
                || !seen.insert(&c.id)
                || !taken.insert((c.written, c.added, c.removed))
            {
                continue;
            }
            for (sum, n) in row.days[day as usize]
                .iter_mut()
                .zip([c.added, c.removed, 1])
            {
                *sum = sum.saturating_add(n)
            }
        }
    }
    rows.into_values().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Noon of local day 100, nine hours ahead of UTC.
    const NOON: i64 = 100 * 86_400 + 3 * 3_600;
    fn commit(id: &str, at: i64, files: &str) -> String {
        format!("@{id} {at} {at}\n\n{files}")
    }
    fn days(said: &str) -> [[u32; 3]; 7] {
        count(100, 540, &[(1, &read(said))])[0].days
    }

    #[test]
    fn lines_go_to_the_day_the_commit_was_made() {
        let first = 94 * 86_400 - 540 * 60;
        let days = days(
            &[
                commit("a", NOON, "10\t2\tsrc/a.rs\n1\t0\tsrc/b.rs\n"),
                // Just after midnight here, still the day before in UTC.
                commit("b", 100 * 86_400 - 9 * 3_600 + 60, "5\t5\tx\n"),
                commit("c", first, "1\t1\tx\n"),
                commit("d", first - 1, "100\t100\tx\n"),
                commit("e", NOON + 86_400, "100\t100\tx\n"),
                // Changes nothing, and is a commit all the same.
                commit("f", NOON - 86_400, ""),
            ]
            .concat(),
        );
        assert_eq!(days[6], [16, 7, 2]);
        assert_eq!(days[5], [0, 0, 1]);
        assert_eq!(days[0], [1, 1, 1]);
        assert_eq!(days[1..5], [[0; 3]; 4]);
    }

    #[test]
    fn what_a_program_wrote_is_left_out() {
        let files = [
            "900\t1\tpackage-lock.json",
            "900\t1\tpnpm-lock.yaml",
            "900\t1\tCargo.lock",
            "900\t1\tweb/dist/app.js",
            "900\t1\tvendor/x.go",
            "900\t1\tsite.min.css",
            "900\t1\ticon.svg",
            "900\t1\tdata/rows.jsonl",
            "900\t1\t\"\\355\\225\\234.csv\"",
            "-\t-\tphoto.png",
            "900\t1\tsrc/{old => dist}/a.ts",
            "900\t1\tnotes.md => rows.csv",
            "900\t1\t\"a\" => \"\\355.csv\"",
            "3\t1\tdist/a.ts => src/a.ts",
            "4\t1\tsrc/{build => made}/a.ts",
            "5\t1\tsrc/distance.ts",
        ];
        assert_eq!(
            days(&commit("a", NOON, &(files.join("\r\n") + "\n")))[6],
            [12, 3, 1]
        );
    }

    #[test]
    fn a_commit_counts_once() {
        let one = read(&commit("a", NOON, "10\t2\ta\n"));
        // Taken over to another branch under another name.
        let again = read(&format!("@b {} {NOON}\n\n10\t2\ta\n", NOON + 60));
        // And a copy of the repository is a project of its own.
        let rows = count(100, 540, &[(1, &one), (1, &one), (1, &again), (2, &one)]);
        assert_eq!(rows[0].days[6], [10, 2, 1]);
        assert_eq!((rows[1].project, rows[1].days[6]), (2, [0; 3]));
    }

    #[test]
    fn a_new_commit_is_noticed_without_asking_git() {
        let dir = tempfile::tempdir().unwrap();
        let (root, tree) = (dir.path().join("app"), dir.path().join("tree"));
        let own = root.join(".git/worktrees/tree");
        fs::create_dir_all(own.join("logs")).unwrap();
        fs::create_dir_all(root.join(".git/logs")).unwrap();
        fs::create_dir_all(&tree).unwrap();
        fs::write(tree.join(".git"), format!("gitdir: {}\n", own.display())).unwrap();
        let look = || (stamp(&root, true), stamp(&root, false), stamp(&tree, false));
        let first = look();
        assert_eq!(look(), first);
        fs::write(own.join("logs/HEAD"), "one\n").unwrap();
        let second = look();
        assert!(second.0 != first.0 && second.1 == first.1 && second.2 != first.2);
        fs::write(root.join(".git/logs/HEAD"), "one\n").unwrap();
        let third = look();
        assert!(third.0 != second.0 && third.1 != second.1 && third.2 == second.2);
        assert_eq!(stamp(dir.path(), true), 0);
    }

    #[test]
    fn odd_words_are_stepped_over() {
        assert!(read("").is_empty());
        let odd = "fatal: no\n@\n@a\n@a x y\n1\t2\tz\n\u{fffd}\n@b 99999999999999999999 1\n";
        assert!(read(odd).is_empty());
        assert_eq!(count(100, 540, &[(1, &[])])[0].days, [[0; 3]; 7]);
        assert!(count(100, 540, &[]).is_empty());
    }
}
