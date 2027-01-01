//! A terminal nobody sees, for the real program. Also for the test that has
//! the real app side at the other end, `src-tauri/tests/terminal.rs`.
#![allow(dead_code)]
use std::{
    fs::File,
    io::{Read, Write},
    os::{
        fd::{AsRawFd, FromRawFd, OwnedFd},
        unix::process::CommandExt,
    },
    path::Path,
    process::{Child, Command, ExitStatus, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};

pub const PATIENCE: Duration = Duration::from_secs(60);

pub fn prepare(c: &mut Command, dir: &Path) {
    c.env("VIBEMON_TERMINAL_ENDPOINT", dir)
        .env("VIBEMON_LANG", "en")
        .env("TERM", "xterm-256color")
        .env("COLORTERM", "truecolor")
        .env_remove("NO_COLOR")
        .env_remove("STY")
        .env_remove("TMUX");
}
pub struct Terminal {
    pub keys: Option<File>,
    /// Kept open to see how the program leaves it.
    pub line: Option<OwnedFd>,
    /// Its modes before the program could change them.
    pub before: [libc::tcflag_t; 4],
    seen: Arc<Mutex<Vec<u8>>>,
    closed: Arc<AtomicBool>,
    pub child: Child,
}
pub fn modes(fd: &OwnedFd) -> [libc::tcflag_t; 4] {
    // SAFETY: the struct is only written to.
    unsafe {
        let mut t: libc::termios = std::mem::zeroed();
        assert_eq!(libc::tcgetattr(fd.as_raw_fd(), &mut t), 0);
        [t.c_iflag, t.c_oflag, t.c_cflag, t.c_lflag]
    }
}
pub fn window(fd: i32, (w, h): (u16, u16)) {
    let size = libc::winsize {
        ws_row: h,
        ws_col: w,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    // SAFETY: the struct lives as long as the call.
    assert_eq!(unsafe { libc::ioctl(fd, libc::TIOCSWINSZ, &size) }, 0);
}
impl Terminal {
    pub fn run(command: Command, size: (u16, u16)) -> Self {
        Self::start(command, size, true)
    }
    /// `own`: the terminal belongs to the program, as it does to a shell. It
    /// gets the signals for it then, and takes it along when it ends.
    pub fn start(mut command: Command, size: (u16, u16), own: bool) -> Self {
        let (mut ours, mut theirs) = (0, 0);
        let none = std::ptr::null_mut();
        // SAFETY: both numbers are written before they are read, and each is
        // owned by one value from here on.
        let (keys, line) = unsafe {
            assert_eq!(
                libc::openpty(&mut ours, &mut theirs, none, none.cast(), none.cast()),
                0
            );
            libc::fcntl(ours, libc::F_SETFD, libc::FD_CLOEXEC);
            libc::fcntl(theirs, libc::F_SETFD, libc::FD_CLOEXEC);
            (File::from_raw_fd(ours), OwnedFd::from_raw_fd(theirs))
        };
        window(ours, size);
        let before = modes(&line);
        let end = || Stdio::from(line.try_clone().unwrap());
        command.stdin(end()).stdout(end()).stderr(end());
        // SAFETY: only calls that are allowed between fork and exec.
        unsafe {
            command.pre_exec(move || {
                libc::setsid();
                if own {
                    libc::ioctl(0, libc::TIOCSCTTY as _, 0);
                }
                Ok(())
            });
        }
        let child = command.spawn().unwrap();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let (mut read, to) = (keys.try_clone().unwrap(), seen.clone());
        let closed = Arc::new(AtomicBool::new(false));
        let stop = closed.clone();
        std::thread::spawn(move || {
            let mut part = [0; 65536];
            while !stop.load(Ordering::SeqCst) {
                let mut news = libc::pollfd {
                    fd: read.as_raw_fd(),
                    events: libc::POLLIN,
                    revents: 0,
                };
                // SAFETY: one struct, as it says.
                if unsafe { libc::poll(&mut news, 1, 20) } == 0 {
                    continue;
                }
                let Ok(n) = read.read(&mut part) else { break };
                if n == 0 {
                    break;
                }
                to.lock().unwrap().extend_from_slice(&part[..n])
            }
        });
        Self {
            keys: Some(keys),
            line: Some(line),
            before,
            seen,
            closed,
            child,
        }
    }
    pub fn press(&mut self, keys: &str) {
        self.keys
            .as_mut()
            .unwrap()
            .write_all(keys.as_bytes())
            .unwrap()
    }
    pub fn raw(&self) -> String {
        String::from_utf8_lossy(&self.seen.lock().unwrap()).into_owned()
    }
    pub fn until(&self, what: &str, there: impl Fn(&str) -> bool) {
        let until = Instant::now() + PATIENCE;
        while !there(&self.raw()) {
            assert!(
                Instant::now() < until,
                "no {what:?} on:\n{}",
                screen(&self.raw())
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    /// Waits until these words are on the screen, also over the end of a row.
    pub fn wait(&self, words: &str) {
        let tight = |s: &str| s.split_whitespace().collect::<String>();
        let want = tight(words);
        self.until(words, |raw| tight(&screen(raw)).contains(&want))
    }
    /// Waits for these codes among what is sent after so many bytes.
    pub fn wait_raw(&self, from: usize, code: &str) {
        self.until(code, |raw| {
            raw.get(from..).is_some_and(|r| r.contains(code))
        })
    }
    pub fn signal(&self, signal: i32) {
        // SAFETY: the child is ours and has not been waited for.
        unsafe { libc::kill(self.child.id() as i32, signal) };
    }
    pub fn close(&mut self) {
        self.closed.store(true, Ordering::SeqCst);
        (self.keys, self.line) = (None, None);
    }
    pub fn end(&mut self) -> ExitStatus {
        let until = Instant::now() + PATIENCE;
        loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                return status;
            }
            assert!(Instant::now() < until, "it does not end");
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}
impl Drop for Terminal {
    fn drop(&mut self) {
        let _ = self.child.kill();
        // What was not read yet would hold it back.
        self.close();
        let _ = self.child.wait();
    }
}
/// Enough for the names in these tests. No package is needed for that.
fn cells_of(c: char) -> usize {
    match c as u32 {
        0..=0x1f | 0x7f..=0x9f | 0x300..=0x36f | 0x200b..=0x200f | 0x202a..=0x202e | 0xfe0f => 0,
        0x1100..=0x115f
        | 0x2e80..=0xa4cf
        | 0xac00..=0xd7a3
        | 0xff00..=0xff60
        | 0x1f300..=0x1faff => 2,
        _ => 1,
    }
}
/// What a terminal of 80 by 24 shows after this. A larger one only gets
/// longer rows here.
pub fn screen(raw: &str) -> String {
    let empty = || vec![vec![' '; 600]; 250];
    let (mut cells, mut behind) = (empty(), empty());
    let (mut x, mut y) = (0usize, 0usize);
    let mut all = raw.chars().peekable();
    while let Some(c) = all.next() {
        match c {
            '\r' => x = 0,
            '\n' => y += 1,
            '\u{8}' => x = x.saturating_sub(1),
            '\x1b' if all.next_if_eq(&'[').is_some() => {
                let mut code = String::new();
                while let Some(c) = all.next_if(|c| !c.is_ascii_alphabetic()) {
                    code.push(c)
                }
                match (all.next(), code.as_str()) {
                    (Some('H'), at) => {
                        let mut at = at.split(';').map(|n| n.parse().unwrap_or(1).max(1) - 1);
                        (y, x) = (at.next().unwrap_or(0), at.next().unwrap_or(0))
                    }
                    (Some('J'), "2") => cells = empty(),
                    (Some('h' | 'l'), "?1049") => std::mem::swap(&mut cells, &mut behind),
                    _ => {}
                }
            }
            c => {
                let n = cells_of(c);
                if n > 0 && y < 250 && x + n <= 600 {
                    cells[y][x] = c;
                    if n == 2 {
                        cells[y][x + 1] = '\0'
                    }
                }
                x += n
            }
        }
    }
    let row = |r: Vec<char>| r.into_iter().filter(|c| *c != '\0').collect::<String>();
    let rows = cells.into_iter().map(|r| row(r).trim_end().to_owned());
    rows.filter(|r| !r.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}
/// The last word about each of the switches is that it is as before.
pub fn given_back(raw: &str) {
    for (on, off) in [
        ("\x1b[?1049h", "\x1b[?1049l"),
        ("\x1b[?25l", "\x1b[?25h"),
        ("\x1b[?1000h", "\x1b[?1000l"),
        ("\x1b[?1006h", "\x1b[?1006l"),
        ("\x1b[?1004h", "\x1b[?1004l"),
        ("\x1b[?2004h", "\x1b[?2004l"),
    ] {
        let last = |code| raw.rfind(code).unwrap_or_else(|| panic!("never {code:?}"));
        assert!(last(off) > last(on), "{on:?} stays");
    }
}
