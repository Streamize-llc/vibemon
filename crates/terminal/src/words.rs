//! The words of the terminal, in English and Korean. English is written in
//! the code and is the key of `locales/ko.json`; `scripts/i18n.mjs` checks
//! both. The language is the app's as soon as it has answered, and the
//! system's until then.
use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicBool, Ordering},
        OnceLock,
    },
};

static KOREAN: AtomicBool = AtomicBool::new(false);
#[cfg(test)]
thread_local! {
    /// Tests run side by side, so each has a language of its own.
    static PINNED: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

pub fn set(tag: &str) {
    let korean = korean(tag);
    #[cfg(test)]
    PINNED.set(Some(korean));
    KOREAN.store(korean, Ordering::Relaxed)
}
pub fn lang() -> &'static str {
    #[cfg(test)]
    if let Some(korean) = PINNED.get() {
        return if korean { "ko" } else { "en" };
    }
    if KOREAN.load(Ordering::Relaxed) {
        "ko"
    } else {
        "en"
    }
}
fn code(tag: &str) -> String {
    let first = tag.trim().split(['-', '_', '.', '@']).next();
    first.unwrap_or_default().to_ascii_lowercase()
}
fn korean(tag: &str) -> bool {
    code(tag) == "ko"
}

pub fn tr(en: &'static str) -> &'static str {
    static KO: OnceLock<HashMap<String, String>> = OnceLock::new();
    if lang() == "en" {
        return en;
    }
    let read =
        || serde_json::from_str(include_str!("../locales/ko.json")).expect("catalog is JSON");
    KO.get_or_init(read).get(en).map_or(en, String::as_str)
}
/// Like `tr`, then fills `{name}`.
pub fn trf(en: &'static str, holes: &[(&str, &str)]) -> String {
    let mut out = tr(en).to_owned();
    for (name, value) in holes {
        out = out.replace(&format!("{{{name}}}"), value)
    }
    out
}

/// The system's language, by the same rule as the app: the first one it
/// speaks, and Korean for somebody in Korea who has it anywhere in the list.
pub fn system() {
    let (tags, in_korea) = match std::env::var("VIBEMON_LANG") {
        Ok(tag) if !tag.trim().is_empty() => (vec![tag], false),
        _ => wanted(),
    };
    set(prefer(&tags, in_korea))
}
fn prefer(tags: &[String], in_korea: bool) -> &'static str {
    let mut spoken = tags
        .iter()
        .map(|t| code(t))
        .filter(|c| c == "ko" || c == "en");
    let ko =
        (in_korea && spoken.clone().any(|c| c == "ko")) || spoken.next().is_some_and(|c| c == "ko");
    if ko {
        "ko"
    } else {
        "en"
    }
}

#[cfg(target_os = "macos")]
fn wanted() -> (Vec<String>, bool) {
    use core_foundation::{array::CFArray, base::TCFType, string::CFString};
    // SAFETY: the array is ours to release and holds only strings.
    let tags: CFArray<CFString> = unsafe {
        let all = core_foundation_sys::locale::CFLocaleCopyPreferredLanguages();
        if all.is_null() {
            return (Vec::new(), false);
        }
        CFArray::wrap_under_create_rule(all)
    };
    let tags: Vec<String> = tags.iter().map(|t| t.to_string()).collect();
    // macOS writes the region into each language, as in `en-KR`.
    let in_korea = tags.first().is_some_and(|t| t.ends_with("-KR"));
    (tags, in_korea)
}
/// The language of the menus, then the one dates and numbers are shown in.
#[cfg(windows)]
fn wanted() -> (Vec<String>, bool) {
    use windows_sys::Win32::Globalization::{
        GetUserDefaultLocaleName, GetUserDefaultUILanguage, LCIDToLocaleName,
    };
    let read = |ask: &dyn Fn(*mut u16, i32) -> i32| {
        let mut name = [0u16; 85];
        let n = ask(name.as_mut_ptr(), name.len() as i32);
        (n > 1).then(|| String::from_utf16_lossy(&name[..n as usize - 1]))
    };
    // SAFETY: the buffer is LOCALE_NAME_MAX_LENGTH wide and its length is passed.
    let menus =
        read(&|to, len| unsafe { LCIDToLocaleName(GetUserDefaultUILanguage() as u32, to, len, 0) });
    // SAFETY: as above.
    let dates = read(&|to, len| unsafe { GetUserDefaultLocaleName(to, len) });
    let in_korea = dates.as_deref().is_some_and(|t| t.ends_with("-KR"));
    (menus.into_iter().chain(dates).collect(), in_korea)
}
#[cfg(not(any(target_os = "macos", windows)))]
fn wanted() -> (Vec<String>, bool) {
    let get = |k| std::env::var(k).ok().filter(|v: &String| !v.is_empty());
    let tag = ["LC_ALL", "LC_MESSAGES", "LANG"].into_iter().find_map(get);
    (tag.into_iter().collect(), false)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_same_language_as_the_app() {
        let of = |tags: &[&str], korea| {
            let tags: Vec<_> = tags.iter().map(|t| t.to_string()).collect();
            prefer(&tags, korea)
        };
        assert_eq!(of(&["ko-KR", "en-KR"], true), "ko");
        assert_eq!(of(&["en-KR", "ko-KR"], true), "ko");
        assert_eq!(of(&["en-US", "ko-KR"], false), "en");
        assert_eq!(of(&["fr-FR", "ko-KR"], false), "ko");
        assert_eq!(of(&["fr-FR"], false), "en");
        assert_eq!(of(&["ko_KR.UTF-8"], false), "ko");
        assert_eq!(of(&[], true), "en");
    }
    #[test]
    fn asks_the_system() {
        wanted();
        set("ko-KR");
        assert_eq!(lang(), "ko");
        set("en");
        assert_eq!(trf("a {n} b {n}", &[("n", "1")]), "a 1 b 1");
    }
}
