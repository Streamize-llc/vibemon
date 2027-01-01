//! `vibemon` and a wish makes a new plugin. The person's own Claude Code or
//! Codex opens right here with the command of Vibemon and the wish in it. When
//! they leave it, what it drew shows in its place. No AI is asked from here:
//! it is their session, in their window, and they can go on talking to it.
use crate::{
    ask::Line,
    once::{self, Stop},
    text,
    words::{tr, trf},
};
use std::{
    ffi::OsString,
    fs,
    io::{self, BufRead, Write},
    path::{Path, PathBuf},
    process::{Command, ExitStatus},
    time::SystemTime,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tool {
    Claude,
    Codex,
}
impl Tool {
    fn name(self) -> &'static str {
        match self {
            Tool::Claude => "Claude Code",
            Tool::Codex => "Codex",
        }
    }
    fn program(self) -> &'static str {
        match self {
            Tool::Claude => "claude",
            Tool::Codex => "codex",
        }
    }
    /// What it calls a command by.
    fn sign(self) -> char {
        match self {
            Tool::Claude => '/',
            Tool::Codex => '$',
        }
    }
    /// The variable and the folder of an account.
    fn account(self) -> (&'static str, &'static str) {
        match self {
            Tool::Claude => ("CLAUDE_CONFIG_DIR", ".claude"),
            Tool::Codex => ("CODEX_HOME", ".codex"),
        }
    }
}

/// One way to start: a tool and one of its accounts.
#[derive(Clone, Debug, PartialEq)]
struct Way {
    tool: Tool,
    program: PathBuf,
    /// The folder to name, where it is not the one the tool takes by itself.
    account: Option<PathBuf>,
    /// When the person last typed something there.
    used: SystemTime,
}
#[derive(Debug, PartialEq)]
enum Lack {
    Tool,
    Command,
}

fn program(path: Option<OsString>, name: &str) -> Option<PathBuf> {
    let ends: &[&str] = if cfg!(windows) {
        &[".exe", ".cmd", ".bat"]
    } else {
        &[""]
    };
    // A folder that depends on where the person stands could be anybody's.
    std::env::split_paths(&path?)
        .filter(|dir| dir.is_absolute())
        .flat_map(|dir| ends.iter().map(move |end| dir.join(format!("{name}{end}"))))
        .find(|file| runs(file))
}
#[cfg(unix)]
fn runs(file: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(file).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}
#[cfg(not(unix))]
fn runs(file: &Path) -> bool {
    file.is_file()
}

/// The accounts that have the command, the one used last first. A shell that
/// names an account means that one and no other.
fn ways(env: impl Fn(&str) -> Option<OsString>, home: &Path) -> Result<Vec<Way>, Lack> {
    let (mut all, mut lack) = (Vec::new(), Lack::Tool);
    for tool in [Tool::Claude, Tool::Codex] {
        let Some(program) = program(env("PATH"), tool.program()) else {
            continue;
        };
        lack = Lack::Command;
        let (variable, folder) = tool.account();
        let named = env(variable).filter(|v| !v.is_empty()).map(PathBuf::from);
        let own = home.join(folder);
        let accounts = match &named {
            Some(dir) => vec![dir.clone()],
            None => accounts(home, folder),
        };
        for dir in accounts {
            let base = match tool {
                Tool::Claude => &dir,
                // Codex reads one folder for all its accounts.
                Tool::Codex => &home.join(".agents"),
            };
            let file = base.join("skills").join("vibemon").join("SKILL.md");
            // Somebody else's command of this name draws nothing.
            if !fs::read_to_string(file).is_ok_and(|t| t.contains("plugin_guide")) {
                continue;
            }
            let used = fs::metadata(dir.join("history.jsonl")).and_then(|m| m.modified());
            all.push(Way {
                tool,
                program: program.clone(),
                account: (named.is_none() && dir != own).then_some(dir),
                used: used.unwrap_or(SystemTime::UNIX_EPOCH),
            })
        }
    }
    all.sort_by_key(|way| std::cmp::Reverse(way.used));
    if all.is_empty() {
        Err(lack)
    } else {
        Ok(all)
    }
}
fn accounts(home: &Path, folder: &str) -> Vec<PathBuf> {
    let more = format!("{folder}-");
    let mut all: Vec<_> = fs::read_dir(home)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| {
            let name = e.file_name();
            let name = name.to_string_lossy();
            name == folder || name.starts_with(&more)
        })
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    all.sort();
    all
}

/// What the tool is given to begin with: the command, the wish, and that it
/// is for here.
fn first(tool: Tool, wish: &str) -> String {
    let words = trf(
        "{wish} (Asked from my terminal: draw it with dots, and when it is done, tell me to type /exit to see it here.)",
        &[("wish", wish)],
    );
    format!("{}vibemon {words}", tool.sign())
}

/// One typed line, or nothing when there is nobody to type it.
fn typed(question: &str) -> Option<String> {
    let mut out = io::stdout().lock();
    let _ = write!(out, "{question} ").and_then(|_| out.flush());
    let mut line = String::new();
    match io::stdin().lock().read_line(&mut line) {
        Ok(n) if n > 0 => Some(text::clean(&line).trim().to_owned()),
        _ => None,
    }
}
fn say(words: &str) {
    let _ = writeln!(io::stdout(), "{words}");
}

/// Whether this is a wish for something new rather than the name of a plugin
/// there is. One word alone is taken for a name that was mistyped.
pub fn wished(line: &Line, words: &str) -> Result<bool, Stop> {
    Ok(words.split_whitespace().nth(1).is_some() && !once::known(line, words)?)
}

/// Has a plugin made, and gives back the one to show, if there is a new one.
pub fn make(line: &Line, wish: &str) -> Result<Option<String>, Stop> {
    // Says what is in the way before anybody thinks about a wish.
    let before = once::names(line)?;
    let home = std::env::home_dir().unwrap_or_default();
    let way = match ways(|name| std::env::var_os(name), &home) {
        Ok(all) => all.into_iter().next(),
        Err(Lack::Command) => None,
        Err(Lack::Tool) => {
            let what = tr("Claude Code or Codex draws the plugins, and neither was found here.");
            let how = tr("Install one of them and try again.");
            return Err(Stop(format!("{what} {how}"), 1));
        }
    };
    let Some(way) = way else {
        let what = tr("Claude Code and Codex do not have the command of Vibemon.");
        let how = tr("Open Vibemon and turn it on in its settings.");
        return Err(Stop(format!("{what} {how}"), 1));
    };
    let wish = match text::clean(wish).trim() {
        "" => typed(tr("What do you want to see?")).unwrap_or_default(),
        wish => wish.to_owned(),
    };
    if wish.is_empty() {
        return Ok(None);
    }
    let tool = way.tool.name();
    say(&trf(
        "{tool} opens here and draws it. When it is done, type /exit and it shows right here.",
        &[("tool", tool)],
    ));
    let mut run = Command::new(&way.program);
    run.arg(first(way.tool, &wish));
    if let Some(dir) = &way.account {
        run.env(way.tool.account().0, dir);
    }
    if wait(run).is_err() {
        let words = trf("{tool} could not be started.", &[("tool", tool)]);
        return Err(Stop(words, 1));
    }
    let after = once::names(line)?;
    let new = after
        .into_iter()
        .rfind(|n| before.iter().all(|b| b.id != n.id));
    let Some(new) = new else {
        say(tr(
            "There is no new plugin for the terminal. Drafts are in Vibemon, under Make your own.",
        ));
        return Ok(None);
    };
    if !new.placed {
        let name = text::cut(&text::clean(&new.title), 40);
        let asked = trf(
            "“{name}” is ready. Put it on your board? Enter puts it there, n only shows it.",
            &[("name", &name)],
        );
        if typed(&asked).is_some_and(|said| yes(&said)) {
            let note = once::place(line, &new.id)?;
            if !note.is_empty() {
                // The picture comes over this, so it waits to be read.
                typed(&format!("{note} {}", tr("Enter goes on.")));
            }
        }
    }
    Ok(Some(new.id))
}
fn yes(said: &str) -> bool {
    // i18n-ok: what a Korean keyboard gives for y, and yes itself.
    const YES: [&str; 7] = ["", "y", "yes", "ㅛ", "네", "예", "응"]; // i18n-ok
    YES.contains(&said.to_lowercase().as_str())
}

/// Runs the tool in this terminal until it is left. Ctrl+C and Ctrl+Z are for
/// the tool: this one stops when the tool has stopped, and goes on with it.
#[cfg(unix)]
fn wait(mut run: Command) -> io::Result<()> {
    use signal_hook::{
        consts::{SIGINT, SIGTSTP},
        flag,
        low_level::unregister,
    };
    use std::{os::unix::process::ExitStatusExt, sync::Arc};
    // Taken rather than ignored: the tool would inherit that it is ignored.
    let held = [
        flag::register(SIGINT, Arc::default())?,
        flag::register(SIGTSTP, Arc::default())?,
    ];
    let child = run.spawn().and_then(|child| {
        let pid = child.id() as libc::pid_t;
        loop {
            let mut status = 0;
            // SAFETY: the child is ours and nobody else waits for it.
            if unsafe { libc::waitpid(pid, &mut status, libc::WUNTRACED) } < 0 {
                let why = io::Error::last_os_error();
                if why.kind() == io::ErrorKind::Interrupted {
                    continue;
                }
                return Err(why);
            }
            if libc::WIFSTOPPED(status) {
                // SAFETY: this program stops too, so that the shell gets the
                // terminal. The next line runs when the person comes back.
                unsafe {
                    libc::raise(libc::SIGSTOP);
                    libc::kill(pid, libc::SIGCONT);
                }
                continue;
            }
            return Ok(ExitStatus::from_raw(status));
        }
    });
    for id in held {
        unregister(id);
    }
    child.map(drop)
}
#[cfg(windows)]
fn wait(mut run: Command) -> io::Result<()> {
    use windows_sys::Win32::System::Console::SetConsoleCtrlHandler;
    unsafe extern "system" fn held(_: u32) -> windows_sys::core::BOOL {
        1
    }
    // SAFETY: the handler only says that there is nothing to do.
    unsafe { SetConsoleCtrlHandler(Some(held), 1) };
    let done: io::Result<ExitStatus> = run.status();
    // SAFETY: the same one is taken away again.
    unsafe { SetConsoleCtrlHandler(Some(held), 0) };
    done.map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::words;
    use std::time::Duration;

    struct Computer(tempfile::TempDir);
    impl Computer {
        fn new() -> Self {
            Self(tempfile::tempdir().unwrap())
        }
        fn at(&self, path: &str) -> PathBuf {
            self.0.path().join(path)
        }
        fn write(&self, path: &str, words: &str) -> PathBuf {
            let path = self.at(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, words).unwrap();
            path
        }
        fn install(&self, tool: Tool) -> PathBuf {
            let end = if cfg!(windows) { ".cmd" } else { "" };
            let file = self.write(&format!("bin/{}{end}", tool.program()), "");
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
            }
            file
        }
        /// An account that was used so many seconds ago.
        fn account(&self, dir: &str, ago: u64) {
            let file = self.write(&format!("{dir}/history.jsonl"), "{}");
            let then = SystemTime::now() - Duration::from_secs(ago);
            let file = fs::File::options().write(true).open(file).unwrap();
            file.set_modified(then).unwrap()
        }
        fn command(&self, dir: &str) {
            self.write(
                &format!("{dir}/skills/vibemon/SKILL.md"),
                "Call plugin_guide.",
            );
        }
        fn ways(&self, named: &[(&str, PathBuf)]) -> Result<Vec<(Tool, Option<PathBuf>)>, Lack> {
            let env = |name: &str| {
                let mut named = named.iter().filter(|(n, _)| *n == name);
                match name {
                    "PATH" => Some(self.at("bin").into_os_string()),
                    _ => named.next().map(|(_, dir)| dir.clone().into_os_string()),
                }
            };
            let all = ways(env, self.0.path())?;
            Ok(all.into_iter().map(|w| (w.tool, w.account)).collect())
        }
    }

    #[test]
    fn the_account_used_last_is_the_one() {
        let c = Computer::new();
        assert_eq!(c.ways(&[]), Err(Lack::Tool));
        c.install(Tool::Claude);
        assert_eq!(c.ways(&[]), Err(Lack::Command));
        c.account(".claude", 5000);
        c.account(".claude-work", 50);
        c.account(".claude-new", 5);
        c.command(".claude");
        c.command(".claude-work");
        // Not ours, though it has the name.
        c.write(".claude-new/skills/vibemon/SKILL.md", "Sing.");
        let work = (Tool::Claude, Some(c.at(".claude-work")));
        let own = (Tool::Claude, None);
        assert_eq!(c.ways(&[]), Ok(vec![work.clone(), own.clone()]));
        // A shell that names an account means it, and it is named already.
        let named = [("CLAUDE_CONFIG_DIR", c.at(".claude"))];
        assert_eq!(c.ways(&named), Ok(vec![own.clone()]));
        let named = [("CLAUDE_CONFIG_DIR", c.at(".claude-new"))];
        assert_eq!(c.ways(&named), Err(Lack::Command));
        // Codex has one folder of commands for all its accounts.
        c.install(Tool::Codex);
        c.account(".codex", 20);
        assert_eq!(c.ways(&[]).unwrap().len(), 2);
        c.command(".agents");
        assert_eq!(c.ways(&[]), Ok(vec![(Tool::Codex, None), work, own]));
    }
    #[test]
    fn a_program_is_only_taken_from_a_whole_path() {
        let c = Computer::new();
        let file = c.install(Tool::Claude);
        let of = |dirs: &[PathBuf]| program(std::env::join_paths(dirs).ok(), "claude");
        assert_eq!(of(&["bin".into(), "".into(), ".".into()]), None);
        assert_eq!(of(&["bin".into(), c.at("none"), c.at("bin")]), Some(file));
        assert_eq!(program(None, "claude"), None);
    }
    #[test]
    fn the_command_comes_first_and_the_wish_in_their_words() {
        words::set("en");
        let claude = first(Tool::Claude, "--version of \"today\"");
        assert!(claude.starts_with("/vibemon --version of \"today\" ("));
        words::set("ko");
        let codex = first(Tool::Codex, "오늘 쓴 비용");
        assert!(
            codex.starts_with("$vibemon 오늘 쓴 비용 (터미널에서"),
            "{codex}"
        );
        // One line: a command file on Windows takes no more.
        assert!(!codex.contains('\n') && codex.contains("/exit"));
        assert!(yes("") && yes("Y") && yes("네") && !yes("n") && !yes("아니"));
    }
}
