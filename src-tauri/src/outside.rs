//! Checks on GitHub, deploys on Vercel and stars, for the pages that show
//! them. They are asked through the person's own `gh` and `vercel`, the way
//! the person would type it, and only about projects they chose. The app has
//! no token for either and never looks into the files the two keep a sign-in
//! in. Of an answer only the few facts below are kept, never the answer.
use crate::writer;
use buddy::readings::{Reach, Shipped, Starred, Went, What};
use regex::Regex;
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc, LazyLock, Mutex,
    },
    time::{Duration, Instant},
};

/// Vercel's program tries for about 15 seconds before it gives up without a
/// connection.
const LIMIT: Duration = Duration::from_secs(25);
/// More than this is not an answer to what is asked here.
const MOST: usize = 2 << 20;
/// How many programs run at once.
const HANDS: usize = 4;
/// How many runs of a repository are looked at for the newest commit.
const RUNS: &str = "20";
/// The most sites of one repository.
const SITES: usize = 6;
/// Without a connection the last answer is shown for this long.
const STALE: i64 = 30 * 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Service {
    GitHub,
    Vercel,
}
/// The person's own programs, where they are installed.
#[derive(Clone, Debug, Default)]
pub struct Programs {
    pub gh: Option<PathBuf>,
    pub vercel: Option<PathBuf>,
    /// Where they find what they start themselves: `vercel` needs `node`,
    /// and the app does not get the terminal's PATH.
    pub dirs: Vec<PathBuf>,
}
impl Programs {
    pub fn find(home: &Path, path: Option<&str>) -> Self {
        let find = |name| {
            writer::program(name, home, path).or_else(|| {
                // Where the installers put them that the writers do not use.
                let more = [
                    home.join("Library/pnpm"),
                    home.join(".local/share/pnpm"),
                    home.join(".local/share/mise/shims"),
                    home.join(".asdf/shims"),
                    "/opt/local/bin".into(),
                ];
                more.iter()
                    .map(|dir| dir.join(name))
                    .find(|p| cfg!(unix) && p.is_file())
            })
        };
        Self {
            gh: find("gh"),
            vercel: find("vercel"),
            dirs: writer::folders(home, path),
        }
    }
}

// ---- what belongs to a project ---------------------------------------------

/// A site on Vercel, from the file its program leaves in a linked folder.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Site {
    pub name: String,
    /// What the program is asked for: the site's own id.
    pub id: String,
    pub team: String,
}
/// A chosen project, and where its code and its sites live.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Home {
    pub project: u64,
    /// Owner and name on GitHub.
    pub repo: Option<(String, String)>,
    /// It has checks that run by themselves.
    pub checks: bool,
    pub sites: Vec<Site>,
}
/// Becomes a word on a command line, so nothing but these letters.
fn word(text: &str) -> bool {
    let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.');
    (1..=100).contains(&text.len()) && text.chars().all(plain) && !text.starts_with(['-', '.'])
}
/// The owner and name in an address on github.com. Any other server is not
/// asked, and nobody else is told its name.
pub fn github(url: &str) -> Option<(String, String)> {
    static ADDRESS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?i)^(?:(?:https?|ssh|git)://(?:[^/@\s]*@)?(?:www\.|ssh\.)?github\.com(?::\d+)?/|(?:[^/@\s]+@)?github\.com(?:-[\w.-]+)?:/?)([^/\s]+)/([^/\s]+?)(?:\.git)?/?$",
        )
        .expect("a fixed address")
    });
    let found = ADDRESS.captures(url.trim())?;
    let (owner, name) = (found[1].to_owned(), found[2].to_owned());
    // A name may begin with a dot, as ".github" does.
    let fits = word(&owner) && word(name.trim_start_matches('.'));
    fits.then_some((owner, name))
}
#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Link {
    id: Option<String>,
    project_id: Option<String>,
    project_name: Option<String>,
    name: Option<String>,
    org_id: Option<String>,
    projects: Vec<Link>,
}
/// The sites a folder is linked to: one, or several for a repository that
/// holds more than one.
pub fn sites(root: &Path) -> Vec<Site> {
    let read = |name: &str| -> Option<Link> {
        let path = root.join(".vercel").join(name);
        // A repository can put a link here to something that never ends.
        let small = path
            .metadata()
            .is_ok_and(|m| m.is_file() && m.len() < 256 * 1024);
        let text = small
            .then(|| std::fs::read_to_string(path).ok())
            .flatten()?;
        serde_json::from_str(&text).ok()
    };
    let folder = root.file_name().map(|n| n.to_string_lossy().into_owned());
    let mut out: Vec<Site> = Vec::new();
    for link in [read("project.json"), read("repo.json")]
        .into_iter()
        .flatten()
    {
        let team = link.org_id.clone();
        let own = Link {
            projects: Vec::new(),
            ..link
        };
        for one in link.projects.into_iter().chain([own]) {
            let Some(id) = one.project_id.or(one.id).filter(|id| word(id)) else {
                continue;
            };
            if out.len() == SITES || out.iter().any(|s| s.id == id) {
                continue;
            }
            let name = one.project_name.or(one.name).filter(|n| word(n));
            let team = one.org_id.or_else(|| team.clone()).unwrap_or_default();
            out.push(Site {
                name: name.or_else(|| folder.clone()).unwrap_or_default(),
                id,
                // A person's own account is where the program looks anyway.
                team: if team.starts_with("team_") && word(&team) {
                    team
                } else {
                    String::new()
                },
            })
        }
    }
    out
}

// ---- asking ------------------------------------------------------------------

/// How a program answered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Said {
    /// Its exit code, what it printed, and what it said about a fault.
    Done(i32, String, String),
    /// It is not installed or did not start.
    Missing,
    /// It did not answer in time, or the app stopped waiting.
    Late,
}
/// Runs one of the programs with these words.
pub type Run<'a> = dyn Fn(Service, &[&str]) -> Said + Sync + 'a;

/// What the programs need to find themselves, their settings and the network.
/// Everything else stays behind: `vercel` begins to sign in by itself when it
/// believes a coding agent started it, and a token in here is not the sign-in
/// the person sees in their programs.
const KEPT: [&str; 34] = [
    "HOME",
    "USER",
    "LOGNAME",
    "LANG",
    "TMPDIR",
    "TEMP",
    "TMP",
    "USERPROFILE",
    "HOMEDRIVE",
    "HOMEPATH",
    "SystemRoot",
    "SystemDrive",
    "WINDIR",
    "ComSpec",
    "PATHEXT",
    "APPDATA",
    "LOCALAPPDATA",
    "PROGRAMDATA",
    "ProgramFiles",
    "XDG_CONFIG_HOME",
    "XDG_DATA_HOME",
    "XDG_STATE_HOME",
    "XDG_CACHE_HOME",
    "GH_CONFIG_DIR",
    "HTTP_PROXY",
    "HTTPS_PROXY",
    "NO_PROXY",
    "http_proxy",
    "https_proxy",
    "no_proxy",
    "SSL_CERT_FILE",
    "SSL_CERT_DIR",
    "NODE_EXTRA_CA_CERTS",
    "DBUS_SESSION_BUS_ADDRESS",
];
/// Starts a program without a shell, a terminal or a window, and waits for it
/// no longer than `limit` or until `stop`.
pub fn run(
    program: Option<&Path>,
    args: &[&str],
    dirs: &[PathBuf],
    limit: Duration,
    stop: &(dyn Fn() -> bool + Sync),
) -> Said {
    let Some(program) = program else {
        return Said::Missing;
    };
    let mut cmd = Command::new(program);
    cmd.env_clear();
    for key in KEPT {
        if let Some(value) = std::env::var_os(key) {
            cmd.env(key, value);
        }
    }
    // One installed with npm starts `node` from its own folder.
    let own = program.parent().into_iter();
    let dirs = own.chain(dirs.iter().map(PathBuf::as_path));
    if let Ok(joined) = std::env::join_paths(dirs) {
        cmd.env("PATH", joined);
    }
    cmd.args(args)
        .current_dir(std::env::temp_dir())
        .env("NO_COLOR", "1")
        .env("GH_PROMPT_DISABLED", "1")
        .env("GH_NO_UPDATE_NOTIFIER", "1")
        .env("GH_NO_EXTENSION_UPDATE_NOTIFIER", "1")
        .env("NO_UPDATE_NOTIFIER", "1")
        .env("VERCEL_TELEMETRY_DISABLED", "1")
        .env("DO_NOT_TRACK", "1")
        // Without this `vercel` opens a page in the browser by itself when a
        // team wants the person to sign in again.
        .env("CI", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // No console window beside the app.
        cmd.creation_flags(0x0800_0000);
    }
    let Ok(mut child) = cmd.spawn() else {
        return Said::Missing;
    };
    type Heard = (Arc<Mutex<Vec<u8>>>, std::sync::mpsc::Receiver<()>);
    fn listen(mut pipe: impl Read + Send + 'static) -> Heard {
        let (say, ended) = std::sync::mpsc::channel();
        let heard = Arc::new(Mutex::new(Vec::new()));
        let all = heard.clone();
        std::thread::spawn(move || {
            let mut part = [0; 16 * 1024];
            while let Ok(n @ 1..) = pipe.read(&mut part) {
                // Past the most it is only kept from standing still.
                if let Ok(mut all) = all.lock() {
                    let room = (MOST - all.len()).min(n);
                    all.extend_from_slice(&part[..room])
                }
            }
            let _ = say.send(());
        });
        (heard, ended)
    }
    let (Some(out), Some(err)) = (child.stdout.take(), child.stderr.take()) else {
        return Said::Missing;
    };
    let (out, err) = (listen(out), listen(err));
    // It would wait for minutes, and nobody signs in from here.
    let asks = || {
        let said = err.0.lock().map(|b| b.clone()).unwrap_or_default();
        Some(String::from_utf8_lossy(&said).into_owned()).filter(|s| s.contains(AGAIN))
    };
    let started = Instant::now();
    let mut turn = 0;
    let status = loop {
        turn += 1;
        match child.try_wait() {
            Ok(Some(status)) => break status,
            // Whether to stop is asked less often: the answer takes a look at
            // what the whole app shares.
            Ok(None)
                if started.elapsed() < limit && (turn % 8 != 0 || !stop() && asks().is_none()) =>
            {
                std::thread::sleep(Duration::from_millis(40))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return asks().map_or(Said::Late, |why| Said::Done(-1, String::new(), why));
            }
        }
    };
    // Something it left running may hold the pipes open. That is not waited
    // for, and what it said itself is there by then.
    let until = Instant::now() + Duration::from_secs(2);
    let rest = |(heard, ended): Heard| {
        let _ = ended.recv_timeout(until.saturating_duration_since(Instant::now()));
        let bytes = heard.lock().map(|b| b.clone()).unwrap_or_default();
        String::from_utf8_lossy(&bytes).into_owned()
    };
    Said::Done(status.code().unwrap_or(-1), rest(out), rest(err))
}

/// What `vercel` says when a team wants a sign-in of its own.
const AGAIN: &str = "must re-authenticate";
/// Whether that is about the one site only: it belongs to somebody else, or
/// to a team with a sign-in of its own.
fn alone(service: Service, said: &Said) -> bool {
    let about = |err: &str| err.contains(AGAIN) || err.to_lowercase().contains("not authorized");
    service == Service::Vercel && matches!(said, Said::Done(_, _, err) if about(err))
}
/// Why a program had nothing to say.
fn reach(service: Service, said: &Said) -> Reach {
    let (code, out, err) = match said {
        Said::Missing => return Reach::Signin,
        Said::Late => return Reach::Offline,
        // It is there, but what it runs on is not.
        Said::Done(126 | 127, ..) => return Reach::Signin,
        Said::Done(code, out, err) => (*code, out, err.to_lowercase()),
    };
    let any = |words: &[&str]| words.iter().any(|w| err.contains(w));
    let signed_out = match service {
        // It keeps a code of its own for this.
        Service::GitHub => code == 4 || any(&["http 401", "bad credentials", "gh auth login"]),
        Service::Vercel => any(&[
            "no existing credentials",
            "not authorized",
            AGAIN,
            // What it calls a sign-in that is no longer good.
            "access to the specified account",
            "token is not valid",
            "vercel login",
        ]),
    };
    if signed_out {
        return Reach::Signin;
    }
    let away = any(&[
        "error connecting",
        "dial tcp",
        "no such host",
        "timeout",
        "timed out",
        "tls handshake",
        "connection refused",
        "connection reset",
        "network is unreachable",
        "enotfound",
        "eai_again",
        "econnre",
        "etimedout",
        "fetch failed",
        "socket hang up",
        "getaddrinfo",
        // Not a missing connection, but just as soon over.
        "not able to load",
        "rate limit",
        "too many requests",
        "http 5",
    ]);
    // Without a connection `vercel` ends as if all went well and says nothing.
    let silent = service == Service::Vercel && code == 0 && out.trim().is_empty();
    if away || silent {
        Reach::Offline
    } else {
        Reach::None
    }
}
/// Once a program is not there, not signed in or not connected, the other
/// projects are not worth a try of their own.
#[derive(Default)]
struct Closed(Mutex<BTreeMap<u8, Reach>>);
impl Closed {
    fn ask(&self, run: &Run, service: Service, args: &[&str]) -> Result<String, Reach> {
        let key = service as u8;
        if let Some(why) = self.0.lock().ok().and_then(|c| c.get(&key).copied()) {
            return Err(why);
        }
        let said = run(service, args);
        if let Said::Done(0, out, _) = &said {
            if !out.trim().is_empty() {
                return Ok(out.clone());
            }
        }
        // With a team Vercel looks at the sign-in before the site and has other
        // words for that, so this is a site of a team the person has left.
        let left = matches!(&said, Said::Done(_, _, err) if service == Service::Vercel
            && err.to_lowercase().contains("not authorized"));
        if left && args.contains(&"--scope") {
            return Err(Reach::None);
        }
        let why = reach(service, &said);
        if matches!(why, Reach::Signin | Reach::Offline) && !alone(service, &said) {
            if let Ok(mut closed) = self.0.lock() {
                closed.insert(key, why);
            }
        }
        Err(why)
    }
}
/// Does each piece of work, a few at a time, and keeps their order.
fn each<T: Sync, R: Send>(work: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let next = AtomicUsize::new(0);
    let done = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..HANDS.min(work.len()) {
            scope.spawn(|| loop {
                let n = next.fetch_add(1, Ordering::Relaxed);
                let Some(one) = work.get(n) else { break };
                let result = f(one);
                if let Ok(mut done) = done.lock() {
                    done.push((n, result))
                }
            });
        }
    });
    let mut done = done.into_inner().unwrap_or_default();
    done.sort_by_key(|(n, _)| *n);
    done.into_iter().map(|(_, r)| r).collect()
}
/// The day of a moment, on the clock of this computer.
fn dated(at: i64, offset: i32) -> String {
    let there = jiff::Timestamp::from_second(at + i64::from(offset) * 60).ok();
    let day = there.filter(|_| at > 0).map(|t| t.to_string());
    day.unwrap_or_default().chars().take(10).collect()
}
fn epoch(text: &str) -> i64 {
    text.parse::<jiff::Timestamp>().map_or(0, |t| t.as_second())
}

// ---- checks and deploys --------------------------------------------------------

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Check {
    conclusion: Option<String>,
    status: Option<String>,
    created_at: Option<String>,
    head_sha: Option<String>,
    workflow_database_id: Option<u64>,
}
/// How the newest commit with checks stands. One push starts several, and one
/// that fails is what the person has to know.
fn checks(said: &str) -> Option<(Went, i64)> {
    let mut runs: Vec<Check> = serde_json::from_str(said).ok()?;
    let at = |c: &Check| c.created_at.as_deref().map_or(0, epoch);
    runs.sort_by_key(|c| std::cmp::Reverse(at(c)));
    // Called off, not needed or not allowed yet says nothing about the work.
    runs.retain(|c| {
        let ended = c.conclusion.as_deref().unwrap_or_default();
        let aside = [
            "cancelled",
            "skipped",
            "neutral",
            "stale",
            "action_required",
        ];
        !aside.contains(&ended)
    });
    let newest = runs.first()?.head_sha.clone();
    let mut seen = BTreeSet::new();
    let of_it = runs
        .iter()
        .filter(|c| c.head_sha == newest && seen.insert(c.workflow_database_id));
    let mut went = Went::Ok;
    let mut last = 0;
    for run in of_it {
        last = last.max(at(run));
        let done = run.status.as_deref() == Some("completed");
        let good = run.conclusion.as_deref() == Some("success");
        went = match (done, good, went) {
            (true, false, _) | (_, _, Went::Bad) => Went::Bad,
            (false, _, _) => Went::Run,
            _ => went,
        }
    }
    Some((went, last))
}
#[derive(Default, Deserialize)]
#[serde(default)]
struct Listed {
    deployments: Vec<Deployed>,
}
#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Deployed {
    state: Option<String>,
    created_at: Option<i64>,
    ready: Option<i64>,
}
fn went(state: &str) -> Option<Went> {
    match state.to_ascii_uppercase().as_str() {
        "READY" => Some(Went::Ok),
        "ERROR" | "BLOCKED" => Some(Went::Bad),
        "BUILDING" | "QUEUED" | "INITIALIZING" | "ANALYZING" | "DEPLOYING" => Some(Went::Run),
        // Called off, usually because a newer one came.
        _ => None,
    }
}
/// The newest deploy that was not called off, from the list as data.
fn deployed(said: &str) -> Option<(Went, i64)> {
    let mut list = serde_json::from_str::<Listed>(said).ok()?.deployments;
    list.sort_by_key(|d| std::cmp::Reverse(d.created_at));
    list.iter().find_map(|d| {
        let went = went(d.state.as_deref()?)?;
        let ready = d.ready.filter(|_| went == Went::Ok);
        Some((went, ready.or(d.created_at)? / 1_000))
    })
}
/// The same from the table older versions print: an age, then a state after
/// a dot.
fn tabled(said: &str, now: i64) -> Option<(Went, i64)> {
    static ROW: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?m)^\s*(\d+)(s|m|h|d|y)\s.*●\s*([A-Za-z]+)").expect("a fixed row")
    });
    ROW.captures_iter(said).find_map(|row| {
        let unit = match &row[2] {
            "s" => 1,
            "m" => 60,
            "h" => 3_600,
            "d" => 86_400,
            _ => 365 * 86_400,
        };
        let age = row[1].parse::<i64>().ok()?.checked_mul(unit)?;
        Some((went(&row[3])?, now - age))
    })
}

/// The newest check and the newest deploy of each project.
pub fn deploys(homes: &[Home], run: &Run, now: i64) -> Vec<Shipped> {
    enum Job<'a> {
        Check(u64, &'a (String, String)),
        Deploy(u64, &'a Site),
    }
    let jobs: Vec<Job> = homes
        .iter()
        .flat_map(|h| {
            let check = h.repo.as_ref().filter(|_| h.checks);
            let check = check.map(|repo| Job::Check(h.project, repo));
            let sites = h.sites.iter().map(|s| Job::Deploy(h.project, s));
            check.into_iter().chain(sites)
        })
        .collect();
    let closed = Closed::default();
    // `vercel` renews its sign-in when that has run out. Of two that do so at
    // once the second is refused and signs the person out, so they take turns.
    let turn = Mutex::new(());
    each(&jobs, |job| match job {
        Job::Check(project, (owner, name)) => {
            let repo = format!("github.com/{owner}/{name}");
            let fields = "conclusion,status,createdAt,headSha,workflowDatabaseId";
            let args = ["run", "list", "-R", &repo, "-L", RUNS, "--json", fields];
            let found = closed.ask(run, Service::GitHub, &args);
            let found = found.and_then(|said| checks(&said).ok_or(Reach::None));
            shipped(*project, name, What::Check, found)
        }
        Job::Deploy(project, site) => {
            let _turn = turn.lock();
            let mut args = vec!["ls", &site.id];
            if !site.team.is_empty() {
                args.extend(["--scope", &site.team])
            }
            let plain = args.clone();
            args.extend(["--prod", "--format", "json", "--non-interactive"]);
            // An older version does not know the last words. It says so, and
            // prints a table without them.
            let old = Mutex::new(false);
            let both = |service: Service, args: &[&str]| {
                let said = run(service, args);
                match &said {
                    Said::Done(_, _, err) if err.contains("unknown or unexpected option") => {
                        if let Ok(mut old) = old.lock() {
                            *old = true
                        }
                        let table: Vec<&str> = plain.iter().copied().chain(["--prod"]).collect();
                        match run(service, &table) {
                            // The table goes beside the answer, which is a
                            // list of addresses.
                            Said::Done(0, out, table) => {
                                Said::Done(0, table + "\n" + &out, String::new())
                            }
                            other => other,
                        }
                    }
                    _ => said,
                }
            };
            let found = closed.ask(&both, Service::Vercel, &args);
            let old = old.into_inner().unwrap_or(false);
            let found = found.and_then(|said| {
                let read = if old {
                    tabled(&said, now)
                } else {
                    deployed(&said)
                };
                read.ok_or(Reach::None)
            });
            shipped(*project, &site.name, What::Deploy, found)
        }
    })
}
fn shipped(project: u64, name: &str, what: What, found: Result<(Went, i64), Reach>) -> Shipped {
    let (state, at) = found.unwrap_or_default();
    Shipped {
        project,
        name: name.to_owned(),
        what,
        reach: found.err().unwrap_or(Reach::Ok),
        state,
        at,
    }
}

// ---- stars -----------------------------------------------------------------------

#[derive(Default, Deserialize)]
#[serde(default)]
struct Answer {
    data: Option<BTreeMap<String, Option<Counted>>>,
}
#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Counted {
    stargazer_count: Option<u32>,
    created_at: Option<String>,
    visibility: Option<String>,
}
/// The stars of the projects that are open to everyone. All are asked for in
/// one question, so it costs the person one request. `offset` is what the
/// clock here is ahead of UTC, in minutes: a day begins at another moment.
pub fn stars(homes: &[Home], run: &Run, offset: i32) -> Vec<Starred> {
    let repos: Vec<_> = homes
        .iter()
        .filter_map(|h| Some((h.project, h.repo.as_ref()?)))
        .collect();
    let mut out = Vec::new();
    let closed = Closed::default();
    for some in repos.chunks(50) {
        let asked: Vec<String> = some
            .iter()
            .enumerate()
            .map(|(n, (_, (owner, name)))| {
                format!("r{n}:repository(owner:\"{owner}\",name:\"{name}\"){{stargazerCount createdAt visibility}}")
            })
            .collect();
        let query = format!("query=query{{{}}}", asked.join(" "));
        let args = ["api", "graphql", "--hostname", "github.com", "-f", &query];
        // One repository that is gone makes the whole answer a fault, and the
        // others are in it all the same.
        let whole = |service: Service, args: &[&str]| match run(service, args) {
            Said::Done(_, out, _) if out.contains("\"stargazerCount\"") => {
                Said::Done(0, out, String::new())
            }
            other => other,
        };
        let said = closed.ask(&whole, Service::GitHub, &args);
        let answer = said.map(|text| serde_json::from_str::<Answer>(&text).unwrap_or_default());
        for (n, (project, (_, name))) in some.iter().enumerate() {
            let found = match &answer {
                Err(why) => Err(*why),
                Ok(a) => {
                    let row = a
                        .data
                        .as_ref()
                        .and_then(|d| d.get(&format!("r{n}"))?.as_ref());
                    let open = row.filter(|r| r.visibility.as_deref() == Some("PUBLIC"));
                    open.ok_or(Reach::None)
                }
            };
            let made = found.ok().and_then(|r| r.created_at.as_deref());
            let since = made.map(|at| dated(epoch(at), offset));
            out.push(Starred {
                project: *project,
                // The name of a repository that is not open stays here.
                repo: found.map_or(String::new(), |_| name.clone()),
                reach: found.err().unwrap_or(Reach::Ok),
                stars: found.ok().and_then(|r| r.stargazer_count).unwrap_or(0),
                since: since.unwrap_or_default(),
            })
        }
    }
    out
}

// ---- the last good answer ----------------------------------------------------------

/// Keeps what was known a short while when a service cannot be reached: a
/// train that enters a tunnel does not make every deploy unknown.
pub struct Memory<T> {
    good: BTreeMap<(u64, What, String), (i64, T)>,
}
impl<T> Default for Memory<T> {
    fn default() -> Self {
        Self {
            good: BTreeMap::new(),
        }
    }
}
impl Memory<Shipped> {
    pub fn settle(&mut self, rows: Vec<Shipped>, now: i64) -> Vec<Shipped> {
        let key = |r: &Shipped| (r.project, r.what, r.name.clone());
        keep(&mut self.good, rows, now, key, |r| r.reach)
    }
}
impl Memory<Starred> {
    pub fn settle(&mut self, rows: Vec<Starred>, now: i64) -> Vec<Starred> {
        // Its name is not known without an answer.
        let key = |r: &Starred| (r.project, What::Check, String::new());
        keep(&mut self.good, rows, now, key, |r| r.reach)
    }
}
fn keep<T: Clone>(
    good: &mut BTreeMap<(u64, What, String), (i64, T)>,
    rows: Vec<T>,
    now: i64,
    key: impl Fn(&T) -> (u64, What, String),
    reach: impl Fn(&T) -> Reach,
) -> Vec<T> {
    good.retain(|k, (at, _)| {
        (0..STALE).contains(&(now - *at)) && rows.iter().any(|r| key(r) == *k)
    });
    rows.into_iter()
        .map(|row| match reach(&row) {
            Reach::Offline => match good.get(&key(&row)) {
                Some((_, old)) => old.clone(),
                None => row,
            },
            Reach::Ok => {
                good.insert(key(&row), (now, row.clone()));
                row
            }
            _ => row,
        })
        .collect()
}

/// Asks the real programs until `stop` says that nobody wants to know.
pub fn asker<'a>(
    programs: &'a Programs,
    stop: &'a (dyn Fn() -> bool + Sync),
) -> impl Fn(Service, &[&str]) -> Said + Sync + 'a {
    move |service, args| {
        let program = match service {
            Service::GitHub => programs.gh.as_deref(),
            Service::Vercel => programs.vercel.as_deref(),
        };
        run(program, args, &programs.dirs, LIMIT, stop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_797_570_000;
    fn home(project: u64, repo: &str, sites: &[&str]) -> Home {
        Home {
            project,
            repo: (!repo.is_empty()).then(|| ("someone".into(), repo.into())),
            checks: true,
            sites: sites
                .iter()
                .map(|id| Site {
                    name: format!("{id}-site"),
                    id: (*id).into(),
                    team: String::new(),
                })
                .collect(),
        }
    }
    fn done(code: i32, out: &str, err: &str) -> Said {
        Said::Done(code, out.into(), err.into())
    }
    /// What the programs were asked, in the order of the letters.
    #[derive(Default)]
    struct Log(Mutex<Vec<String>>);
    impl Log {
        fn add(&self, args: &[&str]) {
            self.0.lock().unwrap().push(args.join(" "))
        }
        fn all(self) -> Vec<String> {
            let mut all = self.0.into_inner().unwrap();
            all.sort();
            all
        }
    }

    #[test]
    fn only_addresses_on_github_are_asked() {
        let known = |url: &str| github(url).map(|(o, n)| format!("{o}/{n}"));
        for url in [
            "https://github.com/someone/app.git",
            "https://github.com/someone/app",
            "https://github.com/someone/app/",
            concat!("https://name:", "word@github.com/someone/app.git"),
            "git@github.com:someone/app.git",
            "ssh://git@github.com/someone/app.git",
            "ssh://git@ssh.github.com:443/someone/app.git",
            "git@github.com-work:someone/app.git",
            "https://www.github.com/someone/app",
        ] {
            assert_eq!(known(url).as_deref(), Some("someone/app"), "{url}");
        }
        assert_eq!(
            known("https://github.com/someone/.github").as_deref(),
            Some("someone/.github")
        );
        for url in [
            "",
            "/Users/example/app",
            "https://gitlab.com/someone/app.git",
            "https://github.com.example.com/someone/app",
            "https://example.com/github.com/someone/app",
            "https://notgithub.com/someone/app",
            "git@git.example.com:someone/app.git",
            "https://github.com/someone",
            "https://github.com/--flag/app",
            "https://github.com/someone/a\")p",
            "https://github.com/someone/app/tree/main",
        ] {
            assert_eq!(known(url), None, "{url}");
        }
    }

    #[test]
    fn sites_come_from_the_file_vercel_leaves() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("framekit");
        std::fs::create_dir_all(root.join(".vercel")).unwrap();
        assert_eq!(sites(&root), []);
        let put =
            |name: &str, text: &str| std::fs::write(root.join(".vercel").join(name), text).unwrap();
        put(
            "project.json",
            r#"{"projectId":"prj_1","orgId":"team_a","projectName":"framekit-web"}"#,
        );
        let site = |name: &str, id: &str, team: &str| Site {
            name: name.into(),
            id: id.into(),
            team: team.into(),
        };
        assert_eq!(sites(&root), [site("framekit-web", "prj_1", "team_a")]);
        // Older files have no name, and a person's own account is no team.
        put("project.json", r#"{"projectId":"prj_1","orgId":"user_a"}"#);
        assert_eq!(sites(&root), [site("framekit", "prj_1", "")]);
        put(
            "repo.json",
            r#"{"orgId":"team_a","remoteName":"origin","projects":[{"id":"prj_1","name":"web","directory":"."},{"id":"prj_2","name":"docs","directory":"docs"},{"id":"prj_3","name":"api","directory":"api","orgId":"team_b"}]}"#,
        );
        assert_eq!(
            sites(&root),
            [
                site("framekit", "prj_1", ""),
                site("docs", "prj_2", "team_a"),
                site("api", "prj_3", "team_b"),
            ]
        );
        // What it says becomes words on a command line, so nothing else may.
        put("repo.json", "{ not json");
        put(
            "project.json",
            r#"{"projectId":"--token","orgId":"team_a"}"#,
        );
        assert_eq!(sites(&root), []);
        put(
            "project.json",
            r#"{"projectId":"prj_1","orgId":"team_a --x"}"#,
        );
        assert_eq!(sites(&root), [site("framekit", "prj_1", "")]);
    }

    #[cfg(unix)]
    #[test]
    fn a_link_to_something_without_an_end_is_not_read() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join(".vercel")).unwrap();
        let pipe = dir.path().join("pipe");
        let made = std::process::Command::new("mkfifo").arg(&pipe).status();
        assert!(made.unwrap().success());
        std::os::unix::fs::symlink(&pipe, dir.path().join(".vercel/project.json")).unwrap();
        let (said, heard) = std::sync::mpsc::channel();
        let root = dir.path().to_owned();
        std::thread::spawn(move || said.send(sites(&root)));
        let found = heard.recv_timeout(Duration::from_secs(5));
        assert_eq!(found.expect("still reading"), []);
    }

    #[test]
    fn a_failed_check_of_the_newest_commit_counts() {
        let run = |sha: &str, flow: u64, status: &str, ended: &str, minute: u8| {
            format!(
                r#"{{"headSha":"{sha}","workflowDatabaseId":{flow},"status":"{status}","conclusion":"{ended}","createdAt":"2026-12-18T04:{minute:02}:00Z"}}"#
            )
        };
        let stand = |runs: &[String]| checks(&format!("[{}]", runs.join(",")));
        let at = |minute: i64| 1_797_566_400 + minute * 60;
        let ok = |flow, minute| run("b", flow, "completed", "success", minute);
        assert_eq!(stand(&[ok(1, 9), ok(2, 8)]), Some((Went::Ok, at(9))));
        assert_eq!(
            stand(&[ok(1, 9), run("b", 2, "completed", "failure", 8)]),
            Some((Went::Bad, at(9)))
        );
        assert_eq!(
            stand(&[ok(1, 9), run("b", 2, "in_progress", "", 8)]),
            Some((Went::Run, at(9)))
        );
        // One that failed and went well the second time went well.
        assert_eq!(
            stand(&[ok(1, 9), run("b", 1, "completed", "failure", 3)]),
            Some((Went::Ok, at(9)))
        );
        // What an older commit did is over, and one called off says nothing.
        assert_eq!(
            stand(&[
                run("c", 1, "completed", "cancelled", 20),
                ok(1, 9),
                run("a", 1, "completed", "failure", 3)
            ]),
            Some((Went::Ok, at(9)))
        );
        assert_eq!(checks("[]"), None);
        assert_eq!(checks("no list"), None);
    }

    #[test]
    fn the_newest_deploy_is_read_from_data_or_a_table() {
        let one = |state: &str, made: i64, ready: &str| {
            format!(r#"{{"url":"a.example","state":"{state}","createdAt":{made},"ready":{ready}}}"#)
        };
        let stand =
            |rows: &[String]| deployed(&format!(r#"{{"deployments":[{}]}}"#, rows.join(",")));
        assert_eq!(
            stand(&[one("READY", 5_000, "9000"), one("ERROR", 3_000, "null")]),
            Some((Went::Ok, 9))
        );
        assert_eq!(
            stand(&[
                one("CANCELED", 9_000, "null"),
                one("BUILDING", 7_000, "null")
            ]),
            Some((Went::Run, 7))
        );
        assert_eq!(stand(&[one("ERROR", 5_000, "null")]), Some((Went::Bad, 5)));
        assert_eq!(stand(&[]), None);
        assert_eq!(deployed("Error"), None);
        let table = "  Age     Deployment             Status      Environment\n  2m      https://a.example      ● Canceled  Production\n  3h      https://b.example      ● Ready     Production\n  4d      https://c.example      ● Error     Production\n";
        assert_eq!(tabled(table, NOW), Some((Went::Ok, NOW - 3 * 3_600)));
        assert_eq!(tabled("No deployments found", NOW), None);
    }

    #[test]
    fn a_service_that_does_not_answer_says_why() {
        use Service::*;
        let cases = [
            (GitHub, Said::Missing, Reach::Signin),
            (GitHub, Said::Late, Reach::Offline),
            (
                Vercel,
                done(127, "", "env: node: No such file or directory"),
                Reach::Signin,
            ),
            (
                GitHub,
                done(
                    4,
                    "",
                    "To get started with GitHub CLI, please run:  gh auth login",
                ),
                Reach::Signin,
            ),
            (
                GitHub,
                done(1, "", "HTTP 401: Bad credentials"),
                Reach::Signin,
            ),
            (
                GitHub,
                done(1, "", "error connecting to api.github.com"),
                Reach::Offline,
            ),
            (GitHub, done(1, "", "HTTP 502: Bad Gateway"), Reach::Offline),
            (
                GitHub,
                done(1, "", "API rate limit exceeded"),
                Reach::Offline,
            ),
            (GitHub, done(1, "", "HTTP 404: Not Found"), Reach::None),
            (GitHub, done(0, "", ""), Reach::None),
            (
                Vercel,
                done(
                    1,
                    "",
                    "Error: No existing credentials found. Please run `vercel login`",
                ),
                Reach::Signin,
            ),
            (Vercel, done(1, "", "Error: Not authorized"), Reach::Signin),
            (
                Vercel,
                done(
                    1,
                    "",
                    "Error: You do not have access to the specified account",
                ),
                Reach::Signin,
            ),
            (
                Vercel,
                done(
                    1,
                    "",
                    "Error: Not able to load user because of unexpected error: An unexpected internal error occurred (500)",
                ),
                Reach::Offline,
            ),
            (
                Vercel,
                done(1, "", "Error: The specified scope does not exist"),
                Reach::None,
            ),
            (Vercel, done(0, " \n", ""), Reach::Offline),
            (
                Vercel,
                done(1, "", "Error: getaddrinfo ENOTFOUND api.vercel.com"),
                Reach::Offline,
            ),
            (
                Vercel,
                done(1, "", "Error: The project was not found"),
                Reach::None,
            ),
        ];
        for (service, said, why) in cases {
            assert_eq!(reach(service, &said), why, "{said:?}");
        }
    }

    #[test]
    fn each_project_is_asked_once_and_only_about_itself() {
        let log = Log::default();
        let run = |service: Service, args: &[&str]| {
            log.add(args);
            match service {
                Service::GitHub => done(
                    0,
                    r#"[{"headSha":"a","workflowDatabaseId":1,"status":"completed","conclusion":"failure","createdAt":"2026-12-18T04:00:00Z"}]"#,
                    "",
                ),
                Service::Vercel => done(
                    0,
                    r#"{"deployments":[{"state":"READY","createdAt":5000,"ready":6000}]}"#,
                    "",
                ),
            }
        };
        let mut homes = [
            home(1, "app", &["prj_1"]),
            home(2, "", &[]),
            home(3, "lib", &[]),
        ];
        homes[0].sites[0].team = "team_a".into();
        // Without checks of its own a repository is not asked for them.
        homes[2].checks = false;
        let rows = deploys(&homes, &run, NOW);
        let short: Vec<_> = rows
            .iter()
            .map(|r| (r.project, r.name.as_str(), r.what, r.reach, r.state, r.at))
            .collect();
        assert_eq!(
            short,
            [
                (1, "app", What::Check, Reach::Ok, Went::Bad, 1_797_566_400),
                (1, "prj_1-site", What::Deploy, Reach::Ok, Went::Ok, 6),
            ]
        );
        assert_eq!(
            log.all(),
            [
                "ls prj_1 --scope team_a --prod --format json --non-interactive",
                "run list -R github.com/someone/app -L 20 --json conclusion,status,createdAt,headSha,workflowDatabaseId",
            ]
        );
    }

    #[test]
    fn one_answer_that_nobody_is_signed_in_is_enough() {
        // One hand at a time, so that the count is certain.
        let log = Log::default();
        let run = |_: Service, args: &[&str]| {
            log.add(args);
            done(4, "", "gh auth login")
        };
        let closed = Closed::default();
        for _ in 0..5 {
            assert_eq!(
                closed.ask(&run, Service::GitHub, &["run"]),
                Err(Reach::Signin)
            );
        }
        // The other program is another matter.
        assert_eq!(closed.ask(&run, Service::Vercel, &["ls"]), Err(Reach::None));
        assert_eq!(log.all(), ["ls", "run"]);
        let gone = |_: Service, _: &[&str]| Said::Missing;
        let rows = deploys(&[home(1, "app", &["prj_1"])], &gone, NOW);
        assert!(rows.iter().all(|r| r.reach == Reach::Signin) && rows.len() == 2);
    }

    #[test]
    fn a_site_of_somebody_else_does_not_sign_the_person_out() {
        let run = |_: Service, args: &[&str]| match args[1] {
            "prj_1" | "prj_3" => done(1, "", "Error: Not authorized"),
            _ => done(
                0,
                r#"{"deployments":[{"state":"READY","createdAt":5000,"ready":6000}]}"#,
                "",
            ),
        };
        let mut homes: Vec<_> = (1..=6)
            .map(|n| home(n, "", &[&format!("prj_{n}")]))
            .collect();
        for h in &mut homes[2..] {
            h.sites[0].team = "team_a".into()
        }
        let reach: Vec<_> = deploys(&homes, &run, NOW).iter().map(|r| r.reach).collect();
        let ok = Reach::Ok;
        assert_eq!(reach, [Reach::Signin, ok, Reach::None, ok, ok, ok]);
    }

    #[test]
    fn a_site_of_somebody_else_says_nothing_about_the_others() {
        for why in [
            "Error: Not authorized",
            "> You must re-authenticate with SAML to use team scope.",
        ] {
            let run = |_: Service, args: &[&str]| match args[1] {
                "prj_1" => done(1, "", why),
                _ => done(
                    0,
                    r#"{"deployments":[{"state":"READY","createdAt":5000}]}"#,
                    "",
                ),
            };
            let rows = deploys(&[home(1, "", &["prj_1", "prj_2", "prj_3"])], &run, NOW);
            let reach: Vec<_> = rows.iter().map(|r| r.reach).collect();
            assert_eq!(reach, [Reach::Signin, Reach::Ok, Reach::Ok], "{why}");
        }
    }

    #[test]
    fn vercel_is_never_asked_twice_at_once() {
        let (now, most) = (AtomicUsize::new(0), AtomicUsize::new(0));
        let run = |_: Service, _: &[&str]| {
            most.fetch_max(now.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
            std::thread::sleep(Duration::from_millis(20));
            now.fetch_sub(1, Ordering::SeqCst);
            done(0, r#"{"deployments":[]}"#, "")
        };
        let homes: Vec<_> = (0..6).map(|n| home(n, "", &["prj_1"])).collect();
        assert_eq!(deploys(&homes, &run, NOW).len(), 6);
        assert_eq!(most.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn an_older_vercel_is_asked_for_its_table() {
        let run = |_: Service, args: &[&str]| {
            if args.contains(&"--format") {
                done(1, "", "Error: unknown or unexpected option: --format")
            } else {
                assert_eq!(args, ["ls", "prj_1", "--prod"]);
                done(
                    0,
                    "https://a.example\n",
                    "  5m   https://a.example   ● Building   Production\n",
                )
            }
        };
        let rows = deploys(&[home(1, "", &["prj_1"])], &run, NOW);
        assert_eq!(
            (rows[0].reach, rows[0].state, rows[0].at),
            (Reach::Ok, Went::Run, NOW - 300)
        );
    }

    #[test]
    fn stars_are_asked_in_one_question_and_only_open_ones_shown() {
        let log = Log::default();
        let run = |_: Service, args: &[&str]| {
            log.add(args);
            // One is gone, so the program calls the whole answer a fault.
            done(
                1,
                r#"{"data":{"r0":{"stargazerCount":128,"createdAt":"2026-05-18T01:02:03Z","visibility":"PUBLIC"},"r1":{"stargazerCount":3,"createdAt":"2026-05-18T01:02:03Z","visibility":"PRIVATE"},"r2":null},"errors":[{"type":"NOT_FOUND"}]}"#,
                "gh: Could not resolve to a Repository",
            )
        };
        let homes = [
            home(1, "app", &[]),
            home(2, "hush-hush", &[]),
            home(3, "gone", &[]),
            home(4, "", &[]),
        ];
        let rows = stars(&homes, &run, 0);
        let short: Vec<_> = rows
            .iter()
            .map(|r| {
                (
                    r.project,
                    r.repo.as_str(),
                    r.reach,
                    r.stars,
                    r.since.as_str(),
                )
            })
            .collect();
        assert_eq!(
            short,
            [
                (1, "app", Reach::Ok, 128, "2026-05-18"),
                (2, "", Reach::None, 0, ""),
                (3, "", Reach::None, 0, ""),
            ]
        );
        let asked = log.all();
        assert_eq!(asked.len(), 1);
        assert!(asked[0].starts_with("api graphql --hostname github.com -f query=query{r0:"));
        let away = |_: Service, _: &[&str]| done(1, "", "error connecting to api.github.com");
        assert!(stars(&homes, &away, 0)
            .iter()
            .all(|r| r.reach == Reach::Offline));
        assert_eq!(stars(&[home(4, "", &[])], &away, 0), []);
        // What was made in the evening in London was made a day later in Seoul.
        assert_eq!(dated(epoch("2026-05-18T15:30:00Z"), 0), "2026-05-18");
        assert_eq!(dated(epoch("2026-05-18T15:30:00Z"), 540), "2026-05-19");
        assert_eq!(dated(epoch("2026-05-18T03:30:00Z"), -480), "2026-05-17");
        assert_eq!(dated(epoch("soon"), 540), "");
    }

    #[test]
    fn a_short_time_without_a_connection_changes_nothing() {
        let row = |reach, at| Shipped {
            project: 1,
            name: "app".into(),
            what: What::Check,
            reach,
            state: Went::Bad,
            at,
        };
        let mut memory = Memory::<Shipped>::default();
        let good = row(Reach::Ok, 50);
        let mut settle = |row: &Shipped, now| memory.settle(vec![row.clone()], now).remove(0);
        assert_eq!(settle(&good, NOW), good);
        let away = row(Reach::Offline, 0);
        assert_eq!(settle(&away, NOW + 600), good);
        // Signed out is an answer, not a missing one.
        let out = row(Reach::Signin, 0);
        assert_eq!(settle(&out, NOW + 700), out);
        assert_eq!(settle(&away, NOW + 1_700), good);
        assert_eq!(settle(&away, NOW + STALE), away);
    }

    #[cfg(unix)]
    mod programs {
        use super::*;
        use std::os::unix::fs::PermissionsExt;

        fn script(dir: &Path, name: &str, body: &str) -> PathBuf {
            let path = dir.join(name);
            std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
            path
        }
        fn usual() -> Vec<PathBuf> {
            vec!["/usr/bin".into(), "/bin".into()]
        }
        fn ask(program: &Path, args: &[&str]) -> Said {
            let limit = Duration::from_secs(40);
            run(Some(program), args, &usual(), limit, &|| false)
        }

        #[test]
        fn a_program_gets_its_words_as_they_are_and_nothing_else() {
            let dir = tempfile::tempdir().unwrap();
            let say = script(
                dir.path(),
                "gh",
                r#"printf '%s|' "$@"; cat; echo "$PWD" >&2; exit 3"#,
            );
            // Nothing is a shell's to read, and nobody waits for an answer.
            let Said::Done(3, out, err) = ask(&say, &["a b", "$(id)", ";ls", ""]) else {
                panic!("it ran")
            };
            assert_eq!(out, "a b|$(id)|;ls||");
            assert!(!err.contains("vibemon"));
            let env = script(dir.path(), "env", "/usr/bin/env");
            let Said::Done(0, out, _) = ask(&env, &[]) else {
                panic!("it ran")
            };
            let keys: BTreeSet<_> = out.lines().filter_map(|l| l.split_once('=')).collect();
            let own = dir.path().to_string_lossy().into_owned() + ":/usr/bin:/bin";
            assert!(keys.contains(&("PATH", own.as_str())));
            assert!(keys.contains(&("GH_PROMPT_DISABLED", "1")));
            // What this test was started with, such as its CARGO_ words, and
            // tokens or signs of a coding agent, are not handed on.
            for (key, _) in &keys {
                let set = [
                    "PATH",
                    "PWD",
                    "OLDPWD",
                    "SHLVL",
                    "_",
                    "NO_COLOR",
                    "GH_PROMPT_DISABLED",
                    "GH_NO_UPDATE_NOTIFIER",
                    "GH_NO_EXTENSION_UPDATE_NOTIFIER",
                    "NO_UPDATE_NOTIFIER",
                    "VERCEL_TELEMETRY_DISABLED",
                    "DO_NOT_TRACK",
                    "CI",
                    "__CF_USER_TEXT_ENCODING",
                ];
                assert!(set.contains(key) || KEPT.contains(key), "{key}");
            }
            assert!(std::env::var_os("CARGO_MANIFEST_DIR").is_some());
            assert!(!KEPT
                .iter()
                .any(|k| k.contains("TOKEN") || k.contains("CLAUDE")));
        }

        #[test]
        fn nobody_is_made_to_sign_in_from_here() {
            let dir = tempfile::tempdir().unwrap();
            // As `vercel` does it: a page in the browser unless it is told
            // that nobody is there, and then a long wait.
            let locked = script(
                dir.path(),
                "vercel",
                "echo '> You must re-authenticate with SAML to use team scope.' >&2\n[ -n \"$CI\" ] || echo 'a page opens' >&2\nexec sleep 30",
            );
            let started = Instant::now();
            let said = run(
                Some(&locked),
                &["ls"],
                &usual(),
                Duration::from_secs(25),
                &|| false,
            );
            assert!(started.elapsed() < Duration::from_secs(10));
            assert_eq!(reach(Service::Vercel, &said), Reach::Signin);
            assert!(matches!(said, Said::Done(-1, _, err) if !err.contains("a page")));
        }

        #[test]
        fn one_that_hangs_is_ended() {
            let dir = tempfile::tempdir().unwrap();
            let hang = script(dir.path(), "vercel", "exec sleep 30");
            let started = Instant::now();
            let limit = Duration::from_millis(300);
            let said = run(Some(&hang), &[], &usual(), limit, &|| false);
            assert_eq!(said, Said::Late);
            let said = run(Some(&hang), &[], &usual(), Duration::from_secs(30), &|| {
                true
            });
            assert_eq!(said, Said::Late);
            // One it left running holds the pipes and is not waited for.
            let left = script(dir.path(), "left", "sleep 40 & echo done");
            let said = ask(&left, &[]);
            assert_eq!(said, done(0, "done\n", ""));
            assert!(started.elapsed() < Duration::from_secs(30));
            assert_eq!(run(None, &[], &[], limit, &|| false), Said::Missing);
            assert_eq!(ask(&dir.path().join("gone"), &[]), Said::Missing);
        }

        #[test]
        fn a_long_answer_does_not_stop_it() {
            let dir = tempfile::tempdir().unwrap();
            let long = script(dir.path(), "gh", "head -c 5000000 /dev/zero | tr '\\0' x");
            let said = ask(&long, &[]);
            let Said::Done(0, out, _) = &said else {
                panic!("{said:?}")
            };
            assert_eq!(out.len(), MOST);
        }

        #[test]
        fn they_are_found_without_the_path_of_a_terminal() {
            let dir = tempfile::tempdir().unwrap();
            let bin = dir.path().join("Library/pnpm");
            std::fs::create_dir_all(&bin).unwrap();
            let vercel = script(&bin, "vercel", "true");
            let found = Programs::find(dir.path(), Some("/nowhere"));
            // One installed for this whole computer may come first.
            let found = found.vercel.unwrap();
            assert!(found == vercel || !found.starts_with(dir.path()));
        }
    }
}
