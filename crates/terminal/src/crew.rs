//! A thread for each widget. The screen never waits for one: it asks for a
//! picture and draws what has come back, so a slow or stuck widget holds up
//! neither the keys nor the others.
use crate::engine::{About, Acted, Fault, Field, Low, Moment, Picture, Tap, Widget, THREAD};
use std::{
    sync::{
        mpsc::{channel, Receiver, Sender},
        Arc,
    },
    time::{Duration, Instant},
};

/// The name of these threads. A panic in one of them is that widget's end,
/// not the program's.
pub const NAME: &str = "widget";
/// Where the places to press are looked for when only words are shown: tall
/// enough for a long list.
const HIDDEN: (usize, usize) = (100, 400);

pub enum Job {
    /// The records, and what the widget keeps unless that is still the same.
    Feed {
        payload: Arc<str>,
        kept: Option<String>,
    },
    /// A picture of so many dots, or words where there is no size.
    Look {
        size: Option<(usize, usize)>,
        now: Moment,
        still: bool,
    },
    Tap {
        which: Press,
        now: Moment,
    },
    Put {
        id: String,
        value: String,
    },
}
#[derive(Clone, Debug, PartialEq)]
pub enum Press {
    /// The first, second … place, as the number keys mean them.
    Nth(usize),
    Id(String),
}
#[derive(Debug)]
pub enum What {
    Picture(Picture),
    Low(Low),
    /// After the records came in: what it is called and can be told.
    Fed(About, Vec<Field>),
    /// After a press or a line that was typed in.
    Acted(Acted, Vec<Field>),
    Fault,
}
#[derive(Debug)]
pub struct Did {
    /// Which worker this comes from.
    pub key: u64,
    pub what: What,
    pub took: Duration,
}

/// Starts one. It ends when `Sender` is dropped.
pub fn hire<T: Send + 'static>(
    key: u64,
    code: Arc<str>,
    out: Sender<T>,
    wrap: fn(Did) -> T,
) -> Sender<Job> {
    let (send, jobs) = channel();
    let tell = move |what, took| out.send(wrap(Did { key, what, took })).is_ok();
    let thread = std::thread::Builder::new()
        .name(NAME.into())
        .stack_size(THREAD);
    // Without a thread nothing comes back, and that is shown as broken.
    let _ = thread.spawn(move || work(&code, &jobs, tell));
    send
}

fn work(code: &str, jobs: &Receiver<Job>, tell: impl Fn(What, Duration) -> bool) {
    let mut widget: Option<Widget> = None;
    let mut taps = Vec::new();
    while let Ok(job) = jobs.recv() {
        let started = Instant::now();
        let what = run(code, &mut widget, &mut taps, job);
        let what = what.unwrap_or_else(|_| {
            // Whatever state it is in, the next one starts afresh.
            widget = None;
            taps.clear();
            What::Fault
        });
        if !tell(what, started.elapsed()) {
            break;
        }
    }
}
fn run(
    code: &str,
    widget: &mut Option<Widget>,
    taps: &mut Vec<Tap>,
    job: Job,
) -> Result<What, Fault> {
    if widget.is_none() {
        // Only the records bring a broken one back.
        if !matches!(job, Job::Feed { .. }) {
            return Err(Fault("It stopped earlier.".into()));
        }
        *widget = Some(Widget::new(code)?);
    }
    let Some(w) = widget else {
        return Err(Fault(String::new()));
    };
    Ok(match job {
        Job::Feed { payload, kept } => {
            w.feed(&payload, kept.as_deref())?;
            What::Fed(w.about()?, w.form()?)
        }
        Job::Look {
            size: Some((x, y)),
            now,
            still,
        } => {
            let picture = w.paint(x, y, now, still)?;
            taps.clone_from(&picture.taps);
            What::Picture(picture)
        }
        Job::Look { now, .. } => {
            taps.clear();
            What::Low(w.low(now)?)
        }
        Job::Tap { which, now } => {
            if taps.is_empty() {
                *taps = w.paint(HIDDEN.0, HIDDEN.1, now, true)?.taps
            }
            let id = match which {
                Press::Id(id) => Some(id),
                Press::Nth(n) => match taps.get(n) {
                    Some(tap) => Some(tap.id.clone()),
                    // A game that takes a press anywhere.
                    None => (n == 0 && taps.is_empty()).then(String::new),
                },
            };
            let acted = match id {
                Some(id) => w.tap(&id, now)?,
                None => Acted::default(),
            };
            What::Acted(acted, w.form()?)
        }
        Job::Put { id, value } => What::Acted(w.put(&id, &value)?, w.form()?),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample;
    use serde_json::json;

    fn hired(code: &str) -> (Sender<Job>, Receiver<Did>) {
        let (out, did) = channel();
        (hire(1, code.into(), out, |d| d), did)
    }
    fn feed(kept: &str) -> Job {
        Job::Feed {
            payload: sample::payload("en").into(),
            kept: Some(kept.into()),
        }
    }
    const NOW: Moment = Moment { t: 1.0, clock: 0.0 };

    #[test]
    fn the_number_keys_press_what_words_show_too() {
        let (jobs, did) = hired(sample::TODO);
        let kept = json!({"items": [{"id": "a", "text": "One"}, {"id": "b", "text": "Two"}]});
        jobs.send(feed(&kept.to_string())).unwrap();
        let What::Fed(about, form) = did.recv().unwrap().what else {
            panic!()
        };
        assert!(about.presses && form[0].id == "add" && form[1].date);
        // Nothing but words was asked for, and the second one is still there.
        jobs.send(Job::Look {
            size: None,
            now: NOW,
            still: false,
        })
        .unwrap();
        assert!(matches!(did.recv().unwrap().what, What::Low(l) if l.rows.len() == 2));
        jobs.send(Job::Tap {
            which: Press::Nth(1),
            now: NOW,
        })
        .unwrap();
        let What::Acted(acted, _) = did.recv().unwrap().what else {
            panic!()
        };
        assert_eq!(acted.kept.unwrap()["items"][1]["done"], true);
        jobs.send(Job::Tap {
            which: Press::Nth(7),
            now: NOW,
        })
        .unwrap();
        assert!(matches!(did.recv().unwrap().what, What::Acted(a, _) if a == Acted::default()));
    }
    #[test]
    fn a_broken_one_comes_back_with_the_next_records() {
        let (jobs, did) =
            hired("dots(() => ({ draw(p, f) { if (f.lang !== 'ko') throw new Error('no') } }))");
        jobs.send(feed("{}")).unwrap();
        assert!(matches!(did.recv().unwrap().what, What::Fed(..)));
        let look = || Job::Look {
            size: Some((24, 24)),
            now: NOW,
            still: false,
        };
        jobs.send(look()).unwrap();
        assert!(matches!(did.recv().unwrap().what, What::Fault));
        jobs.send(look()).unwrap();
        assert!(matches!(did.recv().unwrap().what, What::Fault));
        jobs.send(Job::Feed {
            payload: sample::payload("ko").into(),
            kept: None,
        })
        .unwrap();
        assert!(matches!(did.recv().unwrap().what, What::Fed(..)));
        jobs.send(look()).unwrap();
        assert!(matches!(did.recv().unwrap().what, What::Picture(_)));
    }
}
