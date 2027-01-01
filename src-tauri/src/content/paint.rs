//! Has Codex draw a picture, with its own image model and the account the
//! person is signed in to. It gets one sentence about the picture, an empty
//! folder and nothing else of the person's.
use crate::writer::{setting, signed_out, Writer};
use buddy::i18n::{tr, trf};
use std::{
    io::{Read, Write},
    path::Path,
    process::Stdio,
    time::{Duration, Instant},
};

/// A picture takes about a minute.
const PATIENCE: Duration = Duration::from_secs(240);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shape {
    #[default]
    Portrait,
    Square,
    Wide,
}
impl Shape {
    fn words(self) -> &'static str {
        match self {
            Self::Portrait => "Portrait, 1024 by 1536.",
            Self::Square => "Square, 1024 by 1024.",
            Self::Wide => "Landscape, 1536 by 1024.",
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wish {
    pub what: String,
    pub shape: Shape,
}
fn prompt(wish: &Wish) -> String {
    format!(
        "Draw one picture with your built-in image generation tool and save it as ./out/picture.png in this folder. Do nothing else, read nothing and write no other file.\nWhat is seen: {}\n{} No words, letters, numbers, signs, logos or brands in it, and nobody who looks like a real person.",
        wish.what.trim(),
        wish.shape.words()
    )
}

/// The picture as the tool saved it.
pub fn paint(program: &Path, dir: Option<&Path>, wish: &Wish) -> Result<Vec<u8>, String> {
    let failed = || tr("Codex couldn't draw the picture.").to_owned();
    let work = std::env::temp_dir().join(format!("vibemon-paint-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&work).map_err(|_| tr("Couldn't create a working folder."))?;
    let run = || {
        let mut cmd = setting(Writer::Codex, program, dir);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        let mut child = cmd
            .args([
                "exec",
                "--ephemeral",
                "--skip-git-repo-check",
                "--ignore-user-config",
                "--ignore-rules",
                "--sandbox",
                "workspace-write",
                "--color",
                "never",
                "-C",
            ])
            .arg(&work)
            .arg("-")
            .current_dir(&work)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|_| trf("Couldn't start {tool}.", &[("tool", Writer::Codex.name())]))?;
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(prompt(wish).as_bytes());
        }
        let err = child.stderr.take();
        let said = std::thread::spawn(move || {
            let mut text = String::new();
            if let Some(mut e) = err {
                let _ = e.read_to_string(&mut text);
            }
            text.to_lowercase()
        });
        let until = Instant::now() + PATIENCE;
        loop {
            match child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) if Instant::now() < until => {
                    std::thread::sleep(Duration::from_millis(200))
                }
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(failed());
                }
            }
        }
        let data = std::fs::read(work.join("out").join("picture.png")).unwrap_or_default();
        if vibemon_studio::picture(&data).is_some() {
            return Ok(data);
        }
        let said = said.join().unwrap_or_default();
        Err(
            if ["not logged in", "login", "401 unauthorized"]
                .iter()
                .any(|w| said.contains(w))
            {
                signed_out(Writer::Codex)
            } else {
                failed()
            },
        )
    };
    let done = run();
    let _ = std::fs::remove_dir_all(&work);
    done
}
