//! Facts that are read only while a page asks for them: money and how much
//! the open sessions carry, from the records; lines, from git; checks,
//! deploys and stars, from the person's own programs. The rules are in
//! `buddy::money`, `buddy::lines` and `outside`. This part decides when they
//! run and hands on what they found.
//!
//! Nothing here holds the store while it reads. It takes a copy of what may
//! be read, and asks again before each file whether that still stands. What
//! it needs of the app is behind `Host`, so the tests run all of it without
//! a window.
use super::{access, clock, online, upgrade, Shell, REFRESH};
use buddy::{
    board::Version,
    history::{self, Roots},
    lines::{self, Commit},
    money::{Ledger, Open, Plan, Weights},
    now,
    readings::{Deploys, Lines, Money, Readings, Shipped, Stand, Starred, Stars, Wants},
    Store,
};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::atomic::Ordering,
    time::Duration,
};
use tauri::{AppHandle, Emitter, Manager};
use vibemon_desktop::{
    live, maker,
    outside::{self, Home, Memory, Programs},
    terminal::desk,
};

/// How often the pages are asked what they want. A terminal that just began
/// to show one does not wait longer than this.
const BEAT: Duration = Duration::from_secs(2);
/// A number that goes up all the time is put on screen this often, in
/// seconds: every window reads its whole report again for it.
const SHOW: i64 = 10;
/// And this often while nobody can see it: a phone still gets it, and the
/// battery is not spent on a window that is closed.
const UNSEEN: i64 = 60;
/// Repositories are looked at for new commits this often.
const GIT: i64 = 30;
/// And asked in any case after this long, for one that keeps no notes.
const AGAIN: i64 = 15 * 60;
/// Services are asked this often, while a page shows what they say.
const OUTSIDE: i64 = 5 * 60;
/// What was read is let go when no page has asked for it for this long.
const IDLE: i64 = 10 * 60;

pub(super) fn start(app: &AppHandle) {
    let own = app.clone();
    std::thread::spawn(move || {
        let mut books = Books::default();
        while beat(&own) {
            here(&App(&own), &mut books)
        }
    });
    let own = app.clone();
    std::thread::spawn(move || {
        let mut calls = Calls::default();
        while beat(&own) {
            there(&App(&own), &mut calls)
        }
    });
}
fn exiting(app: &AppHandle) -> bool {
    app.state::<Shell>().exiting.load(Ordering::Acquire)
}
fn beat(app: &AppHandle) -> bool {
    std::thread::sleep(BEAT);
    !exiting(app)
}

/// The pages a terminal shows right now.
pub(super) fn watched(app: &AppHandle) -> Vec<String> {
    let shell = app.state::<Shell>();
    let list = shell.watch.lock();
    list.map(|l| desk::watched(&l, clock().0))
        .unwrap_or_default()
}
/// What the pages on the boards ask for, and those a terminal shows. It can
/// show one of the market's that is on no board.
fn wants(store: &Store, watched: &[String]) -> Wants {
    let market = watched
        .iter()
        .filter(|id| store.board.own(id).is_none())
        .filter_map(|id| maker::shelf(id));
    market.fold(store.board.wants(watched), |sum, html| {
        sum | Version {
            html,
            ..Version::default()
        }
        .wants()
    })
}
/// The facts for a report. One a page asks for that nobody looked for yet is
/// being read, not turned off: the readers begin at their next beat.
pub(super) fn begun(store: &Store, watched: &[String], mut facts: Readings) -> Readings {
    if store.readable().is_none() {
        return facts;
    }
    let wants = wants(store, watched);
    for (asked, stand) in [
        (wants.money, &mut facts.money.state),
        (wants.lines, &mut facts.lines.state),
        (wants.deploys && store.outside, &mut facts.deploys.state),
        (wants.stars && store.outside, &mut facts.stars.state),
    ] {
        if asked && *stand == Stand::Off {
            *stand = Stand::Reading
        }
    }
    facts
}

/// What may be read right now.
struct Allowed {
    wants: Wants,
    plan: Plan,
    roots: Roots,
}
/// What the readers need of the app.
trait Host: Sync {
    /// The time and the minutes east of UTC.
    fn clock(&self) -> (i64, i32);
    /// Nothing while the person paused it or has not set it up.
    fn allowed(&self) -> Option<Allowed>;
    /// The same without looking at the pages, for the middle of the work.
    fn plan(&self) -> Option<Plan>;
    /// The switch for asking GitHub and Vercel.
    fn outside(&self) -> bool;
    /// Puts what was found where the report takes it from, and tells the
    /// screens when it is something new.
    fn show(&self, change: &dyn Fn(&mut Readings));
    /// Whether a window or a terminal shows anything right now.
    fn seen(&self) -> bool;
    /// The open sessions of chosen projects, as their records name them.
    fn open(&self, now: i64) -> Vec<Open>;
    /// The person's own `gh` and `vercel`.
    fn programs(&self) -> Programs;
}
/// Whether to go on with what was begun: the person can pause or turn a
/// source off in the middle of it.
fn still(host: &impl Host, plan: &Plan) -> bool {
    let now = host.plan();
    now.is_some_and(|now| now.folders == plan.folders && now.sources == plan.sources)
}
struct App<'a>(&'a AppHandle);
impl Host for App<'_> {
    fn clock(&self) -> (i64, i32) {
        clock()
    }
    fn allowed(&self) -> Option<Allowed> {
        if !online::unlocked(self.0) || upgrade::required(self.0) {
            return None;
        }
        let watched = watched(self.0);
        access(self.0, |rt| {
            Ok(rt.store.readable().map(|plan| Allowed {
                wants: wants(&rt.store, &watched),
                plan,
                roots: rt.roots.clone(),
            }))
        })
        .ok()
        .flatten()
    }
    fn plan(&self) -> Option<Plan> {
        if exiting(self.0) {
            return None;
        }
        access(self.0, |rt| Ok(rt.store.readable())).ok().flatten()
    }
    fn outside(&self) -> bool {
        access(self.0, |rt| Ok(rt.store.outside)).unwrap_or(false)
    }
    fn show(&self, change: &dyn Fn(&mut Readings)) {
        let shell = self.0.state::<Shell>();
        let changed = match shell.facts.lock() {
            Ok(mut facts) => {
                let old = facts.clone();
                change(&mut facts);
                *facts != old
            }
            Err(_) => false,
        };
        if changed {
            let _ = self.0.emit(REFRESH, "now");
        }
    }
    fn seen(&self) -> bool {
        let windows = self.0.webview_windows();
        let shown = |w: &tauri::WebviewWindow| {
            w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false)
        };
        windows.values().any(shown) || !watched(self.0).is_empty()
    }
    fn open(&self, now: i64) -> Vec<Open> {
        let seats = self.0.state::<live::Shared>().seats();
        access(self.0, |rt| Ok(opened(&rt.store, &seats, &rt.home, now))).unwrap_or_default()
    }
    fn programs(&self) -> Programs {
        let home = access(self.0, |rt| Ok(rt.home.clone())).unwrap_or_default();
        Programs::find(Path::new(&home), std::env::var("PATH").ok().as_deref())
    }
}
fn opened(store: &Store, seats: &[now::Seat], home: &str, now: i64) -> Vec<Open> {
    let rows = live::board(store, seats, home, now).rows;
    let mine = seats.iter().filter(|s| {
        let key = history::session_key(s.tool, &s.session);
        rows.iter().any(|r| r.project != 0 && r.session == key)
    });
    mine.map(|s| Open {
        tool: s.tool,
        session: s.session.clone(),
        cwd: s.cwd.clone(),
    })
    .collect()
}

// ---- on this computer ----------------------------------------------------------

#[derive(Default)]
struct Books {
    ledger: Ledger,
    /// Whether the first look went through, and when money was last asked for.
    whole: bool,
    asked: i64,
    weights: Weights,
    /// When a number was last put on screen.
    shown: i64,
    trees: Trees,
}
fn here(host: &impl Host, books: &mut Books) {
    let (now, offset) = host.clock();
    let day = (now + i64::from(offset) * 60).div_euclid(86_400);
    let Some(may) = host.allowed() else {
        *books = Books::default();
        return host.show(&|f| {
            f.money = Money::default();
            f.tokens.clear();
            f.lines = Lines::default()
        });
    };
    // A number only moves every few seconds, the first one comes at once.
    let moves = may.wants.money || may.wants.tokens;
    let pause = now - books.shown;
    let due =
        !(0..SHOW).contains(&pause) && moves && (!(0..UNSEEN).contains(&pause) || host.seen());
    if may.wants.money {
        books.asked = now;
        if !books.whole {
            host.show(&|f| f.money.state = Stand::Reading)
        }
        if !books.whole || due {
            let midnight = day * 86_400 - i64::from(offset) * 60;
            let go = || still(host, &may.plan);
            let ledger = &mut books.ledger;
            books.whole = ledger.look(&may.roots, &may.plan, (midnight, now), &go);
            if books.whole {
                let money = books.ledger.money(now, day);
                host.show(&|f| f.money = money.clone());
                books.shown = now
            }
        }
    } else {
        host.show(&|f| f.money = Money::default());
        if books.whole && !(0..IDLE).contains(&(now - books.asked)) {
            (books.ledger, books.whole) = (Ledger::default(), false)
        }
    }
    if !may.wants.tokens {
        books.weights = Weights::default();
        host.show(&|f| f.tokens.clear())
    } else if due {
        let tokens = books.weights.look(&may.roots, &host.open(now), now);
        host.show(&|f| f.tokens = tokens.clone());
        books.shown = now
    }
    if may.wants.lines {
        if let Some(rows) = books.trees.look(host, &may.plan, now, day, offset) {
            host.show(&|f| f.lines = rows.clone())
        }
    } else {
        books.trees.asked = None;
        host.show(&|f| f.lines = Lines::default())
    }
}

/// The chosen projects, by their number and their folder.
type Folders = Vec<(u64, String)>;
/// What git said about the chosen projects.
#[derive(Default)]
struct Trees {
    known: BTreeMap<PathBuf, Tree>,
    /// When they were last looked at, for which projects and on which day.
    asked: Option<(i64, Folders, i64)>,
}
#[derive(Default)]
struct Tree {
    stamp: u64,
    at: i64,
    /// Nothing before git answered for the first time.
    commits: Option<Vec<Commit>>,
}
impl Trees {
    fn look(
        &mut self,
        host: &impl Host,
        plan: &Plan,
        now: i64,
        day: i64,
        offset: i32,
    ) -> Option<Lines> {
        if let Some((at, folders, of)) = &self.asked {
            let fresh = (0..GIT).contains(&(now - at));
            if fresh && *folders == plan.folders && *of == day {
                return None;
            }
        }
        let trees = trees(&plan.folders);
        self.known
            .retain(|path, _| trees.iter().any(|t| t.path == *path));
        if self.known.is_empty() && !trees.is_empty() {
            host.show(&|f| f.lines.state = Stand::Reading)
        }
        for t in &trees {
            if !still(host, plan) {
                return None;
            }
            let stamp = lines::stamp(&t.path, t.whole);
            let known = self.known.entry(t.path.clone()).or_default();
            if known.stamp == stamp && (0..AGAIN).contains(&(now - known.at)) {
                continue;
            }
            let said = tauri::async_runtime::block_on(crew_providers::git::changes(
                &t.path,
                now - lines::BACK,
                t.whole,
            ));
            // One that does not answer is left as it was until it changes.
            (known.stamp, known.at) = (stamp, now);
            if let Ok(said) = said {
                known.commits = Some(lines::read(&said))
            }
        }
        self.asked = Some((now, plan.folders.clone(), day));
        let said: Vec<_> = trees
            .iter()
            .filter_map(|t| Some((t.project, self.known[&t.path].commits.as_deref()?)))
            .collect();
        // Without git, or with one that never answers, nothing is known. That
        // is not a week without a commit.
        let known = trees.is_empty() || !said.is_empty();
        Some(Lines {
            state: if known { Stand::Ok } else { Stand::Reading },
            day,
            rows: lines::count(day, offset, &said),
        })
    }
}
/// A working tree to ask, and whether it speaks for its whole repository.
#[derive(Debug, PartialEq, Eq)]
struct Asked {
    project: u64,
    path: PathBuf,
    whole: bool,
}
/// Each repository once, the ones that hold everything first. A folder
/// without a repository has no lines.
fn trees(folders: &[(u64, String)]) -> Vec<Asked> {
    let mut out: Vec<Asked> = folders
        .iter()
        .map(|(project, path)| (*project, Path::new(path)))
        .filter(|(_, path)| path.join(".git").exists())
        .map(|(project, path)| Asked {
            project,
            path: path.to_path_buf(),
            whole: history::main_repository(path) == path,
        })
        .collect();
    out.sort_by_key(|t| !t.whole);
    out
}

// ---- outside of it ----------------------------------------------------------------

/// The last answer of one kind.
struct Call<T> {
    /// When it was asked, and about which projects.
    asked: Option<(i64, Folders)>,
    rows: Vec<T>,
    memory: Memory<T>,
}
impl<T> Default for Call<T> {
    fn default() -> Self {
        Self {
            asked: None,
            rows: Vec::new(),
            memory: Memory::default(),
        }
    }
}
impl<T> Call<T> {
    fn due(&self, plan: &Plan, now: i64) -> bool {
        self.asked.as_ref().is_none_or(|(at, folders)| {
            !(0..OUTSIDE).contains(&(now - at)) || *folders != plan.folders
        })
    }
}
#[derive(Default)]
struct Calls {
    deploys: Call<Shipped>,
    stars: Call<Starred>,
}
fn there(host: &impl Host, calls: &mut Calls) {
    let may = host.allowed().filter(|_| host.outside());
    let Some(may) = may else {
        *calls = Calls::default();
        return host.show(&|f| {
            f.deploys = Default::default();
            f.stars = Default::default()
        });
    };
    let (now, offset) = host.clock();
    let deploys = may.wants.deploys && calls.deploys.due(&may.plan, now);
    let stars = may.wants.stars && calls.stars.due(&may.plan, now);
    if deploys || stars {
        let first = (calls.deploys.asked.is_none(), calls.stars.asked.is_none());
        host.show(&|f| {
            if deploys && first.0 {
                f.deploys.state = Stand::Reading
            }
            if stars && first.1 {
                f.stars.state = Stand::Reading
            }
        });
        // One that was installed since the last time is found this way.
        let programs = host.programs();
        let stop = || !host.outside() || !still(host, &may.plan);
        let homes = homes(&may.plan.folders);
        let ask = outside::asker(&programs, &stop);
        let asked = Some((now, may.plan.folders.clone()));
        let found = (
            deploys.then(|| outside::deploys(&homes, &ask, now)),
            stars.then(|| outside::stars(&homes, &ask, offset)),
        );
        // What a stopped program did not say is not an answer.
        if stop() {
            return;
        }
        if let Some(rows) = found.0 {
            calls.deploys.rows = calls.deploys.memory.settle(rows, now);
            calls.deploys.asked = asked.clone()
        }
        if let Some(rows) = found.1 {
            calls.stars.rows = calls.stars.memory.settle(rows, now);
            calls.stars.asked = asked
        }
    }
    let mut next = (Deploys::default(), Stars::default());
    if may.wants.deploys {
        next.0 = Deploys {
            state: Stand::Ok,
            rows: calls.deploys.rows.clone(),
        }
    }
    if may.wants.stars {
        next.1 = Stars {
            state: Stand::Ok,
            rows: calls.stars.rows.clone(),
        }
    }
    host.show(&|f| (f.deploys, f.stars) = next.clone())
}
/// Where the code and the sites of each project live.
fn homes(folders: &[(u64, String)]) -> Vec<Home> {
    folders
        .iter()
        .map(|(project, path)| {
            let root = Path::new(path);
            let main = history::main_repository(root);
            let remotes = tauri::async_runtime::block_on(crew_providers::git::remotes(root));
            let checks = std::fs::read_dir(root.join(".github/workflows"));
            Home {
                project: *project,
                repo: remotes
                    .unwrap_or_default()
                    .iter()
                    .find_map(|url| outside::github(url)),
                checks: checks.is_ok_and(|mut files| files.next().is_some()),
                // A second working tree is not linked, its repository is.
                sites: Some(outside::sites(root))
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| outside::sites(&main)),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use buddy::state::{Action, DONE};

    fn store(html: &str) -> Store {
        let mut store = Store {
            setup: DONE,
            ..Store::default()
        };
        store.board.places.clear();
        let change = serde_json::from_value(serde_json::json!({
            "do": "put", "board": "mine", "plugin": "left", "span": 1,
            "scope": "all", "fresh": "open", "page": html,
        }));
        let change = Action::Board {
            change: change.unwrap(),
        };
        store.act(change, 10, "/Users/example").unwrap();
        store
    }
    fn stands(store: &Store, facts: Readings) -> [Stand; 4] {
        let f = begun(store, &[], facts);
        [f.money.state, f.lines.state, f.deploys.state, f.stars.state]
    }

    #[test]
    fn what_a_page_asks_for_is_being_read_and_the_rest_is_off() {
        use Stand::*;
        let page = "<script data-dots>f.money.today, f.stars.rows</script>";
        let mut own = store(page);
        assert_eq!(
            stands(&own, Readings::default()),
            [Reading, Off, Off, Reading]
        );
        // What is known already stays.
        let known = Readings {
            money: Money {
                state: Ok,
                ..Money::default()
            },
            ..Readings::default()
        };
        assert_eq!(stands(&own, known), [Ok, Off, Off, Reading]);
        // The switch, a pause and an unfinished setup each keep it off.
        own.outside = false;
        assert_eq!(stands(&own, Readings::default()), [Reading, Off, Off, Off]);
        own.paused = true;
        assert_eq!(stands(&own, Readings::default()), [Off; 4]);
        own = store(page);
        own.setup = 0;
        assert_eq!(stands(&own, Readings::default()), [Off; 4]);
    }

    #[test]
    fn a_terminal_starts_the_readers_of_what_it_shows() {
        let empty = store("<script>data.days</script>");
        assert_eq!(wants(&empty, &[]), Wants::default());
        let every: Vec<String> = maker::SHELF.iter().map(|id| id.to_string()).collect();
        let of_market = every.iter().filter_map(|id| maker::shelf(id));
        let all = of_market.fold(Wants::default(), |sum, html| {
            let page = Version {
                html,
                ..Version::default()
            };
            sum | page.wants()
        });
        // One of the market's is on no board, and one nobody knows is nothing.
        assert_eq!(wants(&empty, &every), all);
        assert_eq!(wants(&empty, &["nobody".into()]), Wants::default());
        // One on a board is judged by the page that is there.
        assert!(
            wants(
                &store("<script data-dots>f.lines.days</script>"),
                &["left".into()]
            )
            .lines
        );
    }
    #[test]
    fn each_plugin_of_the_market_starts_only_what_it_shows() {
        let none = Wants::default();
        for id in maker::SHELF {
            let page = Version {
                html: maker::shelf(id).unwrap(),
                ..Version::default()
            };
            let asked = match id {
                "cost" => Wants {
                    money: true,
                    ..none
                },
                "memory" => Wants {
                    tokens: true,
                    ..none
                },
                "lines" => Wants {
                    lines: true,
                    ..none
                },
                "deploy" => Wants {
                    deploys: true,
                    ..none
                },
                "star" => Wants {
                    stars: true,
                    ..none
                },
                _ => none,
            };
            assert_eq!(page.wants(), asked, "{id}");
            if id == "campfire" {
                assert!(page.past())
            }
        }
    }

    /// Everything the readers need of the app, over a folder of its own.
    #[cfg(unix)]
    struct Desk {
        store: std::sync::Mutex<Store>,
        facts: std::sync::Mutex<Readings>,
        now: std::sync::atomic::AtomicI64,
        offset: i32,
        roots: Roots,
        home: PathBuf,
        seats: Vec<now::Seat>,
        shown: std::sync::atomic::AtomicUsize,
        closed: std::sync::atomic::AtomicBool,
    }
    #[cfg(unix)]
    impl Host for Desk {
        fn clock(&self) -> (i64, i32) {
            (self.now.load(Ordering::Relaxed), self.offset)
        }
        fn allowed(&self) -> Option<Allowed> {
            let store = self.store.lock().unwrap();
            Some(Allowed {
                plan: store.readable()?,
                wants: wants(&store, &[]),
                roots: self.roots.clone(),
            })
        }
        fn plan(&self) -> Option<Plan> {
            self.store.lock().unwrap().readable()
        }
        fn outside(&self) -> bool {
            self.store.lock().unwrap().outside
        }
        fn show(&self, change: &dyn Fn(&mut Readings)) {
            let mut facts = self.facts.lock().unwrap();
            let old = facts.clone();
            change(&mut facts);
            self.shown
                .fetch_add(usize::from(*facts != old), Ordering::Relaxed);
        }
        fn seen(&self) -> bool {
            !self.closed.load(Ordering::Relaxed)
        }
        fn open(&self, now: i64) -> Vec<Open> {
            let store = self.store.lock().unwrap();
            opened(&store, &self.seats, &self.home.to_string_lossy(), now)
        }
        fn programs(&self) -> Programs {
            let own = |name| Some(self.home.join("bin").join(name));
            Programs {
                gh: own("gh"),
                vercel: own("vercel"),
                dirs: vec!["/usr/bin".into(), "/bin".into()],
            }
        }
    }

    /// From the records, the repository and the programs to the report, with
    /// nothing left out but the window.
    #[cfg(unix)]
    #[test]
    fn a_page_gets_its_facts_and_they_stop_when_nobody_asks() {
        use std::{io::Write, os::unix::fs::PermissionsExt, process::Command};
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().canonicalize().unwrap();
        let app = home.join("work/app");
        let write = |path: PathBuf, text: &str| {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, text).unwrap();
            path
        };
        write(app.join("a.txt"), "one\ntwo\nthree\n");
        write(app.join(".github/workflows/ci.yml"), "on: push\n");
        write(
            app.join(".vercel/project.json"),
            r#"{"projectId":"prj_1","orgId":"team_a","projectName":"app-web"}"#,
        );
        write(app.join(".gitignore"), ".vercel\n.github\n.gitignore\n");
        let git = |args: &[&str]| {
            let done = Command::new("git")
                .args(["-c", "user.name=Someone", "-c", "user.email=s@example.com"])
                .args([
                    "-c",
                    "commit.gpgsign=false",
                    "-c",
                    "core.hooksPath=/dev/null",
                ])
                .args(args)
                .current_dir(&app)
                .output()
                .unwrap();
            assert!(done.status.success(), "{args:?}");
        };
        git(&["init", "-q"]);
        git(&["add", "a.txt"]);
        git(&["commit", "-qm", "First"]);
        git(&[
            "remote",
            "add",
            "origin",
            "https://github.com/someone/app.git",
        ]);
        for (name, answer) in [
            (
                "gh",
                r#"case "$1" in run) echo '[{"headSha":"a","workflowDatabaseId":1,"status":"completed","conclusion":"failure","createdAt":"2026-12-18T04:00:00Z"}]';; *) echo '{"data":{"r0":{"stargazerCount":7,"createdAt":"2026-05-18T01:02:03Z","visibility":"PUBLIC"}}}';; esac"#,
            ),
            (
                "vercel",
                r#"echo '{"deployments":[{"state":"READY","createdAt":5000,"ready":6000}]}'"#,
            ),
        ] {
            let log = home.join("asked").display().to_string();
            let text = format!("#!/bin/sh\necho \"{name} $1\" >> '{log}'\n{answer}\n");
            let path = write(home.join("bin").join(name), &text);
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let asked = || {
            let log = std::fs::read_to_string(home.join("asked")).unwrap_or_default();
            log.lines().count()
        };

        let now = clock().0;
        // Noon here, so that midnight does not pass while the test runs.
        let offset = (720 - now.div_euclid(60).rem_euclid(1_440)) as i32;
        let answer = |id: &str, at: i64| {
            let stamp = jiff::Timestamp::from_second(at).unwrap().to_string();
            serde_json::json!({
                "type": "assistant", "timestamp": stamp, "cwd": app, "uuid": format!("{id}-row"),
                "sessionId": "s1", "isSidechain": false, "requestId": id,
                "message": {"id": id, "model": "claude-opus-5-6", "role": "assistant",
                    "usage": {"input_tokens": 1_000_000, "output_tokens": 0}}
            })
            .to_string()
                + "\n"
        };
        let slug = app.to_string_lossy().replace(['/', '.', '_'], "-");
        let record = home.join(format!(".claude/projects/{slug}/s1.jsonl"));
        write(record.clone(), &answer("m1", now - 60));
        std::fs::create_dir_all(home.join(".codex/sessions")).unwrap();

        let mut own = store("<script data-dots>f.money.today, f.lines.days, f.deploys.rows, f.stars.rows, f.now[0].tokens</script>");
        own.folders = vec![buddy::state::Folder {
            id: 5,
            path: app.to_string_lossy().into_owned(),
            name: "app".into(),
            on: true,
            ..Default::default()
        }];
        let desk = Desk {
            store: std::sync::Mutex::new(own),
            facts: Default::default(),
            now: now.into(),
            offset,
            roots: Roots::discover(&home, |_| None),
            seats: vec![now::Seat {
                tool: history::Tool::Claude,
                session: "s1".into(),
                pid: None,
                proc_start: String::new(),
                cwd: app.to_string_lossy().into_owned(),
                root: app.to_string_lossy().into_owned(),
                name: "Work".into(),
                status: now::Status::Working,
                since: now - 60,
                opened: now - 90,
                auto: false,
                source: now::Source::Direct,
                visit: now::Visit::Unknown,
            }],
            home: home.clone(),
            shown: Default::default(),
            closed: Default::default(),
        };
        let (mut books, mut calls) = (Books::default(), Calls::default());
        let mut turn = |ahead: i64| {
            desk.now.store(now + ahead, Ordering::Relaxed);
            here(&desk, &mut books);
            there(&desk, &mut calls);
            desk.facts.lock().unwrap().clone()
        };
        let set = |change: &dyn Fn(&mut Store)| change(&mut desk.store.lock().unwrap());

        let first = turn(0);
        assert_eq!(first.money.state, Stand::Ok);
        let price = first.money.rows[0].usd;
        assert!(first.money.rows.len() == 1 && price > 0.0);
        assert_eq!(first.money.rows[0].project, 5);
        assert_eq!(first.tokens.values().collect::<Vec<_>>(), [&1_000_000]);
        assert_eq!(first.lines.rows[0].days[6], [3, 0, 1]);
        assert_eq!(first.deploys.rows.len(), 2);
        assert_eq!(
            (first.stars.rows[0].repo.as_str(), first.stars.rows[0].stars),
            ("app", 7)
        );
        assert_eq!(asked(), 3);

        // A new answer is there after ten seconds, a new commit after thirty,
        // and the services are left alone for five minutes.
        let mut file = std::fs::File::options().append(true).open(&record).unwrap();
        file.write_all(answer("m2", now).as_bytes()).unwrap();
        assert_eq!(turn(4).money.rows[0].usd, price);
        assert_eq!(turn(12).money.rows[0].usd, price * 2.0);
        std::fs::write(app.join("a.txt"), "one\nthree\n").unwrap();
        git(&["commit", "-qam", "Second"]);
        assert_eq!(turn(34).lines.rows[0].days[6], [3, 1, 2]);
        let shown = desk.shown.load(Ordering::Relaxed);
        turn(46);
        assert_eq!(desk.shown.load(Ordering::Relaxed), shown, "nothing is new");
        assert_eq!(asked(), 3);
        // With every window closed a number moves once a minute, and at once
        // when one is opened.
        desk.closed.store(true, Ordering::Relaxed);
        file.write_all(answer("m3", now + 40).as_bytes()).unwrap();
        assert_eq!(turn(60).money.rows[0].usd, price * 2.0);
        assert_eq!(turn(108).money.rows[0].usd, price * 3.0);
        file.write_all(answer("m4", now + 100).as_bytes()).unwrap();
        assert_eq!(turn(130).money.rows[0].usd, price * 3.0);
        desk.closed.store(false, Ordering::Relaxed);
        assert_eq!(turn(132).money.rows[0].usd, price * 4.0);
        turn(OUTSIDE + 1);
        assert_eq!(asked(), 6);

        // The switch is about the services alone, a pause about everything.
        set(&|s| s.outside = false);
        let still = turn(OUTSIDE + 20);
        assert_eq!(
            (still.money.state, still.lines.state),
            (Stand::Ok, Stand::Ok)
        );
        assert_eq!((still.deploys, still.stars), Default::default());
        set(&|s| (s.outside, s.paused) = (true, true));
        assert_eq!(turn(OUTSIDE + 40), Readings::default());
        assert_eq!(asked(), 6);
        // A source that is off is not read, and neither is a project.
        set(&|s| (s.paused, s.sources[0]) = (false, false));
        assert_eq!(turn(OUTSIDE + 60).money.rows, []);
        set(&|s| (s.sources[0], s.folders[0].on) = (true, false));
        let gone = turn(OUTSIDE + 80);
        assert!(gone.money.rows.is_empty() && gone.lines.rows.is_empty());
        assert!(gone.deploys.rows.is_empty() && gone.stars.rows.is_empty());
        // Without a page that shows them nothing is read at all.
        set(&|s| s.folders[0].on = true);
        assert!(!turn(OUTSIDE + 100).money.rows.is_empty());
        let before = asked();
        set(&|s| s.board.places.clear());
        assert_eq!(turn(3 * OUTSIDE), Readings::default());
        assert_eq!(asked(), before);
    }

    #[cfg(unix)]
    #[test]
    fn a_git_that_does_not_answer_is_no_week_without_a_commit() {
        let dir = tempfile::tempdir().unwrap();
        let (bad, good) = (dir.path().join("bad"), dir.path().join("good"));
        std::fs::create_dir_all(bad.join(".git")).unwrap();
        std::fs::create_dir_all(&good).unwrap();
        let made = std::process::Command::new("git")
            .args(["init", "-q"])
            .current_dir(&good)
            .status();
        assert!(made.unwrap().success());
        let desk = Desk {
            store: std::sync::Mutex::new(store("")),
            facts: Default::default(),
            now: 1_797_570_000.into(),
            offset: 0,
            roots: Roots::default(),
            seats: vec![],
            home: dir.path().into(),
            shown: Default::default(),
            closed: Default::default(),
        };
        let look = |folders: &[&Path]| {
            let mut plan = desk.plan().unwrap();
            let rows = folders.iter().zip(1..);
            plan.folders = rows
                .map(|(path, id)| (id, path.to_string_lossy().into_owned()))
                .collect();
            let mut own = store("");
            own.folders = plan
                .folders
                .iter()
                .map(|(id, path)| buddy::state::Folder {
                    id: *id,
                    path: path.clone(),
                    on: true,
                    ..Default::default()
                })
                .collect();
            *desk.store.lock().unwrap() = own;
            let (now, offset) = desk.clock();
            let day = now.div_euclid(86_400);
            let found = Trees::default().look(&desk, &plan, now, day, offset);
            found.unwrap().state
        };
        assert_eq!(look(&[&bad]), Stand::Reading);
        assert_eq!(look(&[&good]), Stand::Ok);
        assert_eq!(look(&[&bad, &good]), Stand::Ok);
        assert_eq!(look(&[]), Stand::Ok);
    }

    #[test]
    fn a_repository_speaks_once_and_its_whole_tree_first() {
        let dir = tempfile::tempdir().unwrap();
        let at = |name: &str| dir.path().join(name);
        std::fs::create_dir_all(at("app/.git/worktrees/second")).unwrap();
        std::fs::create_dir_all(at("second")).unwrap();
        std::fs::create_dir_all(at("notes")).unwrap();
        let link = format!("gitdir: {}\n", at("app/.git/worktrees/second").display());
        std::fs::write(at("second/.git"), link).unwrap();
        std::fs::write(at("app/.git/worktrees/second/commondir"), "../..\n").unwrap();
        let folder = |id, name: &str| (id, at(name).to_string_lossy().into_owned());
        let found = trees(&[folder(1, "second"), folder(2, "app"), folder(3, "notes")]);
        let short: Vec<_> = found.iter().map(|t| (t.project, t.whole)).collect();
        assert_eq!(short, [(2, true), (1, false)]);
    }

    #[test]
    fn a_service_is_asked_again_when_it_is_time_or_the_projects_change() {
        let plan = |ids: &[u64]| {
            let mut plan = store("").readable().unwrap();
            plan.folders = ids.iter().map(|id| (*id, format!("/x/{id}"))).collect();
            plan
        };
        let mut call = Call::<Starred>::default();
        assert!(call.due(&plan(&[1]), 1_000));
        call.asked = Some((1_000, plan(&[1]).folders));
        assert!(!call.due(&plan(&[1]), 1_000 + OUTSIDE - 1));
        assert!(call.due(&plan(&[1]), 1_000 + OUTSIDE));
        assert!(call.due(&plan(&[1, 2]), 1_001));
        // A clock that was put back does not make it wait for hours.
        assert!(call.due(&plan(&[1]), 500));
    }
}
