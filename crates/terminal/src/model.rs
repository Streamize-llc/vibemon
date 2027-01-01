//! What is on the screen and what the keys do. It knows no terminal: news
//! comes in, cells go out, so all of it can be tried without one.
use crate::{
    ask::{Back, Errand, Shown, Silence, Want},
    colour::Depth,
    crew::{hire, Did, Job, Press, What},
    engine::{About, Field, Low, Moment, Picture},
    entry::{Entry, Step},
    grid::{Area, Grid, Look},
    keep::{Keep, Told},
    place::{self, CREAM, GROUND, RED, SUB, YELLOW},
    text,
    wire::{Answer, State},
    words::{self, tr, trf},
};
use crossterm::event::{
    Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use std::{
    collections::BTreeMap,
    sync::{
        mpsc::{channel, Sender},
        Arc,
    },
    time::{Duration, Instant, SystemTime},
};

/// Ten pictures a second, thirty for a game that fills the screen.
const FAST: Duration = Duration::from_millis(100);
const PLAY: Duration = Duration::from_millis(33);
/// Where nothing moves, nobody looks, or there are only words.
const SLOW: Duration = Duration::from_millis(1000);
/// So much of one core for all pictures together. Slower ones come less
/// often instead.
const SHARE: f64 = 0.15;
const PLAY_SHARE: f64 = 0.3;
/// After so many equal pictures nothing moves.
const STILL: u32 = 10;
/// How long a screen waits for its last picture before it is shown without.
const TOGETHER: Duration = Duration::from_millis(40);
/// A widget that has not come back by now will not.
const STUCK: Duration = Duration::from_secs(10);
/// More than a wall ever holds.
const MOST: usize = 60;

pub enum News {
    Event(Event),
    Shown(Shown),
    Back(Back),
    Did(Did),
    /// The system wants something, by number.
    Signal(i32),
    /// The terminal is gone.
    Gone,
}
#[derive(Debug, PartialEq, Eq)]
pub enum Act {
    Go,
    /// Draw everything again, whatever is there.
    Redraw,
    /// The same, and the terminal may have been changed in the meantime.
    #[cfg_attr(windows, allow(dead_code))]
    Resume,
    /// Back to the shell for now.
    Suspend,
    Leave(i32),
    /// Nothing goes by the name that was asked for.
    Unknown,
}

struct Trouble {
    times: u32,
    again: Instant,
    /// There are new records to try it with.
    fresh: bool,
}
struct Tile {
    /// Its worker, and whether that was given up.
    key: u64,
    gone: bool,
    id: String,
    title: String,
    code: Arc<str>,
    jobs: Sender<Job>,
    /// Jobs that have not come back, and when the last one did.
    out: u32,
    since: Instant,
    looking: bool,
    /// Presses and typed lines that have not come back.
    acts: u32,
    about: About,
    form: Vec<Field>,
    picture: Option<Picture>,
    low: Option<Low>,
    /// What the last look was for.
    size: Option<Option<(usize, usize)>>,
    due: Instant,
    /// Seconds for one picture.
    cost: f64,
    same: u32,
    trouble: Option<Trouble>,
}
impl Tile {
    fn send(&mut self, job: Job, now: Instant) {
        if self.out == 0 {
            self.since = now
        }
        self.out += 1;
        let _ = self.jobs.send(job);
    }
    fn name(&self) -> &str {
        let known = [&self.title, &self.about.name];
        let known = known.into_iter().find(|n| !n.trim().is_empty());
        known.unwrap_or(&self.id)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Link {
    /// The first answer is not there yet.
    Waiting,
    Fine,
    State(State),
    Silent(Silence),
}
/// Where one widget is.
#[derive(Clone, Copy)]
struct Spot {
    tile: usize,
    block: Area,
    /// Without its title.
    inner: Area,
}

pub struct Model {
    depth: Depth,
    start: Instant,
    size: (usize, usize),
    /// Only this one was asked for.
    alone: bool,
    tiles: Vec<Tile>,
    keeps: BTreeMap<String, Keep>,
    payload: Option<Arc<str>>,
    link: Link,
    link_since: Instant,
    /// The time of the day of the last answer.
    read: String,
    note: String,
    pick: usize,
    top: usize,
    /// The chosen one fills the screen.
    one: bool,
    entry: Option<Entry>,
    keys: bool,
    message: Option<(String, Instant)>,
    focus: bool,
    want: Sender<Want>,
    errand: Sender<Errand>,
    out: Sender<News>,
    next_key: u64,
    dirty: Option<Instant>,
    /// Seconds for putting one screen together and sending it.
    screen: f64,
    /// Which words there are about the app, so that new ones are drawn.
    told: u8,
}

impl Model {
    pub fn new(
        depth: Depth,
        alone: bool,
        out: Sender<News>,
        want: Sender<Want>,
        errand: Sender<Errand>,
        now: Instant,
    ) -> Self {
        Self {
            depth,
            start: now,
            size: (0, 0),
            alone,
            tiles: Vec::new(),
            keeps: BTreeMap::new(),
            payload: None,
            link: Link::Waiting,
            link_since: now,
            read: String::new(),
            note: String::new(),
            pick: 0,
            top: 0,
            one: alone,
            entry: None,
            keys: false,
            message: None,
            focus: true,
            want,
            errand,
            out,
            next_key: 0,
            dirty: Some(now),
            screen: 0.0,
            told: 0,
        }
    }
    fn touch(&mut self, now: Instant) {
        self.dirty.get_or_insert(now);
    }
    fn say(&mut self, words: String, now: Instant) {
        self.message = Some((words, now + Duration::from_secs(6)));
        self.touch(now)
    }
    fn moment(&self, now: Instant) -> Moment {
        let unix = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
        Moment {
            t: (now - self.start).as_secs_f64(),
            clock: unix.map_or(0.0, |d| d.as_secs_f64()),
        }
    }

    // ---- what comes in ------------------------------------------------------

    pub fn handle(&mut self, news: News, now: Instant) -> Act {
        match news {
            News::Event(event) => return self.event(event, now),
            News::Shown(shown) => return self.shown(shown, now),
            News::Back(back) => self.back(back, now),
            News::Did(did) => self.did(did, now),
            News::Signal(_) | News::Gone => {}
        }
        Act::Go
    }
    fn shown(&mut self, Shown { asked, got }: Shown, now: Instant) -> Act {
        let link = match &got {
            Ok(a) if a.state == State::Ok => Link::Fine,
            Ok(a) => Link::State(a.state),
            Err(why) => Link::Silent(*why),
        };
        if self.link != link {
            self.link = link;
            self.link_since = now;
            self.touch(now)
        }
        let Ok(answer) = got else { return Act::Go };
        if !answer.lang.is_empty() && words::lang() != answer.lang {
            words::set(&answer.lang);
            self.touch(now)
        }
        match answer.state {
            State::Ok => self.records(answer, asked, now),
            State::Unknown if self.alone => {
                self.note = answer.note;
                return Act::Unknown;
            }
            // What was read before can stay on the screen.
            State::Busy | State::Paused => {}
            // Signed out, switched off: the records are not for this screen.
            _ => {
                self.payload = None;
                self.entry = None;
                for t in &mut self.tiles {
                    (t.picture, t.low) = (None, None)
                }
            }
        }
        Act::Go
    }
    fn records(&mut self, answer: Answer, asked: Instant, now: Instant) {
        self.read = jiff::ZonedDateTime::now().strftime("%H:%M").to_string();
        let note = self.note != answer.note;
        if note {
            self.note = answer.note;
            self.touch(now)
        }
        let fresh = answer.payload.is_some();
        if let Some(payload) = answer.payload {
            self.payload = Some(payload.to_string().into())
        }
        if self.payload.is_none() {
            let _ = self.want.send(Want::All);
            return;
        }
        // Nothing at all is new.
        if !fresh && answer.widgets.is_empty() {
            return;
        }
        let chosen = self.tiles.get(self.pick).map(|t| t.id.clone());
        let mut old = std::mem::take(&mut self.tiles);
        let (before, mut missing) = (old.len(), false);
        for w in answer.widgets.into_iter().take(MOST) {
            if self.tiles.iter().any(|t| t.id == w.id) {
                continue;
            }
            let keep = self.keeps.entry(w.id.clone());
            let mut news = false;
            keep.and_modify(|k| news = k.heard(w.kept.clone(), asked))
                .or_insert_with(|| Keep::new(w.kept, now));
            let at = old.iter().position(|t| t.id == w.id);
            let same = |t: &Tile| w.code.is_empty() || *t.code == *w.code;
            let mut tile = match at.map(|i| old.remove(i)) {
                Some(t) if same(&t) => t,
                _ if w.code.is_empty() => {
                    missing = true;
                    continue;
                }
                _ => {
                    news = true;
                    self.tile(w.id, w.code.into(), now)
                }
            };
            if tile.title != w.title {
                tile.title = w.title;
                self.touch(now)
            }
            self.tiles.push(tile);
            if fresh || news {
                self.feed(self.tiles.len() - 1, news, now)
            }
        }
        if missing {
            let _ = self.want.send(Want::All);
        }
        if !old.is_empty() || self.tiles.len() != before {
            self.touch(now)
        }
        let same = |t: &Tile| Some(&t.id) == chosen.as_ref();
        match self.tiles.iter().position(same) {
            Some(at) => self.pick = at,
            None => {
                // The one on the whole screen is gone from the board.
                self.pick = self.pick.min(self.tiles.len().saturating_sub(1));
                if chosen.is_some() {
                    self.one = self.alone;
                    self.entry = None
                }
            }
        }
        // An ordinary window has no room for it next to the keys.
        let words = text::clean(&self.note);
        if note && !words.is_empty() && self.aside(&self.keys_line(), &words).is_none() {
            self.say(words, now)
        }
    }
    fn tile(&mut self, id: String, code: Arc<str>, now: Instant) -> Tile {
        self.next_key += 1;
        let jobs = hire(self.next_key, code.clone(), self.out.clone(), News::Did);
        Tile {
            key: self.next_key,
            gone: false,
            id,
            title: String::new(),
            code,
            jobs,
            out: 0,
            since: now,
            looking: false,
            acts: 0,
            about: About::default(),
            form: Vec::new(),
            picture: None,
            low: None,
            size: None,
            due: now,
            cost: 0.0,
            same: 0,
            trouble: None,
        }
    }
    /// Gives a widget the records, and what it keeps where that is news.
    fn feed(&mut self, at: usize, kept: bool, now: Instant) {
        let Some(payload) = self.payload.clone() else {
            return;
        };
        let t = &mut self.tiles[at];
        if let Some(trouble) = &mut t.trouble {
            trouble.fresh = true;
            return;
        }
        let all = self.keeps.get(&t.id).and_then(Keep::known);
        let kept = kept.then(|| all.map_or("null".into(), |k| k.to_string()));
        t.send(Job::Feed { payload, kept }, now)
    }
    fn did(&mut self, did: Did, now: Instant) {
        let Some(at) = self.tiles.iter().position(|t| t.key == did.key) else {
            return;
        };
        let t = &mut self.tiles[at];
        t.out = t.out.saturating_sub(1);
        t.since = now;
        let mut changed = false;
        match did.what {
            What::Picture(p) => {
                let took = did.took.as_secs_f64();
                t.cost = if t.cost > 0.0 {
                    0.8 * t.cost + 0.2 * took
                } else {
                    took
                };
                changed = t.picture.as_ref() != Some(&p);
                t.looking = false;
                t.trouble = None;
                (t.picture, t.low) = (Some(p), None)
            }
            What::Low(l) => {
                changed = t.low.as_ref() != Some(&l);
                t.looking = false;
                t.trouble = None;
                (t.picture, t.low) = (None, Some(l))
            }
            What::Fed(about, form) => {
                (t.about, t.form) = (about, form);
                t.due = now;
                return;
            }
            What::Acted(acted, form) => {
                t.due = now;
                t.same = 0;
                t.form = form;
                t.acts = t.acts.saturating_sub(1);
                let id = t.id.clone();
                if let Some(kept) = acted.kept {
                    let keep = self.keeps.entry(id);
                    keep.or_insert_with(|| Keep::new(None, now)).change(kept)
                }
                if let Some(id) = acted.open {
                    let _ = self.errand.send(Errand::Open { id });
                }
                self.typed(at, now);
            }
            What::Fault => {
                (t.looking, t.acts) = (false, 0);
                self.fail(at, now);
                return;
            }
        }
        let t = &mut self.tiles[at];
        t.same = if changed { 0 } else { t.same.saturating_add(1) };
        if changed {
            self.touch(now)
        }
    }
    fn fail(&mut self, at: usize, now: Instant) {
        let t = &mut self.tiles[at];
        // A job sent after the one that failed comes back failed as well.
        if t.trouble
            .as_ref()
            .is_some_and(|x| !x.fresh && x.again > now)
        {
            return;
        }
        let times = t.trouble.as_ref().map_or(0, |x| x.times);
        t.trouble = Some(Trouble {
            times: times + 1,
            again: now + Duration::from_secs(1 << times.min(6)),
            fresh: false,
        });
        (t.picture, t.low) = (None, None);
        if at == self.pick {
            self.entry = None
        }
        self.touch(now)
    }
    fn back(&mut self, back: Back, now: Instant) {
        match back {
            Back::Opening => self.say(tr("Opening Vibemon…").into(), now),
            Back::Opened(true) => {
                self.message = None;
                self.touch(now)
            }
            Back::Opened(false) => self.say(
                tr("Vibemon could not be opened from here. Open it yourself.").into(),
                now,
            ),
            Back::Kept { id, got } => self.kept(&id, &got, now),
        }
    }
    fn kept(&mut self, id: &str, got: &Result<Answer, Silence>, now: Instant) {
        let Some(keep) = self.keeps.get_mut(id) else {
            return;
        };
        let told = keep.back(got, now);
        let at = self.tiles.iter().position(|t| t.id == id);
        let name = at.map_or(id, |i| self.tiles[i].name()).to_owned();
        match told {
            Told::Kept { merged, late } => {
                // The app says so when it had to put it on the board first,
                // and when it could not keep it.
                let note = got.as_ref().map_or("", |a| &a.note);
                if !note.is_empty() {
                    self.say(text::clean(note), now)
                } else if late {
                    self.say(tr("Vibemon has your change now.").into(), now)
                }
                if let Some(i) = at.filter(|_| merged.is_some()) {
                    self.feed(i, true, now)
                }
            }
            Told::Waits(true) => {
                let words = tr("Vibemon does not answer. Your change waits here until it does.");
                self.say(words.into(), now)
            }
            Told::Waits(false) => {}
            Told::Lost => {
                let words = trf(
                    "Your change in {name} was not kept: it is not in Vibemon any more.",
                    &[("name", &text::clean(&name))],
                );
                self.say(words, now);
                if let Some(i) = at {
                    self.feed(i, true, now)
                }
            }
        }
    }

    // ---- keys ---------------------------------------------------------------

    fn event(&mut self, event: Event, now: Instant) -> Act {
        match event {
            Event::Key(key) if key.kind != KeyEventKind::Release => return self.key(key, now),
            Event::Paste(words) => {
                if let Some(entry) = &mut self.entry {
                    entry.paste(&words);
                    self.touch(now)
                }
            }
            Event::Mouse(mouse) => self.mouse(mouse, now),
            Event::Resize(..) => self.touch(now),
            Event::FocusGained | Event::FocusLost => {
                self.focus = event == Event::FocusGained;
                let _ = self.want.send(Want::Seen(self.focus));
                for t in self.tiles.iter_mut().filter(|_| self.focus) {
                    (t.due, t.same) = (now, 0)
                }
            }
            _ => {}
        }
        Act::Go
    }
    fn key(&mut self, key: KeyEvent, now: Instant) -> Act {
        self.touch(now);
        let control = key.modifiers.contains(KeyModifiers::CONTROL);
        match key.code {
            KeyCode::Char('c') if control => return Act::Leave(130),
            KeyCode::Char('z') if control => return Act::Suspend,
            KeyCode::Char('l') if control => return Act::Redraw,
            _ => {}
        }
        if self.entry.is_some() {
            self.type_key(key, now);
            return Act::Go;
        }
        if control || key.modifiers.contains(KeyModifiers::ALT) {
            return Act::Go;
        }
        let code = match key.code {
            KeyCode::Char(c) => KeyCode::Char(latin(c)),
            other => other,
        };
        if self.keys {
            self.keys = false;
            if code != KeyCode::Char('q') {
                return Act::Go;
            }
        }
        // A message goes when something else happens.
        self.message = None;
        match code {
            KeyCode::Char('q') => return Act::Leave(0),
            KeyCode::Char('?') => self.keys = true,
            KeyCode::Char('o') => {
                let _ = self.errand.send(Errand::Open { id: String::new() });
            }
            KeyCode::Esc if self.alone || !self.one => return Act::Leave(0),
            KeyCode::Esc => self.one = false,
            KeyCode::Left | KeyCode::Char('h') => self.choose(-1, now),
            KeyCode::Right | KeyCode::Char('l') => self.choose(1, now),
            KeyCode::Up | KeyCode::Char('k') if !self.one => {
                self.choose(-(self.across() as isize), now)
            }
            KeyCode::Down | KeyCode::Char('j') if !self.one => {
                self.choose(self.across() as isize, now)
            }
            KeyCode::PageUp => self.choose(-(self.page() as isize), now),
            KeyCode::PageDown => self.choose(self.page() as isize, now),
            KeyCode::Home => self.choose(isize::MIN / 2, now),
            KeyCode::End => self.choose(isize::MAX / 2, now),
            KeyCode::Enter if !self.one => self.one = !self.tiles.is_empty(),
            KeyCode::Enter | KeyCode::Char('a') => self.write(),
            KeyCode::Char(' ') => self.press(Press::Nth(0), now),
            KeyCode::Char(c @ '1'..='9') => self.press(Press::Nth(c as usize - '1' as usize), now),
            _ => {}
        }
        Act::Go
    }
    /// What the widget shows can be used: it is drawn, and its records are
    /// on the screen.
    fn usable(&self) -> Option<&Tile> {
        let shown = self.tiles.get(self.pick).filter(|t| t.trouble.is_none());
        shown.filter(|_| self.notice().is_none())
    }
    fn write(&mut self) {
        let form = self.usable().map_or(&[][..], |t| &t.form);
        if let Some(entry) = Entry::new(form) {
            self.entry = Some(entry);
            self.one = true
        }
    }
    fn press(&mut self, which: Press, now: Instant) {
        if self.usable().is_none_or(|t| !t.about.presses) {
            return;
        }
        let job = Job::Tap {
            which,
            now: self.moment(now),
        };
        self.tiles[self.pick].acts += 1;
        self.tiles[self.pick].send(job, now)
    }
    fn choose(&mut self, by: isize, now: Instant) {
        let last = self.tiles.len().saturating_sub(1) as isize;
        let next = (self.pick as isize + by).clamp(0, last) as usize;
        if next != self.pick {
            self.pick = next;
            self.touch(now)
        }
    }
    fn type_key(&mut self, key: KeyEvent, now: Instant) {
        let today = jiff::ZonedDateTime::now().date();
        let Some(entry) = &mut self.entry else { return };
        match entry.key(key, today) {
            Step::Typing | Step::Wrong => {}
            Step::Leave => self.entry = None,
            Step::Put(id, value) => {
                if let Some(t) = self.tiles.get_mut(self.pick) {
                    t.acts += 1;
                    t.send(Job::Put { id, value }, now)
                }
            }
        }
    }
    /// The widget has taken a line, and the keys pressed since then go on.
    fn typed(&mut self, at: usize, now: Instant) {
        if at != self.pick {
            return;
        }
        let Some(entry) = &mut self.entry else { return };
        match entry.taken(&self.tiles[at].form) {
            None => self.entry = None,
            Some(later) => later.into_iter().for_each(|k| self.type_key(k, now)),
        }
        self.touch(now)
    }
    fn mouse(&mut self, mouse: MouseEvent, now: Instant) {
        let (x, y) = (mouse.column as usize, mouse.row as usize);
        match mouse.kind {
            MouseEventKind::ScrollUp if !self.one => self.choose(-(self.across() as isize), now),
            MouseEventKind::ScrollDown if !self.one => self.choose(self.across() as isize, now),
            MouseEventKind::Down(MouseButton::Left) => {
                self.touch(now);
                if std::mem::take(&mut self.keys) || self.entry.is_some() {
                    return;
                }
                let spots = self.spots();
                let Some(spot) = spots.iter().find(|s| s.block.holds(x, y)) else {
                    return;
                };
                let was = std::mem::replace(&mut self.pick, spot.tile);
                if let Some(id) = self.under(spot, x, y) {
                    self.press(Press::Id(id), now)
                } else if was == spot.tile {
                    self.one = true
                }
            }
            _ => {}
        }
    }
    /// The place to press under this cell.
    fn under(&self, spot: &Spot, x: usize, y: usize) -> Option<String> {
        let picture = self.tiles[spot.tile].picture.as_ref()?;
        let area = place::frame(spot.inner);
        if !area.holds(x, y) || !place::pictured(spot.inner, self.depth) {
            return None;
        }
        let (x, y) = ((x - area.x) as f64 + 0.5, (y - area.y) as f64 * 2.0 + 1.0);
        let hit = |t: &&crate::engine::Tap| x >= t.x && y >= t.y && x < t.x + t.w && y < t.y + t.h;
        // The last one drawn lies on top.
        picture.taps.iter().rev().find(hit).map(|t| t.id.clone())
    }

    // ---- what is where ------------------------------------------------------

    /// How the wall is laid out: columns, rows on the screen, and the size of
    /// one place. As few columns as fill the screen well.
    fn wall(&self) -> (usize, usize, usize, usize) {
        let (w, h) = self.size;
        let n = self.tiles.len().max(1);
        if w < place::MIN.0 + 2 || h < place::MIN.1 + 2 {
            let rows = h - usize::from(h > place::MIN.1);
            return (1, rows.min(n).max(1), w, 1);
        }
        // With a title over it and a gap under it.
        let least = if self.depth == Depth::None { 7 } else { 13 };
        let columns = (w / 31).clamp(1, 8).min(n);
        let good = |across: usize| {
            let down = n.div_ceil(across).min((h / least).max(1));
            let (cw, ch) = ((w + 1) / across - 1, h / down);
            let side = (cw as f64).min(2.2 * ch.saturating_sub(2) as f64);
            (side * (n.min(across * down) as f64).sqrt(), down, cw, ch)
        };
        let across = (1..=columns)
            .max_by(|a, b| good(*a).0.total_cmp(&good(*b).0))
            .unwrap_or(1);
        let (_, down, cw, ch) = good(across);
        (across, down, cw, ch)
    }
    fn across(&self) -> usize {
        self.wall().0
    }
    fn page(&self) -> usize {
        let (across, down, ..) = self.wall();
        across * down
    }
    fn spots(&self) -> Vec<Spot> {
        let (w, h) = self.size;
        if self.tiles.is_empty() || w == 0 || h == 0 {
            return Vec::new();
        }
        if self.one {
            // The last row is for the keys, where the picture can spare it.
            let inner = Area::new(0, 0, w, h - usize::from(h > place::MIN.1));
            return vec![Spot {
                tile: self.pick,
                block: inner,
                inner,
            }];
        }
        let (across, down, cw, ch) = self.wall();
        let row = self.pick / across;
        let last = self.tiles.len().div_ceil(across).saturating_sub(down);
        let top = self
            .top
            .min(last)
            .min(row)
            .max((row + 1).saturating_sub(down));
        let first = top * across;
        let shown = first..(first + across * down).min(self.tiles.len());
        let spot = |tile: usize| {
            let (x, y) = ((tile % across) * (cw + 1), (tile / across - top) * ch);
            let inner = match ch {
                1 => Area::new(x, y, cw, 1),
                _ => Area::new(x, y + 1, cw, ch - 2),
            };
            Spot {
                tile,
                block: Area::new(x, y, cw, ch),
                inner,
            }
        };
        shown.map(spot).collect()
    }

    // ---- time ---------------------------------------------------------------

    /// The program was stopped for a while, or the computer slept. Nobody was
    /// late in that time.
    pub fn resumed(&mut self, now: Instant) {
        self.tiles.iter_mut().for_each(|t| t.since = now);
        self.touch(now)
    }
    pub fn resize(&mut self, size: (usize, usize), now: Instant) {
        if self.size != size {
            self.size = size;
            self.touch(now)
        }
    }
    /// How often there is a new picture of each widget on the screen.
    fn every(&self, spots: &[Spot]) -> Duration {
        if !self.focus {
            return SLOW;
        }
        let shown = |s: &Spot| self.tiles[s.tile].picture.as_ref();
        let plays = |s: &Spot| shown(s).is_some_and(|p| p.plays);
        let (least, share) = match self.one && spots.iter().any(plays) {
            true => (PLAY, PLAY_SHARE),
            false => (FAST, SHARE),
        };
        let cost: f64 = spots.iter().map(|s| self.tiles[s.tile].cost).sum();
        let cost = Duration::from_secs_f64(((cost + self.screen) / share).min(5.0));
        least.max(cost)
    }
    /// Asks for the pictures that are due and sends what waits to be kept.
    pub fn step(&mut self, now: Instant) {
        if self
            .message
            .as_ref()
            .is_some_and(|(_, until)| *until <= now)
        {
            self.message = None;
            self.touch(now)
        }
        let told = self.patience(now);
        if std::mem::replace(&mut self.told, told) != told {
            self.touch(now)
        }
        for (id, keep) in &mut self.keeps {
            if let Some((kept, base)) = keep.due(now) {
                let id = id.clone();
                let _ = self.errand.send(Errand::Keep { id, kept, base });
            }
        }
        for at in 0..self.tiles.len() {
            let t = &self.tiles[at];
            if t.out > 0 && now - t.since > STUCK {
                self.leave(at, now)
            }
            let again = |x: &Trouble| x.fresh && x.again <= now;
            if self.tiles[at].trouble.as_ref().is_some_and(again) {
                self.retry(at, now)
            }
        }
        if self.notice().is_some() {
            return;
        }
        let (spots, moment) = (self.spots(), self.moment(now));
        self.top = match (self.one, spots.first()) {
            (false, Some(first)) => first.tile / self.across(),
            _ => self.top,
        };
        let every = self.every(&spots);
        let start = self.start;
        for spot in &spots {
            let area = place::frame(spot.inner);
            let size = place::pictured(spot.inner, self.depth).then_some((area.w, area.h * 2));
            let t = &mut self.tiles[spot.tile];
            if t.size != Some(size) {
                t.size = Some(size);
                (t.due, t.same, t.cost) = (now, 0, 0.0)
            }
            let broken = t.trouble.is_some();
            if t.looking || broken || t.due > now {
                continue;
            }
            t.looking = true;
            t.send(
                Job::Look {
                    size,
                    now: moment,
                    still: false,
                },
                now,
            );
            let every = match size.is_none() || t.same >= STILL {
                true => SLOW,
                false => every,
            };
            // Whole steps from the start on, so that all come together.
            let steps = (now - start).as_secs_f64() / every.as_secs_f64();
            t.due = start + every.mul_f64(steps.floor() + 1.0)
        }
    }
    /// A worker that hangs is left to itself.
    fn leave(&mut self, at: usize, now: Instant) {
        self.next_key += 1;
        let t = &mut self.tiles[at];
        (t.key, t.gone, t.jobs, t.out) = (self.next_key, true, channel().0, 0);
        (t.looking, t.acts) = (false, 0);
        self.fail(at, now)
    }
    /// Gets a new one in its place. One that hangs can't be stopped and keeps
    /// a core busy, so nobody follows it before it has ended. Each worker
    /// holds the code for as long as it lives.
    fn replace(&mut self, at: usize, now: Instant) -> bool {
        let (id, code) = (self.tiles[at].id.clone(), self.tiles[at].code.clone());
        // This one, and the tile's own.
        if Arc::strong_count(&code) > 2 {
            return false;
        }
        let new = self.tile(id, code, now);
        let t = &mut self.tiles[at];
        (t.key, t.gone, t.jobs) = (new.key, false, new.jobs);
        true
    }
    fn retry(&mut self, at: usize, now: Instant) {
        if self.tiles[at].gone && !self.replace(at, now) {
            if let Some(x) = &mut self.tiles[at].trouble {
                x.again = now + SLOW
            }
            return;
        }
        let moment = self.moment(now);
        let times = self.tiles[at].trouble.take().map_or(0, |x| x.times);
        self.feed(at, true, now);
        let t = &mut self.tiles[at];
        t.looking = false;
        // Counted on until a picture has come back.
        t.trouble = Some(Trouble {
            times,
            again: now + Duration::from_secs(3600),
            fresh: false,
        });
        let look = Job::Look {
            size: t.size.flatten(),
            now: moment,
            still: false,
        };
        t.send(look, now);
        // Its failure must count, so it is not taken for an echo.
        if let Some(x) = &mut t.trouble {
            x.again = now
        }
    }
    /// How long nothing has to be done, as far as is known now.
    pub fn wait(&self, now: Instant) -> Duration {
        let mut next = now + SLOW;
        let mut at = |t: Instant| next = next.min(t);
        if let Some((_, until)) = &self.message {
            at(*until)
        }
        if let Some(since) = self.dirty {
            at(since + TOGETHER)
        }
        if self.told < 2 {
            let step = [400, 5000][self.told as usize];
            at(self.link_since + Duration::from_millis(step))
        }
        self.keeps.values().filter_map(Keep::wake).for_each(&mut at);
        if self.notice().is_none() {
            for spot in self.spots() {
                let t = &self.tiles[spot.tile];
                if !t.looking && t.trouble.is_none() {
                    at(t.due)
                }
            }
        }
        next.saturating_duration_since(now)
    }
    /// Whether there is something new, and all of it is there.
    pub fn ready(&self, now: Instant) -> bool {
        self.dirty.is_some_and(|since| {
            let looks = |s: &Spot| self.tiles[s.tile].looking;
            now >= since + TOGETHER || !self.spots().iter().any(looks)
        })
    }
    pub fn drawn(&mut self, took: Duration) {
        self.dirty = None;
        self.screen = 0.8 * self.screen + 0.2 * took.as_secs_f64()
    }

    // ---- on the way out -----------------------------------------------------

    /// Whether a change is not with the app yet. Tries at once.
    pub fn hurry(&mut self, now: Instant) -> bool {
        self.keeps.values_mut().for_each(|k| k.hurry(now));
        self.keeps.values().any(Keep::waits) || self.tiles.iter().any(|t| t.acts > 0)
    }
    /// The names of the widgets whose last change did not get to the app.
    pub fn unkept(&self) -> Vec<String> {
        let waits = self.keeps.iter().filter(|(_, k)| k.waits());
        let name = |id: &String| {
            let tile = self.tiles.iter().find(|t| t.id == *id);
            text::clean(tile.map_or(id, |t| t.name()))
        };
        waits.map(|(id, _)| name(id)).collect()
    }
    /// What there is to say after the screen is gone.
    pub fn last_words(self) -> Option<String> {
        self.message.map(|(words, _)| words)
    }
    /// Why nothing goes by the name that was asked for, if the app knows.
    pub fn note(&self) -> &str {
        &self.note
    }
    pub fn quiet(&mut self) {
        self.message = None
    }
    pub fn closed(&self) -> bool {
        self.link == Link::Silent(Silence::Closed)
    }

    // ---- the picture --------------------------------------------------------

    /// How long the app has been silent: not worth a word, a while, too long.
    fn patience(&self, now: Instant) -> u8 {
        let since = now - self.link_since;
        let steps = [Duration::from_millis(400), Duration::from_secs(5)];
        steps.iter().filter(|s| since >= **s).count() as u8
    }
    /// Words instead of widgets: there is nothing to show, or not any more.
    fn notice(&self) -> Option<Vec<(String, u32)>> {
        if self.payload.is_some() && !self.tiles.is_empty() {
            return None;
        }
        let head = |s: &str| (s.to_owned(), CREAM);
        let rest = |s: &str| (s.to_owned(), SUB);
        let (what, how) = match self.link {
            Link::Waiting if self.told == 0 => ("", ""),
            Link::Waiting if self.told == 1 => (tr("Reading the records…"), ""),
            Link::Fine => (
                tr("There is no plugin here yet."),
                tr("Add one to your board in Vibemon. Press o to open it."),
            ),
            Link::Silent(Silence::Closed) => (
                tr("Vibemon is not open on this computer."),
                tr("Press o to open it. This goes on by itself then."),
            ),
            Link::Waiting | Link::Silent(Silence::Late) => (
                tr("Vibemon does not answer right now."),
                tr("This goes on by itself as soon as it does."),
            ),
            Link::State(state) => state_words(state),
        };
        Some(vec![head(what), rest(how)])
    }
    /// What the last row says about the records, where they are not new.
    fn trouble(&self) -> Option<String> {
        let time = [("time", self.read.as_str())];
        match self.link {
            Link::Silent(Silence::Closed) => Some(trf(
                "Vibemon is not open. This is from {time}. Press o to open it.",
                &time,
            )),
            Link::State(State::Paused) => Some(trf(
                "Reading is paused in Vibemon. This is from {time}.",
                &time,
            )),
            Link::Silent(Silence::Late) | Link::State(State::Busy) if self.told == 2 => {
                Some(trf("Vibemon has not answered since {time}.", &time))
            }
            _ => None,
        }
    }
    pub fn draw(&self, grid: &mut Grid) -> Option<(usize, usize)> {
        let (w, h) = (grid.w, grid.h);
        let all = Area::new(0, 0, w, h);
        if w == 0 || h == 0 {
            return None;
        }
        let depth = self.depth;
        grid.fill(all, place::ground(depth));
        if let Some(words) = self.notice() {
            let words: Vec<_> = words.iter().map(|(s, c)| (s.as_str(), *c)).collect();
            if !words[0].0.is_empty() {
                place::notice(grid, all, &words, depth)
            }
        } else {
            for spot in self.spots() {
                self.tile_at(grid, &spot)
            }
        }
        if self.keys {
            self.help(grid);
            return None;
        }
        if let Some(entry) = &self.entry {
            return self.line(grid, entry);
        }
        let told = self.message.as_ref().map(|(words, _)| words.clone());
        let told = told.or_else(|| self.notice().is_none().then(|| self.trouble())?);
        if let Some(words) = told {
            let row = Area::new(0, h - 1, w, 1);
            let ground = (depth != Depth::None).then_some(YELLOW);
            let ink = if ground.is_some() { 0x241f16 } else { CREAM };
            let words = format!(" {} ", text::cut(&words, w.saturating_sub(2)));
            let look = Look { ground, bold: true };
            grid.fill(row, place::ground(depth));
            grid.say(row, 0, h - 1, &words, ink, look);
        } else if h > place::MIN.1 {
            self.hints(grid)
        }
        None
    }
    fn tile_at(&self, grid: &mut Grid, spot: &Spot) {
        let t = &self.tiles[spot.tile];
        let chosen = spot.tile == self.pick && !self.one;
        let (block, inner, depth) = (spot.block, spot.inner, self.depth);
        if block.h == 1 && !self.one {
            // One line for each: its name and the short sentence.
            let ink = if chosen { YELLOW } else { SUB };
            let mark = if chosen { "▶ " } else { "  " };
            let look = Look {
                ground: None,
                bold: chosen,
            };
            // The sentences begin below each other where there is room.
            let names = self.tiles.iter().map(|t| text::width(t.name()));
            let widest = names.max().unwrap_or(0).min(block.w / 3);
            let name = match block.w < 40 {
                true => text::cut(t.name(), (block.w / 3).max(4)),
                false => text::pad(t.name(), widest),
            };
            let from = grid.say(block, 0, block.y, &format!("{mark}{name} "), ink, look);
            let room = block.w.saturating_sub(from.max(0) as usize);
            let broken = [tr("This one could not be drawn.").to_owned()];
            let words = match (&t.trouble, &t.low) {
                (Some(_), _) => place::sentence(&broken, room),
                (_, Some(low)) => place::sentence(&low.say, room),
                _ => String::new(),
            };
            grid.say(block, from, block.y, &words, CREAM, Look::default());
            return;
        }
        if inner != block {
            let title = format!(
                "{} {}",
                if chosen { "▶" } else { " " },
                text::cut(t.name(), block.w.saturating_sub(2))
            );
            let ink = if chosen { YELLOW } else { SUB };
            let look = Look {
                ground: None,
                bold: chosen,
            };
            grid.say(block, block.x as i64, block.y, &title, ink, look);
        }
        if t.trouble.is_some() {
            place::broken(grid, inner, depth)
        } else if !place::pictured(inner, depth) {
            if let Some(low) = &t.low {
                place::low(grid, inner, low, depth)
            }
        } else if let Some(picture) = &t.picture {
            let area = place::frame(inner);
            place::picture(grid, area, picture);
            if self.one {
                self.numbers(grid, area, picture)
            }
        }
    }
    /// Which number key presses which place.
    fn numbers(&self, grid: &mut Grid, area: Area, picture: &Picture) {
        if picture.taps.len() < 2 {
            return;
        }
        for (i, tap) in picture.taps.iter().take(9).enumerate() {
            let y = ((tap.y + tap.h / 2.0) / 2.0 - 0.5).round();
            let (x, y) = (tap.x.max(0.0).round(), y.max(0.0));
            let (x, y) = (area.x + x as usize, area.y + y as usize);
            let Some(under) = grid.at(x, y).filter(|c| c.letter.ch == ' ') else {
                continue;
            };
            let n = under.ground;
            let light = (n >> 16 & 255) * 3 + (n >> 8 & 255) * 6 + (n & 255) > 1280;
            let ink = if light { 0x4a4029 } else { SUB };
            grid.say(
                area,
                x as i64,
                y,
                &(i + 1).to_string(),
                ink,
                Look::default(),
            );
        }
    }
    /// Where something goes that stands at the end of the row of the keys.
    fn aside(&self, keys: &str, words: &str) -> Option<usize> {
        let from = self.size.0.checked_sub(text::width(words) + 1)?;
        (from > text::width(keys)).then_some(from)
    }
    fn keys_line(&self) -> String {
        let shown = self
            .tiles
            .get(self.pick)
            .filter(|_| self.usable().is_some());
        // Each with how soon it goes where there is too little room. The last
        // to go is `?`, which shows them all.
        let mut all: Vec<(u8, String)> = Vec::new();
        let mut add = |rank, key: &str, words: &str| all.push((rank, format!("{key} {words}")));
        if let Some(t) = shown.filter(|_| self.one) {
            if let Some(first) = t.form.first() {
                add(1, "a", &text::clean(&first.label))
            }
            let taps = t.picture.as_ref().map_or(0, |p| p.taps.len());
            if t.about.presses {
                let key = if taps > 1 { "1–9" } else { tr("Space") };
                add(2, key, &text::clean(&t.about.press))
            }
        } else if shown.is_some() {
            add(3, "←↑↓→", tr("choose"));
            add(1, "Enter", tr("open"))
        }
        add(0, "?", tr("keys"));
        if self.one && !self.alone {
            add(3, "Esc", tr("back"))
        }
        add(4, "q", tr("leave"));
        let line = |all: &[(u8, String)]| {
            let words: Vec<_> = all.iter().map(|a| a.1.as_str()).collect();
            format!(" {} ", words.join("   "))
        };
        while text::width(&line(&all)) > self.size.0 && all.len() > 1 {
            let most = all.iter().map(|a| a.0).max();
            all.retain(|a| Some(a.0) != most)
        }
        line(&all)
    }
    fn hints(&self, grid: &mut Grid) {
        let row = Area::new(0, grid.h - 1, grid.w, 1);
        let line = self.keys_line();
        // The app's own sentence, or which one this is where not all are seen.
        let mut note = text::clean(&self.note);
        let many = self.tiles.len();
        let hidden = self.usable().is_some() && self.spots().len() < many;
        if hidden && (note.is_empty() || self.aside(&line, &note).is_none()) {
            note = format!("{} / {many}", self.pick + 1)
        }
        grid.fill(row, place::ground(self.depth));
        grid.say(row, 0, row.y, &line, SUB, Look::default());
        if let Some(from) = self.aside(&line, &note) {
            grid.say(row, from as i64, row.y, &note, SUB, Look::default());
        }
    }
    fn line(&self, grid: &mut Grid, entry: &Entry) -> Option<(usize, usize)> {
        let (w, y) = (grid.w, grid.h - 1);
        let row = Area::new(0, y, w, 1);
        let colour = self.depth != Depth::None;
        let look = Look {
            ground: colour.then_some(CREAM),
            bold: false,
        };
        let ink = 0x241f16;
        grid.fill(
            row,
            if colour {
                CREAM
            } else {
                place::ground(self.depth)
            },
        );
        let label = text::cut(&entry.field().label, w / 3);
        let bold = Look { bold: true, ..look };
        let from = grid.say(
            row,
            usize::from(w > 12) as i64,
            y,
            &format!("{label}: "),
            ink,
            bold,
        );
        let from = from.clamp(0, w as i64) as usize;
        let (words, at) = entry.typed().seen(w - from);
        let mut end = from + text::width(&words);
        if words.is_empty() {
            let hint = text::cut(&entry.field().hint, (w - from).saturating_sub(1));
            grid.say(row, from as i64, y, &hint, 0x8a7a52, look);
            end += text::width(&hint)
        }
        grid.say(row, from as i64, y, &words, ink, look);
        // It stays open for one more, and every other key is a letter here.
        let back = format!("Esc {} ", tr("back"));
        let to = w.saturating_sub(text::width(&back));
        if end + 2 <= to {
            grid.say(row, to as i64, y, &back, 0x8a7a52, look);
        }
        if entry.wrong {
            let words = tr("That is not a date. Type it like 2027-01-12 or 1/12.");
            let up = y.saturating_sub(1);
            let row = Area::new(0, up, w, 1);
            let look = Look {
                ground: colour.then_some(GROUND),
                bold: true,
            };
            grid.fill(row, place::ground(self.depth));
            let words = format!(" {}", text::cut(words, w.saturating_sub(1)));
            grid.say(row, 0, up, &words, RED, look);
        }
        Some(((from + at).min(w - 1), y))
    }
    fn help(&self, grid: &mut Grid) {
        let rows = [
            ("← ↑ ↓ → · h j k l", tr("choose a plugin")),
            ("Enter", tr("open it, or add something to it")),
            ("a", tr("add or change something")),
            ("Space · 1–9", tr("press what can be pressed")),
            ("Esc", tr("go back")),
            ("o", tr("open Vibemon")),
            ("q", tr("leave")),
        ];
        let (w, h) = (grid.w, grid.h);
        let keys = rows.iter().map(|r| text::width(r.0)).max().unwrap_or(0);
        let words = rows.iter().map(|r| text::width(r.1)).max().unwrap_or(0);
        let (bw, bh) = ((keys + words + 7).min(w), (rows.len() + 2).min(h));
        let area = Area::new((w - bw) / 2, (h - bh) / 2, bw, bh);
        let colour = self.depth != Depth::None;
        grid.fill(
            area,
            if colour {
                0x2c261b
            } else {
                place::ground(self.depth)
            },
        );
        let edge = usize::from(bh > rows.len() + 1);
        for (i, (key, words)) in rows.iter().enumerate() {
            let y = area.y + edge + i;
            grid.say(area, area.x as i64 + 2, y, key, YELLOW, Look::BOLD);
            grid.say(
                area,
                (area.x + keys + 5) as i64,
                y,
                words,
                CREAM,
                Look::default(),
            );
        }
    }
}

/// A letter typed while the keyboard is set to Korean is the key it is on.
fn latin(c: char) -> char {
    const KEYS: &str = "ㅂㅁㅐㅗㅓㅏㅣ"; // i18n-ok
    let key = KEYS.chars().zip("qaohjkl".chars()).find(|(k, _)| *k == c);
    key.map_or(c.to_ascii_lowercase(), |(_, l)| l)
}
/// One plain sentence for each reason the app gives, and what to do.
pub fn state_words(state: State) -> (&'static str, &'static str) {
    match state {
        State::Signin => (
            tr("You are not signed in to Vibemon."),
            tr("Press o to open it, and sign in there."),
        ),
        State::Setup => (
            tr("Vibemon is not set up yet."),
            tr("Press o to open it, and finish the first steps there."),
        ),
        State::Update => (
            tr("Vibemon needs an update first."),
            tr("Press o to open it, and update it there."),
        ),
        State::Paused => (
            tr("Reading is paused in Vibemon."),
            tr("Press o to open it, and turn reading on again."),
        ),
        State::Off => (
            tr("Vibemon in the terminal is turned off."),
            tr("Turn it on in the settings of Vibemon."),
        ),
        State::Unknown => (
            tr("There is no plugin with this name."),
            tr("`vibemon list` shows all names."),
        ),
        State::Ok | State::Busy => (
            tr("Vibemon is still getting the records."),
            tr("This goes on by itself in a moment."),
        ),
        State::Newer | State::Other => (
            tr("This window is from another version of Vibemon."),
            tr("Leave with q and start vibemon again. If that does not help, restart Vibemon."),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{sample, screen::Screen, wire::Widget};
    use ratatui::backend::{Backend, TestBackend};
    use serde_json::json;
    use std::sync::mpsc::{channel, Receiver};

    /// The model with a screen, and a hand on everything around it.
    struct Stage {
        model: Model,
        news: Receiver<News>,
        errands: Receiver<Errand>,
        wants: Receiver<Want>,
        screen: Screen<TestBackend>,
        size: (usize, usize),
        /// Time that did not have to pass.
        ahead: Duration,
    }
    fn answer(lang: &str, widgets: &[(&str, &str)]) -> Answer {
        let widget = |(id, code): &(&str, &str)| Widget {
            id: id.to_string(),
            title: id.to_string(),
            code: code.to_string(),
            kept: None,
            placed: true,
        };
        Answer {
            lang: lang.into(),
            stamp: "1".into(),
            payload: Some(sample::records(lang)),
            widgets: widgets.iter().map(widget).collect(),
            ..Answer::default()
        }
    }
    impl Stage {
        fn new(size: (usize, usize), depth: Depth, alone: bool) -> Self {
            let ((out, news), (want, wants), (errand, errands)) = (channel(), channel(), channel());
            let now = Instant::now();
            let mut model = Model::new(depth, alone, out, want, errand, now);
            model.resize(size, now);
            words::set("en");
            Self {
                model,
                news,
                errands,
                wants,
                screen: Screen::new(TestBackend::new(size.0 as u16, size.1 as u16), depth),
                size,
                ahead: Duration::ZERO,
            }
        }
        fn now(&self) -> Instant {
            Instant::now() + self.ahead
        }
        fn hear(&mut self, answer: Answer) -> &mut Self {
            self.got(Ok(answer))
        }
        fn got(&mut self, got: Result<Answer, Silence>) -> &mut Self {
            let now = self.now();
            let shown = Shown { asked: now, got };
            assert_eq!(self.model.handle(News::Shown(shown), now), Act::Go);
            self.settle()
        }
        /// Until every widget has answered, and draws that.
        fn settle(&mut self) -> &mut Self {
            let until = Instant::now() + Duration::from_secs(20);
            loop {
                let now = self.now();
                self.model.step(now);
                let out = |t: &Tile| t.out > 0;
                if !self.model.tiles.iter().any(out) {
                    break;
                }
                assert!(Instant::now() < until, "a widget never came back");
                if let Ok(news) = self.news.recv_timeout(Duration::from_millis(20)) {
                    self.model.handle(news, now);
                }
            }
            self.draw()
        }
        fn draw(&mut self) -> &mut Self {
            // The backend for tests leaves old letters under wide ones.
            self.screen.forget();
            self.model.dirty = Some(self.now() - TOGETHER);
            assert!(self.model.ready(self.now()));
            self.screen.draw(&self.model, self.size).unwrap();
            self.model.drawn(Duration::ZERO);
            self
        }
        fn later(&mut self, by: Duration) -> &mut Self {
            self.ahead += by;
            self.settle()
        }
        fn resize(&mut self, w: usize, h: usize) -> &mut Self {
            self.size = (w, h);
            self.screen.backend().resize(w as u16, h as u16);
            let now = self.now();
            self.model.resize(self.size, now);
            self.settle()
        }
        fn act(&mut self, event: Event) -> Act {
            let now = self.now();
            let act = self.model.handle(News::Event(event), now);
            self.settle();
            act
        }
        fn code(&mut self, code: KeyCode) -> Act {
            self.act(Event::Key(code.into()))
        }
        fn keys(&mut self, keys: &str) -> &mut Self {
            for c in keys.chars() {
                assert_eq!(self.code(KeyCode::Char(c)), Act::Go);
            }
            self
        }
        fn rows(&mut self) -> Vec<String> {
            let w = self.size.0;
            let cells = self.screen.backend().buffer().content.chunks(w.max(1));
            let row = |r: &[ratatui::buffer::Cell]| -> String {
                let mut out = String::new();
                let mut skip = false;
                for c in r {
                    if !std::mem::replace(&mut skip, text::width(c.symbol()) == 2) {
                        out.push_str(c.symbol())
                    }
                }
                out
            };
            cells.map(row).collect()
        }
        fn text(&mut self) -> String {
            self.rows().join("\n")
        }
        fn errand(&mut self) -> Option<Errand> {
            let now = self.now();
            self.model.step(now);
            self.errands.try_recv().ok()
        }
    }
    const BAD: &str = "dots(() => ({ draw() { throw 1 }, say() { throw 1 } }))";
    const ENDLESS: &str = "dots(() => ({ draw() { for (;;); }, say() { for (;;); } }))";

    #[test]
    fn a_wall_with_two_broken_ones() {
        let mut s = Stage::new((130, 50), Depth::Full, false);
        let all = [
            ("cost", sample::COST),
            ("bad", BAD),
            ("endless", ENDLESS),
            ("fire", sample::CAMPFIRE),
        ];
        s.hear(answer("en", &all));
        let text = s.text();
        assert_eq!(
            text.matches("This one could not be drawn.").count(),
            2,
            "{text}"
        );
        assert!(text.contains("▶ cost") && text.contains("  fire"));
        assert!(
            text.contains("receipt") && text.matches('▀').count() > 50,
            "{text}"
        );
        // The good ones go on, the broken ones wait for new records.
        s.later(Duration::from_secs(5));
        assert!(s.model.tiles[1]
            .trouble
            .as_ref()
            .is_some_and(|t| t.times == 1));
        let mut same = answer("en", &all);
        same.payload = None;
        s.hear(same).later(Duration::from_secs(5));
        assert!(s.model.tiles[1]
            .trouble
            .as_ref()
            .is_some_and(|t| t.times == 1));
        s.hear(answer("en", &all)).later(Duration::from_secs(5));
        assert!(s.model.tiles[1]
            .trouble
            .as_ref()
            .is_some_and(|t| t.times == 2));
        // The maker mended it.
        s.hear(answer(
            "en",
            &[("cost", sample::COST), ("bad", sample::CAMPFIRE)],
        ));
        assert!(!s.text().contains("could not"));
    }
    #[test]
    fn no_size_and_no_record_breaks_the_screen() {
        let all = [
            ("cost\x1b[2J\u{202e}", sample::COST),
            ("todo", sample::TODO),
            ("fire", sample::CAMPFIRE),
            ("jump", sample::JUMP),
        ];
        for depth in [Depth::Full, Depth::Table, Depth::None] {
            let mut s = Stage::new((80, 24), depth, false);
            let mut a = answer("ko", &all);
            a.payload = serde_json::from_str(&sample::hostile()).ok();
            s.hear(a);
            let sizes = [
                (1, 1),
                (2, 1),
                (1, 40),
                (500, 1),
                (23, 9),
                (26, 10),
                (24, 8),
                (25, 9),
                (30, 500),
                (31, 13),
                (39, 7),
                (80, 24),
                (500, 3),
                (499, 140),
            ];
            for (w, h) in sizes {
                s.resize(w, h);
                for key in ["", "\r", "?", "a", "x가\u{202e}", "\u{1b}", "\u{1b}"] {
                    for c in key.chars() {
                        s.code(match c {
                            '\r' => KeyCode::Enter,
                            '\u{1b}' if s.model.one => KeyCode::Esc,
                            '\u{1b}' => KeyCode::Home,
                            c => KeyCode::Char(c),
                        });
                    }
                    let text = s.text();
                    let bad = |c: char| c != '\n' && (c.is_control() || c == '\u{202e}');
                    assert!(!text.contains(bad), "{w}x{h} {key:?}");
                    let wide = |r: &String| text::width(r) == w;
                    assert!(s.rows().iter().all(wide), "{w}x{h} {key:?} {text}");
                }
                s.model.one = false;
                s.model.entry = None;
                s.model.keys = false;
            }
        }
    }
    #[test]
    fn keys_choose_open_and_leave() {
        let mut s = Stage::new((80, 30), Depth::Full, false);
        let ids = ["a", "b", "c", "d", "e", "f"];
        s.hear(answer("en", &ids.map(|id| (id, sample::CAMPFIRE))));
        let across = s.model.across();
        assert!(across == 2 && s.model.spots().len() < 6);
        assert!(s.text().contains("1 / 6"));
        s.code(KeyCode::Down);
        assert_eq!(s.model.pick, across);
        s.keys("ㅓㅣㅗㅏ");
        assert_eq!(s.model.pick, across);
        s.keys("k");
        s.code(KeyCode::Left);
        assert_eq!(s.model.pick, 0);
        s.code(KeyCode::End);
        assert!(s.model.pick == 5 && s.text().contains("▶ f"));
        // The rows on the screen follow, and stay where they are on the way
        // back as long as they can.
        assert_eq!(s.model.spots()[0].tile, 2);
        s.code(KeyCode::Up);
        assert_eq!(s.model.spots()[0].tile, 2);
        s.code(KeyCode::Enter);
        assert!(s.model.one && s.model.spots().len() == 1 && s.text().contains("4 / 6"));
        s.keys("l");
        assert_eq!(s.model.pick, 4);
        s.keys("?");
        assert!(s.text().contains("open Vibemon"));
        s.keys("x");
        assert!(!s.text().contains("open Vibemon") && s.model.one);
        assert_eq!(s.code(KeyCode::Esc), Act::Go);
        assert!(!s.model.one);
        assert_eq!(s.code(KeyCode::Esc), Act::Leave(0));
        assert_eq!(s.code(KeyCode::Char('ㅂ')), Act::Leave(0));
        let control = |c| Event::Key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL));
        assert_eq!(s.act(control('c')), Act::Leave(130));
        assert_eq!(s.act(control('z')), Act::Suspend);
        s.keys("o");
        assert_eq!(s.errand(), Some(Errand::Open { id: "".into() }));
        // A key that is let go is not pressed again, as Windows reports it.
        let mut up = KeyEvent::from(KeyCode::Char('q'));
        up.kind = KeyEventKind::Release;
        assert_eq!(s.act(Event::Key(up)), Act::Go);
    }
    #[test]
    fn the_board_changes_while_it_is_shown() {
        let mut s = Stage::new((80, 24), Depth::Full, false);
        let of = |ids: &[&'static str]| -> Vec<_> {
            ids.iter().map(|i| (*i, sample::CAMPFIRE)).collect()
        };
        s.hear(answer("en", &of(&["a", "b", "c"])));
        s.keys("ll");
        s.code(KeyCode::Enter);
        // Another order: the same one stays on the screen.
        s.hear(answer("en", &of(&["c", "a", "b"])));
        assert!(s.model.one && s.model.pick == 0);
        // It was taken off the board.
        s.hear(answer("en", &of(&["a", "b"])));
        assert!(!s.model.one && s.text().contains("▶ a"));
        // One whose script this program does not have yet is asked for.
        while s.wants.try_recv().is_ok() {}
        let mut a = answer("en", &of(&["a", "b", "new"]));
        a.widgets.iter_mut().for_each(|w| w.code.clear());
        s.hear(a);
        assert!(matches!(s.wants.try_recv(), Ok(Want::All)) && s.model.tiles.len() == 2);
        s.hear(answer("en", &[]));
        assert!(s.text().contains("There is no plugin here yet."));
    }
    #[test]
    fn a_change_is_kept_now_or_later() {
        let mut s = Stage::new((80, 24), Depth::Full, true);
        let mut a = answer("en", &[("todo", sample::TODO)]);
        a.widgets[0].kept = Some(json!({"items": [{"id": "a", "text": "One"}]}));
        s.hear(a.clone());
        s.keys(" ");
        let Some(Errand::Keep { id, kept, base }) = s.errand() else {
            panic!()
        };
        assert_eq!((id.as_str(), &base), ("todo", &a.widgets[0].kept));
        assert_eq!(kept["items"][0]["done"], true);
        // Nobody answers. It is said once, and the change stays on the screen
        // also when the app comes back with what it had.
        let back = |got| {
            News::Back(Back::Kept {
                id: "todo".into(),
                got,
            })
        };
        let now = s.now();
        s.model.handle(back(Err(Silence::Closed)), now);
        assert!(s.settle().text().contains("Your change waits here"));
        assert_eq!(s.model.unkept(), ["todo"]);
        s.hear(a.clone());
        assert_eq!(s.model.keeps["todo"].known(), Some(&kept));
        s.ahead += Duration::from_secs(2);
        let Some(Errand::Keep { kept: again, .. }) = s.errand() else {
            panic!()
        };
        assert_eq!(again, kept);
        let now = s.now();
        let fine = Answer {
            kept: Some(kept.clone()),
            ..Answer::default()
        };
        s.model.handle(back(Ok(fine)), now);
        assert!(s.settle().text().contains("Vibemon has your change now."));
        assert!(s.model.unkept().is_empty() && !s.model.hurry(now));
        // The app could not keep the next one: what it has comes back, with
        // its reason.
        s.keys(" ");
        assert!(matches!(s.errand(), Some(Errand::Keep { .. })));
        let now = s.now();
        let no = Answer {
            kept: Some(kept.clone()),
            note: "Your board is full.".into(),
            ..Answer::default()
        };
        s.model.handle(back(Ok(no)), now);
        assert!(s.settle().text().contains("Your board is full."));
        assert_eq!(s.model.keeps["todo"].known(), Some(&kept));
    }
    #[test]
    fn typing_korean_and_dates() {
        let mut s = Stage::new((60, 24), Depth::Full, true);
        s.hear(answer("en", &[("todo", sample::TODO)]));
        s.keys("a우유");
        s.code(KeyCode::Backspace);
        s.model.entry.as_mut().unwrap();
        s.act(Event::Paste("유 사기\nq".into()));
        let text = s.text();
        assert!(
            text.lines().last().unwrap().contains(": 우유 사기 q"),
            "{text}"
        );
        // The cursor is after the last wide letter.
        let label = text::width(text.lines().last().unwrap().split("우유").next().unwrap());
        let at = s.screen.backend().get_cursor_position().unwrap();
        assert_eq!((at.x as usize, at.y), (label + 11, 23));
        s.code(KeyCode::Enter);
        let Some(Errand::Keep { kept, .. }) = s.errand() else {
            panic!()
        };
        assert_eq!(kept["items"][0]["text"], "우유 사기 q");
        // The same line is ready for one more, and says how to leave it
        // where that is not in the way.
        assert!(s.model.entry.is_some());
        let last = s.rows().pop().unwrap();
        assert!(last.ends_with("Esc back "), "{last}");
        s.act(Event::Paste("길".repeat(30)));
        let last = s.rows().pop().unwrap();
        assert!(last.contains("길길") && !last.contains("Esc"), "{last}");
        let all = KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL);
        s.act(Event::Key(all));
        // Then comes the date.
        s.code(KeyCode::Tab);
        s.keys("13/45");
        s.code(KeyCode::Enter);
        assert!(s.text().contains("That is not a date."));
        s.code(KeyCode::Esc);
        assert!(s.model.entry.is_none() && !s.text().contains("That is not a date."));
        assert_eq!(s.code(KeyCode::Char('q')), Act::Leave(0));
    }
    #[test]
    fn the_mouse_presses_what_is_under_it() {
        let mut s = Stage::new((80, 24), Depth::Full, false);
        let mut a = answer("en", &[("fire", sample::CAMPFIRE), ("todo", sample::TODO)]);
        a.widgets[1].kept =
            Some(json!({"items": [{"id": "a", "text": "One"}, {"id": "b", "text": "Two"}]}));
        s.hear(a);
        let row = s.rows().iter().position(|r| r.contains("Two")).unwrap() as u16;
        let press = |column, row| {
            Event::Mouse(MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Left),
                column,
                row,
                modifiers: KeyModifiers::NONE,
            })
        };
        s.act(press(50, row));
        let Some(Errand::Keep { kept, .. }) = s.errand() else {
            panic!()
        };
        assert_eq!((&kept["items"][1]["done"], s.model.pick), (&json!(true), 1));
        // First it is chosen, then it opens.
        s.act(press(5, 5));
        assert!(s.model.pick == 0 && !s.model.one);
        s.act(press(5, 5));
        assert!(s.model.one);
        s.act(press(79, 23));
        for (x, y) in [(0, 0), (500, 500)] {
            s.act(press(x, y));
        }
    }
    #[test]
    fn says_what_is_with_the_app() {
        let mut s = Stage::new((80, 24), Depth::Full, false);
        assert_eq!(s.draw().text().trim(), "? keys   q leave");
        s.later(Duration::from_secs(1));
        assert!(s.text().contains("Reading the records…"));
        s.later(Duration::from_secs(6));
        assert!(s.text().contains("Vibemon does not answer right now."));
        s.got(Err(Silence::Closed));
        assert!(s.text().contains("Press o to open it."));
        let state = |state| Answer {
            state,
            lang: "ko".into(),
            ..Answer::default()
        };
        s.hear(state(State::Signin));
        assert!(s.text().contains("로그인되어 있지 않아요."));
        let wall = || answer("en", &[("cost", sample::COST)]);
        s.hear(wall());
        assert!(s.text().contains("receipt-app"));
        // What was read stays while the app is away or pauses.
        s.got(Err(Silence::Closed));
        assert!(
            s.text().contains("Vibemon is not open. This is from ")
                && s.text().contains("receipt-app")
        );
        s.got(Err(Silence::Late));
        assert!(!s.text().contains("has not answered"));
        s.later(Duration::from_secs(6));
        assert!(s.text().contains("has not answered") && s.text().contains("receipt-app"));
        s.hear(state(State::Paused));
        assert!(s.text().contains("멈춰") && s.text().contains("receipt-app"));
        // After signing out or switching off nothing of it is left.
        for gone in [State::Signin, State::Off, State::Setup, State::Update] {
            s.hear(wall());
            assert!(s.text().contains("receipt-app"));
            s.hear(state(gone));
            assert!(!s.text().contains("receipt-app") && s.model.payload.is_none());
        }
        // It goes on by itself.
        s.hear(wall());
        assert!(s.text().contains("receipt-app"));
        let mut alone = Stage::new((80, 24), Depth::Full, true);
        let now = alone.now();
        let got = Ok(Answer {
            note: "Because.".into(),
            ..state(State::Unknown)
        });
        let act = alone
            .model
            .handle(News::Shown(Shown { asked: now, got }), now);
        assert_eq!((act, alone.model.note()), (Act::Unknown, "Because."));
    }
    #[test]
    fn the_sentence_of_the_app_is_seen_in_every_window() {
        let words = "These are to begin with. What you put on your board shows here instead.";
        let mut a = answer("en", &[("a", sample::COST), ("b", sample::COST)]);
        a.widgets
            .extend(answer("en", &[("c", sample::COST)]).widgets);
        a.note = words.into();
        // Next to the keys, where it stays.
        let mut wide = Stage::new((160, 24), Depth::Full, false);
        let last = |s: &mut Stage| s.rows().pop().unwrap();
        wide.hear(a.clone());
        let row = last(&mut wide);
        assert!(row.contains("choose") && row.contains(words), "{row}");
        // For a while, and then which of them this is.
        let mut s = Stage::new((80, 24), Depth::Full, false);
        s.hear(a.clone());
        assert!(last(&mut s).contains(words), "{}", last(&mut s));
        s.hear(a).later(Duration::from_secs(7));
        let row = last(&mut s);
        assert!(row.contains("choose") && row.contains("1 / 3"), "{row}");
    }
    #[test]
    fn pictures_come_as_often_as_they_may() {
        let mut s = Stage::new((80, 24), Depth::Full, true);
        s.hear(answer("en", &[("fire", sample::CAMPFIRE)]));
        let spots = s.model.spots();
        s.model.tiles[0].cost = 0.002;
        assert_eq!(s.model.every(&spots), FAST);
        s.model.tiles[0].cost = 0.06;
        assert_eq!(s.model.every(&spots), Duration::from_millis(400));
        s.act(Event::FocusLost);
        assert_eq!(s.model.every(&spots), SLOW);
        assert!(matches!(s.wants.try_recv(), Ok(Want::Seen(false))));
        s.act(Event::FocusGained);
        // A game that is being played.
        let mut s = Stage::new((80, 24), Depth::Full, true);
        s.hear(answer("en", &[("jump", sample::JUMP)]));
        s.model.tiles[0].cost = 0.002;
        assert_eq!(s.model.every(&s.model.spots()), FAST);
        s.keys(" ").later(FAST);
        s.model.tiles[0].cost = 0.002;
        assert_eq!(s.model.every(&s.model.spots()), PLAY);
        // One that does not move.
        let mut s = Stage::new((80, 24), Depth::Full, true);
        s.hear(answer("en", &[("still", "dots(() => ({ draw() {} }))")]));
        for _ in 0..STILL + 2 {
            s.later(FAST);
        }
        let now = s.now();
        assert!(s.model.tiles[0].same >= STILL && s.model.tiles[0].due > now + 2 * FAST);
    }
    #[test]
    fn a_widget_that_hangs_is_replaced() {
        let mut s = Stage::new((80, 24), Depth::Full, false);
        s.hear(answer(
            "en",
            &[("a", sample::CAMPFIRE), ("b", sample::CAMPFIRE)],
        ));
        // Its thread is gone, so nothing ever comes back.
        s.model.tiles[1].jobs = channel().0;
        s.ahead += Duration::from_secs(1);
        let now = s.now();
        s.model.step(now);
        assert!(s.model.tiles[1].out > 0);
        s.model.tiles[0].since = now + STUCK;
        s.ahead += STUCK;
        s.settle();
        assert!(s.text().contains("could not be drawn"));
        s.later(Duration::from_secs(5)).hear(answer(
            "en",
            &[("a", sample::CAMPFIRE), ("b", sample::CAMPFIRE)],
        ));
        assert!(!s
            .later(Duration::from_secs(5))
            .text()
            .contains("could not be drawn"));
    }
    #[test]
    fn one_that_never_comes_back_takes_one_core_and_no_more() {
        // The engine can't be interrupted in the middle of this.
        const HANGS: &str = "dots(() => ({ draw() { [].sort.call({ length: 2 ** 53 - 1 }) } }))";
        let mut s = Stage::new((80, 24), Depth::Full, false);
        for _ in 0..6 {
            // New records, a look, and then it is given up.
            for by in [1, 1, 11] {
                s.ahead += Duration::from_secs(by * STUCK.as_secs());
                let now = s.now();
                if by == 1 {
                    let widgets = [("a", HANGS), ("b", sample::CAMPFIRE)];
                    let got = Ok(answer("en", &widgets));
                    let shown = Shown { asked: now, got };
                    s.model.handle(News::Shown(shown), now);
                }
                s.model.step(now);
                while let Ok(news) = s.news.recv_timeout(Duration::from_millis(100)) {
                    s.model.handle(news, now);
                }
            }
        }
        assert!(s.draw().text().contains("could not be drawn"));
        // The tile, the one that hangs, and nobody after that.
        assert_eq!(Arc::strong_count(&s.model.tiles[0].code), 2);
        assert!(s.model.tiles[1].picture.is_some());
    }
}
