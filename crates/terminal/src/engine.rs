//! One widget in a JavaScript engine of its own. It has the drawing surface
//! and nothing else: no file, no network, no other widget. It may take so
//! much memory and so much time for one picture, and what it gives back is
//! checked, so a broken or hostile one can only spoil its own place.
use crate::{colour, text};
use rquickjs::{
    context::EvalOptions, function::IntoArgs, Array, Context, Ctx, Function, Object, Persistent,
    Runtime, TypedArray, Value,
};
use serde::{de::DeserializeOwned, Deserialize};
use std::{cell::Cell, rc::Rc, time::Duration};

const ENGINE: &str = include_str!("../engine/dots.js");
const DRIVE: &str = include_str!("drive.js");
/// One picture, one press or reading the file. A good one takes a few
/// thousandths of a second. It is the time this thread was at work, not what
/// the clock says: on a busy computer a good one waits long for its turn.
/// The tests ask for far more than any widget, with a slow build and often on
/// a slow computer.
pub const LONGEST: Duration = Duration::from_millis(if cfg!(test) { 2_000 } else { 500 });
const MEMORY: usize = 48 * 1024 * 1024;
const STACK: usize = 512 * 1024;
/// What the thread around it needs, with room for the engine's own work.
pub const THREAD: usize = 4 * 1024 * 1024;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Picture {
    /// In dots.
    pub w: usize,
    pub h: usize,
    pub dots: Vec<u32>,
    pub words: Vec<Word>,
    pub taps: Vec<Tap>,
    /// Somebody is in the middle of a game.
    pub plays: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub text: String,
    pub x: f64,
    pub y: f64,
    pub ink: u32,
    pub bold: bool,
    /// `x` is where it ends.
    pub end: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Tap {
    pub id: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}
/// The same as words and bars.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Low {
    /// The same sentence, the longest first.
    pub say: Vec<String>,
    pub rows: Vec<Row>,
}
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Row {
    pub a: String,
    pub b: String,
    pub v: f64,
    /// A bar would mean nothing here.
    pub words: bool,
}
impl Row {
    /// Something to do or done, which has a box in front of it.
    pub fn ticks(&self) -> bool {
        self.words && (self.b.is_empty() || self.v > 0.0)
    }
}
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct About {
    pub name: String,
    pub ask: String,
    pub press: String,
    pub presses: bool,
}
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Field {
    pub id: String,
    pub date: bool,
    pub label: String,
    pub hint: String,
    pub value: String,
    pub max: f64,
}
/// What a press changed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Acted {
    pub kept: Option<serde_json::Value>,
    pub open: Option<String>,
}

/// It threw, took too long or too much, or gave back something else than a
/// picture. The words are for whoever makes widgets, not for the screen.
#[derive(Debug)]
pub struct Fault(#[cfg_attr(not(test), allow(dead_code))] pub String);
type Result<T> = std::result::Result<T, Fault>;

/// The time now, as widgets get it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Moment {
    /// Seconds since the program started, for what moves.
    pub t: f64,
    /// Unix seconds, for what is counted from the records.
    pub clock: f64,
}

pub struct Widget {
    // Dropped in this order: the engine must outlive what it holds.
    act: Persistent<Object<'static>>,
    context: Context,
    /// What the two above live in.
    _runtime: Runtime,
    until: Rc<Cell<Duration>>,
}
impl Widget {
    pub fn new(code: &str) -> Result<Self> {
        let broken = |e: rquickjs::Error| Fault(e.to_string());
        let runtime = Runtime::new().map_err(broken)?;
        runtime.set_memory_limit(MEMORY);
        runtime.set_max_stack_size(STACK);
        let until = Rc::new(Cell::new(worked() + LONGEST));
        let end = until.clone();
        runtime.set_interrupt_handler(Some(Box::new(move || worked() > end.get())));
        let context = Context::full(&runtime).map_err(broken)?;
        let act = context.with(|ctx| -> Result<_> {
            let made = (|| {
                script::<()>(&ctx, ENGINE)?;
                let width = |v: String| text::width(&v) as f64;
                let width = Function::new(ctx.clone(), width)?;
                let act: Object = script::<Function>(&ctx, DRIVE)?.call((width,))?;
                script::<()>(&ctx, code)?;
                let ready: Function = act.get("ready")?;
                Ok((ready.call::<_, bool>(())?, Persistent::save(&ctx, act)))
            })();
            match made {
                Ok((true, act)) => Ok(act),
                Ok(_) => Err(Fault("It has no picture.".into())),
                Err(e) => Err(told(&ctx, e)),
            }
        })?;
        Ok(Self {
            act,
            context,
            _runtime: runtime,
            until,
        })
    }
    fn call<T>(
        &self,
        name: &str,
        args: impl for<'js> IntoArgs<'js>,
        read: impl for<'js> FnOnce(Value<'js>) -> rquickjs::Result<T>,
    ) -> Result<T> {
        self.until.set(worked() + LONGEST);
        self.context.with(|ctx| {
            let got = (|| {
                let run: Function = self.act.clone().restore(&ctx)?.get(name)?;
                read(run.call(args)?)
            })();
            got.map_err(|e| told(&ctx, e))
        })
    }
    fn read<T: DeserializeOwned>(
        &self,
        name: &str,
        args: impl for<'js> IntoArgs<'js>,
    ) -> Result<T> {
        let raw: String = self.call(name, args, |v| v.get())?;
        serde_json::from_str(&raw).map_err(|e| Fault(e.to_string()))
    }

    /// The records, and what it keeps unless that is still the same.
    pub fn feed(&self, payload: &str, kept: Option<&str>) -> Result<()> {
        self.call("feed", (payload, kept), |_| Ok(()))
    }
    pub fn about(&self) -> Result<About> {
        self.read("about", ())
    }
    pub fn paint(&self, w: usize, h: usize, now: Moment, still: bool) -> Result<Picture> {
        #[derive(Deserialize)]
        struct Rest {
            words: Vec<(String, f64, f64, String, bool, bool)>,
            taps: Vec<(String, f64, f64, f64, f64)>,
            plays: bool,
        }
        let size = (w as f64, h as f64);
        let args = (size.0, size.1, now.t, now.clock, still);
        let (dots, rest) = self.call("paint", args, |v| {
            let both: Array = v.get()?;
            let dots: TypedArray<u32> = both.get(0)?;
            // SAFETY: nothing runs in the engine while the bytes are copied.
            let bytes = unsafe { dots.as_bytes() }.unwrap_or_default();
            let whole = bytes.chunks_exact(4);
            let dots: Vec<u32> = whole
                .map(|c| u32::from_ne_bytes([c[0], c[1], c[2], c[3]]) & 0xffffff)
                .collect();
            Ok((dots, both.get::<String>(1)?))
        })?;
        if dots.len() != w * h {
            return Err(Fault("The picture has another size.".into()));
        }
        let rest: Rest = serde_json::from_str(&rest).map_err(|e| Fault(e.to_string()))?;
        let near = |v: f64| v.clamp(-10_000.0, 10_000.0);
        let word = |(text, x, y, ink, bold, end): (String, f64, f64, String, _, _)| Word {
            text,
            x: near(x),
            y: near(y),
            ink: colour::parse(&ink).unwrap_or(crate::place::CREAM),
            bold,
            end,
        };
        let tap = |(id, x, y, w, h)| Tap { id, x, y, w, h };
        Ok(Picture {
            w,
            h,
            dots,
            words: rest.words.into_iter().map(word).collect(),
            taps: rest.taps.into_iter().map(tap).collect(),
            plays: rest.plays,
        })
    }
    pub fn low(&self, now: Moment) -> Result<Low> {
        self.read("low", (now.t, now.clock))
    }
    pub fn tap(&self, id: &str, now: Moment) -> Result<Acted> {
        self.acted("tap", (id, now.t, now.clock))
    }
    pub fn put(&self, id: &str, value: &str) -> Result<Acted> {
        self.acted("put", (id, value))
    }
    pub fn form(&self) -> Result<Vec<Field>> {
        self.read("form", ())
    }
    fn acted(&self, name: &str, args: impl for<'js> IntoArgs<'js>) -> Result<Acted> {
        #[derive(Default, Deserialize)]
        #[serde(default)]
        struct Raw {
            kept: Option<String>,
            open: Option<String>,
        }
        let raw: Raw = self.read(name, args)?;
        let kept = raw.kept.map(|k| serde_json::from_str(&k)).transpose();
        Ok(Acted {
            kept: kept.map_err(|e| Fault(e.to_string()))?,
            open: raw.open.filter(|o| !o.is_empty()),
        })
    }
    /// Bytes it holds at the moment.
    #[cfg(test)]
    pub fn memory(&self) -> usize {
        self._runtime.memory_usage().malloc_size.max(0) as usize
    }
}
/// How long this thread has been at work.
#[cfg(unix)]
fn worked() -> Duration {
    let mut t = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: the struct is only written to.
    unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut t) };
    Duration::new(t.tv_sec as u64, t.tv_nsec as u32)
}
#[cfg(windows)]
fn worked() -> Duration {
    use windows_sys::Win32::{
        Foundation::FILETIME,
        System::Threading::{GetCurrentThread, GetThreadTimes},
    };
    const NONE: FILETIME = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let (mut made, mut ended, mut kernel, mut user) = (NONE, NONE, NONE, NONE);
    // SAFETY: the handle always means this thread, and all four are only
    // written to.
    unsafe {
        GetThreadTimes(
            GetCurrentThread(),
            &mut made,
            &mut ended,
            &mut kernel,
            &mut user,
        )
    };
    // In steps of 100 nanoseconds.
    let steps = |t: FILETIME| (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64;
    Duration::from_nanos((steps(kernel) + steps(user)) * 100)
}
fn script<'js, T: rquickjs::FromJs<'js>>(ctx: &Ctx<'js>, code: &str) -> rquickjs::Result<T> {
    let mut how = EvalOptions::default();
    // As in the script of a page.
    how.strict = false;
    ctx.eval_with_options(code, how)
}
fn told(ctx: &Ctx, e: rquickjs::Error) -> Fault {
    if !e.is_exception() {
        return Fault(e.to_string());
    }
    let thrown = ctx.catch();
    let words = thrown.as_exception().and_then(|x| x.message());
    Fault(words.unwrap_or_else(|| "It stopped.".into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample;

    const NOW: Moment = Moment {
        t: 3.0,
        clock: 1_798_700_000.0,
    };
    fn made(body: &str) -> Widget {
        Widget::new(&format!("dots((kit) => ({{ {body} }}))")).unwrap()
    }
    fn why<T>(got: Result<T>) -> String {
        got.err().expect("a fault").0
    }

    #[test]
    fn a_picture_with_words_and_places_to_press() {
        let w = made(
            "name: ['Two', '둘'], press: 'Press', play: true,
             draw(p, f, m) { p.rect(0, 0, p.w, 1, '#010203'); p.say(f.who + Math.round(p.t), 2, 4, '#fa0', { bold: true });
               p.say('끝', p.w, 6, 'nonsense', { end: true }); p.tap('go', 0, 2, 10, 2) },
             tap(id, f, m, at) { m.kept.n = (m.kept.n ?? 0) + at; m.playing = true; return { open: id } }",
        );
        w.feed(r#"{"lang":"ko","who":"나"}"#, None).unwrap();
        let about = w.about().unwrap();
        assert_eq!((about.name.as_str(), about.press.as_str()), ("둘", "Press"));
        assert!(about.presses);
        let p = w.paint(20, 16, NOW, false).unwrap();
        assert_eq!(
            (p.dots.len(), p.dots[19], p.dots[20]),
            (320, 0x010203, 0x2c261b)
        );
        assert_eq!(
            (p.words[0].text.as_str(), p.words[0].ink),
            ("나3", 0xffaa00)
        );
        assert!(p.words[0].bold && p.words[1].end && p.words[1].ink == 0xfff7dc);
        assert_eq!((p.taps[0].id.as_str(), p.taps[0].y), ("go", 2.0));
        assert!(!p.plays);
        let acted = w.tap("go", NOW).unwrap();
        assert_eq!(acted.kept, Some(serde_json::json!({"n": 3})));
        assert_eq!(acted.open.as_deref(), Some("go"));
        assert!(w.paint(20, 16, NOW, false).unwrap().plays);
        // What the app says it keeps takes the place of that.
        w.feed("{}", Some(r#"{"n":10}"#)).unwrap();
        assert_eq!(
            w.tap("go", NOW).unwrap().kept,
            Some(serde_json::json!({"n": 13}))
        );
    }
    #[test]
    fn a_broken_file_says_so() {
        for bad in [
            "",
            "dots(() => ({}))",
            "dots(() => null)",
            "}{",
            "throw 1",
            "dots(5)",
        ] {
            assert!(Widget::new(bad).is_err(), "{bad}");
        }
        assert!(why(Widget::new("nothing()")).contains("nothing"));
    }
    #[test]
    fn nothing_but_plain_javascript_is_there() {
        for name in [
            "require",
            "process",
            "std",
            "os",
            "fetch",
            "scriptArgs",
            "print",
            "console",
            "window",
            "document",
        ] {
            let code = format!(
                "if (typeof {name} !== 'undefined') throw 1; dots(() => ({{ draw() {{}} }}))"
            );
            assert!(Widget::new(&code).is_ok(), "{name}");
        }
        assert!(Widget::new("import('fs').then(() => 1); dots(() => ({ draw() {} }))").is_ok());
        assert!(Widget::new("import x from 'fs'; dots(() => ({ draw() {} }))").is_err());
    }
    #[test]
    fn one_that_never_ends_or_eats_the_memory_is_stopped() {
        let started = worked();
        assert!(Widget::new("while (true) {}").is_err());
        let w = made("draw() { for (;;) try { for (;;); } catch {} }");
        assert!(w.paint(24, 24, NOW, false).is_err());
        assert!(worked() - started < 3 * LONGEST);
        let w = made("draw() { const all = []; for (;;) all.push(new Array(1e5).fill(1)) }");
        assert!(w.paint(24, 24, NOW, false).is_err());
        let w = made("draw() { const again = (n) => again(n + 1) + 1; again(0) }");
        assert!(w.paint(24, 24, NOW, false).is_err());
        let w = made("draw() { /^(a+)+$/.test('a'.repeat(60) + 'b') }");
        assert!(w.paint(24, 24, NOW, false).is_err());
    }
    #[test]
    fn what_it_gives_back_is_checked() {
        let lie = |line: &str| made(&format!("draw(p) {{ {line} }}")).paint(24, 24, NOW, false);
        assert!(lie("p.dots = [1, 2]").is_err());
        assert!(lie("p.dots = new Uint32Array(3)").is_err());
        assert!(lie("p.dots = new Uint8Array(24 * 24 * 4)").is_err());
        assert!(lie("p.dots = p.dots.subarray(1)").is_err());
        let p = lie("p.words = 'x'; p.taps = null").unwrap();
        assert!(p.words.is_empty() && p.taps.is_empty());
        let p = lie("p.words = [{}, { text: Symbol.iterator.description, x: 1e300, y: NaN, c: {} }]; p.taps.push({ id: 7, x: '1' })").unwrap();
        assert_eq!(
            (p.words[1].x, p.words[1].y, p.words[1].ink),
            (10_000.0, 0.0, 0xfff7dc)
        );
        assert_eq!((p.taps[0].id.as_str(), p.taps[0].x), ("7", 0.0));
        let p = lie(
            "for (let i = 0; i < 2500; i++) p.say('x'.repeat(5000), 0, 0, '#fff', { max: 1e9 })",
        )
        .unwrap();
        assert!(p.words.len() == 2000 && p.words[0].text.len() == 400);
        // Half of an emoji, in a word and in what it keeps.
        let w = made("draw(p) { p.say('😀'.slice(0, 1) + 'a', 0, 0, '#fff') }, tap(id, f, m) { m.kept.s = '\\\\ud83d ' + '😀'.slice(0, 1) }");
        assert_eq!(
            w.paint(24, 24, NOW, false).unwrap().words[0].text,
            "\u{fffd}a"
        );
        let kept = w.tap("", NOW).unwrap().kept.unwrap();
        assert_eq!(kept["s"], "\\ud83d \u{fffd}");
    }
    #[test]
    fn the_sample_widgets_draw_at_every_size() {
        for (id, code) in sample::WIDGETS {
            let w = Widget::new(code).unwrap();
            for payload in [
                sample::payload("ko"),
                sample::hostile(),
                "{}".into(),
                "null".into(),
            ] {
                w.feed(&payload, Some("{}")).unwrap();
                for (x, y) in [(1, 2), (24, 16), (24, 24), (39, 26), (80, 48), (400, 200)] {
                    w.paint(x, y, NOW, x == 80)
                        .unwrap_or_else(|e| panic!("{id} {x}x{y}: {}", e.0));
                }
                assert!(!w.low(NOW).unwrap().say.is_empty(), "{id}");
            }
            assert!(w.memory() < 8 * 1024 * 1024);
        }
    }
    #[test]
    fn the_widgets_of_the_app_draw_too() {
        for (id, code) in sample::of_the_app() {
            let w = Widget::new(&code).unwrap_or_else(|e| panic!("{id}: {}", e.0));
            for payload in [sample::payload("en"), sample::hostile(), "{}".into()] {
                w.feed(&payload, Some("{}")).unwrap();
                for (x, y) in [(1, 2), (24, 16), (39, 26), (80, 48), (400, 200)] {
                    w.paint(x, y, NOW, x == 80)
                        .unwrap_or_else(|e| panic!("{id} {x}x{y}: {}", e.0));
                }
                assert!(!w.low(NOW).unwrap().say.is_empty(), "{id}");
            }
        }
    }
    /// `cargo test --release -p vibemon-terminal cost_of -- --ignored --nocapture`
    #[test]
    #[ignore = "it measures and prints"]
    fn cost_of_a_picture() {
        let payload = std::env::var("VIBEMON_RECORDS").map_or_else(
            |_| sample::payload("en"),
            |f| std::fs::read_to_string(f).unwrap(),
        );
        // As cells: one on a wall at 80x24, and alone in three windows.
        let sizes = [(39, 14), (79, 20), (200, 57), (400, 97)];
        println!("{:12}{sizes:?}, ms", "");
        for (id, code) in sample::of_the_app() {
            let start = worked();
            let w = Widget::new(&code).unwrap();
            w.feed(&payload, Some("{}")).unwrap();
            let ready = worked() - start;
            print!("{id:12}");
            for (x, y) in sizes {
                let start = worked();
                for n in 0..20 {
                    let t = NOW.t + n as f64 / 10.0;
                    w.paint(x, y * 2, Moment { t, ..NOW }, false).unwrap();
                }
                print!("{:8.2}", (worked() - start).as_secs_f64() * 50.0);
            }
            let (ready, held) = (ready.as_secs_f64() * 1e3, w.memory() / 1024);
            println!("   ready in {ready:.1} ms, {held} KB");
        }
    }
}
