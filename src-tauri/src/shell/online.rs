//! The Vibemon account, SNS posting and sync, as the work window uses them.
//! Every network call runs off the main thread and ends with a "social"
//! refresh. Tokens are read from and written to the encrypted store here and
//! go nowhere else: the screens get `SocialView`, which has none.
use super::{access, clock, persist, report, Shell, REFRESH};
use buddy::{
    alerts::{Coming, Ring},
    i18n::{tr, trf},
    state::Report,
};
use crew_core::{require, Result};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::sync::{
    atomic::{AtomicBool, AtomicI64, AtomicI8, AtomicU64, Ordering},
    Mutex,
};
use tauri::{AppHandle, Emitter, Manager};
use vibemon_desktop::{
    account::{self, Config, Failure, Provider, Secrets, Taken},
    browser,
    diagnostics::{handled, Operation},
    social::{self, Api, Channel, Post, Publish, SignNumber, SocialView},
};

/// How often the service is asked whether the phone took the number.
const NUMBER_ASK: std::time::Duration = std::time::Duration::from_secs(2);
/// Snapshots go up when they change, and at least this often.
const SYNC_EVERY: i64 = 300;
/// The shortest time between two summaries of what is open now.
const NOW_GAP: i64 = 5;
/// How long to wait after one that failed, and after finding nobody signed in.
const NOW_AGAIN: i64 = 60;
/// How long to wait before asking again a service that does not take them.
const NOW_ASK: i64 = 3600;

#[derive(Default)]
pub struct Online {
    config: Option<Config>,
    refresh_lock: Mutex<()>,
    view: Mutex<SocialView>,
    /// Approved posts still waiting for an answer, keyed by what was
    /// approved, so a retry sends the same request id.
    pending: Mutex<Vec<(String, Publish)>>,
    /// Counts the numbers asked for the phone; only the last one is waited for.
    number: AtomicU64,
    stop_login: AtomicBool,
    stop_link: AtomicBool,
    synced: Mutex<String>,
    synced_at: AtomicI64,
    /// The last summary of what is open now that the service took, and when.
    now_sent: Mutex<String>,
    now_at: AtomicI64,
    /// No summary is tried before this time.
    now_hold: AtomicI64,
    now_busy: AtomicBool,
    /// Server schema: 0 not asked, 1 original, 2 linked records, -1 no board.
    now_ready: AtomicI8,
    /// Whether it takes how the look for content stands: 0 not asked, 1 yes, -1 no.
    now_finding: AtomicI8,
    /// The weeks the service took last, and when. Not tried before `weeks_hold`.
    weeks_sent: Mutex<String>,
    weeks_at: AtomicI64,
    weeks_hold: AtomicI64,
}

impl Online {
    pub fn new(smoke: bool) -> Self {
        Self {
            config: (!smoke).then(Config::built).flatten(),
            ..Self::default()
        }
    }
}

fn online(app: &AppHandle) -> tauri::State<'_, Online> {
    app.state::<Online>()
}

fn owner(session: &account::Session) -> String {
    hex::encode(Sha256::digest(session.user.as_bytes()))
}

fn entitled(rt: &super::Runtime, session: &account::Session) -> bool {
    !session.user.is_empty() && session.expires_at > clock().0 && rt.store.owner == owner(session)
}
/// A build made from the source alone has no account service, so there is
/// nobody to sign in as. It opens by itself, except on a store that already
/// belongs to an account.
fn opens_alone(service: bool, smoke: bool, owner: &str) -> bool {
    !service && !smoke && owner.is_empty()
}
fn accountless(app: &AppHandle) -> bool {
    let service = online(app).config.is_some();
    let smoke = app.state::<Shell>().smoke;
    access(app, |rt| Ok(opens_alone(service, smoke, &rt.store.owner))).unwrap_or(false)
}
pub(super) fn unlocked(app: &AppHandle) -> bool {
    if app.state::<Shell>().smoke || accountless(app) {
        return true;
    }
    access(app, |rt| {
        Ok(rt
            .vault
            .as_ref()
            .and_then(|v| v.secrets::<Secrets>().ok())
            .and_then(|s| s.session)
            .is_some_and(|s| entitled(rt, &s)))
    })
    .unwrap_or(false)
}

/// Bind the legacy single-user vault at the first authenticated opening.
/// A different login cannot inherit the projects, preferences or drafts.
pub(super) fn attach(app: &AppHandle) {
    let Some(s) = secrets(app).ok().and_then(|s| s.session) else {
        return;
    };
    if s.user.is_empty() || s.expires_at <= clock().0 {
        return;
    }
    let _ = access(app, |rt| {
        if rt.store.owner.is_empty() {
            let mut updated = rt.store.clone();
            updated.owner = owner(&s);
            if rt.vault.as_mut().is_some_and(|v| v.save(&updated).is_ok()) {
                rt.store = updated
            }
        }
        Ok(())
    });
}
fn scope_key(a: &social::SnsAccount) -> Option<String> {
    if a.state != "linked" {
        return None;
    }
    if !a.binding.is_empty() {
        return Some(format!("{}-{}", a.channel.name(), a.binding));
    }
    // Before the binding API rolls out, never use a display name alone.
    (a.linked_at > 0 && !a.handle.is_empty())
        .then(|| format!("{}-{}-{}", a.channel.name(), a.linked_at, a.handle))
}
fn keys(v: &SocialView) -> Vec<String> {
    let mut out = vec!["local".to_owned()];
    out.extend(v.accounts.iter().filter_map(scope_key));
    out
}
fn studio_save(app: &AppHandle, raw: &str) -> Result<serde_json::Value> {
    let invalid = tr("That request isn't valid.");
    require(raw.len() <= 196608, invalid)?;
    let data: serde_json::Value = serde_json::from_str(raw).map_err(|_| invalid)?;
    let key = data["scope"].as_str().ok_or(invalid)?;
    let rev = data["rev"]
        .as_u64()
        .filter(|n| *n < (1u64 << 53) - 1)
        .ok_or(invalid)?;
    require(
        data["data"]["rules"]["projects"].is_array()
            && data["data"]["voice"].is_object()
            && data["data"]["edits"].is_object()
            && data["data"]["feedback"].is_object(),
        invalid,
    )?;
    let view = view(app);
    require(
        view.account.signed_in && !view.locked && keys(&view).iter().any(|s| s == key),
        invalid,
    )?;
    let report = report(app)?;
    let ids = &data["data"]["rules"]["projects"];
    require(
        ids.as_array().is_some_and(|items| {
            items
                .iter()
                .all(|id| report.projects.iter().any(|p| id == &p.id.to_string()))
        }),
        invalid,
    )?;
    access(app, |rt| {
        let v = rt.vault.as_mut().ok_or(invalid)?;
        let s = v
            .secrets::<Secrets>()
            .ok()
            .and_then(|s| s.session)
            .ok_or(invalid)?;
        require(
            owner(&s) == rt.store.owner && s.expires_at > clock().0,
            invalid,
        )?;
        let existing = rt
            .store
            .channels
            .get(key)
            .and_then(|v| v["rev"].as_u64())
            .unwrap_or(0);
        require(
            existing == rev,
            tr("The post changed. Check it again before posting."),
        )?;
        let next = serde_json::json!({"rev":rev+1,"data":data["data"]});
        let mut store = rt.store.clone();
        store.channels.insert(key.into(), next.clone());
        v.save(&store)
            .inspect_err(|_| handled(Operation::SaveStore))
            .map_err(|_| tr("Couldn't save your changes."))?;
        rt.store = store;
        Ok(next)
    })
}

fn secrets(app: &AppHandle) -> Result<Secrets> {
    access(app, |rt| {
        let vault = rt
            .vault
            .as_ref()
            .ok_or(tr("This run doesn't store anything, so you can't sign in."))?;
        vault
            .secrets::<Secrets>()
            .inspect_err(|_| handled(Operation::LoadCredential))
            .map_err(|_| tr("Couldn't read your account details.").into())
    })
}

fn save(app: &AppHandle, value: &Secrets) -> Result<()> {
    access(app, |rt| {
        let vault = rt
            .vault
            .as_mut()
            .ok_or(tr("This run doesn't store anything."))?;
        vault
            .save_secrets(value)
            .inspect_err(|_| handled(Operation::SaveCredential))
            .map_err(|_| tr("Couldn't save your account details.").into())
    })
}

pub(super) fn changed(app: &AppHandle, f: impl FnOnce(&mut SocialView)) {
    if let Ok(mut v) = online(app).view.lock() {
        f(&mut v)
    }
    let _ = app.emit(REFRESH, "social");
}

pub(super) fn fail(app: &AppHandle, failure: &Failure) {
    if *failure == Failure::Login {
        if let Ok(mut s) = secrets(app) {
            s.session = None;
            let _ = save(app, &s);
        }
    }
    changed(app, |v| {
        v.note(failure);
        v.linking.clear();
        v.sending.clear();
        if *failure == Failure::Login {
            v.accounts.clear();
            v.posts.clear();
            v.teams = Default::default();
            v.assistant = Default::default();
            v.near = Default::default();
        }
    })
}

/// The signed-in session, refreshed when it is about to run out.
fn signed(app: &AppHandle) -> std::result::Result<(Config, Secrets), Failure> {
    let state = online(app);
    let _guard = state.refresh_lock.lock().map_err(|_| Failure::Offline)?;
    let config = online(app).config.clone().ok_or(Failure::Offline)?;
    let mut s = secrets(app).map_err(Failure::Refused)?;
    let Some(session) = s.session.clone() else {
        return Err(Failure::Login);
    };
    let now = clock().0;
    if session.stale(now) {
        let renewed = account::refresh(&config, &session, now)?;
        if renewed.user != session.user
            || secrets(app)
                .ok()
                .and_then(|s| s.session)
                .is_none_or(|current| current.access != session.access)
        {
            return Err(Failure::Offline);
        }
        s.session = Some(renewed);
        save(app, &s).map_err(Failure::Refused)?;
    }
    Ok((config, s))
}

/// The same approval again is the same post: it keeps its first name.
pub(super) fn same(app: &AppHandle, key: String, new: Publish) -> Result<Publish> {
    let o = online(app);
    let mut pending = o.pending.lock().map_err(|_| tr("Try again in a moment."))?;
    if let Some((_, p)) = pending.iter().find(|(k, _)| *k == key) {
        return Ok(p.clone());
    }
    pending.push((key, new.clone()));
    if pending.len() > 20 {
        pending.remove(0);
    }
    Ok(new)
}
pub(super) fn forget(app: &AppHandle, request: &str) {
    if let Ok(mut p) = online(app).pending.lock() {
        p.retain(|(_, q)| q.request_id != request)
    }
}
/// The posts as they were last told, without taking the one-time message.
pub(super) fn view_kept(app: &AppHandle) -> Vec<Post> {
    let o = online(app);
    let v = o.view.lock();
    v.map(|v| v.posts.clone()).unwrap_or_default()
}
/// The same as `spawn`, for work that needs this computer's name there.
pub(super) fn later(
    app: &AppHandle,
    run: impl FnOnce(&AppHandle, &Api, &str) -> std::result::Result<(), Failure> + Send + 'static,
) {
    let app = app.clone();
    std::thread::spawn(move || {
        let done = with_api(&app, |api, device| {
            if device.is_empty() {
                register(&app, api)?;
            }
            let device = secrets(&app).map_err(Failure::Refused)?.device.clone();
            run(&app, api, &device)
        });
        match done {
            Ok(()) => changed(&app, |v| v.server = "ok".into()),
            Err(f) => fail(&app, &f),
        }
    });
}

/// Runs one call as the signed-in person in the background.
fn spawn(
    app: &AppHandle,
    run: impl FnOnce(&AppHandle, &Api) -> std::result::Result<(), Failure> + Send + 'static,
) {
    let app = app.clone();
    std::thread::spawn(move || {
        let outcome = signed(&app).and_then(|(config, s)| {
            let access = s
                .session
                .as_ref()
                .map(|x| x.access.clone())
                .unwrap_or_default();
            run(&app, &Api::new(&config, &access, &s.device))
        });
        match outcome {
            Ok(()) => changed(&app, |v| v.server = "ok".into()),
            Err(f) => fail(&app, &f),
        }
    });
}

/// Runs one call as the signed-in person and hands back what it came to. The
/// second argument is this computer's name at the service, or empty.
pub(super) fn with_api<T, E: From<Failure>>(
    app: &AppHandle,
    run: impl FnOnce(&Api, &str) -> std::result::Result<T, E>,
) -> std::result::Result<T, E> {
    let (config, s) = signed(app)?;
    let access = s
        .session
        .as_ref()
        .map(|x| x.access.clone())
        .unwrap_or_default();
    run(&Api::new(&config, &access, &s.device), &s.device)
}

pub(super) fn refresh_lists(app: &AppHandle, api: &Api) -> std::result::Result<(), Failure> {
    let user = secrets(app)
        .ok()
        .and_then(|s| s.session)
        .map(|s| s.user.clone());
    let accounts = api.accounts()?;
    let posts = api.posts()?;
    if !unlocked(app)
        || user
            != secrets(app)
                .ok()
                .and_then(|s| s.session)
                .map(|s| s.user.clone())
    {
        return Err(Failure::Offline);
    }
    came_back(app, &posts);
    super::carry::told(app, &posts);
    changed(app, |v| {
        v.accounts = accounts;
        v.posts = posts;
    });
    Ok(())
}

/// A post counted as out when the service took it. One it could not put out
/// after all, or that was called off elsewhere, goes back to waiting.
fn came_back(app: &AppHandle, posts: &[Post]) {
    let gone: Vec<&str> = posts
        .iter()
        .filter(|p| !p.counts() && !p.draft_ref.starts_with("piece:"))
        .map(|p| p.id.as_str())
        .collect();
    let mut found = false;
    let _ = access(app, |rt| {
        for folder in rt.store.folders.iter_mut() {
            for id in &gone {
                found |= folder.came_back(id)
            }
        }
        if found {
            persist(rt)
        }
        Ok(())
    });
    if found {
        let _ = app.emit(REFRESH, "change");
    }
}

/// What the screens show. The one-time message is handed over once.
/// A teammate's picture on a team's board, while signed in.
pub(super) fn picture(app: &AppHandle, path: &str) -> Option<String> {
    if !unlocked(app) {
        return None;
    }
    let state = online(app);
    let v = state.view.lock().ok()?;
    vibemon_desktop::teams::picture(&v.teams, path).map(str::to_owned)
}

/// The people the windows were last told about.
pub(super) fn near(app: &AppHandle) -> vibemon_desktop::near::Near {
    let state = online(app);
    let v = state.view.lock();
    v.map(|v| v.near.clone()).unwrap_or_default()
}

pub fn view(app: &AppHandle) -> SocialView {
    let o = online(app);
    let session = secrets(app).ok().and_then(|s| s.session.clone());
    let available = o.config.is_some() && !app.state::<Shell>().memory;
    let waiting = o.view.lock().map(|v| v.account.waiting).unwrap_or(false);
    let mut v = o
        .view
        .lock()
        .map(|mut v| {
            let out = v.clone();
            v.message.clear();
            out
        })
        .unwrap_or_default();
    v.account = account::view(
        available,
        session.as_ref().filter(|s| s.expires_at > clock().0),
        waiting,
    );
    v.open = accountless(app);
    v.locked = v.account.signed_in && !unlocked(app);
    if v.account.signed_in && !v.locked {
        let allowed = keys(&v);
        v.studio = access(app, |rt| {
            Ok(rt
                .store
                .channels
                .iter()
                .filter(|(k, _)| allowed.contains(k))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect())
        })
        .unwrap_or_default();
    }
    if !v.account.signed_in || v.locked {
        v.accounts.clear();
        v.posts.clear();
        v.teams = Default::default();
        v.assistant = Default::default();
        v.near = Default::default();
    }
    v
}

// Refresh an expiring login even when device sync is switched off.
pub(super) fn maintain(app: &AppHandle) {
    if online(app).config.is_none() {
        return;
    }
    let Some(s) = secrets(app).ok().and_then(|s| s.session) else {
        return;
    };
    if !s.stale(clock().0) {
        return;
    }
    match signed(app) {
        Ok(_) => {
            attach(app);
            if unlocked(app) {
                super::start_tools(app);
                super::rescan(app)
            }
            changed(app, |_| {});
        }
        Err(Failure::Login) => fail(app, &Failure::Login),
        Err(_) => {
            if s.expires_at <= clock().0 {
                changed(app, |_| {})
            }
        }
    }
}

fn channel(value: &serde_json::Value) -> Result<Channel> {
    value["channel"]
        .as_str()
        .and_then(Channel::parse)
        .ok_or_else(|| tr("Choose where to post.").into())
}

/// Takes an idea off the waiting list once the service has the post, and puts
/// it back (`post` is None) when a scheduled post is called off.
fn sent(app: &AppHandle, reference: &str, post: Option<&str>) {
    let mut parts = reference.split(':');
    let (Some(project), Some(slot), Some(idea)) = (
        parts.next().and_then(|p| p.parse::<u64>().ok()),
        parts.next(),
        parts.next(),
    ) else {
        return;
    };
    let place = if slot == "0" { "x" } else { "threads" };
    let _ = access(app, |rt| {
        if let Some(f) = rt.store.folders.iter_mut().find(|f| f.id == project) {
            match post {
                Some(post) => f.sent_as(idea, place, post, clock().0),
                None => f.unsent(idea, place),
            };
            persist(rt)
        }
        Ok(())
    });
    let _ = app.emit(REFRESH, "change");
}

/// The stored draft the person approved, checked again here.
fn draft(app: &AppHandle, value: &serde_json::Value) -> Result<(u64, Channel, String, String)> {
    let project = value["project"].as_u64().ok_or(tr("Choose a project."))?;
    let channel = channel(value)?;
    let view = report(app)?;
    let p = view
        .projects
        .iter()
        .find(|p| p.id == project)
        .ok_or(tr("Choose a project."))?;
    let d = &p.drafts[channel.slot()];
    require(!d.text.trim().is_empty(), tr("There's nothing to post."))?;
    if let Some(problem) = d.problem {
        return Err(problem.into());
    }
    require(
        value["rev"].as_u64() == Some(d.rev as u64),
        tr("The post changed. Check it again before posting."),
    )?;
    Ok((project, channel, d.text.clone(), p.idea.clone()))
}

fn parse(value: Option<&str>) -> Result<serde_json::Value> {
    parse_within(value, 16_384)
}

fn parse_within(value: Option<&str>, most: usize) -> Result<serde_json::Value> {
    let raw = value
        .filter(|v| v.len() <= most)
        .ok_or(tr("That request isn't valid."))?;
    serde_json::from_str(raw).map_err(|_| tr("That request isn't valid.").into())
}

/// One of the account, SNS or sync operations. Returns `None` when the
/// operation is not one of them.
pub async fn act(
    app: &AppHandle,
    operation: &str,
    value: Option<String>,
) -> Option<Result<serde_json::Value>> {
    let smoke = app.state::<Shell>().smoke;
    let null = serde_json::Value::Null;
    let blocked = || -> Result<()> {
        require(
            !smoke,
            tr("The sample doesn't connect to an account, X or Threads."),
        )
    };
    Some(match operation {
        "studioSave" => studio_save(app, value.as_deref().unwrap_or_default()),
        "team" => super::teams::act(app, value).await,
        "assistant" => super::assistant::act(app, value).await,
        "near" => super::near::act(app, value).await,
        "phoneBoard" => super::teams::pictures(app, value).await,
        "phoneApps" => super::phone::act(app, value).await,
        "account" => Ok(serde_json::to_value(view(app)).unwrap_or(null)),
        "intent" => (|| {
            require(!smoke, tr("The sample doesn't open the browser."))?;
            // The text on screen, which may be newer than the saved draft. It
            // passes the same length and privacy check that guards copying.
            let request = parse(value.as_deref())?;
            let channel = channel(&request)?;
            let text = request["text"].as_str().unwrap_or_default();
            if let Some(problem) = buddy::rules::problem(text, channel.slot()) {
                return Err(problem.into());
            }
            let url = social::intent(channel, text);
            require(social::intent_ok(&url), tr("That address can't be opened."))?;
            browser::open_account(&url).map_err(|_| tr("Couldn't open the browser."))?;
            Ok(null)
        })(),
        "seek" => (|| {
            require(!smoke, tr("The sample doesn't open the browser."))?;
            let request = parse(value.as_deref())?;
            let word = |key: &str| request[key].as_str().unwrap_or_default();
            let words = word("words");
            // What is searched for is seen by the place.
            require(
                words.is_empty() || buddy::story::fit_to_show(words),
                tr("Keep private details out of the search."),
            )?;
            let url = social::page(word("place"), word("to"), words)
                .ok_or(tr("That address can't be opened."))?;
            browser::open_account(&url).map_err(|_| tr("Couldn't open the browser."))?;
            Ok(null)
        })(),
        "number" => {
            if let Err(e) = blocked() {
                return Some(Err(e));
            }
            let app = app.clone();
            tauri::async_runtime::spawn_blocking(move || number(&app))
                .await
                .unwrap_or_else(|_| Err(tr("Try again in a moment.").into()))
                .map(|()| null)
        }
        "login" => (|| {
            blocked()?;
            let config = online(app)
                .config
                .clone()
                .ok_or(tr("Sign-in isn't available in this build."))?;
            let provider = value
                .as_deref()
                .and_then(Provider::parse)
                .ok_or(tr("Choose how to sign in."))?;
            drop_number(app);
            secrets(app)?;
            Ok(serde_json::json!(login(app, config, provider)?))
        })(),
        "loginStop" => {
            online(app).stop_login.store(true, Ordering::Release);
            Ok(null)
        }
        "logout" => (|| {
            let state = online(app);
            state.number.fetch_add(1, Ordering::AcqRel);
            super::assistant::stop_waiting();
            let _guard = state
                .refresh_lock
                .lock()
                .map_err(|_| tr("Try again in a moment."))?;
            state.stop_link.store(true, Ordering::Release);
            let mut s = secrets(app)?;
            let old = s.session.take();
            let device = std::mem::take(&mut s.device);
            save(app, &Secrets::default())?;
            if let Ok(mut p) = online(app).pending.lock() {
                p.clear()
            }
            changed(app, |v| *v = SocialView::default());
            // This computer stops syncing and the session ends on the server.
            // Local data is already gone whether or not these answers arrive.
            if let (Some(config), Some(session)) = (online(app).config.clone(), old) {
                std::thread::spawn(move || {
                    if !device.is_empty() {
                        let _ = Api::new(&config, &session.access, &device).forget(&device);
                    }
                    account::logout(&config, &session)
                });
            }
            Ok(null)
        })(),
        "snsRefresh" => (|| {
            blocked()?;
            spawn(app, refresh_lists);
            Ok(null)
        })(),
        "snsLink" => (|| {
            blocked()?;
            let channel = value
                .as_deref()
                .and_then(Channel::parse)
                .ok_or(tr("Choose what to connect."))?;
            let o = online(app);
            o.stop_link.store(false, Ordering::Release);
            changed(app, |v| v.linking = channel.name().into());
            spawn(app, move |app, api| {
                let link = api.link(channel)?;
                browser::open_account(&link.url)
                    .map_err(|_| Failure::Refused(tr("Couldn't open the browser.").into()))?;
                let stop = || app.state::<Online>().stop_link.load(Ordering::Acquire);
                let done = social::follow(api, &link, social::LINK_WAIT, std::thread::sleep, stop)?;
                changed(app, |v| {
                    v.linking.clear();
                    v.message = match done.handle.as_str() {
                        "" => tr("Account connected.").into(),
                        h => trf("Connected @{handle}.", &[("handle", h)]),
                    };
                });
                refresh_lists(app, api)
            });
            Ok(null)
        })(),
        "snsLinkStop" => {
            online(app).stop_link.store(true, Ordering::Release);
            changed(app, |v| v.linking.clear());
            Ok(null)
        }
        "snsUnlink" => (|| {
            let channel = value
                .as_deref()
                .and_then(Channel::parse)
                .ok_or(tr("Choose what to disconnect."))?;
            spawn(app, move |app, api| {
                api.unlink(channel)?;
                changed(app, |v| v.message = tr("Disconnected.").into());
                refresh_lists(app, api)
            });
            Ok(null)
        })(),
        "snsPublish" => (|| {
            blocked()?;
            let request = parse_within(value.as_deref(), 16_384 + social::Picture::MOST)?;
            require(request["approved"] == true, tr("Review the post first."))?;
            let (project, channel, text, idea) = draft(app, &request)?;
            let picture = match request.get("picture").filter(|p| !p.is_null()) {
                Some(p) => Some(social::Picture::new(
                    p["png"].as_str().unwrap_or_default(),
                    p["alt"].as_str().unwrap_or_default(),
                )?),
                None => None,
            };
            // The words on the picture are public too.
            if picture
                .as_ref()
                .is_some_and(|p| buddy::rules::problem(&p.alt, channel.slot()).is_some())
            {
                return Err(tr("Remove private paths and sensitive details.").into());
            }
            let reference = format!("{project}:{}:{idea}", channel.slot());
            let at = request["at"].as_i64().filter(|t| *t > 0);
            if let Some(t) = at {
                let now = clock().0;
                require(
                    t > now + 60 && t < now + 60 * 86_400,
                    tr("Pick a time within the next 60 days."),
                )?;
            }
            let key = format!(
                "{reference}:{}:{}:{}:{}",
                channel.name(),
                hex::encode(Sha256::digest(text.as_bytes())),
                at.unwrap_or(0),
                picture.as_ref().map(|p| p.alt.as_str()).unwrap_or_default()
            );
            let new = Publish::new(channel, &text, &reference, at).with(picture);
            let post = same(app, key, new)?;
            changed(app, |v| v.sending = format!("{project}:{}", channel.slot()));
            spawn(app, move |app, api| {
                let done = api.publish(&post)?;
                // The network turned it down: the idea keeps waiting, and the
                // next approval is a new request.
                if done.counts() {
                    sent(app, &post.draft_ref, Some(&done.id));
                }
                forget(app, &post.request_id);
                changed(app, |v| {
                    v.sending.clear();
                    v.message = if !done.counts() {
                        tr("It wasn't posted. This week shows why.").into()
                    } else if done.state == "scheduled" {
                        tr("Scheduled. You can see it in “What went out”.").into()
                    } else {
                        tr("Post requested. You can see the result in “What went out”.").into()
                    };
                    v.posts.retain(|p| p.id != done.id);
                    v.posts.insert(0, done);
                });
                Ok(())
            });
            Ok(null)
        })(),
        "snsCancel" => (|| {
            blocked()?;
            let id = value
                .filter(|v| {
                    (1..=64).contains(&v.len())
                        && v.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                })
                .ok_or(tr("Choose a scheduled post."))?;
            spawn(app, move |app, api| {
                let post = api.cancel(&id)?;
                sent(app, &post.draft_ref, None);
                changed(app, |v| {
                    v.message = tr("Scheduled post canceled.").into();
                    if let Some(p) = v.posts.iter_mut().find(|p| p.id == post.id) {
                        *p = post
                    }
                });
                Ok(())
            });
            Ok(null)
        })(),
        "snsClaim" => {
            if let Err(e) = blocked() {
                return Some(Err(e));
            }
            let handle = app.clone();
            let got = tauri::async_runtime::spawn_blocking(move || {
                signed(&handle).and_then(|(config, s)| {
                    let access = s
                        .session
                        .as_ref()
                        .map(|x| x.access.clone())
                        .unwrap_or_default();
                    Api::new(&config, &access, &s.device).claim()
                })
            })
            .await;
            match got {
                Ok(Ok(claim)) => Ok(serde_json::to_value(claim).unwrap_or(null)),
                Ok(Err(f)) => {
                    let message = f.message();
                    fail(app, &f);
                    Err(message)
                }
                Err(_) => Err(tr("Couldn't get a code.").into()),
            }
        }
        _ => return None,
    })
}

/// Shows six digits and waits in the background for a phone to take them.
fn number(app: &AppHandle) -> Result<()> {
    let o = online(app);
    let config = o
        .config
        .clone()
        .filter(|_| !app.state::<Shell>().memory)
        .ok_or(tr("Sign-in isn't available in this build."))?;
    require(
        !o.view.lock().map(|v| v.account.waiting).unwrap_or(true)
            && secrets(app)?
                .session
                .is_none_or(|s| s.expires_at <= clock().0),
        tr("Try again in a moment."),
    )?;
    // Whoever asks last is the one that counts.
    let turn = o.number.fetch_add(1, Ordering::AcqRel) + 1;
    let until = clock().0 + account::NUMBER.as_secs() as i64;
    let number = account::Number::ask(&config, std::env::consts::OS).map_err(|f| f.message())?;
    if o.number.load(Ordering::Acquire) != turn {
        return Ok(());
    }
    changed(app, |v| {
        v.number = Some(SignNumber {
            code: number.code.clone(),
            until,
        })
    });
    let app = app.clone();
    std::thread::spawn(move || follow_number(&app, &config, &number, turn));
    Ok(())
}

fn follow_number(app: &AppHandle, config: &Config, number: &account::Number, turn: u64) {
    let o = online(app);
    let ours = || o.number.load(Ordering::Acquire) == turn;
    let session = loop {
        std::thread::sleep(NUMBER_ASK);
        if !ours() {
            return;
        }
        match number.take(config, clock().0) {
            Ok(Taken::In(session)) => break Some(session),
            Ok(Taken::Waiting) | Err(Failure::Offline | Failure::Refused(_)) if number.live() => {}
            _ => break None,
        }
    };
    let Some(session) = session else {
        if ours() {
            changed(app, |v| {
                if let Some(n) = v.number.as_mut().filter(|n| n.code == number.code) {
                    n.until = 0
                }
            })
        }
        return;
    };
    // Another way in was chosen while the phone answered: this one is not kept.
    if o.number
        .compare_exchange(turn, turn + 1, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        account::logout(config, &session);
        return;
    }
    let kept = secrets(app).and_then(|mut s| {
        s.session = Some((*session).clone());
        save(app, &s)
    });
    changed(app, |v| v.number = None);
    match kept {
        Ok(()) => after_login(app),
        Err(e) => {
            account::logout(config, &session);
            fail(app, &Failure::Refused(e.to_string()))
        }
    }
}

/// Signing in another way ends the wait for the phone.
fn drop_number(app: &AppHandle) {
    let o = online(app);
    o.number.fetch_add(1, Ordering::AcqRel);
    if o.view.lock().is_ok_and(|v| v.number.is_some()) {
        changed(app, |v| v.number = None)
    }
}

fn after_login(app: &AppHandle) {
    attach(app);
    if unlocked(app) {
        super::start_tools(app);
        super::greet(app);
        super::rescan(app)
    }
    changed(app, |v| {
        v.server = "ok".into();
        v.message = tr("Signed in.").into()
    });
    if !unlocked(app) {
        return;
    }
    spawn(app, |app, api| {
        register(app, api)?;
        refresh_lists(app, api)
    });
}

/// Answers with the browser's name when it is not the default one.
fn login(app: &AppHandle, config: Config, provider: Provider) -> Result<Option<&'static str>> {
    let o = online(app);
    require(
        !o.view.lock().map(|v| v.account.waiting).unwrap_or(true),
        tr("Waiting for you to sign in in the browser."),
    )?;
    o.stop_login.store(false, Ordering::Release);
    let pkce = account::Pkce::new();
    let state = account::state();
    let listener = account::listen(state.clone())
        .map_err(|_| tr("Couldn't get ready for the sign-in response."))?;
    let url = account::authorize(&config, provider, listener.port(), &state, &pkce.challenge);
    let other = browser::open_account(&url).map_err(|_| tr("Couldn't open the browser."))?;
    changed(app, |v| v.account.waiting = true);
    let app = app.clone();
    std::thread::spawn(move || {
        let stop = || app.state::<Online>().stop_login.load(Ordering::Acquire);
        let outcome = listener
            .wait(account::WAIT, stop)
            .map_err(Failure::Refused)
            .and_then(|code| account::exchange(&config, &code, &pkce.verifier, clock().0));
        changed(&app, |v| v.account.waiting = false);
        match outcome.and_then(|session| {
            let mut s = secrets(&app).map_err(Failure::Refused)?;
            s.session = Some(session);
            save(&app, &s).map_err(Failure::Refused)
        }) {
            Ok(()) => {
                after_login(&app);
            }
            Err(f) => {
                let f = if f == Failure::Login {
                    Failure::Refused(tr("Couldn't finish signing in. Try again.").into())
                } else {
                    f
                };
                fail(&app, &f)
            }
        }
    });
    Ok(other)
}

/// Gives this computer a device id once, for sync.
fn register(app: &AppHandle, api: &Api) -> std::result::Result<(), Failure> {
    let mut s = secrets(app).map_err(Failure::Refused)?;
    if !s.device.is_empty() {
        return Ok(());
    }
    let platform = match std::env::consts::OS {
        "macos" => "macos",
        "windows" => "windows",
        _ => return Ok(()),
    };
    // A plain label, not the computer's own name.
    let name = if platform == "macos" { "Mac" } else { "PC" };
    s.device = api.register(name, platform)?;
    save(app, &s).map_err(Failure::Refused)
}

/// Hands the service what is open now: when it changed, when a wait became
/// old enough to tell the person, and otherwise as often as the summary
/// itself promises. Only while someone is signed in on a registered
/// computer. A paused app says once that it stopped looking, and then
/// nothing. Called from the watcher every few seconds, so everything that
/// costs runs on its own thread and never twice at once.
pub fn now(app: &AppHandle, open: buddy::snapshot::Open, ripe: usize) {
    let o = online(app);
    if o.config.is_none() || app.state::<Shell>().smoke {
        return;
    }
    let at = clock().0;
    if at < o.now_hold.load(Ordering::Acquire) || o.now_busy.load(Ordering::Acquire) {
        return;
    }
    let Ok(bytes) = serde_json::to_vec(&(&open, ripe)) else {
        return;
    };
    let hash = hex::encode(Sha256::digest(&bytes));
    let same = o.now_sent.lock().map(|h| *h == hash).unwrap_or(false);
    let beat = i64::from(open.beat);
    if same && (!open.watching || at - o.now_at.load(Ordering::Acquire) < beat) {
        return;
    }
    if o.now_busy.swap(true, Ordering::AcqRel) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let o = online(&app);
        let hold = send_now(&app, &open);
        if hold == NOW_GAP {
            if let Ok(mut h) = o.now_sent.lock() {
                *h = hash
            }
            o.now_at.store(at, Ordering::Release);
        }
        o.now_hold.store(clock().0 + hold, Ordering::Release);
        o.now_busy.store(false, Ordering::Release);
    });
}

/// Sends one summary. Returns how long to wait before the next try:
/// `NOW_GAP` when the service took it.
fn send_now(app: &AppHandle, open: &buddy::snapshot::Open) -> i64 {
    let o = online(app);
    let Ok(s) = secrets(app) else {
        return NOW_AGAIN;
    };
    if !unlocked(app) || s.session.is_none() || s.device.is_empty() {
        return NOW_AGAIN;
    }
    let Ok((config, s)) = signed(app) else {
        // The sync tick finds a session that ran out and says so.
        return NOW_AGAIN;
    };
    let access = s
        .session
        .as_ref()
        .map(|x| x.access.clone())
        .unwrap_or_default();
    let api = Api::new(&config, &access, &s.device);
    if o.now_ready.load(Ordering::Acquire) <= 0 || o.now_finding.load(Ordering::Acquire) == 0 {
        match api.record_version(&s.device) {
            Ok((version, finding)) if version > 0 => {
                o.now_ready.store(version, Ordering::Release);
                o.now_finding
                    .store(if finding { 1 } else { -1 }, Ordering::Release);
            }
            Ok(_) => {
                o.now_ready.store(-1, Ordering::Release);
                return NOW_ASK;
            }
            Err(_) => return NOW_AGAIN,
        }
    }
    let mut open = open.clone();
    if o.now_finding.load(Ordering::Acquire) != 1 {
        open.finding = None;
    }
    match api.now(&s.device, &open) {
        Ok([apps, contents]) => {
            if apps > 0 {
                super::phone::fetch(app, &api, &s.device);
            }
            if contents > 0 {
                super::carry::tick(app, true);
            }
            NOW_GAP
        }
        // A project the service has not been given yet: the sync summary
        // goes first, and this follows on a later try. A service that went
        // back to an earlier version is asked again what it takes.
        Err(_) => {
            o.now_finding.store(0, Ordering::Release);
            NOW_AGAIN
        }
    }
}

/// Tells the phone, and hands over the dated alerts to ring while this
/// computer is off. False when the service cannot take them yet. Blocks, so
/// it is called off the main thread. `trial` is the person seeing how one
/// arrives, which counts for nothing.
pub fn bells(
    app: &AppHandle,
    ring: &[Ring],
    coming: Option<&[Coming]>,
    trial: bool,
) -> Result<bool> {
    let unready = || tr("Sign in to open your workspace.").to_owned();
    require(!app.state::<Shell>().smoke && unlocked(app), &unready())?;
    let (config, s) = signed(app).map_err(|_| unready())?;
    let token = s.session.as_ref().map(|x| x.access.clone());
    require(!s.device.is_empty(), &unready())?;
    let api = Api::new(&config, token.as_deref().unwrap_or_default(), &s.device);
    // The service refuses what looks like a key or a folder of this computer.
    let home = access(app, |rt| Ok(rt.home.clone()))?;
    let row = |own: &str, alert: &str, name: &str, text: &str| serde_json::json!({"own": own, "alert": alert, "name": buddy::mask::mask(name, &home), "text": buddy::mask::mask(text, &home)});
    let ring: Vec<Value> = ring
        .iter()
        .map(|r| row(&r.own, &r.alert, &r.name, &r.text))
        .collect();
    let mut body = serde_json::json!({ "ring": ring, "trial": trial });
    if let Some(coming) = coming {
        body["coming"] = coming
            .iter()
            .map(|c| {
                let mut v = row(&c.own, &c.alert, &c.name, &c.text);
                v["at"] = c.at.into();
                v
            })
            .collect()
    }
    api.bells(&s.device, &body)
        .map_err(|_| tr("Couldn't reach your phone. Try again.").to_owned())
}

/// Uploads the week of each product when it changed or every few minutes, and
/// takes what the person said on the phone. Goes after the summary, because
/// the service takes a week only for a project it knows.
fn tick_weeks(app: &AppHandle, view: &Report) {
    let o = online(app);
    let now = clock().0;
    if now < o.weeks_hold.load(Ordering::Acquire) {
        return;
    }
    let Ok((offset, done)) = access(app, |rt| Ok((rt.store.offset, rt.store.marked.clone())))
    else {
        return;
    };
    let mut upload = buddy::weeks::upload(view, offset);
    let Ok(bytes) = serde_json::to_vec(&upload.weeks) else {
        return;
    };
    let hash = hex::encode(Sha256::digest(&bytes));
    let same = o.weeks_sent.lock().map(|h| *h == hash).unwrap_or(false);
    if same && done.is_empty() && now - o.weeks_at.load(Ordering::Acquire) < SYNC_EVERY {
        return;
    }
    upload.done = done;
    let outcome = signed(app).and_then(|(config, s)| {
        let access = s
            .session
            .as_ref()
            .map(|x| x.access.clone())
            .unwrap_or_default();
        Api::new(&config, &access, &s.device).weeks(&s.device, &upload)
    });
    match outcome {
        Ok(Some(marks)) => {
            if let Ok(mut h) = o.weeks_sent.lock() {
                *h = hash
            }
            o.weeks_at.store(now, Ordering::Release);
            let changed = access(app, |rt| {
                rt.store.unmark(&upload.done);
                let changed = rt.store.marks(&marks, now);
                if changed || !upload.done.is_empty() {
                    persist(rt)
                }
                Ok(changed)
            })
            .unwrap_or(false);
            if changed {
                let _ = app.emit(REFRESH, "phone");
            }
        }
        // A service without weeks is asked again later.
        Ok(None) => o.weeks_hold.store(now + NOW_ASK, Ordering::Release),
        // The summary's own upload says when a sign-in ran out.
        Err(_) => o.weeks_hold.store(now + NOW_AGAIN, Ordering::Release),
    }
}

/// Uploads the sync summary when it changed or every few minutes, while
/// signed in, registered and not paused. Called from the background loop.
pub fn tick(app: &AppHandle) {
    let o = online(app);
    if o.config.is_none() || app.state::<Shell>().smoke {
        return;
    }
    let Ok(s) = secrets(app) else { return };
    if !unlocked(app) || s.session.is_none() || s.device.is_empty() {
        return;
    }
    let Ok(view) = report(app) else { return };
    if view.settings.paused {
        return;
    }
    if tick_summary(app, &view) {
        tick_weeks(app, &view);
        super::carry::tick(app, false)
    }
    if super::carry::ask_again(app) {
        let _ = with_api(app, |api, _| refresh_lists(app, api));
    }
}
/// Sends what is synced from here right away, for a request that needs it
/// there. A paused app sends nothing.
pub(super) fn sync_now(app: &AppHandle) {
    if let Some(view) = report(app).ok().filter(|v| !v.settings.paused) {
        tick_summary(app, &view);
    }
}
/// True while the service holds a summary of what is on this computer.
fn tick_summary(app: &AppHandle, view: &Report) -> bool {
    let o = online(app);
    let snap = if o.now_ready.load(Ordering::Acquire) == 3 {
        buddy::snapshot::studio_snapshot(view)
    } else if o.now_ready.load(Ordering::Acquire) == 2 {
        buddy::snapshot::linked_snapshot(view)
    } else {
        buddy::snapshot::snapshot(view)
    };
    let Ok(bytes) = serde_json::to_vec(&snap) else {
        return false;
    };
    let hash = hex::encode(Sha256::digest(&bytes));
    let now = clock().0;
    let same = o.synced.lock().map(|h| *h == hash).unwrap_or(false);
    if same && now - o.synced_at.load(Ordering::Acquire) < SYNC_EVERY {
        return true;
    }
    let outcome = signed(app).and_then(|(config, s)| {
        let access = s
            .session
            .as_ref()
            .map(|x| x.access.clone())
            .unwrap_or_default();
        Api::new(&config, &access, &s.device).snapshot(&s.device, &snap)
    });
    match outcome {
        Ok(()) => {
            if let Ok(mut h) = o.synced.lock() {
                *h = hash
            }
            o.synced_at.store(now, Ordering::Release);
            true
        }
        Err(Failure::Login) => {
            fail(app, &Failure::Login);
            false
        }
        // A missed upload is tried again on the next tick.
        Err(_) => {
            o.synced_at.store(now, Ordering::Release);
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use social::SnsAccount;
    #[test]
    fn only_a_build_without_the_service_opens_without_an_account() {
        assert!(opens_alone(false, false, ""));
        // The official app asks who it is, whatever is in the store.
        assert!(!opens_alone(true, false, ""));
        // A store somebody signed in to stays theirs in any build.
        assert!(!opens_alone(false, false, "a1b2"));
        assert!(!opens_alone(false, true, ""));
    }
    #[test]
    fn generation_changes_do_not_inherit_preferences() {
        let mut account = SnsAccount {
            channel: Channel::Threads,
            state: "linked".into(),
            handle: "same".into(),
            linked_at: 0,
            binding: String::new(),
            daily_limit: 0,
            used_today: 0,
            media: false,
        };
        assert_eq!(scope_key(&account), None);
        account.linked_at = 1;
        let fallback = scope_key(&account);
        account.linked_at = 2;
        assert_ne!(fallback, scope_key(&account));
        account.binding = "1".repeat(32);
        let first = scope_key(&account);
        account.binding = "2".repeat(32);
        assert_ne!(first, scope_key(&account));
        account.binding = "1".repeat(32);
        account.channel = Channel::X;
        assert_ne!(first, scope_key(&account));
        account.state = "needs_reconnect".into();
        assert_eq!(scope_key(&account), None);
    }
}
