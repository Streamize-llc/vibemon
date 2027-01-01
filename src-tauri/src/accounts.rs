//! The coding tools this person is signed in to, one row per account. A tool
//! keeps each account in a folder of its own, so the same tool can be on the
//! list more than once. The tools themselves say who is signed in and what is
//! left. No key is read, and signing in always happens on the tool's own page
//! in the browser.
use crate::writer::{setting, Writer};
pub use buddy::limits::{Account, Signed as State};
use buddy::{
    history::Roots,
    i18n::{tr, trf},
    limits,
};
use serde_json::{json, Value};
use std::{
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::mpsc,
    time::{Duration, Instant},
};

/// A tool that starts cold can take this long to say who is signed in.
const PATIENCE: Duration = Duration::from_secs(40);
/// How long a sign-in page is waited for.
pub const SIGNING: Duration = Duration::from_secs(600);

/// One folder a tool keeps an account in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub id: String,
    pub tool: Writer,
    /// Nothing for the folder the tool uses by itself.
    pub dir: Option<PathBuf>,
    /// Where the tool keeps what it last heard about the allowance.
    notes: PathBuf,
}

/// Every folder worth asking about: the tool's own, the others the person
/// keeps next to it, and those signed in to from here.
pub fn places(roots: &Roots, ours: &Path, have: [bool; 2]) -> Vec<Place> {
    let mut out: Vec<Place> = Vec::new();
    let mut add = |tool: Writer, dir: Option<PathBuf>| {
        let folder = match (&dir, tool) {
            (Some(d), _) => d.clone(),
            (None, Writer::Claude) => roots.home.join(".claude"),
            (None, Writer::Codex) => roots.home.join(".codex"),
        };
        let id = buddy::key(&[tool.key(), &folder.to_string_lossy()]);
        if out.iter().any(|p| p.id == id) {
            return;
        }
        let notes = match (&dir, tool) {
            (None, Writer::Claude) => roots.home.join(".claude.json"),
            (_, Writer::Claude) => folder.join(".claude.json"),
            _ => folder,
        };
        out.push(Place {
            id,
            tool,
            dir,
            notes,
        })
    };
    let made = |tool: Writer| {
        let mut dirs: Vec<PathBuf> = std::fs::read_dir(ours)
            .map(|d| d.flatten().map(|e| e.path()).collect())
            .unwrap_or_default();
        dirs.retain(|d| {
            d.is_dir()
                && d.file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with(tool.key()))
        });
        dirs.sort();
        dirs
    };
    for (tool, have, usual, rest) in [
        (Writer::Claude, have[0], ".claude", &roots.claude),
        (Writer::Codex, have[1], ".codex", &roots.codex),
    ] {
        if !have {
            continue;
        }
        add(tool, None);
        for dir in rest.iter().filter(|d| **d != roots.home.join(usual)) {
            add(tool, Some(dir.clone()))
        }
        for dir in made(tool) {
            add(tool, Some(dir))
        }
    }
    out
}

/// The accounts to write with, best first: the one chosen for making things,
/// those known to be signed in, those nobody asked about, and last the ones
/// that were signed out or have nothing left. Asking a tool who is signed in
/// can take most of a minute, so nobody is asked here: the next one is tried
/// when a tool says it is signed out.
pub fn in_turn(mut places: Vec<Place>, chosen: &str, known: &[Account]) -> Vec<Place> {
    places.sort_by_key(|p| {
        let row = known.iter().find(|r| r.id == p.id);
        let rank = match row {
            Some(r) if r.ready() => 0,
            Some(r) if r.state != State::Checking => 2,
            _ => 1,
        };
        (rank.max(1) == 2, p.id != chosen, rank)
    });
    places
}

/// A new folder for one more account of a tool.
pub fn room(ours: &Path, tool: Writer, now: i64) -> Result<Place, String> {
    let dir = ours.join(format!("{}-{now}", tool.key()));
    std::fs::create_dir_all(&dir).map_err(|_| tr("Couldn't create a working folder."))?;
    Ok(Place {
        id: buddy::key(&[tool.key(), &dir.to_string_lossy()]),
        tool,
        notes: match tool {
            Writer::Claude => dir.join(".claude.json"),
            Writer::Codex => dir.clone(),
        },
        dir: Some(dir),
    })
}

/// Lines a program prints, one at a time, until it ends or time is up.
struct Talk {
    child: Child,
    lines: mpsc::Receiver<String>,
    until: Instant,
}
impl Talk {
    fn start(mut cmd: Command, patience: Duration) -> Option<Self> {
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let out = child.stdout.take()?;
        let (send, lines) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                if send.send(line).is_err() {
                    break;
                }
            }
        });
        Some(Self {
            child,
            lines,
            until: Instant::now() + patience,
        })
    }
    fn say(&mut self, message: &Value) {
        if let Some(stdin) = self.child.stdin.as_mut() {
            let _ = writeln!(stdin, "{message}");
            let _ = stdin.flush();
        }
    }
    fn line(&self) -> Option<String> {
        let left = self.until.checked_duration_since(Instant::now())?;
        self.lines.recv_timeout(left).ok()
    }
    fn json(&self) -> Option<Value> {
        loop {
            if let Ok(v) = serde_json::from_str(&self.line()?) {
                return Some(v);
            }
        }
    }
}
impl Drop for Talk {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn text(v: &Value, key: &str) -> String {
    v[key]
        .as_str()
        .unwrap_or_default()
        .chars()
        .take(120)
        .collect()
}

fn claude(place: &Place, program: &Path) -> Option<Account> {
    let mut cmd = setting(Writer::Claude, program, place.dir.as_deref());
    cmd.args(["auth", "status", "--json"]);
    let talk = Talk::start(cmd, PATIENCE)?;
    let mut all = String::new();
    while let Some(line) = talk.line() {
        all.push_str(&line);
        all.push('\n')
    }
    let said: Value = serde_json::from_str(all.trim()).ok()?;
    let state = if said["loggedIn"].as_bool()? {
        State::In
    } else {
        State::Out
    };
    Some(Account {
        who: text(&said, "email"),
        plan: text(&said, "subscriptionType"),
        state,
        ..Account::default()
    })
}

/// Starts the tool's own local server and asks it. It answers over the pipe
/// it was started with and is stopped right after.
fn codex_server(place: &Place, program: &Path, patience: Duration) -> Option<Talk> {
    let mut cmd = setting(Writer::Codex, program, place.dir.as_deref());
    cmd.arg("app-server");
    let mut talk = Talk::start(cmd, patience)?;
    talk.say(&json!({"id": 1, "method": "initialize", "params": {"clientInfo": {"name": "vibemon", "title": "Vibemon", "version": env!("CARGO_PKG_VERSION")}}}));
    talk.say(&json!({"method": "initialized"}));
    Some(talk)
}
fn codex(place: &Place, program: &Path) -> Option<Account> {
    let mut talk = codex_server(place, program, PATIENCE)?;
    talk.say(&json!({"id": 2, "method": "account/read", "params": {"refreshToken": false}}));
    talk.say(&json!({"id": 3, "method": "account/rateLimits/read"}));
    let (mut account, mut limits) = (None, None);
    while account.is_none() || limits.is_none() {
        let Some(v) = talk.json() else { break };
        match v["id"].as_i64() {
            Some(2) => {
                // Signed out, there is no allowance to wait for.
                let out = v["result"]["account"].is_null();
                account = Some(v["result"]["account"].clone());
                if out {
                    break;
                }
            }
            Some(3) => limits = Some(v["result"]["rateLimits"].clone()),
            _ => {}
        }
    }
    let account = account?;
    let row = |w: &Value| {
        Some((
            (100.0 - w["usedPercent"].as_f64()?.clamp(0.0, 100.0)).round() as u8,
            w["resetsAt"].as_i64().unwrap_or(0),
        ))
    };
    let tight = limits.and_then(|l| {
        [row(&l["primary"]), row(&l["secondary"])]
            .into_iter()
            .flatten()
            .min_by_key(|r| r.0)
    });
    Some(Account {
        who: text(&account, "email"),
        plan: text(&account, "planType"),
        state: if account.is_null() {
            State::Out
        } else {
            State::In
        },
        left: tight.map(|t| t.0),
        resets: tight.map_or(0, |t| t.1),
        ..Account::default()
    })
}

/// Who is signed in in one place. A tool that does not answer counts as
/// signed out, so nothing is started on a guess.
pub fn ask(place: &Place, program: &Path, now: i64) -> Account {
    let found = match place.tool {
        Writer::Claude => claude(place, program),
        Writer::Codex => codex(place, program),
    };
    let mut row = Account {
        id: place.id.clone(),
        tool: place.tool.key().into(),
        ..found.unwrap_or(Account {
            state: State::Out,
            ..Account::default()
        })
    };
    if place.tool == Writer::Claude && row.state == State::In {
        if let Some(g) = limits::claude(&place.notes, now) {
            (row.left, row.resets) = (Some(g.left), g.resets)
        }
    }
    row
}

/// The address a tool wants opened, once it says one. Only its own maker's
/// pages are ever opened.
fn trusted(tool: Writer, address: &str) -> bool {
    let hosts: &[&str] = match tool {
        Writer::Claude => &["claude.ai", "claude.com", "anthropic.com"],
        Writer::Codex => &["openai.com", "chatgpt.com"],
    };
    url::Url::parse(address).is_ok_and(|u| {
        u.scheme() == "https"
            && u.username().is_empty()
            && u.host_str().is_some_and(|h| {
                hosts
                    .iter()
                    .any(|x| h == *x || h.strip_suffix(x).is_some_and(|r| r.ends_with('.')))
            })
    })
}

/// Signs in to one place. `open` shows the tool's page in a browser, `stop`
/// says the person gave up.
pub fn sign_in(
    place: &Place,
    program: &Path,
    open: &dyn Fn(&str) -> Result<(), String>,
    stop: &dyn Fn() -> bool,
) -> Result<(), String> {
    let failed = || {
        trf(
            "Couldn't sign in to {tool}. Try again.",
            &[("tool", place.tool.name())],
        )
    };
    match place.tool {
        Writer::Codex => {
            let mut talk =
                codex_server(place, program, Duration::from_millis(400)).ok_or_else(failed)?;
            talk.say(
                &json!({"id": 2, "method": "account/login/start", "params": {"type": "chatgpt"}}),
            );
            let up = Instant::now();
            while up.elapsed() < SIGNING && !stop() {
                talk.until = Instant::now() + Duration::from_millis(400);
                let Some(v) = talk.json() else {
                    if matches!(talk.child.try_wait(), Ok(Some(_))) {
                        return Err(failed());
                    }
                    continue;
                };
                if v["id"] == 2 {
                    let address = v["result"]["authUrl"].as_str().unwrap_or_default();
                    if !trusted(place.tool, address) {
                        return Err(failed());
                    }
                    open(address)?
                }
                if v["method"] == "account/login/completed" {
                    return if v["params"]["success"] == true {
                        Ok(())
                    } else {
                        Err(failed())
                    };
                }
            }
            Err(failed())
        }
        Writer::Claude => {
            // The tool opens its page through whatever BROWSER names. Ours
            // only writes the address down, so the page can be opened in a
            // browser that is able to answer this computer.
            let work = std::env::temp_dir().join(format!("vibemon-sign-{}", place.id));
            std::fs::create_dir_all(&work).map_err(|_| tr("Couldn't create a working folder."))?;
            let note = work.join("page.txt");
            let _ = std::fs::remove_file(&note);
            let mut cmd = setting(Writer::Claude, program, place.dir.as_deref());
            cmd.args(["auth", "login", "--claudeai"])
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let script = work.join("open.sh");
                let body = "#!/bin/sh\nd=$(dirname \"$0\")\nprintf '%s' \"$1\" > \"$d/page.tmp\" && mv \"$d/page.tmp\" \"$d/page.txt\"\n";
                std::fs::write(&script, body).map_err(|_| failed())?;
                std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700))
                    .map_err(|_| failed())?;
                cmd.env("BROWSER", &script);
            }
            let result = (|| {
                let mut child = cmd.spawn().map_err(|_| failed())?;
                let up = Instant::now();
                let mut shown = cfg!(not(unix));
                loop {
                    if let Ok(Some(status)) = child.try_wait() {
                        return status.success().then_some(()).ok_or_else(failed);
                    }
                    if !shown {
                        if let Ok(address) = std::fs::read_to_string(&note) {
                            shown = true;
                            let ok = trusted(place.tool, address.trim())
                                .then_some(())
                                .ok_or_else(failed)
                                .and_then(|()| open(address.trim()));
                            if let Err(why) = ok {
                                let _ = child.kill();
                                let _ = child.wait();
                                return Err(why);
                            }
                        }
                    }
                    if up.elapsed() > SIGNING || stop() {
                        let _ = child.kill();
                        let _ = child.wait();
                        return Err(failed());
                    }
                    std::thread::sleep(Duration::from_millis(200));
                }
            })();
            let _ = std::fs::remove_dir_all(&work);
            result
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use std::sync::Mutex;

    #[test]
    fn every_folder_with_an_account_is_one_row() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        for d in [
            ".claude/projects",
            ".claude-second/projects",
            ".claude-tool",
            ".codex/sessions",
            "ours/codex-17",
            "ours/other",
        ] {
            std::fs::create_dir_all(home.join(d)).unwrap();
        }
        let roots = Roots::discover(home, |_| None);
        let rows = places(&roots, &home.join("ours"), [true, true]);
        let dirs: Vec<_> = rows
            .iter()
            .map(|p| {
                let name = p.dir.as_ref().map(|d| d.file_name().unwrap().to_owned());
                (p.tool.key(), name.map(|n| n.into_string().unwrap()))
            })
            .collect();
        assert_eq!(
            dirs,
            [
                ("claude", None),
                ("claude", Some(".claude-second".into())),
                ("codex", None),
                ("codex", Some("codex-17".into())),
            ]
        );
        assert!(rows[0].notes.ends_with(".claude.json"));
        // Without the program there is nobody to ask.
        assert_eq!(places(&roots, home, [false, true]).len(), 1);
        assert!(rows.iter().all(|r| buddy::board::named(&r.id)));
    }

    #[test]
    fn writing_tries_the_accounts_that_can_first() {
        let place = |id: &str| Place {
            id: id.into(),
            tool: Writer::Claude,
            dir: (id != "own").then(|| PathBuf::from(id)),
            notes: PathBuf::new(),
        };
        let row = |id: &str, state, left| Account {
            id: id.into(),
            state,
            left,
            ..Account::default()
        };
        let order = |chosen: &str, known: &[Account]| {
            let all = ["own", "second", "third"].map(place).to_vec();
            let ids: Vec<String> = in_turn(all, chosen, known)
                .into_iter()
                .map(|p| p.id)
                .collect();
            ids.join(" ")
        };
        let (is_in, out) = (State::In, State::Out);
        assert_eq!(order("", &[]), "own second third");
        assert_eq!(order("third", &[]), "third own second");
        // Signed out of the tool's own folder, signed in to another one.
        let known = [row("own", out, None), row("second", is_in, Some(40))];
        assert_eq!(order("", &known), "second third own");
        // The chosen one waits its turn when it has nothing left.
        let known = [row("second", is_in, Some(0)), row("third", is_in, None)];
        assert_eq!(order("second", &known), "third own second");
        assert_eq!(
            order("", &[row("second", State::Checking, None)]),
            "own second third"
        );
    }

    #[test]
    fn only_the_makers_own_pages_are_opened() {
        assert!(trusted(
            Writer::Claude,
            "https://claude.com/cai/oauth/authorize?x=1"
        ));
        assert!(trusted(
            Writer::Codex,
            "https://auth.openai.com/oauth/authorize"
        ));
        for bad in [
            "http://claude.ai/x",
            "https://claude.ai.example.com/",
            "https://notclaude.ai/",
            "file:///etc/passwd",
            "https://a@claude.ai/",
        ] {
            assert!(!trusted(Writer::Claude, bad), "{bad}");
        }
    }

    #[cfg(unix)]
    fn program(dir: &Path, body: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let file = dir.join("tool");
        std::fs::write(&file, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
        file
    }
    #[cfg(unix)]
    fn place(tool: Writer, dir: &Path) -> Place {
        let mut p = room(dir, tool, 7).unwrap();
        p.id = "test-place".into();
        p
    }

    #[cfg(unix)]
    #[test]
    fn claude_says_who_is_signed_in_and_its_notes_say_what_is_left() {
        let dir = tempfile::tempdir().unwrap();
        let p = place(Writer::Claude, dir.path());
        std::fs::write(
            p.dir.as_ref().unwrap().join(".claude.json"),
            r#"{"cachedUsageUtilization":{"fetchedAtMs":1798279280338,"utilization":{"five_hour":null,"seven_day":{"utilization":12,"resets_at":"2027-01-01T08:00:00+00:00"}}}}"#,
        )
        .unwrap();
        let tool = program(
            dir.path(),
            r#"[ -n "$CLAUDE_CONFIG_DIR" ] && echo '{"loggedIn": true, "email": "a@example.com",
 "subscriptionType": "max"}'"#,
        );
        let row = ask(&p, &tool, 1_798_280_000);
        assert_eq!(
            (row.who.as_str(), row.plan.as_str()),
            ("a@example.com", "max")
        );
        assert_eq!((row.left, row.ready()), (Some(88), true));
        let out = program(dir.path(), r#"echo '{"loggedIn": false}'"#);
        assert_eq!(ask(&p, &out, 1).state, State::Out);
        let broken = program(dir.path(), "exit 3");
        assert_eq!(ask(&p, &broken, 1).state, State::Out);
    }

    #[cfg(unix)]
    #[test]
    fn codex_answers_over_its_own_pipe() {
        let dir = tempfile::tempdir().unwrap();
        let p = place(Writer::Codex, dir.path());
        let tool = program(
            dir.path(),
            r#"while read -r l; do case "$l" in
*'"id":2'*) echo '{"id":2,"result":{"account":{"type":"chatgpt","email":"b@example.com","planType":"pro"}}}';;
*'"id":3'*) echo '{"id":3,"result":{"rateLimits":{"primary":{"usedPercent":100,"resetsAt":1798843767},"secondary":null}}}';;
esac; done"#,
        );
        let row = ask(&p, &tool, 1);
        assert_eq!((row.who.as_str(), row.left), ("b@example.com", Some(0)));
        assert!(row.state == State::In && !row.ready());
        let out = program(
            dir.path(),
            r#"while read -r l; do case "$l" in *'"id":2'*) echo '{"id":2,"result":{"account":null}}';; esac; done"#,
        );
        assert_eq!(ask(&p, &out, 1).state, State::Out);
    }

    #[cfg(unix)]
    #[test]
    fn signing_in_shows_the_tools_page_and_waits_for_it() {
        let dir = tempfile::tempdir().unwrap();
        let seen = Mutex::new(Vec::new());
        let open = |a: &str| {
            seen.lock().unwrap().push(a.to_owned());
            Ok(())
        };
        let tool = program(
            dir.path(),
            r#""$BROWSER" 'https://claude.com/cai/oauth/authorize?code=true'; sleep 1"#,
        );
        sign_in(&place(Writer::Claude, dir.path()), &tool, &open, &|| false).unwrap();
        let tool = program(
            dir.path(),
            r#"while read -r l; do case "$l" in *login/start*) echo '{"id":2,"result":{"type":"chatgpt","loginId":"x","authUrl":"https://auth.openai.com/oauth/authorize?x"}}'; echo '{"method":"account/login/completed","params":{"loginId":"x","success":true,"error":null}}';; esac; done"#,
        );
        sign_in(&place(Writer::Codex, dir.path()), &tool, &open, &|| false).unwrap();
        assert_eq!(seen.lock().unwrap().len(), 2);
        // Giving up stops the program.
        let slow = program(dir.path(), "sleep 30");
        assert!(sign_in(&place(Writer::Claude, dir.path()), &slow, &open, &|| true).is_err());
        let wrong = program(dir.path(), r#""$BROWSER" 'https://example.com/'; sleep 30"#);
        assert!(sign_in(&place(Writer::Claude, dir.path()), &wrong, &open, &|| false).is_err());
        assert_eq!(seen.lock().unwrap().len(), 2);
    }
}
