//! What a person asked for more than once, in their own words. Requests that
//! say nearly the same thing are counted together. The words stay on this
//! computer: nothing here goes to a phone, a team or a coding tool.
use serde::Serialize;
use std::collections::{BTreeSet, HashMap, HashSet};

/// The longest request worth comparing. Longer ones are about one task.
pub const LONGEST: usize = 80;
/// The most different requests compared at a time, most repeated first.
const COMPARED: usize = 300;
/// Two requests are the same when this share of their letter pairs match.
const ALIKE: f64 = 0.6;
/// From this many letters a request is about one task.
const LONG: usize = 24;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Repeat {
    /// The wording used most often.
    pub text: String,
    pub times: u32,
    pub sessions: u32,
    /// The project it was asked in most.
    pub project: u64,
    pub at: i64,
    /// The session it was last asked in.
    pub session: String,
}
#[derive(Clone, Copy, Debug)]
pub struct Ask<'a> {
    pub project: u64,
    pub session: &'a str,
    pub at: i64,
    pub text: &'a str,
}

/// Words that only tell a tool to carry on. They repeat, but there is nothing
/// in them to learn from.
const CARRY_ON: [&str; 44] = [
    "yes",
    "okay",
    "sure",
    "next",
    "continue",
    "proceed",
    "doit",
    "yesdoit",
    "goahead",
    "yesgoahead",
    "keepgoing",
    "carryon",
    "thanks",
    "thankyou",
    "looksgood",
    "great",
    "perfect",
    "nice",
    "good",
    "yesplease",
    "please",
    // i18n-ok-start
    "계속해",
    "계속해줘",
    "계속진행해",
    "계속진행해줘",
    "계속진행",
    "이어서해",
    "이어서해줘",
    "이어서진행해",
    "이어서진행해줘",
    "진행해",
    "진행해줘",
    "진행시켜",
    "진행하자",
    "해줘",
    "그렇게해",
    "그렇게해줘",
    "좋아요",
    "그래요",
    "알겠어",
    "고마워",
    "감사합니다",
    "맞아요",
    "오케이",
    // i18n-ok-end
];

/// A request without the marks a tool adds, or nothing when it cannot repeat
/// in a way that means something: a command that already exists, a word of
/// agreement, or a long piece of text.
pub fn plain(text: &str) -> Option<&str> {
    let mut text = text.trim();
    while text.starts_with("[Image") {
        text = text[text.find(']')? + 1..].trim_start()
    }
    let short = text.chars().take(LONGEST + 1).count() <= LONGEST;
    (short && !text.contains('\n') && !text.starts_with(['/', '$', '!', '<', '#'])).then_some(())?;
    let bare = bare(text);
    let hangul = bare.iter().any(|c| ('\u{AC00}'..='\u{D7A3}').contains(c));
    let word: String = bare.iter().collect();
    (bare.len() >= if hangul { 3 } else { 4 } && !CARRY_ON.contains(&word.as_str())).then_some(text)
}
/// Letters and digits only. Lone Korean consonants are not words.
fn bare(text: &str) -> Vec<char> {
    text.chars()
        .flat_map(char::to_lowercase)
        .filter(|c| c.is_alphanumeric() && !('\u{3131}'..='\u{318E}').contains(c))
        .collect()
}
fn pairs(letters: &[char]) -> Vec<(char, char)> {
    let mut out: Vec<_> = letters.windows(2).map(|w| (w[0], w[1])).collect();
    out.sort_unstable();
    out
}
fn alike(a: &[(char, char)], b: &[(char, char)]) -> bool {
    let most = 2.0 * a.len().min(b.len()) as f64 / (a.len() + b.len()) as f64;
    if most < ALIKE {
        return false;
    }
    let (mut i, mut j, mut same) = (0, 0, 0);
    while i < a.len() && j < b.len() {
        match a[i].cmp(&b[j]) {
            std::cmp::Ordering::Less => i += 1,
            std::cmp::Ordering::Greater => j += 1,
            std::cmp::Ordering::Equal => {
                same += 1;
                i += 1;
                j += 1
            }
        }
    }
    2.0 * same as f64 / (a.len() + b.len()) as f64 >= ALIKE
}

/// Requests made at least twice, most often first.
pub fn repeats<'a>(asks: impl IntoIterator<Item = Ask<'a>>, most: usize) -> Vec<Repeat> {
    #[derive(Default)]
    struct Group<'a> {
        text: &'a str,
        pairs: Vec<(char, char)>,
        times: u32,
        at: i64,
        last: &'a str,
        sessions: BTreeSet<&'a str>,
        projects: HashMap<u64, u32>,
    }
    // The same words first, so the rest compares each wording once.
    let mut same: HashMap<Vec<char>, Group> = HashMap::new();
    // A forked conversation carries the requests made before it split.
    let mut seen = HashSet::new();
    for ask in asks {
        if !seen.insert((ask.at, ask.text)) {
            continue;
        }
        let Some(text) = plain(ask.text) else {
            continue;
        };
        let letters = bare(text);
        let g = same.entry(letters).or_insert_with_key(|k| Group {
            pairs: pairs(k),
            ..Group::default()
        });
        g.times += 1;
        g.sessions.insert(ask.session);
        *g.projects.entry(ask.project).or_default() += 1;
        if g.text.is_empty() || ask.at > g.at {
            (g.text, g.at, g.last) = (text, ask.at, ask.session)
        }
    }
    let mut rows: Vec<Group> = same.into_values().collect();
    rows.sort_by(|a, b| (b.times, b.at, a.text).cmp(&(a.times, a.at, b.text)));
    rows.truncate(COMPARED);
    let mut groups: Vec<Group> = Vec::new();
    for row in rows {
        match groups.iter_mut().find(|g| alike(&g.pairs, &row.pairs)) {
            Some(g) => {
                g.times += row.times;
                if row.at > g.at {
                    (g.at, g.last) = (row.at, row.last)
                }
                g.sessions.extend(row.sessions);
                for (project, n) in row.projects {
                    *g.projects.entry(project).or_default() += n
                }
            }
            None => groups.push(row),
        }
    }
    let mut out: Vec<Repeat> = groups
        .into_iter()
        // A long request sent twice in one sitting was sent again, not a habit.
        .filter(|g| g.times > 1 && (g.sessions.len() > 1 || g.pairs.len() < LONG))
        .map(|g| Repeat {
            text: g.text.into(),
            times: g.times,
            sessions: g.sessions.len() as u32,
            project: g
                .projects
                .into_iter()
                .max_by_key(|(id, n)| (*n, *id))
                .map_or(0, |(id, _)| id),
            at: g.at,
            session: g.last.into(),
        })
        .collect();
    out.sort_by(|a, b| (b.times, b.sessions, b.at).cmp(&(a.times, a.sessions, a.at)));
    out.truncate(most);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask<'a>(project: u64, session: &'a str, at: i64, text: &'a str) -> Ask<'a> {
        Ask {
            project,
            session,
            at,
            text,
        }
    }

    #[test]
    fn nearly_the_same_request_is_counted_once_with_its_usual_wording() {
        let rows = repeats(
            [
                ask(1, "a", 1, "크롬으로 열어"),
                ask(1, "a", 2, "크롬으로 열어줘"),
                ask(2, "b", 3, "크롬으로 열어"),
                ask(1, "b", 4, "[Image #4] 크롬으로 열어!"),
                ask(1, "a", 5, "Open the pull request"),
                ask(1, "c", 6, "open the pull request please"),
                ask(1, "c", 7, "결제 화면 고쳐줘"),
                // Copied into a fork, so not a new request.
                ask(1, "fork", 7, "결제 화면 고쳐줘"),
            ],
            9,
        );
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].text, "크롬으로 열어!");
        assert_eq!((rows[0].times, rows[0].sessions), (4, 2));
        assert_eq!((rows[0].project, rows[0].at), (1, 4));
        assert_eq!(rows[0].session, "b");
        assert_eq!((rows[1].times, rows[1].sessions), (2, 2));
    }

    #[test]
    fn words_that_teach_nothing_are_left_out() {
        for text in [
            "ㅇㅇ",
            "ㄱㄱㄱ",
            "계속 진행해",
            "yes, go ahead",
            "ok",
            "/model",
            "$vibemon handoff",
            "<command>x</command>",
            "",
        ] {
            assert_eq!(plain(text), None, "{text}");
        }
        assert_eq!(plain(&"긴 요청 ".repeat(30)), None);
        assert_eq!(plain("[Image #1] [Image #2] 이거 봐줘"), Some("이거 봐줘"));
        assert_eq!(plain("커밋해"), Some("커밋해"));
        assert_eq!(plain("[Image #1"), None);
        let same = [ask(1, "a", 1, "ㅇㅇ"), ask(1, "a", 2, "ㅇㅇ")];
        assert!(repeats(same, 9).is_empty());
        let long = "전체적으로 계획을 세워서 빠진 부분까지 모두 고쳐줘 지금 바로";
        assert!(repeats([ask(1, "a", 1, long), ask(1, "a", 2, long)], 9).is_empty());
        assert_eq!(
            repeats([ask(1, "a", 1, long), ask(1, "b", 2, long)], 9).len(),
            1
        );
        let once = [ask(1, "a", 1, "커밋해"), ask(1, "a", 2, "배포해")];
        assert!(repeats(once, 9).is_empty());
    }
}
