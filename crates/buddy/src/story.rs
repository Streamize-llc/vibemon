//! Reads single claims out of one retained request: a measured change, the
//! step to try next, and what must never appear in a post.
use crate::{
    history::{Tests, Turn},
    i18n::{tr, trf},
    mask::{clean, sentences},
    rules,
};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Metric {
    pub id: String,
    pub before: String,
    pub after: String,
    /// Keep the whole sentence so the reader sees the sample and limitations.
    pub quote: String,
}

fn compiled(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).expect("static expression"))
}

macro_rules! matches_text {
    ($text:expr,$re:expr) => {{
        static RE: OnceLock<Regex> = OnceLock::new();
        compiled(&RE, $re).is_match($text)
    }};
}

// i18n-ok-start: patterns recognize source material, not interface strings.
pub(crate) fn private(line: &str) -> bool {
    // A product in closed testing may say so.
    static TESTING: OnceLock<Regex> = OnceLock::new();
    let line = &*compiled(&TESTING, r"비공개(?:로)?\s*(?:시험|테스트|베타)").replace_all(line, "");
    !clean(line)
        || matches_text!(
            line,
            r"(?i)(?:\[(?:hidden|email|가림|이메일)\]|https?://|~/|@|[A-Za-z]:\\|(?:^|\s)/[\w.-]+/|\b(?:api[_-]?key|password|secret|revenue|MRR|ARR)\b|매출|비밀번호|비공개|고객명|구독자|기밀|[$₩€])"
        )
}

/// Whether a text may be shown to strangers: nothing private in it.
pub fn fit_to_show(text: &str) -> bool {
    !private(text)
}

pub(crate) fn editorial(t: &Turn) -> bool {
    matches_text!(
        &t.asked,
        r"(?i)(?:초안|게시물|트윗|포스팅|올릴 글|이 글|글감|tweet|post draft|this draft|social post)"
    ) && matches_text!(
        &t.asked,
        r"(?i)(?:평가|어때|피드백|비판|올릴|누가|다시 써|검토|첨삭|고쳐|review|critique|rewrite|feedback|rate this)"
    ) || matches_text!(
        &t.report,
        r"(?i)(?:올릴 사람(?:은|이)? 없|nobody (?:would|will) post|no one would post)"
    )
}

/// Only explicit like-unit performance comparisons, never bare counts,
/// currency, forecasts, ranges or two numbers found in different sentences.
pub fn metric(report: &str) -> Option<Metric> {
    if !report.bytes().any(|b| b.is_ascii_digit()) {
        return None;
    }
    static PAIR: OnceLock<Regex> = OnceLock::new();
    let re=PAIR.get_or_init(||Regex::new(
        r"(?i)(?:^|[^\p{N}.,+\-])(?P<a>\d{1,6}(?:\.\d{1,3})?)\s*(?P<u>milliseconds?|seconds?|minutes?|ms|s|min|밀리초|초|분|MB|KB|GB|%)\s*(?:에서|→|->|\bto\b)\s*(?P<b>\d{1,6}(?:\.\d{1,3})?)\s*(?P<v>milliseconds?|seconds?|minutes?|ms|s|min|밀리초|초|분|MB|KB|GB|%)?").unwrap());
    let mut result = None;
    for line in sentences(report) {
        if private(&line)
            || line.chars().count() > 110
            || matches_text!(
                &line,
                r"(?i)목표|예상|예시|가정|계획|미확인|아니|않았|싶|줄이면|줄일|수 있|걸릴|예정|가령|\?|…|\b(?:target|goal|example|could|would|might|plan|estimate|if|not|unverified|expect|will|hypothetical)\b"
            )
        {
            continue;
        }
        for cap in re.captures_iter(&line) {
            let unit = &cap["u"];
            let end = cap
                .name("v")
                .unwrap_or_else(|| cap.name("b").unwrap())
                .end();
            let rest = &line[end..];
            if cap
                .name("v")
                .is_some_and(|v| !unit.eq_ignore_ascii_case(v.as_str()))
                || rest.starts_with(|c: char| {
                    c.is_ascii_alphanumeric()
                        || c == ',' && rest.as_bytes().get(1).is_some_and(u8::is_ascii_digit)
                })
                || rest.starts_with("초")
                || rest.starts_with("분")
                || rest.starts_with("시간")
                || (cap.name("v").is_none()
                    && !rest.trim().is_empty()
                    && !matches_text!(rest, r"^[.,!](?:\s|$)"))
                || cap["a"].parse::<f64>().ok() == cap["b"].parse::<f64>().ok()
            {
                continue;
            }
            if result.is_some() {
                return None;
            }
            let format = |value: &str| {
                if unit.len() > 3 && unit.is_ascii() {
                    format!("{value} {unit}")
                } else {
                    format!("{value}{unit}")
                }
            };
            result = Some(Metric {
                id: crate::key(&[&line]),
                before: format(&cap["a"]),
                after: format(&cap["b"]),
                quote: line.clone(),
            });
        }
    }
    result
}
// i18n-ok-end

/// This is deliberately a separate field from the tool's own recap.
pub fn suggest(t: &Turn, metric: Option<&Metric>) -> String {
    let step = if t.open {
        tr("Check the latest response before continuing.")
    } else if rules::tests_of(t) == Tests::Failed {
        tr("Reproduce the failing case first, then rerun that test after the fix.")
    } else if let Some(change) = metric {
        return trf(
            "Can you reproduce {before} → {after} on another sample? Keep the settings the same.",
            &[("before", &change.before), ("after", &change.after)],
        );
    // i18n-ok-start: duplicate work described in the source
    } else if matches_text!(
        &t.report,
        r"(?i)두 번|중복|\btwice\b|\bduplicat(?:e|ed|ion)\b"
    ) {
        // i18n-ok-end
        tr("Run the same input again and count how many times it is processed.")
    } else if rules::tests_of(t) == Tests::Ran {
        tr("Check the last test output before calling this done.")
    } else if t.deployed {
        tr("Try the changed flow in the target environment and check the release log.")
    } else if t.edits > 0 && rules::tests_of(t) == Tests::None {
        tr("Reproduce the original problem with the change applied.")
    } else if t.committed || t.pushed || rules::tests_of(t) == Tests::Passed {
        tr("Check one edge case the successful run may not cover.")
    } else {
        tr("Turn the finding into a small reproducible check.")
    };
    step.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn talk_about_a_post_and_private_words_are_recognized() {
        let turn = |asked: &str, report: &str| Turn {
            asked: asked.into(),
            report: report.into(),
            ..Turn::default()
        };
        assert!(editorial(&turn("이 초안 누가 올릴까?", "고쳤어요.")));
        assert!(editorial(&turn("fix", "Nobody would post this.")));
        assert!(!editorial(&turn("초안 저장 버튼 추가", "넣었어요.")));
        for bad in [
            "/Users/example/dev/.env 에 있어요.",
            "https://example.com 에 있어요.",
            "이번 달 매출이 늘었어요.",
            "MRR is up",
            "비공개 저장소에 올렸어요.",
        ] {
            assert!(private(bad), "{bad}");
        }
        assert!(!private("영상 한 편이 57초 걸려요."));
        assert!(!private("지금은 비공개로 시험하고 있어요."));
    }

    #[test]
    fn comparable_results_only() {
        let m = metric("같은 영상 한 편이 100초에서 57초로 줄었어요.").unwrap();
        assert_eq!((m.before.as_str(), m.after.as_str()), ("100초", "57초"));
        assert!(m.quote.contains("한 편"));
        assert!(metric("One video went from 100 seconds to 57.").is_some());
        assert!(metric("Median latency went from 16.8ms to 9.7ms.").is_some());
        for text in [
            "시간을 100초에서 57초로 줄일 계획이에요.",
            "예시로 100초 → 57초.",
            "100초에서 57분으로 바꿨어요.",
            "한 편 100초. 다른 한 편 57초.",
            "크기 80MB → 57MB. 시간 100초 → 57초.",
            "목표는 1초에서 0.1초예요.",
            "Time went from 15ms to 4s.",
            "Revenue went from 30% to 70%.",
            "100초에서 100초로 바꿨어요.",
            "Duration target: 99s → 42s.",
            "Total from 1,100ms to 20ms.",
        ] {
            assert!(metric(text).is_none(), "{text}");
        }
    }
}
