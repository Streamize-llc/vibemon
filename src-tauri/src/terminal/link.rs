//! The command `vibemon`: a link to the program inside the app, in a folder
//! where terminals look for commands. It is made when the person turns the
//! switch on, follows the app when that moves and goes when the switch goes
//! off. A file that is not ours is never replaced or removed, and nobody's
//! shell files are ever written to.
use buddy::i18n::{tr, trf};
use buddy::state::Terminal;
use std::{
    ffi::OsStr,
    fs, io,
    path::{Path, PathBuf},
};

/// What the person types.
pub const COMMAND: &str = "vibemon";
/// The program the command starts, next to the app's own.
#[cfg(not(windows))]
pub const PROGRAM: &str = "vibemon-terminal";
#[cfg(windows)]
pub const PROGRAM: &str = "vibemon-terminal.exe";
/// Windows starts a command from a small file. This line in it says whose.
#[cfg(any(windows, test))]
const MARK: &str = "rem Made by Vibemon. Switched off in Vibemon, it is deleted.";

/// What there is to know about this computer before the link is made.
pub struct Computer<'a> {
    pub home: &'a Path,
    /// The program inside the app.
    pub program: &'a Path,
    /// The folders a command may go to, the best first. The first one is made
    /// when it is missing and none of the others will do.
    pub folders: Vec<PathBuf>,
    /// Where terminals look for commands, as far as it is known without
    /// asking.
    pub known: Vec<PathBuf>,
    /// The person's shell.
    pub shell: PathBuf,
    /// Asks the shell where it looks. It runs the person's own shell files,
    /// so it is only called when `known` does not answer it.
    pub ask: &'a dyn Fn(&Path) -> Option<Vec<PathBuf>>,
}

/// What is at a path the command would have.
#[derive(Debug, PartialEq)]
enum There {
    Nothing,
    /// Ours, and what it starts.
    Ours(PathBuf),
    Theirs,
}

/// Makes the command, or puts it right. `old` is what was made before.
pub fn make(on: &Computer, old: &Terminal) -> Result<Terminal, String> {
    if !on.program.is_file() {
        return Err(tr("A part of Vibemon is missing. Install it again.").into());
    }
    if passing(on.program) {
        return Err(
            tr("Move Vibemon to the Applications folder first, then open it there.").into(),
        );
    }
    let (folder, listed, asked) = choose(on);
    let link = folder.join(file_name());
    // A second program of that name would hide this one, or this one it. A
    // folder, or a link to nothing, is no program.
    let all = on.known.iter().chain(&asked);
    if let Some(theirs) = all
        .map(|dir| dir.join(file_name()))
        .find(|path| path.is_file() && there(path) == There::Theirs)
    {
        return Err(taken(on, &theirs));
    }
    fs::create_dir_all(&folder).map_err(|_| refused(on, &folder))?;
    match there(&link) {
        There::Ours(target) if target == on.program && !outdated(&link, on.program) => {}
        There::Nothing => write(on.program, &link, false).map_err(|e| because(on, &link, e))?,
        There::Ours(_) => write(on.program, &link, true).map_err(|e| because(on, &link, e))?,
        There::Theirs => return Err(taken(on, &link)),
    }
    let before = Path::new(&old.link);
    if !old.link.is_empty() && before != link {
        let _ = remove(before);
    }
    let (line, file) = if listed {
        Default::default()
    } else {
        line(&on.shell)
    };
    Ok(Terminal {
        on: true,
        settled: true,
        link: link.to_string_lossy().into_owned(),
        line,
        file,
    })
}

/// Takes the command away again if it is ours.
pub fn remove(link: &Path) -> io::Result<()> {
    match there(link) {
        There::Ours(_) => fs::remove_file(link),
        _ => Ok(()),
    }
}

/// Whether the command has to be made again, after an update or because the
/// app moved. One that somebody else put there stays.
pub fn stale(state: &Terminal, program: &Path) -> bool {
    if state.link.is_empty() {
        return false;
    }
    let link = Path::new(&state.link);
    match there(link) {
        There::Nothing => true,
        There::Ours(target) => target != program || outdated(link, program),
        There::Theirs => false,
    }
}
/// Whether the command is still there and ours.
pub fn stands(state: &Terminal) -> bool {
    !state.link.is_empty() && matches!(there(Path::new(&state.link)), There::Ours(_))
}

/// The path as people write it.
pub fn short(path: &Path, home: &Path) -> String {
    match path.strip_prefix(home) {
        Ok(rest) if !cfg!(windows) => format!("~/{}", rest.display()),
        _ => path.display().to_string(),
    }
}
fn taken(on: &Computer, path: &Path) -> String {
    trf(
        "Another program already has the name vibemon: {path}. It was left as it is.",
        &[("path", &short(path, on.home))],
    )
}
fn refused(on: &Computer, path: &Path) -> String {
    trf(
        "The command couldn't be put in {path}. Check that you may write there.",
        &[("path", &short(path, on.home))],
    )
}
fn because(on: &Computer, link: &Path, e: io::Error) -> String {
    match e.kind() {
        // Someone put it there a moment ago.
        io::ErrorKind::AlreadyExists => taken(on, link),
        io::ErrorKind::InvalidInput => {
            tr("The name of the folder Vibemon is in can't be used for this. Install Vibemon in its usual folder.").into()
        }
        _ => refused(on, link.parent().unwrap_or(link)),
    }
}

/// The first folder that is there, can be written to and is looked in,
/// whether it is looked in, and what the shell said if it was asked.
fn choose(on: &Computer) -> (PathBuf, bool, Vec<PathBuf>) {
    let fit: Vec<&PathBuf> = on.folders.iter().filter(|d| writable(d)).collect();
    let first = fit.first().filter(|d| holds(&on.known, d));
    if let Some(dir) = first {
        return (dir.to_path_buf(), true, Vec::new());
    }
    let asked = (!on.shell.as_os_str().is_empty())
        .then(|| (on.ask)(&on.shell))
        .flatten()
        .unwrap_or_default();
    if let Some(dir) = fit
        .into_iter()
        .find(|d| holds(&asked, d) || holds(&on.known, d))
    {
        return (dir.clone(), true, asked);
    }
    let dir = on.folders.first().cloned().unwrap_or_default();
    let listed = holds(&asked, &dir) || holds(&on.known, &dir);
    (dir, listed, asked)
}
fn holds(all: &[PathBuf], dir: &Path) -> bool {
    all.iter().any(|d| same(d, dir))
}
/// Windows does not tell capitals from small letters in a path.
fn same(a: &Path, b: &Path) -> bool {
    if cfg!(windows) {
        let plain = |p: &Path| {
            let text = p.to_string_lossy().to_lowercase().replace('/', "\\");
            text.trim_end_matches('\\').to_owned()
        };
        return plain(a) == plain(b);
    }
    a.components().eq(b.components())
}
/// Tried out, because rights and what a folder allows are two things.
fn writable(dir: &Path) -> bool {
    if !dir.is_dir() {
        return false;
    }
    let probe = dir.join(format!(".vibemon-{}", uuid::Uuid::new_v4().simple()));
    let fine = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
        .is_ok();
    let _ = fs::remove_file(probe);
    fine
}
/// An app opened from the file it was downloaded in, or from the hidden place
/// a Mac runs a new app from, is gone after the next start.
pub fn passing(program: &Path) -> bool {
    cfg!(target_os = "macos")
        && (program.starts_with("/Volumes")
            || program
                .components()
                .any(|c| c.as_os_str() == "AppTranslocation"))
}

/// The one line that makes terminals look in the first folder, and the file
/// it belongs in. No file means it is typed once.
fn line(shell: &Path) -> (String, String) {
    let (line, file) = if cfg!(windows) {
        (
            r#"$env:Path += ";$env:LOCALAPPDATA\Microsoft\WindowsApps""#,
            "$PROFILE",
        )
    } else {
        let name = shell.file_name().unwrap_or_default().to_string_lossy();
        match &*name {
            "fish" => ("fish_add_path ~/.local/bin", ""),
            "bash" => (r#"export PATH="$HOME/.local/bin:$PATH""#, "~/.bash_profile"),
            _ => (r#"export PATH="$HOME/.local/bin:$PATH""#, "~/.zshrc"),
        }
    };
    (line.into(), file.into())
}

// ---- updates on Windows ------------------------------------------------------

/// The names it can take there. A terminal may stay open over several updates,
/// and its program keeps its name as long. The installer knows them as well
/// (packaging/windows/installer.nsh).
fn aside(program: &Path) -> [PathBuf; 4] {
    ["old", "old2", "old3", "old4"].map(|end| program.with_extension(end))
}
/// Windows does not replace a program while it runs, but lets it be renamed.
/// So the one a terminal may be showing goes out of an installer's way.
pub fn make_way() {
    if let Some(program) = program().filter(|_| cfg!(windows)) {
        step_aside(&program)
    }
}
/// Nothing was installed, or something was: then the old one goes as soon as
/// no terminal shows it any more.
pub fn come_back() {
    if let Some(program) = program().filter(|_| cfg!(windows)) {
        step_back(&program)
    }
}
fn step_aside(program: &Path) {
    if program.is_file() {
        sweep(program);
        if let Some(free) = aside(program).into_iter().find(|old| !old.exists()) {
            let _ = fs::rename(program, free);
        }
    }
}
fn step_back(program: &Path) {
    if program.is_file() {
        return sweep(program);
    }
    let made = |old: &PathBuf| old.metadata().and_then(|m| m.modified()).ok();
    let there = aside(program).into_iter().filter(|old| old.is_file());
    if let Some(last) = there.max_by_key(made) {
        let _ = fs::rename(last, program);
    }
}
/// One that still runs can't be deleted and stays for the next time.
fn sweep(program: &Path) {
    for old in aside(program) {
        let _ = fs::remove_file(old);
    }
}

// ---- what is written ---------------------------------------------------------

#[cfg(not(windows))]
use linked::*;
#[cfg(not(windows))]
mod linked {
    use super::*;

    pub fn file_name() -> &'static str {
        COMMAND
    }
    pub(super) fn there(path: &Path) -> There {
        match fs::symlink_metadata(path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => There::Nothing,
            Ok(at) if at.file_type().is_symlink() => match fs::read_link(path) {
                Ok(target) if target.file_name().is_some_and(|n| n == PROGRAM) => {
                    There::Ours(target)
                }
                _ => There::Theirs,
            },
            // Also what can't be looked at.
            _ => There::Theirs,
        }
    }
    /// A link holds nothing that could be old.
    pub fn outdated(_: &Path, _: &Path) -> bool {
        false
    }
    pub fn write(program: &Path, link: &Path, ours: bool) -> io::Result<()> {
        use std::os::unix::fs::symlink;
        if !ours {
            // Fails when something came there in the meantime.
            return symlink(program, link);
        }
        let beside = link.with_file_name(format!(".vibemon-{}", uuid::Uuid::new_v4().simple()));
        symlink(program, &beside)?;
        fs::rename(&beside, link).inspect_err(|_| {
            let _ = fs::remove_file(&beside);
        })
    }
}

#[cfg(windows)]
use written::*;
/// Making a link needs special rights on Windows, so there it is a file of a
/// few lines. The tests run it everywhere.
#[cfg(any(windows, test))]
mod written {
    use super::*;

    /// The folders a path may start with, as the file writes them.
    fn bases() -> Vec<(&'static str, PathBuf)> {
        ["LOCALAPPDATA", "USERPROFILE"]
            .into_iter()
            .filter_map(|name| {
                let at = std::env::var_os(name)?;
                (!at.is_empty()).then(|| (name, at.into()))
            })
            .collect()
    }
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn file_name() -> &'static str {
        "vibemon.cmd"
    }
    pub(super) fn there(path: &Path) -> There {
        there_from(path, &bases())
    }
    pub(super) fn there_from(path: &Path, bases: &[(&str, PathBuf)]) -> There {
        match fs::symlink_metadata(path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => There::Nothing,
            Ok(at) if at.is_file() && at.len() < 4096 => {
                let text = fs::read_to_string(path).unwrap_or_default();
                if !text.lines().any(|l| l.trim_end() == MARK) {
                    return There::Theirs;
                }
                let set = text
                    .lines()
                    .find_map(|l| l.strip_prefix("set \"VIBEMON_AT="));
                let at = set.and_then(|l| l.trim_end().strip_suffix('"'));
                There::Ours(at.map(|at| full(at, bases)).unwrap_or_default())
            }
            _ => There::Theirs,
        }
    }
    fn full(at: &str, bases: &[(&str, PathBuf)]) -> PathBuf {
        for (name, base) in bases {
            if let Some(rest) = at.strip_prefix(&format!("%{name}%\\")) {
                return base.join(rest.replace("%%", "%"));
            }
        }
        at.replace("%%", "%").into()
    }
    /// The words around the path can change with a version.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn outdated(link: &Path, program: &Path) -> bool {
        fs::read_to_string(link).ok() != text(program, &bases())
    }
    /// Such a file is read in an older alphabet, so a person's name in the
    /// path is left to Windows to fill in. What is still not plain can't be
    /// written.
    pub(super) fn text(program: &Path, bases: &[(&str, PathBuf)]) -> Option<String> {
        let near = bases.iter().find_map(|(name, base)| {
            let rest = program.strip_prefix(base).ok()?;
            Some((format!("%{name}%\\"), rest.to_str()?))
        });
        let (start, rest) = match near {
            Some(near) => near,
            None => (String::new(), program.to_str()?),
        };
        let odd = |c: char| !(' '..='~').contains(&c) || c == '"';
        if rest.contains(odd) {
            return None;
        }
        let at = format!("{start}{}", rest.replace('%', "%%"));
        Some(
            [
                "@echo off",
                MARK,
                "setlocal",
                &format!("set \"VIBEMON_AT={at}\""),
                "if not exist \"%VIBEMON_AT%\" (",
                "  echo Vibemon is not where it was. Open Vibemon once, then try again. 1>&2",
                "  exit /b 1",
                ")",
                "\"%VIBEMON_AT%\" %*",
                "",
            ]
            .join("\r\n"),
        )
    }
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn write(program: &Path, link: &Path, ours: bool) -> io::Result<()> {
        let text = text(program, &bases()).ok_or(io::ErrorKind::InvalidInput)?;
        put(&text, link, ours)
    }
    pub(super) fn put(text: &str, link: &Path, ours: bool) -> io::Result<()> {
        use std::io::Write;
        let fresh = |path: &Path| {
            let mut file = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(path)?;
            file.write_all(text.as_bytes())
        };
        if !ours {
            return fresh(link);
        }
        let beside = link.with_file_name(format!(".vibemon-{}", uuid::Uuid::new_v4().simple()));
        fresh(&beside)
            .and_then(|()| fs::rename(&beside, link))
            .inspect_err(|_| {
                let _ = fs::remove_file(&beside);
            })
    }
}

// ---- this computer -----------------------------------------------------------

/// The program inside the app that runs now.
pub fn program() -> Option<PathBuf> {
    Some(std::env::current_exe().ok()?.parent()?.join(PROGRAM))
}
/// The folders a command may go to on this computer.
pub fn folders(home: &Path) -> Vec<PathBuf> {
    #[cfg(windows)]
    {
        let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
        let local = local.unwrap_or_else(|| home.join("AppData").join("Local"));
        vec![local.join("Microsoft").join("WindowsApps")]
    }
    #[cfg(not(windows))]
    vec![
        home.join(".local/bin"),
        "/opt/homebrew/bin".into(),
        "/usr/local/bin".into(),
    ]
}
/// Where every terminal looks, whatever the person's shell files add.
pub fn known() -> Vec<PathBuf> {
    let mut all = whole(&std::env::var_os("PATH").unwrap_or_default());
    if cfg!(target_os = "macos") {
        let more = fs::read_dir("/etc/paths.d").into_iter().flatten().flatten();
        let files = [PathBuf::from("/etc/paths")];
        for file in files.into_iter().chain(more.map(|f| f.path())) {
            let text = fs::read_to_string(file).unwrap_or_default();
            all.extend(
                text.lines()
                    .map(str::trim)
                    .filter(|l| l.starts_with('/'))
                    .map(PathBuf::from),
            )
        }
    }
    all
}
/// The folders in a list of them. One that depends on where somebody stands
/// says nothing about a new terminal.
fn whole(path: &OsStr) -> Vec<PathBuf> {
    std::env::split_paths(path)
        .filter(|p| p.is_absolute())
        .collect()
}
/// The shell a new terminal starts with.
pub fn shell() -> PathBuf {
    if cfg!(windows) {
        return PathBuf::new();
    }
    let own = std::env::var_os("SHELL").map(PathBuf::from);
    own.filter(|s| s.is_absolute() && s.is_file())
        .unwrap_or_else(|| "/bin/zsh".into())
}

/// Starts the person's shell the way a new terminal does and has it say where
/// it looks for commands. Everything else it says is dropped, it has no
/// terminal to draw on, and it is stopped after a few seconds.
#[cfg(unix)]
pub fn ask(shell: &Path) -> Option<Vec<PathBuf>> {
    ask_within(shell, std::time::Duration::from_secs(4))
}
#[cfg(unix)]
fn ask_within(shell: &Path, limit: std::time::Duration) -> Option<Vec<PathBuf>> {
    use std::{
        io::Read,
        os::unix::process::CommandExt,
        process::{Command, Stdio},
        sync::mpsc,
        time::Instant,
    };
    let mark = format!("vibemon-{}", uuid::Uuid::new_v4().simple());
    let mut cmd = Command::new(shell);
    cmd.args(["-l", "-i", "-c"])
        .arg(format!("echo {mark}; /usr/bin/printenv PATH; echo {mark}"))
        .current_dir(std::env::temp_dir())
        .env("TERM", "dumb")
        // A shell that asks whether it may update itself would wait for ever.
        .env("DISABLE_AUTO_UPDATE", "true")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    // SAFETY: setsid is safe to call between fork and exec. It gives the shell
    // a group of its own, so that all it starts can be stopped, and takes any
    // terminal away from it.
    unsafe {
        cmd.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    let mut child = cmd.spawn().ok()?;
    let mut out = child.stdout.take()?;
    let (send, came) = mpsc::channel();
    std::thread::spawn(move || {
        let mut part = [0; 4096];
        while let Ok(n @ 1..) = out.read(&mut part) {
            if send.send(part[..n].to_vec()).is_err() {
                break;
            }
        }
    });
    let until = Instant::now() + limit;
    let mut said = Vec::new();
    let between = |said: &[u8]| {
        let text = String::from_utf8_lossy(said).into_owned();
        let mut parts = text.split(&mark);
        let (_, path, _) = (parts.next()?, parts.next()?, parts.next()?);
        Some(path.trim().to_owned())
    };
    let path = loop {
        if let Some(path) = between(&said) {
            break Some(path);
        }
        let left = until.saturating_duration_since(Instant::now());
        match came.recv_timeout(left) {
            Ok(part) if said.len() < 256 * 1024 => said.extend(part),
            _ => break None,
        }
    };
    if let Ok(id @ 2..) = libc::pid_t::try_from(child.id()) {
        // SAFETY: the shell has not been waited for yet, so the number is
        // still its own, and so is the group.
        unsafe {
            libc::killpg(id, libc::SIGKILL);
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    let all = whole(path?.as_ref());
    (!all.is_empty()).then_some(all)
}
/// The path of a Windows terminal is the one this program has.
#[cfg(not(unix))]
pub fn ask(_: &Path) -> Option<Vec<PathBuf>> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_update_finds_the_way_free_and_one_that_fails_leaves_the_program() {
        let temp = tempfile::tempdir().unwrap();
        let program = temp.path().join(PROGRAM);
        let all = || fs::read_dir(temp.path()).unwrap().count();
        step_back(&program);
        step_aside(&program);
        assert_eq!(all(), 0);
        fs::write(&program, "first").unwrap();
        step_aside(&program);
        assert!(!program.exists());
        step_back(&program);
        assert_eq!(fs::read_to_string(&program).unwrap(), "first");
        step_aside(&program);
        fs::write(&program, "second").unwrap();
        step_back(&program);
        assert_eq!(fs::read_to_string(&program).unwrap(), "second");
        assert_eq!(all(), 1);
        // A terminal is open since the update before that. A folder can't be
        // deleted like a file either, and stands for its program here.
        fs::create_dir(program.with_extension("old")).unwrap();
        step_aside(&program);
        assert!(!program.exists(), "the way must be free");
        step_back(&program);
        assert_eq!(fs::read_to_string(&program).unwrap(), "second");
        step_aside(&program);
        fs::write(&program, "third").unwrap();
        step_back(&program);
        assert_eq!(fs::read_to_string(&program).unwrap(), "third");
        assert_eq!(all(), 2);
    }

    #[test]
    fn a_command_file_finds_the_app_whatever_the_persons_name_is() {
        let bases = [("LOCALAPPDATA", PathBuf::from("/사람/Local"))];
        let program = Path::new("/사람/Local/VibeMon/50% off/vibemon-terminal.exe");
        let text = written::text(program, &bases).unwrap();
        assert!(text.is_ascii());
        assert!(
            text.contains(
                "set \"VIBEMON_AT=%LOCALAPPDATA%\\VibeMon/50%% off/vibemon-terminal.exe\"\r\n"
            ),
            "{text}"
        );
        let temp = tempfile::tempdir().unwrap();
        let link = temp.path().join("vibemon.cmd");
        written::put(&text, &link, false).unwrap();
        assert_eq!(
            written::there_from(&link, &bases),
            There::Ours(program.into())
        );
        // Again only where it is known to be ours.
        assert_eq!(
            written::put(&text, &link, false).unwrap_err().kind(),
            io::ErrorKind::AlreadyExists
        );
        written::put(&text, &link, true).unwrap();
        fs::write(&link, "@echo off\r\necho mine\r\n").unwrap();
        assert_eq!(written::there(&link), There::Theirs);
        assert_eq!(written::there(&temp.path().join("none")), There::Nothing);
        // A folder that can't be written in such a file is said, not guessed.
        assert_eq!(
            written::text(Path::new("/다른 곳/vibemon-terminal.exe"), &bases),
            None
        );
        assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 1);
    }
}

#[cfg(all(test, unix))]
mod unix_tests {
    use super::*;
    use std::{
        cell::Cell,
        os::unix::fs::{symlink, PermissionsExt},
        time::{Duration, Instant},
    };

    struct Mac {
        temp: tempfile::TempDir,
        asked: Cell<usize>,
    }
    impl Mac {
        /// A made-up home with the three folders, and the app in it.
        fn new(folders: &[&str]) -> Self {
            let temp = tempfile::tempdir().unwrap();
            for dir in folders.iter().chain(&["App/Contents/MacOS"]) {
                fs::create_dir_all(temp.path().join(dir)).unwrap();
            }
            let mac = Self {
                temp,
                asked: Cell::new(0),
            };
            fs::write(mac.program("App"), "program").unwrap();
            mac
        }
        fn at(&self, name: &str) -> PathBuf {
            self.temp.path().join(name)
        }
        fn program(&self, app: &str) -> PathBuf {
            self.at(app).join("Contents/MacOS").join(PROGRAM)
        }
        fn make(
            &self,
            app: &str,
            known: &[&str],
            shell: Option<&[&str]>,
            old: &Terminal,
        ) -> Result<Terminal, String> {
            let ask = |_: &Path| {
                self.asked.set(self.asked.get() + 1);
                shell.map(|all| all.iter().map(|d| self.at(d)).collect())
            };
            make(
                &Computer {
                    home: self.temp.path(),
                    program: &self.program(app),
                    folders: ["local", "brew", "usr"].map(|d| self.at(d)).into(),
                    known: known.iter().map(|d| self.at(d)).collect(),
                    shell: "/bin/zsh".into(),
                    ask: &ask,
                },
                old,
            )
        }
    }

    #[test]
    fn the_first_folder_that_terminals_look_in_gets_the_command() {
        let none = Terminal::default();
        // Known without asking: the shell is not started.
        let mac = Mac::new(&["local", "brew", "usr"]);
        let made = mac.make("App", &["local"], None, &none).unwrap();
        let link = mac.at("local/vibemon");
        assert_eq!((made.on, Path::new(&made.link)), (true, &*link));
        assert_eq!((&*made.line, mac.asked.get()), ("", 0));
        assert_eq!(fs::read_link(&link).unwrap(), mac.program("App"));
        assert!(stands(&made) && !stale(&made, &mac.program("App")));

        // The shell looks in one that is not known.
        let mac = Mac::new(&["local", "brew", "usr"]);
        let made = mac.make("App", &["usr"], Some(&["brew"]), &none).unwrap();
        assert_eq!(Path::new(&made.link), mac.at("brew/vibemon"));
        assert_eq!((&*made.line, mac.asked.get()), ("", 1));

        // A folder that can't be written to is passed over.
        let mac = Mac::new(&["local", "usr"]);
        let locked = fs::Permissions::from_mode(0o555);
        fs::set_permissions(mac.at("local"), locked).unwrap();
        let made = mac.make("App", &["local", "usr"], None, &none).unwrap();
        assert_eq!(Path::new(&made.link), mac.at("usr/vibemon"));

        // None of them: the first is made, with the line that is missing.
        let mac = Mac::new(&[]);
        let made = mac.make("App", &[], None, &none).unwrap();
        assert_eq!(Path::new(&made.link), mac.at("local/vibemon"));
        assert_eq!(
            (&*made.line, &*made.file),
            (r#"export PATH="$HOME/.local/bin:$PATH""#, "~/.zshrc")
        );
        // Added since: the line goes.
        let again = mac.make("App", &[], Some(&["local"]), &made).unwrap();
        assert_eq!((&*again.line, &again.link), ("", &made.link));
        // Nothing but the command was left anywhere.
        assert_eq!(fs::read_dir(mac.at("local")).unwrap().count(), 1);
    }

    #[test]
    fn what_is_not_ours_is_neither_replaced_nor_removed() {
        let none = Terminal::default();
        type Put = fn(&Path);
        let others: [Put; 3] = [
            |p| fs::write(p, "#!/bin/sh\necho mine\n").unwrap(),
            |p| symlink("/somewhere/else/vibemon", p).unwrap(),
            |p| fs::create_dir(p).unwrap(),
        ];
        for put in others {
            let mac = Mac::new(&["local", "usr"]);
            let link = mac.at("local/vibemon");
            put(&link);
            let before = fs::symlink_metadata(&link).unwrap().modified().unwrap();
            let why = mac.make("App", &["local"], None, &none).unwrap_err();
            assert!(why.contains("~/local/vibemon"), "{why}");
            remove(&link).unwrap();
            let after = fs::symlink_metadata(&link).unwrap().modified().unwrap();
            assert_eq!(before, after);
            let state = Terminal {
                on: true,
                link: link.to_string_lossy().into(),
                ..none.clone()
            };
            assert!(!stands(&state) && !stale(&state, &mac.program("App")));
        }
        // Also one in another folder, which this one would hide.
        let mac = Mac::new(&["local", "usr"]);
        fs::write(mac.at("usr/vibemon"), "mine").unwrap();
        assert!(mac.make("App", &["local", "usr"], None, &none).is_err());
        assert!(!mac.at("local/vibemon").exists());
        // Or one only the person's shell knows of.
        let why = mac.make("App", &[], Some(&["local", "usr"]), &none);
        assert!(why.unwrap_err().contains("~/usr/vibemon"));
        assert!(!mac.at("local/vibemon").exists());
    }

    #[test]
    fn what_no_terminal_would_start_is_not_in_the_way() {
        let none = Terminal::default();
        let mac = Mac::new(&["local", "folder/vibemon", "gone", "shut"]);
        symlink("/no/such/program", mac.at("gone/vibemon")).unwrap();
        fs::write(mac.at("file"), "").unwrap();
        let shut = |mode| fs::set_permissions(mac.at("shut"), fs::Permissions::from_mode(mode));
        shut(0).unwrap();
        let known = ["local", "folder", "gone", "file", "shut", "missing"];
        let made = mac.make("App", &known, None, &none);
        shut(0o755).unwrap();
        assert_eq!(Path::new(&made.unwrap().link), mac.at("local/vibemon"));
    }

    #[test]
    fn a_folder_that_depends_on_where_one_stands_is_not_looked_in() {
        let path = std::env::join_paths(["", ".", "bin", "/one"]).unwrap();
        assert_eq!(whole(&path), [PathBuf::from("/one")]);
    }

    #[test]
    fn the_command_follows_the_app_and_goes_with_the_switch() {
        let mac = Mac::new(&["local", "usr", "Moved/Contents/MacOS"]);
        let made = mac
            .make("App", &["usr"], None, &Terminal::default())
            .unwrap();
        assert_eq!(Path::new(&made.link), mac.at("usr/vibemon"));
        fs::rename(mac.program("App"), mac.program("Moved")).unwrap();
        assert!(stale(&made, &mac.program("Moved")));
        // Now the person's shell looks in a better folder: only one stays.
        let moved = mac.make("Moved", &["local"], None, &made).unwrap();
        assert_eq!(
            fs::read_link(&moved.link).unwrap(),
            mac.program("Moved"),
            "{moved:?}"
        );
        assert!(!stale(&moved, &mac.program("Moved")));
        assert!(fs::symlink_metadata(&made.link).is_err());
        // The same place again, for an app that moved.
        fs::create_dir_all(mac.at("Third/Contents/MacOS")).unwrap();
        fs::rename(mac.program("Moved"), mac.program("Third")).unwrap();
        let third = mac.make("Third", &["local"], None, &moved).unwrap();
        assert_eq!(fs::read_link(&third.link).unwrap(), mac.program("Third"));
        fs::remove_file(&third.link).unwrap();
        assert!(stale(&third, &mac.program("Third")));
        let back = mac.make("Third", &["local"], None, &third).unwrap();
        remove(Path::new(&back.link)).unwrap();
        assert!(fs::symlink_metadata(&back.link).is_err());
        assert_eq!(fs::read_dir(mac.at("local")).unwrap().count(), 0);
        // An app without the program says so and makes nothing.
        assert!(mac.make("App", &["local"], None, &back).is_err());
        assert_eq!(fs::read_dir(mac.at("local")).unwrap().count(), 0);
    }

    #[test]
    fn the_shell_says_where_it_looks_and_is_never_waited_for_long() {
        let temp = tempfile::tempdir().unwrap();
        let shell = |name: &str, body: &str| {
            let file = temp.path().join(name);
            fs::write(&file, format!("#!/bin/sh\n{body}\n")).unwrap();
            fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
            file
        };
        // What the person's files print is dropped.
        let chatty = shell(
            "chatty",
            "test \"$1 $2 $3\" = '-l -i -c' || exit 1\necho 'Welcome /not/this'\nPATH=\"/one two/bin:relative:/opt/x\" /bin/sh -c \"$4\"",
        );
        let all = ask_within(&chatty, Duration::from_secs(20)).unwrap();
        assert_eq!(all, [PathBuf::from("/one two/bin"), "/opt/x".into()]);
        // One that waits, with something it started, is stopped with it.
        let gone = temp.path().join("late");
        let stuck = shell(
            "stuck",
            &format!("(sleep 2; touch '{}') &\nsleep 60", gone.display()),
        );
        let began = Instant::now();
        assert_eq!(ask_within(&stuck, Duration::from_millis(300)), None);
        assert!(began.elapsed() < Duration::from_secs(5));
        std::thread::sleep(Duration::from_millis(2300));
        assert!(!gone.exists(), "what it started must be gone too");
        assert_eq!(
            ask_within(&shell("broken", "exit 3"), Duration::from_secs(20)),
            None
        );
        assert_eq!(ask(Path::new("/no/such/shell")), None);
    }
}

#[cfg(all(test, windows))]
mod windows_tests {
    use super::*;
    use std::process::Command;

    #[test]
    fn the_command_file_starts_the_program_and_passes_everything_on() {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path().join("사람");
        let program = base.join("50% off").join(PROGRAM);
        fs::create_dir_all(program.parent().unwrap()).unwrap();
        let link = temp.path().join("vibemon.cmd");
        let text = written::text(&program, &[("LOCALAPPDATA", base.clone())]).unwrap();
        written::put(&text, &link, false).unwrap();
        let run = |words: &[&str]| {
            let mut command = Command::new(&link);
            command.args(words).env("LOCALAPPDATA", &base);
            command.output().unwrap()
        };
        // The shell of Windows stands for the program: it does what it is told.
        fs::copy(std::env::var_os("ComSpec").unwrap(), &program).unwrap();
        let said = run(&["/d", "/c", "echo", "two words"]);
        assert!(
            String::from_utf8_lossy(&said.stdout).contains("two words"),
            "{said:?}"
        );
        assert_eq!(run(&["/d", "/c", "exit", "3"]).status.code(), Some(3));
        fs::remove_file(&program).unwrap();
        let gone = run(&[]);
        assert_eq!(gone.status.code(), Some(1));
        assert!(
            String::from_utf8_lossy(&gone.stderr).contains("Open Vibemon once"),
            "{gone:?}"
        );
    }
}
