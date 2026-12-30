//! Summaries built without a model, and the limits a post has. They quote what the session
//! reported and say so when the record does not answer a question.
use crate::{
    history::{Session, Tests, Tool, Turn},
    i18n::{self, tr, trf},
    mask::{clean, clip, hangul, sentences},
};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

pub const X_LIMIT: usize = 280;
pub const THREADS_LIMIT: usize = 500;

fn pattern(cell: &'static OnceLock<Regex>, source: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(source).expect("static pattern"))
}

fn next_step() -> &'static Regex {
    // i18n-ok-start: these match what people and agents write, in any language.
    static CELL: OnceLock<Regex> = OnceLock::new();
    pattern(
        &CELL,
        r"(?i)다음(?:은|으로|에는|엔| 단계| 작업| 할 일)|남은 (?:일|작업|것)|이어서|후속|해야 (?:합니다|해요|함|할)|해 주세요|해주세요|필요합니다|필요해요|next step|next,|next:|next is|todo|to do|remaining|follow[- ]up",
    )
    // i18n-ok-end
}

/// Where a project stands, read from what its commands did. A reply's
/// wording never decides it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum State {
    /// A deploy command ran and did not fail.
    Deployed,
    /// Pushed, with no deploy command in the record.
    Pushed,
    Committed,
    /// The last test run passed.
    Verified,
    /// The last test run failed.
    Failing,
    /// Tests ran. The record does not show how they ended.
    Tested,
    Editing,
    #[default]
    Reviewing,
    Stale,
}
impl State {
    pub fn label(self) -> &'static str {
        match self {
            State::Deployed => tr("Deploy command ran"),
            State::Pushed => tr("Pushed, not deployed"),
            State::Committed => tr("Committed"),
            State::Verified => tr("Tests passed"),
            State::Failing => tr("Tests failed"),
            State::Tested => tr("Tests ran, no result"),
            State::Editing => tr("Editing"),
            State::Reviewing => tr("Reviewing"),
            State::Stale => tr("Needs a look"),
        }
    }
    pub fn tone(self) -> &'static str {
        match self {
            State::Deployed => "blue",
            State::Pushed | State::Committed | State::Verified => "green",
            State::Failing | State::Tested | State::Editing => "gold",
            State::Reviewing => "iris",
            State::Stale => "gray",
        }
    }
}

/// What a project page says about the latest work. Each line names where it
/// comes from: what the agent wrote, what the record shows, what is missing.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Summary {
    /// A single retained request, never a folder-wide set of flags.
    pub source: String,
    pub at: i64,
    pub branch: String,
    pub suggestion: String,
    pub metric: Option<crate::story::Metric>,
    pub reason: String,
    pub title: String,
    pub state: State,
    /// What the agent reported, in its own words.
    pub confirmed: String,
    /// What the record itself shows: test runs, commits, pushes, edits.
    pub observed: String,
    /// What the record does not hold.
    pub unknown: String,
    /// The next step the tool wrote down for the person coming back. Empty
    /// when it wrote none, or something was asked after it.
    pub next: String,
    /// Whether `confirmed` quotes a report, `observed` holds a fact and
    /// `next` was written by the tool.
    pub found: [bool; 3],
}
impl Summary {
    pub fn mark(&self) -> String {
        // The language is part of it: a draft written from the same lines in
        // another language is a different draft.
        crate::key(&[
            i18n::lang().code(),
            &self.source,
            &self.branch,
            &self.suggestion,
            &self.reason,
            self.metric.as_ref().map_or("", |m| m.id.as_str()),
            &self.title,
            &self.confirmed,
            &self.observed,
            &self.unknown,
            &self.next,
        ])
    }
}

const STALE: i64 = 3 * 86_400;
/// How long after its last row a turn with no recorded end still counts as
/// running. A turn the person interrupted never records one.
const RUNNING: i64 = 10 * 60;

fn readable(report: &str) -> Vec<String> {
    let all = sentences(report);
    let korean: Vec<String> = all.iter().filter(|s| hangul(s)).cloned().collect();
    if korean.is_empty() {
        all
    } else {
        korean
    }
}
fn short(text: &str, max: usize) -> String {
    clip(text.trim_end_matches([':', ' ']), max)
}

/// How a turn's tests ended. A turn stored before results were read only
/// says that tests ran.
pub fn tests_of(turn: &Turn) -> Tests {
    match turn.tests {
        Tests::None if turn.tested => Tests::Ran,
        other => other,
    }
}

/// Sessions a person started. Automated runs are counted and folded away,
/// and never speak for a project.
pub fn by_people<'a>(sessions: &[&'a Session]) -> Vec<&'a Session> {
    sessions.iter().copied().filter(|s| !s.auto).collect()
}

/// Builds a project summary from its sessions.
pub fn summarize(sessions: &[&Session], now: i64) -> Summary {
    let people = by_people(sessions);
    let Some(latest) = people.iter().max_by_key(|s| s.ended) else {
        return match sessions.iter().max_by_key(|s| s.ended) {
            None => Summary::default(),
            Some(run) => Summary {
                title: run.title.clone(),
                state: if now - run.ended > STALE {
                    State::Stale
                } else {
                    State::Reviewing
                },
                confirmed: tr("Only automated runs are recorded here.").into(),
                observed: tr("No session started by a person is in the record.").into(),
                ..Summary::default()
            },
        };
    };
    let newest = people
        .iter()
        .flat_map(|s| s.turns.iter().map(move |t| (*s, t)))
        .filter(|(_, t)| t.at > 0 && t.at <= now)
        .max_by_key(|(s, t)| (!t.open || now - s.ended >= RUNNING, t.at, &s.id));
    let Some((session, turn)) = newest else {
        return Summary {
            title: latest.title.clone(),
            ..Summary::default()
        };
    };
    one(session, turn, now)
}

/// No sliding array index: the reader keeps only the last few requests.
pub fn event_key(s: &Session, t: &Turn) -> String {
    // Mask labels are localized when the app language changes.
    let asked = t
        .asked
        .replace(i18n::Lang::Ko.tr("[hidden]"), "[hidden]")
        .replace(i18n::Lang::Ko.tr("[email]"), "[email]");
    crate::key(&[&s.id, &t.at.to_string(), &asked])
}

fn recorded_next(latest: &Session, t: &Turn) -> String {
    // The next step, only where the tool itself wrote one down after the
    // last request. The reader drops the note as soon as something is asked.
    let asked_last = latest.turns.last().map_or(0, |t| t.at);
    (latest
        .turns
        .last()
        .is_some_and(|last| std::ptr::eq(last, t))
        && !latest.recap.is_empty()
        && latest.recap_at >= asked_last)
        .then(|| {
            sentences(&latest.recap)
                .into_iter()
                .rev()
                .find(|s| next_step().is_match(s))
        })
        .flatten()
        .map(|s| short(&s, 200))
        .unwrap_or_default()
}

pub(crate) fn one(latest: &Session, t: &Turn, now: i64) -> Summary {
    let tests = tests_of(t);
    let Turn {
        committed,
        pushed,
        deployed,
        edits,
        ..
    } = *t;
    let state = if now - t.at > STALE {
        State::Stale
    } else if tests == Tests::Failed {
        State::Failing
    } else if deployed {
        State::Deployed
    } else if pushed {
        State::Pushed
    } else if committed {
        State::Committed
    } else {
        match tests {
            Tests::Passed => State::Verified,
            Tests::Failed => State::Failing,
            Tests::Ran => State::Tested,
            Tests::None if edits > 0 => State::Editing,
            Tests::None => State::Reviewing,
        }
    };

    let handoff = handoff_fields(t);
    let mut confirmed = handoff.done.clone();
    for s in readable(&t.report) {
        if !handoff.done.is_empty() {
            break;
        }
        if s.ends_with('?') {
            continue;
        }
        if confirmed.chars().count() >= 60 {
            break;
        }
        if !confirmed.is_empty() {
            confirmed.push(' ')
        }
        confirmed.push_str(&short(&s, 110))
    }
    let quoted = !confirmed.is_empty();
    if !quoted {
        confirmed = trf(
            "Worked on the request “{asked}”.",
            &[("asked", &clip(&t.asked, 60))],
        );
    }

    // What the record shows, and what it does not hold.
    let mut seen: Vec<String> = Vec::new();
    let mut missing: Vec<&str> = Vec::new();
    match tests {
        Tests::Passed => seen.push(tr("Tests passed").into()),
        Tests::Failed => seen.push(tr("Tests failed").into()),
        Tests::Ran => {
            seen.push(tr("Tests ran").into());
            missing.push(tr("how the tests ended"))
        }
        Tests::None => missing.push(tr("a test run")),
    }
    for (did, yes, no) in [
        (committed, tr("Committed"), tr("a commit")),
        (pushed, tr("Pushed"), tr("a push")),
        (deployed, tr("Deploy command ran"), tr("a deploy command")),
    ] {
        if did {
            seen.push(yes.into())
        } else {
            missing.push(no)
        }
    }
    if edits > 0 {
        seen.push(trf("{count} edits", &[("count", &edits.to_string())]))
    }
    let observed = !seen.is_empty();
    let seen = if observed {
        seen.join(" · ")
    } else {
        tr("No test run, commit or edit is recorded.").into()
    };
    let unknown = if !handoff.unknown.is_empty() {
        handoff.unknown
    } else if missing.is_empty() {
        String::new()
    } else {
        trf(
            "Not in the record: {list}.",
            &[("list", &missing.join(", "))],
        )
    };

    let next = if is_handoff(t) {
        handoff.next
    } else {
        recorded_next(latest, t)
    };
    let metric = crate::story::metric(if is_handoff(t) { &confirmed } else { &t.report });
    let suggestion = if next.is_empty() {
        crate::story::suggest(t, metric.as_ref())
    } else {
        String::new()
    };
    Summary {
        title: if !handoff.title.is_empty() {
            handoff.title
        } else if latest.turns.len() > 1 && !t.asked.is_empty() {
            short(&t.asked, 60)
        } else {
            latest.title.clone()
        },
        source: event_key(latest, t),
        at: t.at,
        branch: latest.branch.clone(),
        metric,
        suggestion,
        reason: String::new(),
        state,
        found: [quoted, observed, !next.is_empty()],
        confirmed,
        observed: seen,
        unknown,
        next,
    }
}

/// One line of evidence shown under a project.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Event {
    /// Only a finished, human-initiated turn inside the selected project.
    pub eligible: bool,
    pub proof: String,
    /// Claims and measurements must stay attached to the specific request.
    pub handoff: bool,
    pub metric: Option<crate::story::Metric>,
    pub id: String,
    pub at: i64,
    pub tool: Tool,
    pub title: String,
    pub asked: String,
    pub unknown: String,
    pub next: String,
    pub suggestion: String,
    pub body: String,
    pub session: String,
    pub tested: bool,
    pub committed: bool,
    pub deployed: bool,
    pub pushed: bool,
    pub tests: Tests,
    pub edits: u32,
}

/// An installation or a mention in an ordinary request is not a handoff.
fn is_handoff(t: &Turn) -> bool {
    let mut words = t.asked.split_whitespace();
    matches!(words.next(), Some("/vibemon" | "$vibemon"))
        && words.next() == Some("handoff")
        && !t.open
        && !t.report.trim().is_empty()
}

/// The optional project skill returns four labelled lines. Only a completed,
/// explicit invocation can supply these fields. The report is already masked.
/// Headings are not proof of test success, a commit or a deployment.
#[derive(Default)]
struct Handoff {
    title: String,
    done: String,
    unknown: String,
    next: String,
}

fn handoff_fields(t: &Turn) -> Handoff {
    let mut fields = Handoff::default();
    if !is_handoff(t) {
        return fields;
    }
    // i18n-ok-start: parse localized output, including older unlabelled replies.
    let plain = crate::mask::plain(&t.report);
    for line in plain.lines() {
        let Some((label, value)) = line.split_once(['|', ':', '：', '·']) else {
            continue;
        };
        let value = value.trim();
        if matches!(value, "" | "-" | "—" | "–") {
            continue;
        }
        match label.trim().to_ascii_lowercase().as_str() {
            "title" | "제목" | "タイトル" => fields.title = short(value, 60),
            "done" | "완료" | "확인한 내용" | "結果" | "完了" => {
                fields.done = clip(value, 220)
            }
            "unverified" | "미확인" | "미검증" | "未確認" => {
                fields.unknown = clip(value, 200)
            }
            "next" | "next step" | "다음" | "다음 작업" | "次の作業" => {
                fields.next = clip(value, 200)
            }
            _ => {}
        }
    }
    if fields.done.is_empty() {
        let lines = sentences(&plain);
        if fields.next.is_empty() {
            if let Some(line) = lines.iter().find(|s| next_step().is_match(s)) {
                fields.next = clip(line, 200);
            }
        }
        for line in lines {
            if next_step().is_match(&line) {
                continue;
            }
            let lower = line.to_ascii_lowercase();
            if [
                "미확인",
                "아직",
                "확인하지",
                "unverified",
                "not yet",
                "未確認",
            ]
            .iter()
            .any(|word| lower.contains(word))
            {
                if fields.unknown.is_empty() {
                    fields.unknown = clip(&line, 200)
                }
            } else if fields.done.is_empty() && !line.ends_with('?') {
                fields.done = clip(&line, 220);
            }
        }
    }
    if fields.title.is_empty() {
        fields.title = short(&fields.done, 60);
    }
    // i18n-ok-end
    fields
}

pub fn events(sessions: &[&Session], max: usize) -> Vec<Event> {
    let mut out: Vec<Event> = by_people(sessions)
        .into_iter()
        .flat_map(|s| {
            s.turns.iter().map(move |t| {
                let said = readable(&t.report);
                let body = said.iter().take(2).cloned().collect::<Vec<_>>().join(" ");
                let handoff = handoff_fields(t);
                let body = if !handoff.done.is_empty() {
                    handoff.done
                } else {
                    clip(if body.is_empty() { &t.report } else { &body }, 220)
                };
                let next = if is_handoff(t) {
                    handoff.next
                } else {
                    recorded_next(s, t)
                };
                let metric = (!t.open)
                    .then(|| crate::story::metric(if is_handoff(t) { &body } else { &t.report }))
                    .flatten();
                let suggestion = if next.is_empty() {
                    crate::story::suggest(t, metric.as_ref())
                } else {
                    String::new()
                };
                Event {
                    proof: crate::key(&[
                        &s.id,
                        &t.at.to_string(),
                        &t.asked,
                        &t.report,
                        &format!("{:?}/{}", tests_of(t), t.deployed),
                    ]),
                    eligible: !t.open
                        && !s.auto
                        && !s.packed
                        && s.scope == crate::history::Scope::Own,
                    handoff: is_handoff(t),
                    metric,
                    next,
                    suggestion,
                    id: event_key(s, t),
                    at: t.at,
                    tool: s.tool,
                    title: if handoff.title.is_empty() {
                        short(sentences(&t.asked).first().unwrap_or(&t.asked), 40)
                    } else {
                        handoff.title
                    },
                    asked: t.asked.clone(),
                    unknown: handoff.unknown,
                    body,
                    session: s.id.clone(),
                    tested: t.tested,
                    committed: t.committed,
                    deployed: t.deployed,
                    pushed: t.pushed,
                    tests: tests_of(t),
                    edits: t.edits,
                }
            })
        })
        .collect();
    out.sort_by(|a, b| b.at.cmp(&a.at).then_with(|| a.id.cmp(&b.id)));
    out.truncate(max);
    out
}

pub fn limit(channel: usize) -> usize {
    if channel == 0 {
        X_LIMIT
    } else {
        THREADS_LIMIT
    }
}

/// The units used by the Tellscene publishing gateway. The console count
/// and the native approval guard must agree for mixed-language text.
pub fn post_units(text: &str, channel: usize) -> usize {
    use icu_properties::{
        props::{EmojiModifier, ExtendedPictographic, RegionalIndicator},
        CodePointSetData,
    };
    if channel == 0 {
        return icu_normalizer::ComposingNormalizer::new_nfc()
            .normalize(text)
            .chars()
            .map(|c| match c as u32 {
                0..=4351 | 8192..=8205 | 8208..=8223 | 8242..=8247 => 1,
                _ => 2,
            })
            .sum();
    }
    let emoji = CodePointSetData::new::<ExtendedPictographic>();
    let modifier = CodePointSetData::new::<EmojiModifier>();
    let indicator = CodePointSetData::new::<RegionalIndicator>();
    text.chars()
        .map(|c| {
            if emoji.contains(c) || modifier.contains(c) || indicator.contains(c) {
                c.len_utf8()
            } else {
                1
            }
        })
        .sum()
}

/// Keep complete paragraphs when possible. Only generated drafts may be cut.
pub fn fit(text: &str, channel: usize) -> String {
    let max = limit(channel);
    if post_units(text, channel) <= max {
        return text.to_owned();
    }
    let mut kept = String::new();
    for part in text.split("\n\n") {
        let extra = if kept.is_empty() { 0 } else { 2 };
        if post_units(&kept, channel) + extra + post_units(part, channel) > max {
            break;
        }
        if extra > 0 {
            kept.push_str("\n\n")
        }
        kept.push_str(part)
    }
    if kept.is_empty() {
        let available = max.saturating_sub(post_units("…", channel));
        let mut cut: String = text.chars().take(available).collect();
        while post_units(&cut, channel) > available {
            cut.pop();
        }
        return format!("{}…", cut.trim_end());
    }
    kept
}

pub const TONES: usize = 4;

/// Why a post cannot be approved as written.
pub fn problem(text: &str, channel: usize) -> Option<&'static str> {
    if text.trim().is_empty() {
        Some(tr("Write something first."))
    } else if !clean(text) {
        Some(tr("Remove private paths and sensitive details."))
    } else if post_units(text, channel) > limit(channel) {
        Some(if channel == 0 {
            tr("Keep it within 280 characters.")
        } else {
            tr("Keep it within 500 characters.")
        })
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn turn(at: i64, asked: &str, report: &str) -> Turn {
        Turn {
            at,
            asked: asked.into(),
            report: report.into(),
            ..Turn::default()
        }
    }
    fn session(ended: i64, turns: Vec<Turn>) -> Session {
        Session {
            id: format!("s{ended}"),
            tool: Tool::Codex,
            branch: "main".into(),
            title: "렌더링 시간 단축".into(),
            started: ended - 600,
            ended,
            requests: turns.len() as u32,
            edits: turns.iter().map(|t| t.edits).sum(),
            turns,
            ..Session::default()
        }
    }
    fn tested(t: &mut Turn, how: Tests) {
        t.tested = true;
        t.tests = how;
        t.checked = t.at
    }

    #[test]
    fn handoffs_require_a_completed_invocation() {
        let mut t = turn(100, "/vibemon handoff", "");
        assert!(!is_handoff(&t));
        t.report = "Done. Next: QA".into();
        assert!(is_handoff(&t));
        t.asked = "$vibemon handoff for tomorrow".into();
        assert!(is_handoff(&t));
        t.asked = "please install /vibemon handoff".into();
        assert!(!is_handoff(&t));
        t.asked = "/vibemon handoffish".into();
        assert!(!is_handoff(&t));
        t.asked = "/vibemon handoff".into();
        t.open = true;
        assert!(!is_handoff(&t));
    }

    #[test]
    fn structured_handoff_separates_measurements_from_proposed_work() {
        let mut t = turn(1_000,"$vibemon handoff","Title | 렌더링 시간 단축\nDone | 영상 한 편을 100초에서 57초로 단축했어요.\nUnverified | 긴 영상의 화질\nNext | 다음에는 57초에서 32초로 줄일 수 있는지 확인해요.");
        let s = session(1_100, vec![t.clone()]);
        let summary = summarize(&[&s], 1_200);
        let e = events(&[&s], 10).pop().unwrap();
        assert_eq!(summary.title, "렌더링 시간 단축");
        assert_eq!(summary.confirmed, e.body);
        assert_eq!(summary.unknown, "긴 영상의 화질");
        assert_eq!(summary.unknown, e.unknown);
        assert_eq!(summary.next, e.next);
        assert!(summary.next.contains("32초"));
        assert!(e.handoff && e.metric.as_ref().unwrap().after.contains("57"));
        assert_eq!(e.tests, Tests::None);
        t.asked = "show a sample".into();
        assert!(handoff_fields(&t).next.is_empty());
        t.asked = "/vibemon handoff".into();
        t.report = "Title | Partial\nDone | Moved the buttons.\nUnverified | -\nNext | -".into();
        assert!(handoff_fields(&t).next.is_empty());
        t.report =
            "Shorter login screen. Not yet tested. Next step is to try it on the phone.".into();
        let parts = handoff_fields(&t);
        assert_eq!(parts.done, "Shorter login screen.");
        assert_eq!(parts.unknown, "Not yet tested.");
        assert!(parts.next.starts_with("Next step"));
    }

    #[test]
    fn quotes_the_report_and_states_what_the_record_shows() {
        // The expected text below is the Korean wording.
        crate::i18n::pin(crate::i18n::Lang::Ko);
        let mut t = turn(
            1_000,
            "렌더링이 느린 이유를 찾아줘",
            "## 결과\n같은 프레임을 두 번 변환하던 부분을 고쳤어요. 영상 한 편이 100초에서 57초로 줄었어요.\n- 긴 영상은 아직 확인하지 못했어요.\n- 배포까지 끝냈어요.",
        );
        tested(&mut t, Tests::Passed);
        t.edits = 2;
        let mut s = session(1_100, vec![t]);
        let out = summarize(&[&s], 1_200);
        assert_eq!(out.state, State::Verified);
        assert_eq!(
            out.confirmed,
            "같은 프레임을 두 번 변환하던 부분을 고쳤어요. 영상 한 편이 100초에서 57초로 줄었어요. 긴 영상은 아직 확인하지 못했어요."
        );
        // The reply says it deployed. The record holds no deploy command.
        assert_eq!(out.observed, "테스트 통과 · 수정 2회");
        assert_eq!(out.unknown, "기록에 없는 것: 커밋, 푸시, 배포 명령.");
        assert_eq!(out.next, "", "no next step is made up from a reply");
        assert_eq!(out.found, [true, true, false]);
        assert_eq!(out.mark(), summarize(&[&s], 1_300).mark());

        // While a newer turn is still running, its last words are not a
        // report: the finished turn is quoted until it ends or goes quiet.
        let mut busy = turn(
            1_150,
            "긴 영상도 재줘",
            "긴 영상 세 편을 내려받는 중이에요. 곧 측정을 시작할게요.",
        );
        busy.open = true;
        busy.edits = 1;
        let mut two = s.clone();
        two.turns.push(busy);
        two.ended = 1_190;
        assert!(summarize(&[&two], 1_200)
            .confirmed
            .starts_with("같은 프레임을"));
        assert!(summarize(&[&two], 1_190 + RUNNING)
            .confirmed
            .starts_with("긴 영상 세 편을"));
        two.turns[1].open = false;
        assert!(summarize(&[&two], 1_200)
            .confirmed
            .starts_with("긴 영상 세 편을"));

        // The tool's own note for the person coming back names the next step.
        s.recap =
            "렌더링 시간을 줄이는 작업을 했어요. 다음은 긴 영상 3편으로 다시 재는 거예요.".into();
        s.recap_at = 1_050;
        let out = summarize(&[&s], 1_200);
        assert_eq!(out.next, "다음은 긴 영상 3편으로 다시 재는 거예요.");
        assert_eq!(out.found, [true, true, true]);
        // A note older than the last request is about earlier work.
        s.recap_at = 900;
        assert_eq!(summarize(&[&s], 1_200).next, "");
    }

    #[test]
    fn the_state_follows_commands_and_the_newest_test_run() {
        let at = |at: i64, f: fn(&mut Turn)| {
            let mut t = turn(at, "a", "b");
            f(&mut t);
            t
        };
        let state = |turns: Vec<Turn>| summarize(&[&session(1_000, turns)], 1_100).state;
        assert_eq!(state(vec![at(900, |_| ())]), State::Reviewing);
        assert_eq!(state(vec![at(900, |t| t.edits = 1)]), State::Editing);
        assert_eq!(state(vec![at(900, |t| t.tested = true)]), State::Tested);
        assert_eq!(
            state(vec![
                at(800, |t| tested(t, Tests::Passed)),
                at(900, |t| tested(t, Tests::Failed))
            ]),
            State::Failing
        );
        assert_eq!(
            state(vec![
                at(800, |t| tested(t, Tests::Failed)),
                at(900, |t| tested(t, Tests::Passed))
            ]),
            State::Verified
        );
        assert_eq!(
            state(vec![at(900, |t| t.committed = true)]),
            State::Committed
        );
        assert_eq!(
            state(vec![
                at(800, |t| t.committed = true),
                at(900, |t| t.pushed = true)
            ]),
            State::Pushed
        );
        assert_eq!(
            state(vec![
                at(800, |t| t.pushed = true),
                at(900, |t| t.deployed = true)
            ]),
            State::Deployed
        );
        for s in [
            State::Deployed,
            State::Pushed,
            State::Tested,
            State::Failing,
        ] {
            for lang in crate::i18n::Lang::ALL {
                crate::i18n::pin(lang);
                assert!(s.label().encode_utf16().count() <= 24, "{}", s.label());
            }
        }
    }

    #[test]
    fn states_what_the_record_does_not_say() {
        // The expected text below is the Korean wording.
        crate::i18n::pin(crate::i18n::Lang::Ko);
        let s = session(
            1_000,
            vec![turn(900, "색을 바꿔줘", "Changed the accent color in the theme file and rebuilt the app without errors at all.")],
        );
        let out = summarize(&[&s], 1_000 + 4 * 86_400);
        assert_eq!(out.state, State::Stale);
        assert_eq!(out.observed, "테스트 실행·커밋·수정 기록이 없어요.");
        assert_eq!(
            out.unknown,
            "기록에 없는 것: 테스트 실행, 커밋, 푸시, 배포 명령."
        );
        assert_eq!(out.next, "");
        assert_eq!(out.found, [true, false, false]);
        assert_eq!(summarize(&[], 0), Summary::default());

        // A script's runs never speak for the project.
        let mut script = s.clone();
        script.auto = true;
        let out = summarize(&[&script], 1_100);
        assert_eq!(out.confirmed, "자동 실행만 기록돼 있어요.");
        assert_eq!(out.found, [false, false, false]);
    }

    #[test]
    fn gateway_counts_are_the_same_for_korean_emoji_and_combining_marks() {
        assert_eq!(post_units("A가🚀", 0), 5);
        assert_eq!(post_units("A가🚀", 1), 6);
        assert_eq!(post_units("e\u{301}", 0), 1);
        assert_eq!(post_units("👍🏽🇰🇷", 1), 16);
        for (channel, text) in [(0, "가".repeat(141)), (1, "🚀".repeat(126))] {
            assert!(problem(&text, channel).is_some());
            let short = fit(&text, channel);
            assert!(short.ends_with('…'));
            assert!(problem(&short, channel).is_none());
        }
    }

    #[test]
    fn a_post_is_cut_at_a_paragraph_and_refused_when_private() {
        // The expected text below is the Korean wording.
        crate::i18n::pin(crate::i18n::Lang::Ko);
        let long = format!("{}\n\n{}", "가".repeat(100), "나".repeat(100));
        assert_eq!(fit(&long, 1), long);
        assert_eq!(fit(&long, 0), "가".repeat(100));
        assert!(fit(&"가".repeat(200), 0).ends_with('…'));
        assert_eq!(
            problem("설정은 /Users/example/app/.env 에 있어요.", 1),
            Some("민감한 정보나 개인 경로를 지워 주세요.")
        );
        assert_eq!(problem("", 0), Some("본문을 입력해 주세요."));
        assert!(problem(&"가".repeat(281), 0).is_some());
        assert!(problem(&"가".repeat(281), 1).is_none());
    }

    #[test]
    fn lists_evidence_newest_first() {
        let a = session(
            500,
            vec![turn(
                400,
                "첫 요청입니다. 두 번째 문장.",
                "첫 결과를 확인했어요.",
            )],
        );
        let b = session(
            900,
            vec![turn(
                800,
                "둘째 요청",
                "둘째 결과를 확인했어요. 추가 문장이에요. 세 번째는 빠져요.",
            )],
        );
        let list = events(&[&a, &b], 10);
        assert_eq!(list.len(), 2);
        assert_eq!(
            (list[0].title.as_str(), list[1].title.as_str()),
            ("둘째 요청", "첫 요청입니다.")
        );
        assert_eq!(list[0].body, "둘째 결과를 확인했어요. 추가 문장이에요.");
        assert_eq!(events(&[&a, &b], 1).len(), 1);
    }
}
