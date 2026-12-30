//! The words the app shows. English is written in the code and is the
//! fallback; every other language is a catalog keyed by the English text, in
//! `crates/buddy/locales/<code>.json`. `scripts/i18n.mjs` checks that every
//! key used in the code has a translation and that no catalog entry is stale.
//!
//! The language is one per process: the person's choice, or the system's.
//! `set` changes it; a test can pin its own thread with `pin`.
use serde::{Deserialize, Serialize};
use std::{
    cell::Cell,
    collections::HashMap,
    sync::{
        atomic::{AtomicU8, Ordering},
        OnceLock,
    },
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    #[default]
    En,
    Ko,
}
impl Lang {
    pub const ALL: [Lang; 2] = [Lang::En, Lang::Ko];

    /// Reads a BCP 47 or POSIX tag such as `ko-KR`, `ko_KR.UTF-8` or `en`.
    /// Anything that is not a language with a catalog is English.
    pub fn from_tag(tag: &str) -> Lang {
        Lang::known(tag).unwrap_or(Lang::En)
    }
    /// The language to start in, from the languages a person put in order in
    /// their system. It is the first one the app speaks, with one exception:
    /// many people in Korea keep the system in English with Korean below it,
    /// and they read and post in Korean.
    pub fn preferred(tags: &[String], in_korea: bool) -> Lang {
        let mut spoken = tags.iter().filter_map(|t| Lang::known(t));
        if in_korea && spoken.clone().any(|l| l == Lang::Ko) {
            return Lang::Ko;
        }
        spoken.next().unwrap_or(Lang::En)
    }
    fn known(tag: &str) -> Option<Lang> {
        let code = tag
            .trim()
            .split(['-', '_', '.', '@'])
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        match code.as_str() {
            "ko" => Some(Lang::Ko),
            "en" => Some(Lang::En),
            _ => None,
        }
    }
    pub fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Ko => "ko",
        }
    }
    fn index(self) -> u8 {
        match self {
            Lang::En => 0,
            Lang::Ko => 1,
        }
    }
    fn from_index(i: u8) -> Lang {
        if i == 1 {
            Lang::Ko
        } else {
            Lang::En
        }
    }
    fn catalog(self) -> Option<&'static HashMap<String, String>> {
        static KO: OnceLock<HashMap<String, String>> = OnceLock::new();
        match self {
            Lang::En => None,
            Lang::Ko => Some(KO.get_or_init(|| {
                serde_json::from_str(include_str!("../locales/ko.json")).expect("catalog is JSON")
            })),
        }
    }
    /// The text in this language, or the English it is keyed by.
    pub fn tr(self, en: &'static str) -> &'static str {
        self.catalog()
            .and_then(|c| c.get(en))
            .map_or(en, String::as_str)
    }
}

static CURRENT: AtomicU8 = AtomicU8::new(0);
thread_local! {
    static PINNED: Cell<Option<Lang>> = const { Cell::new(None) };
}

/// Changes the language for the whole process. On a pinned thread it
/// changes only that thread's pin, so tests never move each other.
pub fn set(lang: Lang) {
    if PINNED.with(Cell::get).is_some() {
        return pin(lang);
    }
    CURRENT.store(lang.index(), Ordering::Relaxed)
}
/// Fixes the language for this thread only, for tests.
pub fn pin(lang: Lang) {
    PINNED.with(|p| p.set(Some(lang)))
}
pub fn lang() -> Lang {
    PINNED
        .with(Cell::get)
        .unwrap_or_else(|| Lang::from_index(CURRENT.load(Ordering::Relaxed)))
}

/// The current language's text for `en`.
pub fn tr(en: &'static str) -> &'static str {
    lang().tr(en)
}
/// Like `tr`, then fills `{name}` placeholders.
pub fn trf(en: &'static str, args: &[(&str, &str)]) -> String {
    fill(tr(en), args)
}
/// `one` when `n` is 1 in English, otherwise `other`. Catalogs translate
/// `other` only; `{n}` is filled with the count.
pub fn trn(n: i64, one: &'static str, other: &'static str, args: &[(&str, &str)]) -> String {
    let lang = lang();
    let text = if lang == Lang::En && n == 1 {
        one
    } else {
        lang.tr(other)
    };
    let count = n.to_string();
    let mut all = vec![("n", count.as_str())];
    all.extend_from_slice(args);
    fill(text, &all)
}
fn fill(text: &str, args: &[(&str, &str)]) -> String {
    let mut out = text.to_owned();
    for (k, v) in args {
        out = out.replace(&format!("{{{k}}}"), v);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_and_fallbacks() {
        for (tag, want) in [
            ("ko-KR", Lang::Ko),
            ("ko_KR.UTF-8", Lang::Ko),
            ("KO", Lang::Ko),
            ("en-US", Lang::En),
            ("ja-JP", Lang::En),
            ("", Lang::En),
        ] {
            assert_eq!(Lang::from_tag(tag), want, "{tag}");
        }
        pin(Lang::Ko);
        assert_eq!(tr("Not a key in any catalog"), "Not a key in any catalog");
        assert_eq!(
            trn(1, "{n} session", "{n} sessions", &[]),
            Lang::Ko.tr("{n} sessions").replace("{n}", "1")
        );
        pin(Lang::En);
        assert_eq!(trn(1, "{n} session", "{n} sessions", &[]), "1 session");
        assert_eq!(trn(3, "{n} session", "{n} sessions", &[]), "3 sessions");
        assert_eq!(trf("Hi {name}", &[("name", "Ada")]), "Hi Ada");
    }

    #[test]
    fn the_system_order_decides_except_for_korean_in_korea() {
        let pick = |tags: &[&str], in_korea| {
            let tags: Vec<String> = tags.iter().map(|t| t.to_string()).collect();
            Lang::preferred(&tags, in_korea)
        };
        assert_eq!(pick(&["ko-KR", "en-KR"], true), Lang::Ko);
        assert_eq!(pick(&["en-KR", "ko-KR"], true), Lang::Ko);
        assert_eq!(pick(&["en-KR", "ko-KR"], false), Lang::En);
        assert_eq!(pick(&["en-KR"], true), Lang::En);
        assert_eq!(pick(&["en-US", "ko-US"], false), Lang::En);
        // A language the app does not speak is passed over.
        assert_eq!(pick(&["ja-JP", "ko-JP", "en-JP"], false), Lang::Ko);
        assert_eq!(pick(&["ja-JP"], false), Lang::En);
        assert_eq!(pick(&[], true), Lang::En);
    }

    #[test]
    fn catalog_parses_and_keeps_placeholders() {
        let ko = Lang::Ko.catalog().unwrap();
        let holes = |s: &str| {
            let mut v: Vec<String> = s
                .split('{')
                .skip(1)
                .filter_map(|p| p.split_once('}').map(|(k, _)| k.to_owned()))
                .filter(|k| k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
                .collect();
            v.sort();
            v
        };
        for (en, text) in ko {
            assert!(!text.trim().is_empty(), "empty translation for {en:?}");
            assert_eq!(holes(en), holes(text), "placeholders differ for {en:?}");
        }
    }
}
