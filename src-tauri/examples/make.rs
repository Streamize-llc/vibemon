//! Live check: makes a small app with the coding tool named on the command line
//! and then changes one part of it, with the account that tool is signed in to
//! on this computer. Only what is said here is sent: no record is read.
//!
//!   make <claude|codex> <settings folder or -> <own|kit> <file for the result> <say> [<say> …]
use buddy::board::{Made, Own, Say, Version};
use std::{path::Path, time::Instant};
use vibemon_desktop::{
    maker::{self, Ask},
    writer::{self, Run, Writer},
};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [tool, dir, look, out, says @ ..] = args.as_slice() else {
        panic!("make <claude|codex> <folder|-> <own|kit> <file> <say>…")
    };
    let kind = if tool == "codex" {
        Writer::Codex
    } else {
        Writer::Claude
    };
    let home = std::env::var("HOME").expect("HOME");
    let path = std::env::var("PATH").ok();
    let program = writer::find(kind, Path::new(&home), path.as_deref())
        .unwrap_or_else(|| panic!("{} not found", kind.name()));
    let mut own = Own {
        id: "a1".into(),
        free: look == "own",
        fresh: "open".into(),
        ..Own::default()
    };
    for say in says {
        own.says.push(Say {
            mine: true,
            text: say.clone(),
            ..Say::default()
        });
        let started = Instant::now();
        let first = std::cell::Cell::new(0.0);
        let heard = |partial: &str| {
            if first.get() == 0.0 {
                if let Some(a) = maker::about(partial) {
                    first.set(started.elapsed().as_secs_f32());
                    println!("HEARD {:.0}s {a:?}", first.get())
                }
            }
        };
        let run = Run {
            dir: (dir != "-").then(|| Path::new(dir.as_str())),
            timeout: maker::TIMEOUT,
            heard: Some(&heard),
            stop: None,
        };
        let page = own.versions.get(own.cur).map_or(0, |v| v.html.len());
        let mut ask = Ask {
            id: own.id.clone(),
            full: true,
            ..Ask::default()
        };
        let made = maker::make(kind, &program, &own, &ask, &run);
        let mut made: Made = match made {
            Ok(made) => made,
            Err(why) => {
                println!("FAILED {:.0}s {why}", started.elapsed().as_secs_f32());
                std::process::exit(1)
            }
        };
        println!(
            "MADE {:.0}s drawn={} full={} page={page}->{} name={:?} say={:?} chips={:?}",
            started.elapsed().as_secs_f32(),
            made.drawn,
            made.full,
            made.html.len(),
            made.name,
            made.say,
            made.chips
        );
        // As the app does, so the next line of the conversation knows it.
        if let Some(again) = &made.again {
            println!("AGAIN {} -> {again}", own.fresh);
            own.fresh = again.clone()
        }
        for a in &made.alerts {
            println!("ALERT {a:?}")
        }
        let keep = |own: &mut Own, made: &Made| {
            own.versions.push(Version {
                html: made.html.clone(),
                free: own.free,
                full: made.full,
                lang: made.lang.clone(),
                ..Version::default()
            });
            own.cur = own.versions.len() - 1;
        };
        let faults = maker::faults(&made.html, own.free, made.full);
        if made.drawn {
            keep(&mut own, &made)
        }
        if made.drawn && !faults.is_empty() {
            println!("FAULTS {faults:?}");
            ask.faults = faults;
            let fixed = maker::make(kind, &program, &own, &ask, &run).expect("the second try");
            println!("LEFT {:?}", maker::faults(&fixed.html, own.free, made.full));
            made.html = fixed.html;
            own.versions.pop();
            keep(&mut own, &made)
        }
        own.name = made.name.clone();
        own.says.push(Say {
            text: made.say.clone(),
            ..Say::default()
        });
        if made.alerts_changed {
            own.bell.take(made.alerts.clone(), 0)
        }
    }
    let last = own.versions.last().expect("a page");
    let result = serde_json::json!({
        "say": own.says.last().map(|s| s.text.clone()), "name": own.name, "label": "", "html": last.html,
        "chips": [], "drawn": true, "lang": last.lang, "full": last.full, "edits": [],
        "alertsChanged": true, "alerts": own.bell.list,
    });
    std::fs::write(out, result.to_string()).expect("write");
}
