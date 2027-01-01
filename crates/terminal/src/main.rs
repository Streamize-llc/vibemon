//! `vibemon` in a terminal: the person's small widgets, drawn with dots, live
//! from the app on the same computer. The app reads the records and keeps
//! everything; this only asks it, draws, and passes on what was pressed. With
//! a wish behind it the person's own coding tool opens and draws a new one.
mod ask;
mod colour;
mod crew;
mod engine;
mod entry;
mod grid;
mod keep;
mod make;
mod model;
mod once;
mod place;
mod screen;
mod text;
mod words;
use vibemon_terminal::wire;

use colour::Depth;
use model::{Model, News};
use once::{Paper, Stop};
use std::{
    io::{IsTerminal, Write},
    process::exit,
    sync::mpsc::channel,
    time::Instant,
};
use words::{tr, trf};

#[derive(Debug, PartialEq)]
enum Ask {
    /// The widget of this name, or the wall.
    Show {
        name: Option<String>,
        once: bool,
    },
    /// A new one from a wish, or from what they type when asked.
    Make(String),
    List,
    Help,
    Version,
}
/// The question on the command line, or the word nobody knows.
fn asked(args: impl Iterator<Item = String>) -> Result<Ask, String> {
    let (mut words, mut once, mut plain) = (Vec::new(), false, false);
    for arg in args {
        match arg.as_str() {
            "--" if !plain => plain = true,
            "--once" if !plain => once = true,
            "-h" | "--help" if !plain => return Ok(Ask::Help),
            "-V" | "--version" if !plain => return Ok(Ask::Version),
            _ if arg.starts_with('-') && !plain => return Err(arg),
            _ => words.push(arg),
        }
    }
    let new = !once && !plain && words.first().is_some_and(|w| w == "new");
    if new {
        words.remove(0);
    }
    // A name of two words needs no quotes, and neither does a wish.
    let name: String = words.join(" ").trim().chars().take(2000).collect();
    if new {
        return Ok(Ask::Make(name));
    }
    match (name.as_str(), once, plain) {
        ("list", false, false) => Ok(Ask::List),
        ("help", false, false) => Ok(Ask::Help),
        ("", ..) => Ok(Ask::Show { name: None, once }),
        _ => Ok(Ask::Show {
            name: Some(name),
            once,
        }),
    }
}
fn help() -> String {
    let rows = [
        (
            "vibemon",
            tr("all plugins of your board that are drawn with dots"),
        ),
        ("vibemon cost", tr("one plugin, by its name")),
        (
            tr("vibemon show what I spent today"),
            tr("makes a new one from what you want to see"),
        ),
        ("vibemon new", tr("the same, and asks what you want to see")),
        ("vibemon list", tr("the names of all of them")),
        ("vibemon --once [name]", tr("print it one time and leave")),
        ("vibemon --version", tr("which version this is")),
    ];
    let widest = rows.iter().map(|r| text::width(r.0)).max().unwrap_or(0);
    let mut out = format!(
        "{}\n\n",
        tr("Your Vibemon plugins in the terminal, drawn with dots.")
    );
    for (what, words) in rows {
        out.push_str(&format!("  {}   {words}\n", text::pad(what, widest)))
    }
    let keys = tr("While it is open, ? shows the keys and q leaves.");
    out + &format!("\n{keys}\n")
}

/// Prints and leaves. A pipe that nobody reads any more is not a mistake.
fn say(words: &str, code: i32) -> ! {
    let mut out = std::io::stdout().lock();
    let _ = out.write_all(words.as_bytes()).and_then(|_| out.flush());
    exit(code)
}
fn stop(Stop(words, code): Stop) -> ! {
    // A closed stderr is no reason to panic.
    let _ = writeln!(std::io::stderr(), "vibemon: {words}");
    exit(code)
}

fn main() {
    words::system();
    let args = std::env::args_os().skip(1);
    let ask = asked(args.map(|a| a.to_string_lossy().into_owned()));
    let env = |name: &str| std::env::var(name).ok();
    let tty = std::io::stdout().is_terminal();
    let depth = if tty { colour::depth(env) } else { Depth::None };
    let paper = Paper {
        depth,
        size: tty.then(screen::size),
    };
    // A terminal that can only print gets what a pipe gets.
    let dumb = env("TERM").is_some_and(|t| t == "dumb");
    #[cfg(windows)]
    let dumb = dumb || !crossterm::ansi_support::supports_ansi();
    // Nor can one be left that gets no keys: `something | vibemon`.
    let sees = tty && !dumb && std::io::stdin().is_terminal();
    let done = |got: Result<String, Stop>| match got {
        Ok(words) => say(&words, 0),
        Err(why) => stop(why),
    };
    match ask {
        Err(word) => {
            let word = text::cut(&text::clean(&word), 40);
            let words = trf("“{word}” is not known here.", &[("word", &word)]);
            stop(Stop(
                format!("{words} {}", tr("`vibemon --help` shows what is.")),
                once::USAGE,
            ))
        }
        Ok(Ask::Help) => say(&help(), 0),
        Ok(Ask::Version) => say(&format!("vibemon {}\n", env!("CARGO_PKG_VERSION")), 0),
        Ok(Ask::List) => done(once::list(&ask::line(), paper)),
        Ok(Ask::Make(wish)) if sees => create(&wish, depth),
        Ok(Ask::Make(_)) => stop(Stop(
            tr("A new plugin is made in a terminal you can type in.").into(),
            once::USAGE,
        )),
        Ok(Ask::Show { name, once }) => {
            if once || !sees {
                done(once::show(&ask::line(), name.as_deref(), paper))
            }
            if let Some(words) = &name {
                match make::wished(&ask::line(), words) {
                    Ok(true) => create(words, depth),
                    Ok(false) => {}
                    Err(why) => stop(why),
                }
            }
            live(name, depth)
        }
    }
}
fn create(wish: &str, depth: Depth) -> ! {
    match make::make(&ask::line(), wish) {
        Ok(Some(id)) => live(Some(id), depth),
        Ok(None) => exit(0),
        Err(why) => stop(why),
    }
}
fn live(name: Option<String>, depth: Depth) -> ! {
    screen::on_panic();
    let (out, news) = channel();
    let ids = name.iter().cloned().collect();
    let want = ask::follow(ask::line(), ids, out.clone(), News::Shown);
    let errand = ask::runner(ask::line(), ask::start, out.clone(), News::Back);
    let model = Model::new(
        depth,
        name.is_some(),
        out.clone(),
        want,
        errand,
        Instant::now(),
    );
    let tell = |words: &str| {
        let _ = writeln!(std::io::stderr(), "vibemon: {words}");
    };
    match screen::run(model, depth, &news, out) {
        Ok(end) => {
            let Some(code) = end.code else {
                stop(once::unknown(&name.unwrap_or_default(), &end.note))
            };
            for name in &end.lost {
                tell(&trf(
                    "Your last change in {name} was not kept: Vibemon did not answer.",
                    &[("name", name)],
                ))
            }
            if let Some(words) = end.words.filter(|_| end.lost.is_empty()) {
                tell(&words)
            }
            exit(code)
        }
        // No terminal to read the keys from. A picture is still possible.
        Err(_) => {
            let size = Some(screen::size());
            match once::show(&ask::line(), name.as_deref(), Paper { depth, size }) {
                Ok(words) => say(&words, 0),
                Err(why) => stop(why),
            }
        }
    }
}

#[cfg(test)]
mod sample;
#[cfg(test)]
mod tests {
    use super::*;
    fn of(words: &[&str]) -> Result<Ask, String> {
        asked(words.iter().map(|w| w.to_string()))
    }
    fn show(name: Option<&str>, once: bool) -> Result<Ask, String> {
        Ok(Ask::Show {
            name: name.map(str::to_owned),
            once,
        })
    }
    #[test]
    fn the_command_line() {
        assert_eq!(of(&[]), show(None, false));
        assert_eq!(of(&["비용"]), show(Some("비용"), false));
        assert_eq!(of(&["To", "do", "--once"]), show(Some("To do"), true));
        assert_eq!(of(&["--once"]), show(None, true));
        assert_eq!(of(&["list"]), Ok(Ask::List));
        assert_eq!(of(&["--", "list"]), show(Some("list"), false));
        assert_eq!(of(&["cost", "-h"]), Ok(Ask::Help));
        assert_eq!(of(&["-V"]), Ok(Ask::Version));
        assert_eq!(of(&["--colour"]), Err("--colour".into()));
        assert_eq!(of(&["--", "-x"]), show(Some("-x"), false));
        let make = |wish: &str| Ok(Ask::Make(wish.into()));
        assert_eq!(of(&["new"]), make(""));
        assert_eq!(of(&["new", "오늘", "비용"]), make("오늘 비용"));
        assert_eq!(of(&["--", "new"]), show(Some("new"), false));
        assert_eq!(of(&["new", "--once"]), show(Some("new"), true));
        let long = "길".repeat(5000);
        let Ok(Ask::Show {
            name: Some(name), ..
        }) = of(&[&long])
        else {
            panic!()
        };
        assert_eq!(name.chars().count(), 2000);
    }
    #[test]
    fn the_help_says_all_of_it() {
        for lang in ["en", "ko"] {
            words::set(lang);
            let help = help();
            for word in ["list", "new", "--once", "--version", "?"] {
                assert!(help.contains(word), "{help}");
            }
        }
    }
}
