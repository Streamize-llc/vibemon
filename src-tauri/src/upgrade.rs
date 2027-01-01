//! Keeps the app current.
//!
//! When the setting is on, the feed is read about every six hours (sooner
//! after a failure). A newer version this computer is due for is downloaded in
//! the background and verified, then installed when the person restarts from
//! the app or quits it. A check the person asks for skips the staged rollout.
//! A version below the feed's minimum is held: every action and every read of
//! session files waits until it updates.
use crate::terminal::link;
use crate::updates::{self, Checked, Pending, Source, Text, INACTIVE};
use buddy::{i18n::tr, i18n::trf, state::UpdateView};
use crew_core::Result;
use semver::Version;
use serde::{Deserialize, Serialize};
use std::{
    path::PathBuf,
    sync::{Mutex, MutexGuard},
};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_updater::Update;

/// Seconds between automatic checks.
pub const EVERY: i64 = 6 * 3600;
/// Seconds before retrying after a failed check.
pub const RETRY: i64 = 3600;
/// Shown when something is refused because an update is required.
pub const HELD: &Text =
    &Text(|| tr("This version is no longer supported. Update, then try again."));
const NOTHING: &Text = &Text(|| tr("There's no update to install. Check for updates first."));
const FAILED: &Text = &Text(|| {
    tr("Couldn't install the update. Make sure Vibemon is in your Applications folder, then try again.")
});
const PAUSE: std::time::Duration = std::time::Duration::from_millis(1400);
const FILE: &str = "update.json";
const REFRESH: &str = "buddy-refresh";

/// Window commands that still work while an update is required. Signing out
/// and disconnecting an account stay possible; posting does not.
pub const WHILE_HELD: [&str; 14] = [
    "ready",
    "hide",
    "minimize",
    "zoom",
    "main",
    "pop",
    "quit",
    "updateCheck",
    "updateInstall",
    "updateLater",
    "updateSeen",
    "download",
    "logout",
    "snsUnlink",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// No signed channel in this build.
    Off,
    /// Nothing to show yet, or a newer version exists that this computer is
    /// not due for.
    Idle,
    Checking,
    /// The feed has nothing newer.
    Latest,
    /// A newer version waits for the person to start the download.
    Available,
    Downloading,
    /// A verified package waits for a restart or quit.
    Ready,
    Installing,
    Failed,
}
impl Phase {
    pub fn name(self) -> &'static str {
        match self {
            Phase::Off => "off",
            Phase::Idle => "idle",
            Phase::Checking => "checking",
            Phase::Latest => "latest",
            Phase::Available => "available",
            Phase::Downloading => "downloading",
            Phase::Ready => "ready",
            Phase::Installing => "installing",
            Phase::Failed => "failed",
        }
    }
    fn busy(self) -> bool {
        matches!(
            self,
            Phase::Checking | Phase::Downloading | Phase::Installing
        )
    }
}

/// Kept beside the encrypted store as plain JSON. Nothing in it is personal: a
/// random number for the staged rollout, the last minimum the feed named, and
/// which versions were seen or put off.
#[derive(Serialize, Deserialize, Default)]
struct Saved {
    seed: u64,
    minimum: Option<String>,
    /// The last version whose first run was acknowledged.
    #[serde(default)]
    version: Option<String>,
    /// The version the person put off.
    #[serde(default)]
    later: Option<String>,
}

/// What the native shell does around an installation.
pub struct Hooks {
    /// Saves everything right before a package replaces the app. An error
    /// keeps the running version.
    pub prepare: fn(&AppHandle) -> Result<()>,
    /// Undoes `prepare` when the installation fails.
    pub abort: fn(&AppHandle),
}

struct Inner {
    phase: Phase,
    pending: Option<Pending>,
    ready: Option<(Update, Vec<u8>)>,
    progress: u8,
    /// A download is in flight.
    loading: bool,
    install_after: bool,
    checked: i64,
    attempted: i64,
    failed: bool,
    error: String,
    minimum: Option<Version>,
    seed: u64,
    told: Option<Version>,
    seen: Option<String>,
    later: Option<String>,
    /// The first run of a newer version.
    after: bool,
}

pub struct Upgrades {
    source: Option<Source>,
    current: Version,
    file: Option<PathBuf>,
    hooks: Hooks,
    inner: Mutex<Inner>,
}

fn now() -> i64 {
    jiff::Timestamp::now().as_second()
}
fn seed() -> u64 {
    let id = uuid::Uuid::new_v4();
    let mut b = [0u8; 8];
    b.copy_from_slice(&id.as_bytes()[..8]);
    u64::from_le_bytes(b).max(1)
}
fn emit(app: &AppHandle) {
    let _ = app.emit(REFRESH, "update");
}

impl Upgrades {
    /// `dir` is where the small policy file lives. Without one (the invented
    /// sample, or a run that stores nothing) updates stay off.
    pub fn new(current: Version, dir: Option<PathBuf>, hooks: Hooks) -> Self {
        let source = dir.as_ref().and_then(|_| Source::config().ok());
        Self::with(source, current, dir, hooks)
    }
    fn with(source: Option<Source>, current: Version, dir: Option<PathBuf>, hooks: Hooks) -> Self {
        let file = dir.map(|d| d.join(FILE));
        let saved: Saved = file
            .as_ref()
            .and_then(|f| std::fs::read(f).ok())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        // 0.8.0 and older saved a number and no version.
        let after = source.is_some()
            && saved.seed != 0
            && saved
                .version
                .as_deref()
                .and_then(updates::plain)
                .is_none_or(|v| v < current);
        let seen = if after {
            saved.version
        } else {
            Some(current.to_string())
        };
        let this = Self {
            source,
            current,
            file,
            hooks,
            inner: Mutex::new(Inner {
                phase: Phase::Idle,
                pending: None,
                ready: None,
                progress: 0,
                loading: false,
                install_after: false,
                checked: 0,
                attempted: 0,
                failed: false,
                error: String::new(),
                minimum: saved.minimum.as_deref().and_then(updates::plain),
                seed: if saved.seed == 0 { seed() } else { saved.seed },
                told: None,
                seen,
                later: saved.later,
                after,
            }),
        };
        {
            let mut i = this.lock();
            if this.source.is_none() {
                i.phase = Phase::Off
            }
            if saved.seed == 0 {
                this.save(&i)
            }
        }
        this
    }
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn save(&self, i: &Inner) {
        let (Some(file), true) = (&self.file, self.source.is_some()) else {
            return;
        };
        let saved = Saved {
            seed: i.seed,
            minimum: i.minimum.as_ref().map(|m| m.to_string()),
            version: i.seen.clone(),
            later: i.later.clone(),
        };
        if let Ok(bytes) = serde_json::to_vec(&saved) {
            let temp = file.with_extension("json.tmp");
            if std::fs::write(&temp, bytes).is_ok() {
                let _ = std::fs::rename(&temp, file);
            }
        }
    }
    fn held(&self, i: &Inner) -> bool {
        self.source.is_some() && updates::below(&self.current, i.minimum.as_ref())
    }
    pub fn required(&self) -> bool {
        self.held(&self.lock())
    }
    pub fn view(&self) -> UpdateView {
        let i = self.lock();
        let offer = i
            .ready
            .as_ref()
            .map(|(u, _)| (u.version.clone(), updates::notes(u.body.as_deref())))
            .or_else(|| {
                i.pending
                    .as_ref()
                    .map(|p| (p.offer.version.clone(), p.offer.notes.clone()))
            })
            .unwrap_or_default();
        UpdateView {
            channel: self.source.is_some(),
            phase: i.phase.name().into(),
            current: self.current.to_string(),
            progress: i.progress,
            checked: i.checked,
            required: self.held(&i),
            minimum: i
                .minimum
                .as_ref()
                .map(|m| m.to_string())
                .unwrap_or_default(),
            error: i.error.clone(),
            going: i.install_after || i.phase == Phase::Installing,
            later: !offer.0.is_empty() && i.later.as_deref() == Some(offer.0.as_str()),
            after: i.after,
            words: i
                .pending
                .as_ref()
                .filter(|p| p.offer.version == offer.0)
                .map(|p| p.offer.words.clone())
                .unwrap_or_default(),
            version: offer.0,
            notes: offer.1,
        }
    }
    /// The person puts the version on offer off. It still switches on quit.
    fn put_off(&self) {
        let version = self.view().version;
        let mut i = self.lock();
        if !version.is_empty() && !self.held(&i) {
            i.later = Some(version);
            i.install_after = false;
            self.save(&i)
        }
    }
    /// The person has read what changed in the version that is running.
    fn acknowledge(&self) {
        let mut i = self.lock();
        i.after = false;
        i.seen = Some(self.current.to_string());
        self.save(&i)
    }
}

/// Whether a window command may run. Everything except the window controls
/// and the update itself waits while an update is required.
pub fn allowed(app: &AppHandle, operation: &str) -> bool {
    WHILE_HELD.contains(&operation) || !app.state::<Upgrades>().required()
}
pub fn required(app: &AppHandle) -> bool {
    app.state::<Upgrades>().required()
}
pub fn view(app: &AppHandle) -> UpdateView {
    app.state::<Upgrades>().view()
}

pub fn later(app: &AppHandle) {
    app.state::<Upgrades>().put_off();
    emit(app)
}
pub fn seen(app: &AppHandle) {
    app.state::<Upgrades>().acknowledge();
    emit(app)
}

/// Called every minute or two. Checks when the setting is on, or when this
/// version is held, and a check is due.
pub fn tick(app: &AppHandle, auto: bool) {
    let u = app.state::<Upgrades>();
    if u.source.is_none() {
        return;
    }
    let due = {
        let i = u.lock();
        let wait = if i.failed { RETRY } else { EVERY };
        (auto || u.held(&i)) && !i.phase.busy() && now() - i.attempted >= wait
    };
    if due {
        check(app, false, auto)
    }
}

/// Reads the feed. `manual` is a check the person asked for. `auto` is the
/// setting that allows downloading without asking.
pub fn check(app: &AppHandle, manual: bool, auto: bool) {
    let u = app.state::<Upgrades>();
    if u.source.is_none() {
        return;
    }
    let before = {
        let mut i = u.lock();
        if i.phase.busy() {
            return;
        }
        let before = i.phase;
        i.phase = Phase::Checking;
        i.attempted = now();
        if manual {
            i.error.clear()
        }
        before
    };
    emit(app);
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let u = app.state::<Upgrades>();
        let Some(source) = u.source.as_ref() else {
            return;
        };
        let result = source.check(&app).await;
        let (download, notify) = settle(&u, result, before, manual, auto);
        // Restart pressed during the check, with a package already here.
        let install = {
            let mut i = u.lock();
            i.phase == Phase::Ready && std::mem::take(&mut i.install_after)
        };
        emit(&app);
        if let Some(minimum) = notify {
            let _ = app
                .notification()
                .builder()
                .title("Vibemon")
                .body(trf(
                    "This version is no longer supported. Update to {minimum} or later.",
                    &[("minimum", &minimum.to_string())],
                ))
                .show();
        }
        if install {
            let _ = install_now(&app);
        } else if download {
            fetch(&app)
        }
    });
}

/// Applies one check result. Returns whether to download now and, once per
/// minimum, the minimum to tell the person about.
fn settle(
    u: &Upgrades,
    result: Result<Checked>,
    before: Phase,
    manual: bool,
    auto: bool,
) -> (bool, Option<Version>) {
    let mut i = u.lock();
    let Checked { policy, pending } = match result {
        Ok(c) => c,
        Err(e) => {
            i.failed = true;
            i.error = e;
            if i.ready.is_none() {
                i.install_after = false
            }
            i.phase = if i.ready.is_some() {
                Phase::Ready
            } else if manual || before == Phase::Failed {
                Phase::Failed
            } else if before == Phase::Available && i.pending.is_some() {
                Phase::Available
            } else {
                Phase::Idle
            };
            return (false, None);
        }
    };
    i.failed = false;
    i.error.clear();
    i.checked = now();
    if i.minimum != policy.minimum {
        i.minimum = policy.minimum.clone();
        u.save(&i);
    }
    let held = u.held(&i);
    let notify = (held && i.told != i.minimum).then(|| {
        i.told = i.minimum.clone();
        i.minimum.clone().unwrap_or_else(|| u.current.clone())
    });
    let Some(pending) = pending else {
        // Paused or withdrawn: a package downloaded earlier is not installed.
        i.pending = None;
        i.ready = None;
        i.install_after = false;
        i.phase = Phase::Latest;
        return (false, notify);
    };
    let version = pending.offer.version.clone();
    if i.ready.as_ref().is_some_and(|(r, _)| r.version == version) {
        i.pending = Some(pending);
        i.phase = Phase::Ready;
        return (false, notify);
    }
    i.ready = None;
    if !updates::eligible(&policy, i.seed, &version, manual, held) {
        i.pending = None;
        i.install_after = false;
        i.phase = Phase::Idle;
        return (false, notify);
    }
    i.pending = Some(pending);
    let download = auto || held || i.install_after;
    i.phase = if download {
        Phase::Downloading
    } else {
        Phase::Available
    };
    (download, notify)
}

/// Downloads and verifies the package on offer, in the background.
fn fetch(app: &AppHandle) {
    let u = app.state::<Upgrades>();
    let Some(pending) = ({
        let mut i = u.lock();
        match (&i.pending, i.phase) {
            _ if i.loading => None,
            (_, Phase::Installing) | (None, _) => None,
            (Some(p), _) => {
                let p = p.clone();
                i.loading = true;
                i.phase = Phase::Downloading;
                i.progress = 0;
                i.error.clear();
                Some(p)
            }
        }
    }) else {
        return;
    };
    emit(app);
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let u = app.state::<Upgrades>();
        let Some(source) = u.source.as_ref() else {
            return;
        };
        let shown = app.clone();
        let mut last = 0u8;
        let mut progress = move |got: usize, total: Option<u64>| {
            let Some(total) = total.filter(|t| *t > 0) else {
                return;
            };
            let pct = ((got as u64).saturating_mul(100) / total).min(100) as u8;
            if pct >= last.saturating_add(2) || (pct == 100 && last != 100) {
                last = pct;
                shown.state::<Upgrades>().lock().progress = pct;
                emit(&shown)
            }
        };
        let result = source.fetch(&app, &pending, &mut progress).await;
        let install = {
            let mut i = u.lock();
            i.loading = false;
            match result {
                Ok((update, bytes)) => {
                    let current = i
                        .pending
                        .as_ref()
                        .is_some_and(|p| p.offer.version == update.version);
                    if current {
                        i.ready = Some((update, bytes));
                        i.phase = Phase::Ready;
                        i.progress = 100;
                        std::mem::take(&mut i.install_after)
                    } else {
                        // The feed changed while this was downloading.
                        i.phase = Phase::Idle;
                        false
                    }
                }
                Err(e) => {
                    i.phase = Phase::Failed;
                    i.failed = true;
                    i.install_after = false;
                    i.error = e;
                    false
                }
            }
        };
        emit(&app);
        if install {
            let _ = install_now(&app);
        }
    });
}

/// Installs the downloaded package and restarts. Without one, starts the
/// download and installs when it is done.
pub fn install(app: &AppHandle) -> Result<()> {
    let u = app.state::<Upgrades>();
    if u.source.is_none() {
        return Err(INACTIVE.into());
    }
    {
        let mut i = u.lock();
        match i.phase {
            Phase::Ready => {}
            Phase::Installing => return Ok(()),
            // The download, or the check that starts it, installs when done.
            Phase::Downloading | Phase::Checking => {
                i.install_after = true;
                return Ok(());
            }
            _ if i.pending.is_some() => {
                i.install_after = true;
                drop(i);
                fetch(app);
                return Ok(());
            }
            // A version that must update may have been offline until now.
            _ if u.held(&i) => {
                i.install_after = true;
                drop(i);
                check(app, true, true);
                return Ok(());
            }
            _ => return Err(NOTHING.into()),
        }
    }
    install_now(app)
}

fn install_now(app: &AppHandle) -> Result<()> {
    let u = app.state::<Upgrades>();
    let Some((update, bytes)) = ({
        let mut i = u.lock();
        if i.phase != Phase::Ready {
            None
        } else {
            i.phase = Phase::Installing;
            i.error.clear();
            i.ready.clone()
        }
    }) else {
        return Err(NOTHING.into());
    };
    emit(app);
    // Long enough to read that the window is about to close.
    std::thread::sleep(PAUSE);
    let fail = |message: String| {
        crate::diagnostics::handled(crate::diagnostics::Operation::InstallUpdate);
        let mut i = u.lock();
        i.phase = Phase::Ready;
        i.error = message.clone();
        drop(i);
        emit(app);
        Err(message)
    };
    if let Err(e) = (u.hooks.prepare)(app) {
        return fail(e);
    }
    // On Windows this starts the installer and ends this process; the
    // installer opens the new version when it is done.
    link::make_way();
    match update.install(&bytes) {
        Ok(()) => app.restart(),
        Err(_) => {
            link::come_back();
            (u.hooks.abort)(app);
            fail(FAILED.into())
        }
    }
}

/// On quit: puts a downloaded package in place without reopening the app.
pub fn quit(app: &AppHandle) {
    let u = app.state::<Upgrades>();
    let ready = {
        let mut i = u.lock();
        if i.phase == Phase::Ready {
            i.phase = Phase::Installing;
            i.ready.take()
        } else {
            None
        }
    };
    if let Some((update, bytes)) = ready {
        #[cfg(windows)]
        let update = update.restart_after_install(false);
        link::make_way();
        if update.install(&bytes).is_err() {
            link::come_back()
        }
    }
}

/// After the person erases their data: a new rollout number and no saved
/// minimum. A package already downloaded stays.
pub fn forget(app: &AppHandle) {
    let u = app.state::<Upgrades>();
    let mut i = u.lock();
    i.seed = seed();
    i.minimum = None;
    i.told = None;
    u.save(&i);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::updates::{Policy, Source};

    fn hooks() -> Hooks {
        Hooks {
            prepare: |_| Ok(()),
            abort: |_| (),
        }
    }
    fn open(current: &str, dir: Option<PathBuf>) -> Upgrades {
        Upgrades::with(
            Some(Source::sample()),
            updates::plain(current).unwrap(),
            dir,
            hooks(),
        )
    }
    fn found(version: &str, minimum: Option<&str>, rollout: u8) -> Result<Checked> {
        Ok(Checked {
            policy: Policy {
                minimum: minimum.and_then(updates::plain),
                rollout,
            },
            pending: Some(Pending::sample(version)),
        })
    }
    fn none(minimum: Option<&str>) -> Result<Checked> {
        Ok(Checked {
            policy: Policy {
                minimum: minimum.and_then(updates::plain),
                rollout: 100,
            },
            pending: None,
        })
    }
    fn phase(u: &Upgrades) -> Phase {
        u.lock().phase
    }

    #[test]
    fn a_build_without_a_channel_never_checks_or_holds() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(FILE), r#"{"seed":9,"minimum":"9.0.0"}"#).unwrap();
        let u = Upgrades::with(
            None,
            updates::plain("0.2.0").unwrap(),
            Some(dir.path().into()),
            hooks(),
        );
        assert_eq!(phase(&u), Phase::Off);
        assert!(!u.required());
        let view = u.view();
        assert!(!view.channel && !view.required);
        assert_eq!(view.phase, "off");
    }

    #[test]
    fn automatic_checks_download_what_this_computer_is_due_for() {
        let u = open("0.2.0", None);
        assert_eq!(
            settle(&u, found("0.3.0", None, 100), Phase::Idle, false, true),
            (true, None)
        );
        assert_eq!(phase(&u), Phase::Downloading);
        assert_eq!(u.view().version, "0.3.0");

        // With the setting off, the person decides.
        let u = open("0.2.0", None);
        assert_eq!(
            settle(&u, found("0.3.0", None, 100), Phase::Idle, true, false),
            (false, None)
        );
        assert_eq!(phase(&u), Phase::Available);

        // Nothing newer.
        assert_eq!(
            settle(&u, none(None), Phase::Available, false, true),
            (false, None)
        );
        assert_eq!(phase(&u), Phase::Latest);
        assert_eq!(u.view().version, "");
    }

    #[test]
    fn staged_rollout_applies_to_automatic_checks_only() {
        let u = open("0.2.0", None);
        assert_eq!(
            settle(&u, found("0.3.0", None, 0), Phase::Idle, false, true),
            (false, None)
        );
        assert_eq!(phase(&u), Phase::Idle);
        assert_eq!(u.view().version, "", "a held-back version is not announced");
        assert_eq!(
            settle(&u, found("0.3.0", None, 0), Phase::Idle, true, true),
            (true, None)
        );
        assert_eq!(phase(&u), Phase::Downloading);
    }

    #[test]
    fn a_minimum_above_this_version_holds_it_until_it_updates() {
        let dir = tempfile::tempdir().unwrap();
        let u = open("0.2.0", Some(dir.path().into()));
        // Even with automatic updates off and a rollout of zero.
        let (download, told) = settle(
            &u,
            found("0.3.0", Some("0.3.0"), 0),
            Phase::Idle,
            false,
            false,
        );
        assert!(download);
        assert_eq!(told, updates::plain("0.3.0"));
        assert!(u.required());
        let view = u.view();
        assert!(view.required);
        assert_eq!(view.minimum, "0.3.0");
        // Told once per minimum.
        assert_eq!(
            settle(
                &u,
                found("0.3.0", Some("0.3.0"), 0),
                Phase::Downloading,
                false,
                false
            )
            .1,
            None
        );
        // The minimum survives a restart, so an offline start is still held.
        let again = open("0.2.0", Some(dir.path().into()));
        assert!(again.required());
        assert_eq!(again.lock().seed, u.lock().seed);
        // A newer build is not held by it.
        assert!(!open("0.3.0", Some(dir.path().into())).required());
        // The feed lowering its minimum releases the hold.
        settle(&again, none(Some("0.1.0")), Phase::Idle, false, false);
        assert!(!again.required());
        assert!(!open("0.2.0", Some(dir.path().into())).required());
    }

    #[test]
    fn failures_keep_what_was_on_offer_and_retry_sooner() {
        let u = open("0.2.0", None);
        settle(&u, found("0.3.0", None, 100), Phase::Idle, true, false);
        assert_eq!(phase(&u), Phase::Available);
        settle(
            &u,
            Err(updates::UNAVAILABLE.into()),
            Phase::Available,
            false,
            false,
        );
        assert_eq!(phase(&u), Phase::Available);
        assert!(u.lock().failed);
        settle(
            &u,
            Err(updates::UNAVAILABLE.into()),
            Phase::Idle,
            true,
            false,
        );
        assert_eq!(phase(&u), Phase::Failed);
        assert_eq!(u.view().error, String::from(updates::UNAVAILABLE));
        settle(&u, none(None), Phase::Failed, true, false);
        assert!(!u.lock().failed && u.view().error.is_empty());
        const { assert!(RETRY < EVERY) };
    }

    #[test]
    fn a_restart_asked_for_during_a_check_is_kept_only_while_it_can_happen() {
        let u = open("0.2.0", None);
        settle(&u, found("0.3.0", None, 100), Phase::Idle, true, false);
        u.lock().install_after = true;
        // The check that follows finds the same version: download, then install.
        assert_eq!(
            settle(
                &u,
                found("0.3.0", None, 100),
                Phase::Available,
                false,
                false
            ),
            (true, None)
        );
        assert!(u.lock().install_after);
        // A failed check with nothing downloaded drops the request.
        settle(
            &u,
            Err(updates::UNAVAILABLE.into()),
            Phase::Downloading,
            false,
            false,
        );
        assert!(!u.lock().install_after);
        // So does a version this computer is no longer offered.
        u.lock().install_after = true;
        settle(&u, found("0.3.0", None, 0), Phase::Idle, false, false);
        assert!(!u.lock().install_after);
        assert_eq!(phase(&u), Phase::Idle);
    }

    #[test]
    fn only_window_controls_and_the_update_run_while_held() {
        for op in WHILE_HELD {
            assert!(!["write", "erase", "export", "addFolder", "publish", "login"].contains(&op));
        }
        assert!(WHILE_HELD.contains(&"updateInstall") && WHILE_HELD.contains(&"quit"));
    }

    #[test]
    fn the_first_run_of_a_newer_version_is_told_once() {
        let dir = tempfile::tempdir().unwrap();
        let at = || Some(PathBuf::from(dir.path()));
        assert!(!open("0.8.0", at()).view().after, "a new installation");
        // What 0.8.0 left behind.
        std::fs::write(dir.path().join(FILE), r#"{"seed":9,"minimum":null}"#).unwrap();
        let u = open("0.9.0", at());
        assert!(u.view().after);
        assert!(open("0.9.0", at()).view().after, "until it is read");
        u.acknowledge();
        assert!(!u.view().after);
        assert!(!open("0.9.0", at()).view().after);
        assert!(open("0.10.0", at()).view().after);
        assert!(!open("0.8.0", at()).view().after, "an older version");
    }

    #[test]
    fn a_version_can_be_put_off_unless_it_is_required() {
        let dir = tempfile::tempdir().unwrap();
        let u = open("0.9.0", Some(dir.path().into()));
        settle(&u, found("0.10.0", None, 100), Phase::Idle, true, false);
        assert!(!u.view().later);
        u.lock().install_after = true;
        assert!(u.view().going);
        u.put_off();
        assert!(u.view().later && !u.view().going);
        // Kept over a restart, for that version only.
        let u = open("0.9.0", Some(dir.path().into()));
        settle(&u, found("0.10.0", None, 100), Phase::Idle, true, false);
        assert!(u.view().later);
        settle(&u, found("0.11.0", None, 100), Phase::Idle, true, false);
        assert!(!u.view().later);
        let must = found("0.11.0", Some("0.11.0"), 100);
        settle(&u, must, Phase::Idle, true, false);
        u.put_off();
        assert!(!u.view().later);
    }

    #[test]
    fn the_rollout_number_is_saved_on_first_run() {
        let dir = tempfile::tempdir().unwrap();
        let u = open("0.2.0", Some(dir.path().into()));
        let first = u.lock().seed;
        assert!(first > 0);
        let saved: Saved =
            serde_json::from_slice(&std::fs::read(dir.path().join(FILE)).unwrap()).unwrap();
        assert_eq!(saved.seed, first);
        assert_eq!(saved.minimum, None);
    }
}
