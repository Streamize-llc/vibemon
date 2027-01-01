//! Prints instead of taking the terminal over: one picture, or plain words
//! where there are no colours, as in a pipe. And the list of names.
use crate::{
    ask::{Line, Silence},
    colour::Depth,
    crew::{hire, Did, Job, What},
    engine::{Low, Moment},
    grid::{Area, Grid, Look},
    model::state_words,
    place::{self, SUB},
    text,
    wire::{Answer, Name, Op, Request, State, Widget},
    words::{self, tr, trf},
};
use std::{
    sync::{
        mpsc::{channel, Receiver},
        Arc,
    },
    time::{Duration, Instant, SystemTime},
};

/// A broken question, or a name nothing goes by.
pub const USAGE: i32 = 2;
/// How long to wait for the app, and for records it is still reading.
const PATIENCE: Duration = Duration::from_secs(20);
const READING: Duration = Duration::from_secs(8);
const PAUSE: Duration = Duration::from_millis(500);

/// Why there is nothing to print: words for the person and the exit code.
#[derive(Debug, PartialEq)]
pub struct Stop(pub String, pub i32);

/// What the terminal, or whatever stands in its place, can show.
#[derive(Clone, Copy, Debug)]
pub struct Paper {
    pub depth: Depth,
    /// Columns and rows of a terminal. In a pipe lines are as long as they
    /// are.
    pub size: Option<(usize, usize)>,
}

/// One question on a thread of its own: an app that hangs must not hang this
/// as well.
fn question(line: &Line, op: Op, name: &str) -> Result<Answer, Stop> {
    match ask(line, op)? {
        a if a.state == State::Unknown => Err(unknown(name, &a.note)),
        a => Ok(a),
    }
}
fn ask(line: &Line, op: Op) -> Result<Answer, Stop> {
    let (line, (send, got)) = (line.clone(), channel());
    std::thread::spawn(move || {
        let _ = send.send(line(&Request::new(op)));
    });
    let answer = got.recv_timeout(PATIENCE).unwrap_or(Err(Silence::Late));
    let stop = |(what, how): (&str, &str)| Err(Stop(format!("{what} {how}"), 1));
    match answer {
        Ok(a) => {
            words::set(&a.lang);
            match a.state {
                State::Ok | State::Unknown => Ok(a),
                // The keys these sentences name are not there now.
                state => stop(outside(state)),
            }
        }
        Err(Silence::Closed) => stop((
            tr("Vibemon is not open on this computer."),
            tr("Open it and try again."),
        )),
        Err(Silence::Late) => stop((
            tr("Vibemon does not answer right now."),
            tr("Try again in a moment."),
        )),
    }
}
fn outside(state: State) -> (&'static str, &'static str) {
    let what = state_words(state).0;
    let how = match state {
        State::Signin => tr("Open it and sign in there."),
        State::Setup => tr("Open it and finish the first steps there."),
        State::Update => tr("Open it and update it there."),
        State::Paused => tr("Open it and turn reading on again."),
        State::Off => tr("Open Vibemon and turn it on in its settings."),
        State::Unknown => tr("`vibemon list` shows all names."),
        State::Ok | State::Busy => tr("Try again in a moment."),
        State::Newer | State::Other => tr("Close Vibemon and open it again."),
    };
    (what, how)
}
/// Nothing goes by this name. The app may know why.
pub fn unknown(name: &str, note: &str) -> Stop {
    let name = text::cut(&text::clean(name), 60);
    let what = match text::clean(note) {
        note if note.is_empty() => trf("There is no plugin called “{name}”.", &[("name", &name)]),
        note => note,
    };
    let how = [
        outside(State::Unknown).1,
        tr("`vibemon new` makes a new one."),
    ];
    Stop(format!("{what} {}", how.join(" ")), USAGE)
}

pub fn names(line: &Line) -> Result<Vec<Name>, Stop> {
    Ok(question(line, Op::Names { of: String::new() }, "")?.names)
}
/// Whether a plugin goes by this, also one that opens in the app only.
pub fn known(line: &Line, name: &str) -> Result<bool, Stop> {
    match ask(line, Op::Names { of: name.into() })? {
        a if a.state == State::Unknown => Ok(a.inside),
        _ => Ok(true),
    }
}
/// Puts one on the person's board. Gives back why not, if it does not fit.
pub fn place(line: &Line, id: &str) -> Result<String, Stop> {
    Ok(text::clean(
        &question(line, Op::Place { id: id.into() }, id)?.note,
    ))
}
pub fn list(line: &Line, paper: Paper) -> Result<String, Stop> {
    let names = names(line)?;
    if names.is_empty() {
        return Err(Stop(tr("There is no plugin here yet.").into(), 1));
    }
    Ok(table(&names, paper.size.map(|s| s.0)))
}
fn table(names: &[Name], room: Option<usize>) -> String {
    let widest = |of: fn(&Name) -> &str, most: usize| {
        let all = names.iter().map(|n| text::width(&text::clean(of(n))));
        all.max().unwrap_or(0).min(most)
    };
    let (ids, titles) = (widest(|n| &n.id, 24), widest(|n| &n.title, 30));
    let mut out = String::new();
    for n in names {
        // In a pipe the whole id counts: it is what the command takes.
        let id = match room {
            Some(_) => text::pad(&n.id, ids),
            None => text::pad(&n.id, ids.max(text::width(&n.id))),
        };
        let placed = if n.placed { tr("on your board") } else { "" };
        let gap = if placed.is_empty() || n.ask.is_empty() {
            ""
        } else {
            " · "
        };
        let row = format!(
            "{id}  {}  {}{gap}{placed}",
            text::pad(&n.title, titles),
            text::clean(&n.ask)
        );
        let row = room.map_or(row.clone(), |w| text::cut(&row, w));
        out.push_str(row.trim_end());
        out.push('\n')
    }
    out
}

/// The wall, or the one that is asked for.
pub fn show(line: &Line, name: Option<&str>, paper: Paper) -> Result<String, Stop> {
    let ids: Vec<String> = name.iter().map(|n| n.to_string()).collect();
    let until = Instant::now() + READING;
    let answer = loop {
        let op = Op::Show {
            ids: ids.clone(),
            have: String::new(),
        };
        let answer = question(line, op, name.unwrap_or_default())?;
        if !reading(&answer) || Instant::now() > until {
            break answer;
        }
        std::thread::sleep(PAUSE)
    };
    if answer.widgets.is_empty() {
        return Err(Stop(tr("There is no plugin here yet.").into(), 1));
    }
    let note = text::clean(&answer.note);
    let mut out = print(answer, paper);
    if !note.is_empty() {
        out.push_str(&format!("{note}\n"))
    }
    Ok(out)
}
/// Whether a part of the records that one of these widgets uses is still
/// being read for the first time.
fn reading(answer: &Answer) -> bool {
    let Some(records) = answer.payload.as_ref().and_then(|p| p.as_object()) else {
        return false;
    };
    let mut parts = records
        .iter()
        .filter(|(_, v)| v.get("state").is_some_and(|s| s == "reading"));
    parts.any(|(name, _)| {
        answer
            .widgets
            .iter()
            .any(|w| w.code.contains(name.as_str()))
    })
}

/// How large each is: as wide as there is room, and not higher than a screen.
fn sizes(paper: Paper, many: usize) -> Option<(usize, usize, usize)> {
    let (w, h) = paper.size.filter(|_| paper.depth != Depth::None)?;
    if w < place::MIN.0 {
        return None;
    }
    let across = (w / 31).clamp(1, 8).min(many);
    let each = ((w + 1) / across - 1).min(place::MAX.0);
    let most = h.saturating_sub(3).clamp(place::MIN.1, 24);
    Some((across, each, (each * 3 / 8).clamp(place::MIN.1, most)))
}
fn print(answer: Answer, paper: Paper) -> String {
    let payload: Arc<str> = answer.payload.unwrap_or_default().to_string().into();
    let sizes = sizes(paper, answer.widgets.len());
    let dots = sizes.map(|(_, w, h)| (w, h * 2));
    let titles: Vec<String> = answer
        .widgets
        .iter()
        .map(|w| text::clean(&w.title))
        .collect();
    let all = pictures(answer.widgets, &payload, dots);
    let Some((across, w, h)) = sizes else {
        let one = |(title, what): (&String, &Option<What>)| {
            let title = Some(title).filter(|_| titles.len() > 1);
            plain(title, what, paper.size.map(|s| s.0))
        };
        let all: Vec<String> = titles.iter().zip(&all).map(one).collect();
        return all.join("\n");
    };
    // One alone needs no title: it was asked for by name.
    let head = usize::from(all.len() > 1);
    let down = all.len().div_ceil(across);
    let each = h + 2 * head;
    let wide = across * (w + 1) - 1;
    let mut grid = Grid::new(wide, down * each - head);
    for (i, what) in all.iter().enumerate() {
        let (x, y) = ((i % across) * (w + 1), (i / across) * each);
        let area = Area::new(x, y + head, w, h);
        if head > 0 {
            let row = Area::new(x, y, w, 1);
            grid.say(row, x as i64, y, &text::cut(&titles[i], w), SUB, Look::BOLD);
        }
        match what {
            Some(What::Picture(p)) => place::picture(&mut grid, area, p),
            _ => place::broken(&mut grid, area, paper.depth),
        }
    }
    grid.print(paper.depth)
}
/// Every picture, or the words where there is no size. A widget that is
/// broken or never answers leaves a gap.
fn pictures(
    widgets: Vec<Widget>,
    payload: &Arc<str>,
    size: Option<(usize, usize)>,
) -> Vec<Option<What>> {
    let unix = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    let now = Moment {
        t: 0.0,
        clock: unix.map_or(0.0, |d| d.as_secs_f64()),
    };
    let start = |w: Widget| -> Receiver<Did> {
        let (out, did) = channel();
        let jobs = hire(0, w.code.into(), out, |d| d);
        let kept = Some(w.kept.unwrap_or_default().to_string());
        let payload = payload.clone();
        let _ = jobs.send(Job::Feed { payload, kept });
        let _ = jobs.send(Job::Look {
            size,
            now,
            still: true,
        });
        did
    };
    let all: Vec<_> = widgets.into_iter().map(start).collect();
    let until = Instant::now() + Duration::from_secs(5);
    let end = |did: Receiver<Did>| loop {
        let left = until.saturating_duration_since(Instant::now());
        match did.recv_timeout(left).ok()?.what {
            What::Fed(..) | What::Acted(..) => {}
            What::Fault => return None,
            what => return Some(what),
        }
    };
    all.into_iter().map(end).collect()
}
/// Words and nothing else: for a pipe, a screen reader, or no colours.
fn plain(title: Option<&String>, what: &Option<What>, room: Option<usize>) -> String {
    let none = Low {
        say: vec![tr("This one could not be drawn.").into()],
        rows: Vec::new(),
    };
    let low = match what {
        Some(What::Low(low)) => low,
        _ => &none,
    };
    let mut rows = Vec::new();
    let inside = if let Some(title) = title {
        rows.push(title.clone());
        "  "
    } else {
        ""
    };
    let say = low.say.first().map_or("", String::as_str);
    match room {
        Some(w) => {
            let wrapped = text::wrap(say, w.saturating_sub(inside.len()).max(1));
            rows.extend(wrapped.into_iter().map(|r| format!("{inside}{r}")))
        }
        None => rows.push(format!("{inside}{}", text::clean(say))),
    }
    let named = low.rows.iter().filter(|r| !r.ticks() && !r.b.is_empty());
    let widest = named.map(|r| text::width(&text::clean(&r.a))).max();
    let widest = widest.unwrap_or(0).min(40);
    for r in &low.rows {
        let (a, b) = (text::clean(&r.a), text::clean(&r.b));
        let row = match (r.ticks(), b.is_empty()) {
            (true, _) => format!("[{}] {a}", if r.v > 0.0 { "x" } else { " " }),
            (_, true) => a,
            _ if text::width(&a) > widest => format!("{a}  {b}"),
            _ => format!("{}  {b}", text::pad(&a, widest)),
        };
        if !row.trim().is_empty() {
            rows.push(format!("{inside}{}", row.trim_end()))
        }
    }
    let cut = |r: String| room.map_or(r.clone(), |w| text::cut(&r, w)) + "\n";
    rows.into_iter().map(cut).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample;
    use serde_json::json;

    const PIPE: Paper = Paper {
        depth: Depth::None,
        size: None,
    };
    fn app(answer: Answer) -> Line {
        Arc::new(move |_| Ok(answer.clone()))
    }
    fn widget(id: &str, title: &str, code: &str) -> Widget {
        Widget {
            id: id.into(),
            title: title.into(),
            code: code.into(),
            kept: Some(
                json!({"items": [{"id": "a", "text": "장보기\x1b[2J"}, {"id": "b", "text": "done one", "done": true}]}),
            ),
            placed: true,
        }
    }
    fn wall() -> Answer {
        Answer {
            lang: "en".into(),
            payload: Some(sample::records("en")),
            widgets: vec![
                widget("cost", "Cost", sample::COST),
                widget(
                    "x",
                    "Broken\x07",
                    "dots(() => ({ draw() { throw 1 }, say() { throw 1 } }))",
                ),
                widget("todo", "To do", sample::TODO),
            ],
            note: "More are in Vibemon.".into(),
            ..Answer::default()
        }
    }
    #[test]
    fn a_pipe_gets_plain_words() {
        let out = show(&app(wall()), None, PIPE).unwrap();
        assert!(!out.contains('\x1b') && !out.contains('\x07'), "{out}");
        assert!(out.starts_with("Cost\n  "), "{out}");
        assert!(
            out.contains("  receipt-app  $216\n  메모 상자    $201\n"),
            "{out}"
        );
        assert!(
            out.contains("\nBroken\n  This one could not be drawn.\n\nTo do\n"),
            "{out}"
        );
        assert!(out.contains("  [ ] 장보기"), "{out}");
        assert!(out.contains("  [x] done one\n"), "{out}");
        assert!(out.ends_with("More are in Vibemon.\n"));
    }
    #[test]
    fn a_terminal_gets_a_picture() {
        let paper = |w, h, depth| Paper {
            depth,
            size: Some((w, h)),
        };
        let lines = |out: &str| out.lines().count();
        let out = show(&app(wall()), None, paper(100, 40, Depth::Full)).unwrap();
        assert!(out.contains("\x1b[0;1;38;2;") && out.contains('▀'));
        assert_eq!(lines(&out), 1 + 12 + 1);
        let mut one = wall();
        one.widgets.truncate(1);
        one.note.clear();
        let out = show(&app(one.clone()), Some("cost"), paper(80, 24, Depth::Table)).unwrap();
        assert!(out.contains(";48;5;") && !out.contains(";2;"));
        assert_eq!(lines(&out), 21);
        assert!(out.ends_with("\x1b[0m\n"));
        let out = show(&app(one), Some("cost"), paper(20, 24, Depth::Full)).unwrap();
        assert!(
            !out.contains('\x1b') && out.lines().all(|l| text::width(l) <= 20),
            "{out}"
        );
    }
    #[test]
    fn says_why_there_is_nothing() {
        let state = |state| Answer {
            state,
            lang: "en".into(),
            ..Answer::default()
        };
        let stop = |s| show(&app(state(s)), Some("co\x1bst"), PIPE).unwrap_err();
        assert_eq!(stop(State::Signin).1, 1);
        assert_eq!(
            stop(State::Unknown),
            Stop(
                "There is no plugin called “cost”. `vibemon list` shows all names. `vibemon new` makes a new one.".into(),
                2
            )
        );
        let closed: Line = Arc::new(|_| Err(Silence::Closed));
        assert_eq!(list(&closed, PIPE).unwrap_err().1, 1);
        for s in [
            State::Setup,
            State::Update,
            State::Paused,
            State::Off,
            State::Busy,
            State::Newer,
            State::Other,
        ] {
            assert!(!stop(s).0.contains("Press"), "{s:?}");
        }
    }
    #[test]
    fn names_in_columns() {
        let name = |id: &str, title: &str, placed| Name {
            id: id.into(),
            title: title.into(),
            ask: "What is asked".into(),
            placed,
        };
        words::set("en");
        let all = [
            name("cost", "비용", true),
            name("campfire", "Camp\x1bfire", false),
        ];
        assert_eq!(
            table(&all, None),
            "cost      비용      What is asked · on your board\ncampfire  Campfire  What is asked\n"
        );
        assert!(table(&all, Some(20)).lines().all(|l| text::width(l) <= 20));
    }
    #[test]
    fn waits_for_records_that_are_still_read() {
        let mut a = wall();
        a.payload = Some(json!({"money": {"state": "reading"}}));
        assert!(reading(&a));
        a.payload = Some(json!({"stars": {"state": "reading"}, "money": {"state": "ok"}}));
        assert!(!reading(&a));
    }
}
