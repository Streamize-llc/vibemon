//! Where account pages open. Normally that is the default browser. Tor
//! Browser is the exception: it does not let a page reach this computer, so a
//! sign-in that starts there can never come back to the app.

use std::io;

#[cfg(any(target_os = "macos", test))]
const TOR: &str = "org.torproject.torbrowser";
/// Bundle ids and the names people know, in the order they are tried. Safari
/// is on every Mac, so it closes the list.
#[cfg(any(target_os = "macos", test))]
const OTHERS: [(&str, &str); 6] = [
    ("com.google.Chrome", "Google Chrome"),
    ("com.brave.Browser", "Brave Browser"),
    ("com.microsoft.edgemac", "Microsoft Edge"),
    ("company.thebrowser.Browser", "Arc"),
    ("org.mozilla.firefox", "Firefox"),
    ("com.apple.Safari", "Safari"),
];

/// The browser to use in place of the default one, if the default is Tor.
#[cfg(any(target_os = "macos", test))]
fn stand_in(
    default: Option<&str>,
    installed: impl Fn(&str) -> bool,
) -> Option<(&'static str, &'static str)> {
    if !default?.eq_ignore_ascii_case(TOR) {
        return None;
    }
    OTHERS.into_iter().find(|(id, _)| installed(id))
}

/// Opens a page that belongs to an account. Answers with the browser's name
/// when it is not the default one, so the screen can say where to look.
#[cfg(target_os = "macos")]
pub fn open_account(url: &str) -> io::Result<Option<&'static str>> {
    use objc2_app_kit::NSWorkspace;
    use objc2_foundation::{NSBundle, NSString, NSURL};
    let workspace = NSWorkspace::sharedWorkspace();
    let default = NSURL::URLWithString(&NSString::from_str("https://vibemon.dev"))
        .and_then(|page| workspace.URLForApplicationToOpenURL(&page))
        .and_then(|app| NSBundle::bundleWithURL(&app))
        .and_then(|bundle| bundle.bundleIdentifier())
        .map(|id| id.to_string());
    let other = stand_in(default.as_deref(), |id| {
        workspace
            .URLForApplicationWithBundleIdentifier(&NSString::from_str(id))
            .is_some()
    });
    let Some((id, name)) = other else {
        return open::that_detached(url).map(|()| None);
    };
    let done = std::process::Command::new("/usr/bin/open")
        .args(["-b", id, url])
        .status()?;
    if done.success() {
        Ok(Some(name))
    } else {
        Err(io::Error::other("open"))
    }
}

#[cfg(not(target_os = "macos"))]
pub fn open_account(url: &str) -> io::Result<Option<&'static str>> {
    open::that_detached(url).map(|()| None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_tor_gives_way_and_only_to_a_browser_that_is_there() {
        assert_eq!(stand_in(Some("com.apple.Safari"), |_| true), None);
        assert_eq!(stand_in(Some("org.mozilla.firefox"), |_| true), None);
        assert_eq!(stand_in(None, |_| true), None);
        let name = |ids: &[&str]| stand_in(Some(TOR), |id| ids.contains(&id)).map(|b| b.1);
        assert_eq!(
            name(&["com.apple.Safari", "com.google.Chrome"]),
            Some("Google Chrome")
        );
        assert_eq!(name(&["com.apple.Safari"]), Some("Safari"));
        assert_eq!(name(&[]), None);
    }
}
