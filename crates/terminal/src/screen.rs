//! The terminal itself: taking it over, drawing on it, and giving it back as
//! it was, however the program ends.
use crate::{
    colour::Depth,
    crew,
    grid::Grid,
    model::{Act, Model, News},
};
use crossterm::{
    cursor::{Hide, Show},
    event::{
        self, DisableBracketedPaste, DisableFocusChange, EnableBracketedPaste, EnableFocusChange,
    },
    execute, queue,
    terminal::{
        disable_raw_mode, enable_raw_mode, BeginSynchronizedUpdate, EndSynchronizedUpdate,
        EnterAlternateScreen, LeaveAlternateScreen,
    },
};
use ratatui::{
    backend::{Backend, CrosstermBackend},
    buffer::Buffer,
    layout::Rect,
};
use std::{
    io::{self, BufWriter, Write},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, RecvTimeoutError, Sender},
    },
    time::{Duration, Instant},
};

/// Presses and the wheel only. crossterm asks for every move of the mouse as
/// well, which nothing here needs.
#[cfg(unix)]
mod mouse {
    use crossterm::style::Print;
    pub const ON: Print<&str> = Print("\x1b[?1000h\x1b[?1006h");
    pub const OFF: Print<&str> = Print("\x1b[?1006l\x1b[?1000l");
}
#[cfg(windows)]
mod mouse {
    use crossterm::event::{DisableMouseCapture, EnableMouseCapture};
    pub const ON: EnableMouseCapture = EnableMouseCapture;
    pub const OFF: DisableMouseCapture = DisableMouseCapture;
}

static TAKEN: AtomicBool = AtomicBool::new(false);

fn take() -> io::Result<()> {
    enable_raw_mode()?;
    TAKEN.store(true, Ordering::SeqCst);
    let mut out = io::stdout();
    execute!(
        out,
        EnterAlternateScreen,
        Hide,
        EnableBracketedPaste,
        EnableFocusChange,
        mouse::ON
    )
}
/// Gives the terminal back. Doing it twice does nothing.
pub fn give_back() {
    if !TAKEN.swap(false, Ordering::SeqCst) {
        return;
    }
    let mut out = io::stdout();
    // Each on its own: where one fails the others still count.
    let _ = execute!(out, EndSynchronizedUpdate, mouse::OFF);
    let _ = execute!(out, DisableFocusChange, DisableBracketedPaste);
    let _ = execute!(out, Show, LeaveAlternateScreen);
    let _ = disable_raw_mode();
}
/// For the words of a panic to be readable, and for any thread's to end the
/// program. A widget's thread is only that widget's end.
pub fn on_panic() {
    let usual = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if std::thread::current().name() == Some(crew::NAME) {
            return;
        }
        give_back();
        usual(info);
        std::process::exit(1)
    }));
}

/// What the last picture was, so that only what changed is sent.
pub struct Screen<B> {
    backend: B,
    shown: Buffer,
    next: Buffer,
    grid: Grid,
    depth: Depth,
    fresh: bool,
}
impl<B: Backend> Screen<B> {
    pub fn new(backend: B, depth: Depth) -> Self {
        Self {
            backend,
            shown: Buffer::default(),
            next: Buffer::default(),
            grid: Grid::new(0, 0),
            depth,
            fresh: true,
        }
    }
    /// The whole picture next time.
    pub fn forget(&mut self) {
        self.fresh = true
    }
    pub fn draw(&mut self, model: &Model, size: (usize, usize)) -> Result<(), B::Error> {
        if (self.grid.w, self.grid.h) != size {
            self.grid = Grid::new(size.0, size.1);
            self.next = Buffer::empty(Rect::new(0, 0, size.0 as u16, size.1 as u16));
            self.fresh = true
        }
        let cursor = model.draw(&mut self.grid);
        self.grid.paint(&mut self.next, self.depth);
        if std::mem::take(&mut self.fresh) {
            self.backend.clear()?;
            self.shown = Buffer::empty(self.next.area)
        }
        self.backend.draw(self.shown.diff(&self.next).into_iter())?;
        std::mem::swap(&mut self.shown, &mut self.next);
        match cursor {
            Some((x, y)) => {
                self.backend.set_cursor_position((x as u16, y as u16))?;
                self.backend.show_cursor()
            }
            None => self.backend.hide_cursor(),
        }
    }
}

#[cfg(test)]
impl Screen<ratatui::backend::TestBackend> {
    pub fn backend(&mut self) -> &mut ratatui::backend::TestBackend {
        &mut self.backend
    }
}

/// Columns and rows. A terminal that does not know gets the usual ones.
pub fn size() -> (usize, usize) {
    let (w, h) = crossterm::terminal::size().unwrap_or_default();
    let or = |n: u16, usual| if n == 0 { usual } else { n as usize };
    (or(w, 80), or(h, 24))
}

/// The keys, the mouse and new sizes, as they come.
fn listen(out: Sender<News>) {
    std::thread::spawn(move || loop {
        let news = match event::read() {
            Ok(event) => News::Event(event),
            Err(_) => News::Gone,
        };
        let gone = matches!(news, News::Gone);
        if out.send(news).is_err() || gone {
            return;
        }
    });
}

#[cfg(unix)]
mod system {
    use super::*;
    use libc::{SIGCONT, SIGHUP, SIGINT, SIGQUIT, SIGTERM, SIGTSTP};

    pub fn watch(out: Sender<News>) -> io::Result<()> {
        let all = [SIGINT, SIGTERM, SIGHUP, SIGQUIT, SIGTSTP, SIGCONT];
        let mut signals = signal_hook::iterator::Signals::new(all)?;
        std::thread::spawn(move || {
            for signal in signals.forever() {
                if out.send(News::Signal(signal)).is_err() {
                    return;
                }
            }
        });
        Ok(())
    }
    pub fn act(signal: i32) -> Act {
        match signal {
            SIGTSTP => Act::Suspend,
            // Stopped and started by somebody else, and a shell in between.
            SIGCONT => Act::Resume,
            _ => Act::Leave(128 + signal),
        }
    }
    /// Back to the shell until it says to go on.
    pub fn stop() {
        // SAFETY: plain calls with valid pointers. The handler that was there
        // comes back afterwards.
        unsafe {
            let mut old: libc::sigaction = std::mem::zeroed();
            let mut new: libc::sigaction = std::mem::zeroed();
            // First whatever was started together with this program, such as a
            // script around it, then this program itself.
            new.sa_sigaction = libc::SIG_IGN;
            libc::sigaction(SIGTSTP, &new, &mut old);
            libc::kill(0, SIGTSTP);
            new.sa_sigaction = libc::SIG_DFL;
            libc::sigaction(SIGTSTP, &new, std::ptr::null_mut());
            libc::raise(SIGTSTP);
            libc::sigaction(SIGTSTP, &old, std::ptr::null_mut());
        }
    }
    /// Whether the terminal is still there. A closed one is not always
    /// announced.
    pub fn there() -> bool {
        // SAFETY: the struct is only written to.
        unsafe {
            let mut now: libc::termios = std::mem::zeroed();
            libc::tcgetattr(libc::STDOUT_FILENO, &mut now) == 0
        }
    }
}
#[cfg(windows)]
mod system {
    use super::*;
    use std::sync::Mutex;
    use windows_sys::{
        core::BOOL,
        Win32::System::Console::{SetConsoleCtrlHandler, CTRL_BREAK_EVENT, CTRL_C_EVENT},
    };

    static OUT: Mutex<Option<Sender<News>>> = Mutex::new(None);

    /// Ctrl-C arrives as a key. This is for Ctrl-Break, a window that closes
    /// and the end of the session.
    pub fn watch(out: Sender<News>) -> io::Result<()> {
        if let Ok(mut to) = OUT.lock() {
            *to = Some(out)
        }
        // SAFETY: the handler is a plain function that stays.
        match unsafe { SetConsoleCtrlHandler(Some(told), 1) } {
            0 => Err(io::Error::last_os_error()),
            _ => Ok(()),
        }
    }
    /// The system calls this on a thread of its own.
    unsafe extern "system" fn told(kind: u32) -> BOOL {
        if let Ok(Some(out)) = OUT.lock().as_deref() {
            let _ = out.send(News::Signal(kind as i32));
        }
        if !matches!(kind, CTRL_C_EVENT | CTRL_BREAK_EVENT) {
            // The program is ended as soon as this comes back, and after five
            // seconds in any case. Until then the last changes can be sent.
            std::thread::sleep(Duration::from_secs(4))
        }
        1
    }
    pub fn act(kind: i32) -> Act {
        match kind as u32 {
            CTRL_C_EVENT | CTRL_BREAK_EVENT => Act::Leave(130),
            _ => Act::Leave(129),
        }
    }
    pub fn stop() {}
    pub fn there() -> bool {
        true
    }
}

/// How it ended.
pub struct End {
    /// The exit code, or nothing where no widget goes by the name.
    pub code: Option<i32>,
    /// Why not, if the app knows.
    pub note: String,
    /// What is left to say about changes made at the last moment.
    pub words: Option<String>,
    /// The widgets whose last change did not get to the app.
    pub lost: Vec<String>,
}
/// Runs until somebody leaves.
pub fn run(
    mut model: Model,
    depth: Depth,
    news: &Receiver<News>,
    out: Sender<News>,
) -> io::Result<End> {
    system::watch(out.clone())?;
    if let Err(e) = take() {
        give_back();
        return Err(e);
    }
    listen(out);
    let writer = BufWriter::with_capacity(64 * 1024, io::stdout());
    let mut screen = Screen::new(CrosstermBackend::new(writer), depth);
    let ended = watch(&mut model, &mut screen, news);
    give_back();
    let code = ended.unwrap_or(Some(129));
    model.quiet();
    settle(&mut model, news);
    Ok(End {
        code,
        note: model.note().to_owned(),
        lost: model.unkept(),
        words: model.last_words(),
    })
}
fn watch<W: Write>(
    model: &mut Model,
    screen: &mut Screen<CrosstermBackend<W>>,
    news: &Receiver<News>,
) -> io::Result<Option<i32>> {
    let (mut checked, mut lap) = (Instant::now(), Instant::now());
    let mut size = size_now(model);
    let mut back = Instant::now();
    loop {
        let wait = model.wait(lap);
        let mut first = match news.recv_timeout(wait) {
            Ok(one) => Some(one),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return Ok(Some(1)),
        };
        let now = Instant::now();
        if now - lap > wait + Duration::from_secs(2) {
            model.resumed(now)
        }
        // Everything that is there already, before the next picture.
        for _ in 0..1000 {
            let Some(one) = first.or_else(|| news.try_recv().ok()) else {
                break;
            };
            first = None;
            let act = match one {
                News::Signal(signal) => system::act(signal),
                News::Gone => Act::Leave(129),
                News::Event(event::Event::Resize(..)) => {
                    size = size_now(model);
                    Act::Go
                }
                other => model.handle(other, now),
            };
            match act {
                Act::Go => {}
                Act::Leave(code) => return Ok(Some(code)),
                Act::Unknown => return Ok(None),
                // The end of an own pause is reported as well.
                Act::Resume if back.elapsed() < Duration::from_secs(1) => {}
                Act::Suspend | Act::Redraw | Act::Resume => {
                    if act == Act::Suspend {
                        give_back();
                        system::stop()
                    }
                    if act != Act::Redraw {
                        disable_raw_mode()?;
                        take()?;
                        back = Instant::now()
                    }
                    screen.forget();
                    size = size_now(model);
                    model.resumed(Instant::now())
                }
            }
        }
        if now - checked > Duration::from_secs(1) {
            if !system::there() {
                return Ok(Some(129));
            }
            // Some terminals change their size without a word.
            size = size_now(model);
            checked = now
        }
        model.step(now);
        if model.ready(now) {
            let started = Instant::now();
            queue!(screen.backend, BeginSynchronizedUpdate)?;
            screen.draw(model, size)?;
            execute!(screen.backend, EndSynchronizedUpdate)?;
            model.drawn(started.elapsed())
        }
        lap = Instant::now()
    }
}
fn size_now(model: &mut Model) -> (usize, usize) {
    let now = size();
    model.resize(now, Instant::now());
    now
}
/// Waits a moment for changes that are still on their way to the app.
fn settle(model: &mut Model, news: &Receiver<News>) {
    let until = Instant::now() + Duration::from_millis(1500);
    while model.hurry(Instant::now()) && Instant::now() < until && !model.closed() {
        model.step(Instant::now());
        match news.recv_timeout(Duration::from_millis(50)) {
            Ok(news @ (News::Back(_) | News::Did(_))) => {
                model.handle(news, Instant::now());
            }
            Ok(_) | Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{grid::Look, text};

    /// A terminal that knows nothing but the letters it is sent.
    fn sent(from: &str, to: &str) -> (String, String) {
        let row = |words: &str| {
            let mut grid = Grid::new(24, 1);
            grid.fill(crate::grid::Area::new(0, 0, 24, 1), 0x102030);
            grid.say(
                crate::grid::Area::new(0, 0, 24, 1),
                0,
                0,
                words,
                0xffffff,
                Look::default(),
            );
            let mut buffer = Buffer::empty(Rect::new(0, 0, 24, 1));
            grid.paint(&mut buffer, Depth::Full);
            (buffer, grid.row(0))
        };
        let ((old, _), (new, want)) = (row(from), row(to));
        let mut cells = vec![String::from(" "); 24];
        let mut put = |x: usize, word: &str| {
            // Half of a wide letter that is written over goes as a whole.
            for at in [x, x + text::width(word) - 1] {
                if at < 24 && cells[at].is_empty() {
                    cells[at - 1] = " ".into();
                    cells[at] = " ".into()
                }
                if at < 23 && cells[at + 1].is_empty() {
                    cells[at + 1] = " ".into()
                }
            }
            cells[x] = word.into();
            if text::width(word) == 2 {
                cells[x + 1] = String::new()
            }
        };
        for buffer in [&old, &new] {
            let was = if std::ptr::eq(buffer, &old) {
                Buffer::empty(old.area)
            } else {
                old.clone()
            };
            for (x, _, cell) in was.diff(buffer) {
                put(x as usize, cell.symbol())
            }
        }
        (cells.concat(), want)
    }
    #[test]
    fn what_is_sent_becomes_what_is_meant() {
        let rows = [
            "",
            "가나다라마바사",
            " 가나다라마바사",
            "a가b나c다d라",
            "abcdefghijklmnop",
            "가 나 다 라 마",
            "  가나",
            "ab가나다x라y",
        ];
        for from in rows {
            for to in rows {
                let (is, want) = sent(from, to);
                assert_eq!(is, want, "{from:?} -> {to:?}");
            }
        }
    }
}
