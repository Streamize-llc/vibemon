//! Puts the connection and the command into the coding tools the person uses,
//! and takes both out again. The connection is added by the tool's own
//! command, so none of its settings files is ever rewritten here. The command
//! is one file with our mark in it. A file without the mark is somebody
//! else's and stays as it is.
use super::*;
use crate::{
    accounts::Place,
    content,
    tools::install::HANDOFF,
    writer::{plain, Writer},
};
use buddy::{
    i18n::{self, tr, trf},
    state::{Spot, Workshop},
};
use std::{
    fs,
    path::Path,
    process::Stdio,
    time::{Duration, Instant},
};

/// Goes up when the words below change, so that every place gets the new ones.
const EDITION: u32 = 3;
const MARK: &str = "<!-- Written by VibeMon. Switched off in VibeMon, it is deleted. -->";
/// A tool that starts cold takes seconds. One that hangs is given up.
const PATIENCE: Duration = Duration::from_secs(45);

/// What the places were given: another program, language or wording means
/// that they are given it again.
pub fn given(binary: &Path) -> String {
    let lang = match i18n::lang() {
        Lang::Ko => "ko",
        Lang::En => "en",
    };
    format!("{EDITION} {lang} {}", binary.to_string_lossy())
}
/// The person's own settings folders. The accounts that are signed in to from
/// this app are only used by it, so they need nothing.
pub fn spots(places: &[Place], ours: &Path) -> Vec<Spot> {
    places
        .iter()
        .filter(|p| p.dir.as_ref().is_none_or(|d| !d.starts_with(ours)))
        .map(|p| Spot {
            tool: u8::from(p.tool == Writer::Codex),
            dir: p
                .dir
                .as_ref()
                .map(|d| d.to_string_lossy().into_owned())
                .unwrap_or_default(),
        })
        .collect()
}
fn tool(spot: &Spot) -> Writer {
    if spot.tool == 1 {
        Writer::Codex
    } else {
        Writer::Claude
    }
}
fn folder(spot: &Spot) -> Option<&Path> {
    (!spot.dir.is_empty()).then(|| Path::new(&spot.dir))
}
/// Codex reads one folder for all its accounts.
fn skill(spot: &Spot, home: &Path, name: &str) -> PathBuf {
    let base = match (tool(spot), folder(spot)) {
        (Writer::Codex, _) => home.join(".agents"),
        (Writer::Claude, Some(dir)) => dir.to_owned(),
        (Writer::Claude, None) => home.join(".claude"),
    };
    base.join("skills").join(name).join("SKILL.md")
}

/// The command as the tool reads it.
fn words(tool: Writer) -> String {
    let about = tr("Makes a video, a picture or cards that bring new people to your product, or a plugin for your VibeMon board. With handoff after it, it sums up this session for whoever goes on.");
    let hint = tr("what you want to make");
    let quoted = |text: &str| json!(text).to_string();
    let head = match tool {
        Writer::Claude => format!(
            "name: {COMMAND}\ndescription: {}\nargument-hint: {}\nallowed-tools: {}",
            quoted(about),
            quoted(&format!("[{hint} | handoff]")),
            (content::TOOLS.iter().chain(&TOOLS))
                .map(|t| format!("mcp__{NAME}__{t}"))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        Writer::Codex => format!("name: {COMMAND}\ndescription: {}", quoted(about)),
    };
    let (sign, asked) = match tool {
        Writer::Claude => ('/', "What they typed after the command: $ARGUMENTS"),
        Writer::Codex => ('$', "What they typed is in their message."),
    };
    format!(
        "---\n{head}\n---\n\n{MARK}\n\nThis is the one command of VibeMon, the app on this computer that makes content which brings new people to the person's products and shows their work on a board. {asked}\n\nDo exactly one of these four.\n\n# They typed nothing after it\n\nSay in their language, in three short lines, what it does: `{sign}{COMMAND}` and a video, a picture or cards they want to post makes it from their real product, with one example of your own for this project, `{sign}{COMMAND}` and what they want to see makes a plugin for their board, and `{sign}{COMMAND} handoff` sums up this session for whoever goes on. Then wait. Call no tool.\n\n# The first word they typed is handoff\n\n{HANDOFF}\n\n# They want something to post\n\nA video, a picture, cards, a post, content or marketing for this product or another one, or they name a proposal or a piece that waits in VibeMon. Call content_guide of the MCP server \"{NAME}\" now, before anything else, and work the way it says.\n\n# They typed anything else\n\nThey want a plugin on their board, or a change to one they made. Call plugin_guide of the MCP server \"{NAME}\" now, before anything else, and work the way it says. Read none of their files for this.\n\nIf that server or its tools are missing, tell them in their language: this session was open before the command was added, so start a new one, or VibeMon has to be opened and its switch in the settings turned on again. Do not draw anything in another way.\n"
    )
}

/// Runs one of the tool's own commands to its end.
fn run(spot: &Spot, program: &Path, args: &[&str]) -> bool {
    let mut cmd = plain(tool(spot), program, folder(spot));
    let child = cmd
        .args(args)
        .current_dir(std::env::temp_dir())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    let Ok(mut child) = child else { return false };
    let until = Instant::now() + PATIENCE;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) if Instant::now() < until => std::thread::sleep(Duration::from_millis(40)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return false;
            }
        }
    }
}
fn disconnect(spot: &Spot, program: &Path) -> bool {
    match tool(spot) {
        Writer::Claude => run(spot, program, &["mcp", "remove", "--scope", "user", NAME]),
        Writer::Codex => run(spot, program, &["mcp", "remove", NAME]),
    }
}
fn connect(spot: &Spot, program: &Path, binary: &str) -> bool {
    let ours = [NAME, "--", binary, FLAG];
    let args = match tool(spot) {
        Writer::Claude => [&["mcp", "add", "--scope", "user"], &ours[..]].concat(),
        Writer::Codex => [&["mcp", "add"], &ours[..]].concat(),
    };
    // Claude Code takes about ten seconds for either, and refuses a name it
    // already has. So one from before is removed only when it is in the way.
    run(spot, program, &args) || (disconnect(spot, program) && run(spot, program, &args))
}
/// Whether the command may be written there, or removed.
fn ours(file: &Path) -> bool {
    match fs::symlink_metadata(file) {
        Ok(meta) => meta.is_file() && fs::read_to_string(file).is_ok_and(|t| t.contains(MARK)),
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
    }
}
fn write(file: &Path, text: &str) -> Result<(), String> {
    if !ours(file) {
        return Err(trf(
            "There already is a command of your own called {name}. Rename it first.",
            &[("name", COMMAND)],
        ));
    }
    let failed = || tr("Couldn't add the command. Try again.").to_owned();
    let dir = file.parent().ok_or_else(failed)?;
    fs::create_dir_all(dir).map_err(|_| failed())?;
    // Codex has one place for all its accounts, so two may write at once.
    let part = dir.join(format!(".{}.new", uuid::Uuid::new_v4().simple()));
    fs::write(&part, text)
        .and_then(|()| fs::rename(&part, file))
        .map_err(|_| failed())
}
fn erase(file: &Path) {
    if file.exists() && ours(file) {
        let _ = fs::remove_file(file);
        // Only an empty folder goes.
        if let Some(dir) = file.parent() {
            let _ = fs::remove_dir(dir);
        }
    }
}

/// Gives every place the connection and the command. A tool that is not on
/// this computer is left out. Gives back the places that have both, and why
/// another has not.
pub fn add(
    spots: &[Spot],
    programs: &[Option<PathBuf>; 2],
    binary: &Path,
    home: &Path,
) -> (Vec<Spot>, Option<String>) {
    let path = binary.to_string_lossy();
    let done: Vec<Result<Option<Spot>, String>> = std::thread::scope(|all| {
        let each: Vec<_> = spots
            .iter()
            .map(|spot| {
                let path = &path;
                all.spawn(move || {
                    let Some(program) = &programs[usize::from(spot.tool == 1)] else {
                        return Ok(None);
                    };
                    let file = skill(spot, home, COMMAND);
                    write(&file, &words(tool(spot)))?;
                    if !connect(spot, program, path) {
                        if spot.tool == 0 {
                            erase(&file)
                        }
                        return Err(trf(
                            "{tool} didn't take the command. Try again.",
                            &[("tool", tool(spot).name())],
                        ));
                    }
                    erase(&skill(spot, home, NAME));
                    Ok(Some(spot.clone()))
                })
            })
            .collect();
        each.into_iter()
            .map(|t| t.join().unwrap_or(Ok(None)))
            .collect()
    });
    let why = done.iter().find_map(|r| r.as_ref().err().cloned());
    (done.into_iter().flatten().flatten().collect(), why)
}
/// The places that had the command and are to be cleared, now that only `done`
/// have it. Codex has one file for all its accounts, so it stays while one of
/// them still uses it.
pub fn lost(before: Vec<Spot>, done: &[Spot]) -> Vec<Spot> {
    let shared = |s: &Spot| s.tool == 1 && done.iter().any(|d| d.tool == 1);
    let mut lost = before;
    lost.retain(|s| !done.contains(s) && !shared(s));
    lost
}
/// Takes both out again wherever they were put.
pub fn remove(spots: &[Spot], programs: &[Option<PathBuf>; 2], home: &Path) {
    std::thread::scope(|all| {
        for spot in spots {
            all.spawn(move || {
                erase(&skill(spot, home, COMMAND));
                erase(&skill(spot, home, NAME));
                if let Some(program) = &programs[usize::from(spot.tool == 1)] {
                    disconnect(spot, program);
                }
            });
        }
    })
}
/// Whether what was given still fits this program, these words and places.
pub fn stale(state: &Workshop, spots: &[Spot], programs: &[Option<PathBuf>; 2], now: &str) -> bool {
    let wanted = spots
        .iter()
        .filter(|s| programs[usize::from(s.tool == 1)].is_some());
    state.on && (state.given != now || wanted.into_iter().any(|s| !state.spots.contains(s)))
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// A stand-in for a coding tool that notes what it was asked.
    fn program(dir: &Path, name: &str, works: bool) -> PathBuf {
        let file = dir.join(name);
        let end = if works { "exit 0" } else { "exit 1" };
        fs::write(
            &file,
            format!("#!/bin/sh\nprintf '%s|' \"${{CLAUDE_CONFIG_DIR}}${{CODEX_HOME}}\" \"$@\" >> \"$0.log\"\necho >> \"$0.log\"\n{end}\n"),
        )
        .unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
        file
    }
    fn log(program: &Path) -> String {
        fs::read_to_string(format!("{}.log", program.display())).unwrap_or_default()
    }
    fn spot(tool: u8, dir: &str) -> Spot {
        Spot {
            tool,
            dir: dir.into(),
        }
    }

    #[test]
    fn both_tools_get_the_command_and_lose_it_again() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().join("home");
        let more = temp.path().join("second account");
        let programs = [
            Some(program(temp.path(), "claude", true)),
            Some(program(temp.path(), "codex", true)),
        ];
        let all = [spot(0, ""), spot(0, more.to_str().unwrap()), spot(1, "")];
        let binary = Path::new("/Applications/Vibe mon.app/vibemon");
        let (done, why) = add(&all, &programs, binary, &home);
        assert_eq!((done.len(), why), (3, None));
        let files = [
            home.join(".claude/skills/vibemon/SKILL.md"),
            more.join("skills/vibemon/SKILL.md"),
            home.join(".agents/skills/vibemon/SKILL.md"),
        ];
        for file in &files {
            assert!(fs::read_to_string(file).unwrap().contains(MARK), "{file:?}");
        }
        let claude = log(programs[0].as_ref().unwrap());
        assert!(claude.contains("|mcp|add|--scope|user|vibemon-plugin|--|/Applications/Vibe mon.app/vibemon|--vibemon-plugin|"));
        assert!(claude.contains("second account|mcp|add|"));
        assert!(log(programs[1].as_ref().unwrap())
            .contains("|mcp|add|vibemon-plugin|--|/Applications/Vibe mon.app/vibemon|"));

        let state = Workshop {
            on: true,
            settled: true,
            given: given(binary),
            spots: done.clone(),
        };
        assert!(!stale(&state, &all, &programs, &given(binary)));
        assert!(stale(&state, &all, &programs, &given(Path::new("/other"))));
        assert!(stale(&state, &[spot(1, "/new")], &programs, &given(binary)));

        // Up to 0.9.0 the command had the name of the connection. One of the
        // person's own with that name stays.
        let old = skill(&all[0], &home, NAME);
        let own = skill(&all[2], &home, NAME);
        for (file, text) in [(&old, MARK), (&own, "mine")] {
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, text).unwrap();
        }
        add(&all, &programs, binary, &home);
        assert!(!old.exists() && own.exists() && files.iter().all(|f| f.exists()));

        remove(&done, &programs, &home);
        assert!(files
            .iter()
            .all(|f| !f.exists() && !f.parent().unwrap().exists()));
        assert!(log(programs[1].as_ref().unwrap()).contains("|mcp|remove|vibemon-plugin|"));
    }

    #[test]
    fn a_file_of_the_persons_own_stays_and_a_failure_leaves_nothing() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().join("home");
        let theirs = home.join(".claude/skills/vibemon/SKILL.md");
        fs::create_dir_all(theirs.parent().unwrap()).unwrap();
        fs::write(&theirs, "mine").unwrap();
        let works = [Some(program(temp.path(), "claude", true)), None];
        let (done, why) = add(&[spot(0, ""), spot(1, "")], &works, Path::new("/x"), &home);
        assert!(done.is_empty() && why.is_some());
        remove(&[spot(0, "")], &works, &home);
        assert_eq!(fs::read_to_string(&theirs).unwrap(), "mine");
        fs::remove_file(&theirs).unwrap();

        let fails = [Some(program(temp.path(), "claude", false)), None];
        let (done, why) = add(&[spot(0, "")], &fails, Path::new("/x"), &home);
        assert!(done.is_empty() && why.is_some() && !theirs.exists());
    }

    #[test]
    fn a_file_that_another_account_still_uses_is_not_cleared() {
        let all = vec![spot(0, "/a"), spot(0, "/b"), spot(1, "/c"), spot(1, "/d")];
        let done = [spot(0, "/a"), spot(1, "/c")];
        assert_eq!(lost(all.clone(), &done), [spot(0, "/b")]);
        assert_eq!(lost(all.clone(), &[]), all);
    }

    #[test]
    fn accounts_that_only_the_app_uses_get_nothing() {
        let temp = tempfile::tempdir().unwrap();
        let ours = temp.path().join("accounts");
        let roots = buddy::history::Roots {
            home: temp.path().into(),
            claude: vec![temp.path().join(".claude"), temp.path().join(".claude-2")],
            ..Default::default()
        };
        fs::create_dir_all(ours.join("claude-17")).unwrap();
        let places = crate::accounts::places(&roots, &ours, [true, true]);
        assert_eq!(places.len(), 4);
        let spots = spots(&places, &ours);
        assert_eq!(spots.len(), 3);
        assert!(spots.iter().any(|s| s.dir.ends_with(".claude-2")));
        assert_eq!(spots.iter().filter(|s| s.tool == 1).count(), 1);
    }
}

/// Apart from the others, because these need no stand-in and so run on
/// Windows too.
#[cfg(test)]
mod real {
    use super::*;

    fn spot(tool: u8, dir: &Path) -> Spot {
        Spot {
            tool,
            dir: dir.to_string_lossy().into(),
        }
    }

    /// Against the coding tools themselves, in settings folders of its own:
    /// CREW_TRY_TOOLS=<empty folder> cargo test … -- --ignored real_tools
    #[test]
    #[ignore = "Starts the installed Claude Code and Codex"]
    fn real_tools_take_the_command_and_give_it_back() {
        let base = PathBuf::from(std::env::var("CREW_TRY_TOOLS").unwrap());
        let user = PathBuf::from(std::env::var("HOME").unwrap());
        let path = std::env::var("PATH").ok();
        let programs = Writer::ALL.map(|w| crate::writer::find(w, &user, path.as_deref()));
        let dirs = [base.join("claude one"), base.join("codex")];
        dirs.iter().for_each(|d| fs::create_dir_all(d).unwrap());
        let all = [spot(0, &dirs[0]), spot(1, &dirs[1])];
        let binary = PathBuf::from(std::env::var("CREW_TRY_BINARY").unwrap());
        let (done, why) = add(&all, &programs, &binary, &base);
        println!("INSTALLED {} {why:?} {programs:?}", done.len());
        assert_eq!(done.len(), programs.iter().flatten().count());
        let read = |f: PathBuf| fs::read_to_string(f).unwrap_or_default();
        let written = || {
            [
                read(dirs[0].join(".claude.json")),
                read(dirs[1].join("config.toml")),
            ]
            .map(|t| t.contains(NAME) && t.contains(FLAG))
        };
        assert_eq!(written(), [true, true]);
        if std::env::var_os("CREW_TRY_KEEP").is_none() {
            remove(&done, &programs, &base);
            assert_eq!(written(), [false, false]);
        }
    }
}
