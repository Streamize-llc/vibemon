//! Tries the studio on a piece in a folder, without a window:
//! cargo run -p vibemon-studio --example studio -- film <folder> <name> <address> '<steps>' [phone|desktop|square]
//! cargo run -p vibemon-studio --example studio -- take <folder> <name> <recording>
//! cargo run -p vibemon-studio --example studio -- draw|make <folder> '<form>' [moment]
use std::{path::Path, time::Instant};
use vibemon_studio as studio;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let arg = |n: usize| args.get(n).map(String::as_str).unwrap_or_default();
    let home = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .unwrap_or_default();
    let Some(program) = studio::find(Path::new(&home)) else {
        eprintln!("{}", studio::Trouble::NoBrowser);
        std::process::exit(2)
    };
    let folder = Path::new(arg(1));
    let begun = Instant::now();
    let said = match arg(0) {
        "film" => studio::film(
            &program,
            &studio::Shoot {
                address: arg(3).into(),
                steps: serde_json::from_str(arg(4)).expect("steps"),
                screen: serde_json::from_value(arg(5).into()).unwrap_or_default(),
                before: None,
            },
            &folder.join("clips").join(arg(2)),
        )
        .map(|f| {
            format!(
                "{}x{} {:.2}s {} pictures {:?}",
                f.width,
                f.height,
                f.seconds,
                f.times.len(),
                f.marks
            )
        }),
        "take" => studio::take(
            &program,
            Path::new(arg(3)),
            &folder.join("clips").join(arg(2)),
        )
        .map(|f| {
            format!(
                "{}x{} {:.2}s {} pictures",
                f.width,
                f.height,
                f.seconds,
                f.times.len()
            )
        }),
        what @ ("draw" | "make") => {
            let page = std::fs::read_to_string(folder.join("page.html")).expect("page.html");
            let form: studio::Form = serde_json::from_str(arg(2)).expect("form");
            if what == "draw" {
                studio::draw(&program, folder, &page, &form, arg(3).parse().ok()).map(|d| {
                    std::fs::write(folder.join("sheet.png"), &d.sheet).expect("sheet.png");
                    format!(
                        "{} KB, {:?}, {:#?}",
                        d.sheet.len() / 1024,
                        d.sound,
                        d.faults
                    )
                })
            } else {
                studio::make(&program, folder, &page, &form, &|_| true).map(|m| format!("{m:?}"))
            }
        }
        _ => Ok("film, take, draw or make".into()),
    };
    match said {
        Ok(text) => println!("{text}\n{:.1} s", begun.elapsed().as_secs_f64()),
        Err(why) => {
            eprintln!("{why}");
            std::process::exit(1)
        }
    }
}
