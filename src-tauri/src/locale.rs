//! The language the app starts in, from the person's system. The app follows it
//! until they pick one in Settings.
use buddy::i18n::Lang;

/// `VIBEMON_LANG=ko` or `en` overrides the system, for tests and pictures.
pub fn system() -> Lang {
    match std::env::var("VIBEMON_LANG") {
        Ok(tag) if !tag.trim().is_empty() => Lang::from_tag(&tag),
        _ => {
            let (tags, in_korea) = wanted();
            Lang::preferred(&tags, in_korea)
        }
    }
}

/// The languages in the person's order, and whether they live in Korea.
#[cfg(target_os = "macos")]
fn wanted() -> (Vec<String>, bool) {
    use objc2_foundation::{ns_string, NSBundle, NSLocale, NSUserDefaults};
    // System Settings > General > Language & Region.
    let tags: Vec<String> = NSLocale::preferredLanguages()
        .iter()
        .map(|t| t.to_string())
        .collect();
    // The same page can set a language for one app. That choice comes first in
    // the list and is followed as it is.
    let chosen = NSBundle::mainBundle().bundleIdentifier().is_some_and(|id| {
        NSUserDefaults::standardUserDefaults()
            .persistentDomainForName(&id)
            .is_some_and(|own| own.objectForKey(ns_string!("AppleLanguages")).is_some())
    });
    // macOS writes the region into each language, as in `en-KR`.
    let in_korea = !chosen && tags.first().is_some_and(|t| t.ends_with("-KR"));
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
    let tag = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .into_iter()
        .find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty()));
    (tag.into_iter().collect(), false)
}
