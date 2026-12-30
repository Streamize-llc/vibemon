//! Text leaves a session file only through `mask`. Paths under a user's home
//! folder, credentials and e-mail addresses are replaced before anything is
//! stored or shown.
use crate::i18n::{tr, Lang};
use regex::Regex;
use std::sync::OnceLock;

/// What a hidden credential or e-mail address becomes, in the language shown.
pub fn hidden() -> &'static str {
    tr("[hidden]")
}
pub fn mail_mark() -> &'static str {
    tr("[email]")
}

fn compiled(cell: &'static OnceLock<Regex>, source: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(source).expect("static pattern"))
}
fn secret() -> &'static Regex {
    static CELL: OnceLock<Regex> = OnceLock::new();
    compiled(
        &CELL,
        concat!(
            r"vbm_[A-Za-z0-9]{8,}|gh[pousr]_[A-Za-z0-9]{20,}",
            r"|github_pat_[A-Za-z0-9_]{20,}|AKIA[0-9A-Z]{16}|ASIA[0-9A-Z]{16}",
            r"|xox[baprs]-[A-Za-z0-9\-]{10,}|AIza[A-Za-z0-9_\-]{30,}|sb_secret_[A-Za-z0-9_\-]{16,}",
            r"|eyJ[A-Za-z0-9_\-]{12,}\.[A-Za-z0-9_\-]{12,}\.[A-Za-z0-9_\-]{8,}",
            // Any armoured block header, not only private keys: a summary has
            // no use for one, and the sync service refuses them all.
            r"|-{5}BEGIN[A-Z0-9 ]*-*",
            r"|(?i:bearer)\s+[A-Za-z0-9._\-]{16,}",
        ),
    )
}
/// `sk-` keys. A letter or digit right before it is an ordinary word such as
/// "task-management-system", which must stay readable.
fn sk() -> &'static Regex {
    static CELL: OnceLock<Regex> = OnceLock::new();
    compiled(&CELL, r"(^|[^A-Za-z0-9])sk-[A-Za-z0-9_\-]{10,}")
}
fn assignment() -> &'static Regex {
    static CELL: OnceLock<Regex> = OnceLock::new();
    compiled(
        &CELL,
        r#"(?i)\b(pass(?:word|wd)?|secret|token|api[_-]?key|private[_-]?key)(["']?\s*[=:]\s*)["']?[^\s"',;]{6,}["']?"#,
    )
}
fn profile() -> &'static Regex {
    static CELL: OnceLock<Regex> = OnceLock::new();
    compiled(
        &CELL,
        r#"(?:/Users|/home)/[^/\s"'`:,)]+|[A-Za-z]:[\\/]+(?i:users)[\\/]+[^\\/\s"'`:,)]+"#,
    )
}
fn mail() -> &'static Regex {
    static CELL: OnceLock<Regex> = OnceLock::new();
    compiled(&CELL, r"[A-Za-z0-9._%+\-]+@[A-Za-z0-9.\-]+\.[A-Za-z]{2,}")
}

/// Replaces home folders, credentials and e-mail addresses.
pub fn mask(text: &str, home: &str) -> String {
    let own = if home.len() > 1 {
        text.replace(home, "~")
    } else {
        text.to_owned()
    };
    let paths = profile().replace_all(&own, "~");
    let (hidden, mark) = (hidden(), mail_mark());
    let named = sk().replace_all(&paths, format!("${{1}}{hidden}"));
    let keys = secret().replace_all(&named, hidden);
    let pairs = assignment().replace_all(&keys, format!("${{1}}${{2}}{hidden}"));
    mail().replace_all(&pairs, mark).into_owned()
}

/// True when text a person typed is free of credentials and private paths.
pub fn clean(text: &str) -> bool {
    // A marker `mask` left, in any language, is not a value: `API_KEY=[hidden]`
    // is what masked text looks like.
    let mut text = std::borrow::Cow::Borrowed(text);
    for lang in Lang::ALL {
        for marker in [lang.tr("[hidden]"), lang.tr("[email]")] {
            if text.contains(marker) {
                text = text.replace(marker, " ").into();
            }
        }
    }
    !sk().is_match(&text)
        && !secret().is_match(&text)
        && !profile().is_match(&text)
        && !assignment().is_match(&text)
}

/// Collapses whitespace and cuts at a character boundary.
pub fn clip(text: &str, max: usize) -> String {
    let mut out = String::with_capacity(text.len().min(max * 4));
    let mut count = 0;
    let mut gap = false;
    for c in text.chars() {
        if c.is_whitespace() {
            gap = count > 0;
            continue;
        }
        if gap {
            out.push(' ');
            count += 1;
            gap = false;
        }
        if count >= max {
            out.push('…');
            return out;
        }
        out.push(c);
        count += 1;
    }
    out
}

/// Like `clip`, but keeps line breaks so lists and tables stay recognizable.
pub fn tidy(text: &str, max: usize) -> String {
    let mut out = String::new();
    let mut count = 0;
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if count >= max {
            out.push('…');
            break;
        }
        if !out.is_empty() {
            out.push('\n');
            count += 1;
        }
        let line = clip(line, max - count.min(max));
        count += line.chars().count();
        out.push_str(&line);
    }
    out
}

/// Removes Markdown decoration so a report reads as plain sentences.
pub fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut fenced = false;
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with("```") {
            fenced = !fenced;
            continue;
        }
        if fenced || t.starts_with('|') || t.starts_with("---") || t.is_empty() {
            continue;
        }
        let t = t.trim_start_matches(['#', '>', '-', '*', '•', ' ']);
        let t = t
            .split_once(". ")
            .filter(|(n, _)| !n.is_empty() && n.len() <= 2 && n.bytes().all(|b| b.is_ascii_digit()))
            .map_or(t, |(_, rest)| rest);
        let t = t.replace("**", "").replace('`', "");
        if !t.trim().is_empty() {
            out.push_str(t.trim());
            out.push('\n');
        }
    }
    out
}

/// Splits plain text into sentences. A line break always ends one.
pub fn sentences(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    for line in plain(text).lines() {
        let chars: Vec<char> = line.chars().collect();
        let mut start = 0;
        for i in 0..chars.len() {
            let end = matches!(chars[i], '.' | '!' | '?' | '。')
                && chars.get(i + 1).is_none_or(|c| c.is_whitespace())
                && !(chars[i] == '.'
                    && i > 0
                    && chars[i - 1].is_ascii_digit()
                    && i + 1 < chars.len());
            if end || i + 1 == chars.len() {
                let s: String = chars[start..=i].iter().collect();
                let s = s.trim();
                if s.chars().count() >= 6 {
                    found.push(s.to_owned());
                }
                start = i + 1;
            }
        }
    }
    found
}

pub fn hangul(text: &str) -> bool {
    text.chars().any(|c| ('\u{AC00}'..='\u{D7A3}').contains(&c))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masked_text_is_clean_in_every_language() {
        let text = format!("API_KEY=sk-{} mail team@sample.invalid", "a".repeat(14));
        for lang in Lang::ALL {
            crate::i18n::pin(lang);
            let out = mask(&text, "/Users/example");
            assert!(out.contains(hidden()) && clean(&out), "{lang:?}: {out}");
        }
    }

    #[test]
    fn hides_home_folders_credentials_and_mail() {
        // The expected text below is the Korean wording.
        crate::i18n::pin(crate::i18n::Lang::Ko);
        let token = format!("sk-{}", "a".repeat(14));
        let text = format!(
            "cd /Users/example/app && API_KEY={token} run; mail team@sample.invalid; C:\\Users\\example\\app"
        );
        let out = mask(&text, "/Users/example");
        assert!(
            !out.contains("example/app") && !out.contains(&token),
            "{out}"
        );
        assert!(
            out.contains("~/app") && out.contains(hidden()) && out.contains(mail_mark()),
            "{out}"
        );
        assert!(clean(&out));
        assert!(!clean(&text));
    }

    #[test]
    fn hides_what_the_sync_service_would_refuse() {
        let text = concat!(
            "키는 sk-abcdefghijklmnop 이고 \"sk-zyxwvutsrqponm\" 도 있어요. ",
            r"c:\users\example\work 와 D:/USERS/example/app 에 있고 ",
            "-----BEGIN CERTIFICATE----- 로 시작해요."
        );
        let out = mask(text, "/Users/example");
        for gone in ["abcdefghijklmnop", "zyxwvutsrqponm", "example", "BEGIN"] {
            assert!(!out.contains(gone), "{gone} left in {out}");
        }
        assert!(clean(&out) && !clean(text));
    }

    #[test]
    fn leaves_ordinary_words_that_end_in_sk() {
        let text =
            "task-management-system 과 disk-usage-report, risk-assessment-notes 를 정리했어요.";
        assert_eq!(mask(text, "/Users/example"), text);
        assert!(clean(text));
    }

    #[test]
    fn keeps_ordinary_text() {
        let text = "렌더링 시간이 100초에서 57초로 줄었어요. token 값은 그대로 두었어요.";
        assert_eq!(mask(text, "/Users/example"), text);
        assert!(clean(text));
    }

    #[test]
    fn clips_by_character() {
        assert_eq!(clip("  가나다\n\n라마  ", 4), "가나다 …");
        assert_eq!(clip("abc", 9), "abc");
        assert_eq!(tidy(" 가  나 \n\n| a |\n 다 ", 50), "가 나\n| a |\n다");
        assert_eq!(tidy("가나다라\n마바사", 6), "가나다라\n마…");
    }

    #[test]
    fn splits_sentences_without_markdown() {
        let report = "## 결과\n- 테스트 12개가 통과했어요. 배포는 하지 않았어요.\n```\ncode. here\n```\n| a | b |\n1. 버전 1.2 기준으로 확인했습니다";
        assert_eq!(
            sentences(report),
            [
                "테스트 12개가 통과했어요.",
                "배포는 하지 않았어요.",
                "버전 1.2 기준으로 확인했습니다"
            ]
        );
    }
}
