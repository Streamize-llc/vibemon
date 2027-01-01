//! What the coding tool the person already uses writes for them: three
//! proposals once a week, a post from one request they chose, a rewrite
//! of the one on the editor, and the introduction of a product. One of them
//! runs at a time, in the background, and the windows are told when it ends.
use super::{access, board, clock, content, persist, report, status_now, Runtime, Shell, REFRESH};
use buddy::{
    i18n::{tr, trf},
    mask,
    picks::{Ask, Piece},
};
use crew_core::{require, Result};
use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex,
    },
    time::Duration,
};
use tauri::{AppHandle, Emitter, Manager};
use vibemon_desktop::{
    diagnostics::{handled, Operation},
    picks, pieces,
    writer::{self, Writer},
};

/// What is being written: a project's draft by its number, or one of these.
const PICKING: u64 = u64::MAX;
const INTRODUCING: u64 = u64::MAX - 1;
const ANSWERING: u64 = u64::MAX - 2;

/// The project whose draft is being rewritten, and whether ideas are looked
/// for.
pub(super) fn busy(writing: &AtomicU64) -> (u64, bool) {
    match writing.load(Ordering::Acquire) {
        PICKING => (0, true),
        INTRODUCING | ANSWERING => (0, false),
        id => (id, false),
    }
}

/// The tool chosen for writing, where it was found on this computer.
fn tool(app: &AppHandle) -> Result<(Writer, PathBuf)> {
    let shell = app.state::<Shell>();
    require(
        !shell.smoke,
        tr("The sample run doesn't start a coding tool."),
    )?;
    let engine = access(app, |rt| Ok(rt.store.engine))?;
    let kind = Writer::from_engine(engine).ok_or(tr("Connect Claude Code or Codex first."))?;
    let program = shell
        .writers
        .lock()
        .ok()
        .and_then(|w| w[engine as usize - 1].clone())
        .ok_or(trf(
            "Couldn't find {tool} on this computer.",
            &[("tool", kind.name())],
        ))?;
    Ok((kind, program))
}
/// Has the tool write something, with an account that is signed in. People
/// keep more than one, and the tool's own folder is not always the one in use.
fn written(
    app: &AppHandle,
    (kind, program): (Writer, &Path),
    job: &writer::Job,
    prompt: &str,
    timeout: Duration,
) -> Result<serde_json::Value> {
    static WORKED: Mutex<Option<(Writer, Option<PathBuf>)>> = Mutex::new(None);
    let mut dirs = board::accounts_of(app, kind);
    if dirs.is_empty() {
        dirs.push(None)
    }
    let last = WORKED.lock().ok().and_then(|w| w.clone());
    if let Some((_, dir)) = last.filter(|(k, _)| *k == kind) {
        // Keeps the order of the others.
        dirs.sort_by_key(|d| *d != dir)
    }
    let out = writer::signed_out(kind);
    let mut first = None;
    for dir in dirs {
        match writer::ask(kind, program, dir.as_deref(), job, prompt, timeout) {
            Err(why) if why == out => first = first.or(Some(why)),
            answer => {
                if let (Ok(_), Ok(mut w)) = (&answer, WORKED.lock()) {
                    *w = Some((kind, dir))
                }
                return answer;
            }
        }
    }
    Err(first.unwrap_or(out))
}
fn hold(app: &AppHandle, what: u64) -> Result<()> {
    require(
        app.state::<Shell>()
            .writing
            .compare_exchange(0, what, Ordering::AcqRel, Ordering::Acquire)
            .is_ok(),
        tr("Another draft is being written. Try again in a moment."),
    )
}
fn free(app: &AppHandle) {
    app.state::<Shell>().writing.store(0, Ordering::Release)
}

/// The tone, a sample of the person's writing and what they confirmed about
/// their work type, for the tool's instructions.
fn person(rt: &Runtime) -> (usize, String, String) {
    let (now, offset) = clock();
    let view = rt.store.persona(now, offset, true);
    let about = if view.confirmed > 0 {
        view.memo
    } else {
        String::new()
    };
    (rt.store.style as usize, rt.store.voice.clone(), about)
}
fn unread(kind: Writer) -> String {
    trf(
        "Couldn't read the answer from {tool}.",
        &[("tool", kind.name())],
    )
}

/// Reads the last weeks and takes in this week's proposals. `asked` when the
/// person pressed the button: only then does a failure interrupt them.
pub(super) fn pick(app: &AppHandle, ask: Ask<'static>, asked: bool) -> Result<()> {
    let (kind, program) = tool(app)?;
    hold(app, PICKING)?;
    let ready = access(app, |rt| {
        require(!rt.store.paused, tr("Reading is paused."))?;
        let (now, offset) = clock();
        let brief = rt.store.brief(now, ask);
        require(
            !brief.products.is_empty(),
            tr("Say what your product is first."),
        )?;
        // The first look of a week is not one of the extra ones.
        let again = brief.products.iter().any(|p| {
            let n = buddy::promo::week(now, offset);
            let of = rt.store.folders.iter().find(|f| f.id == p.id);
            of.is_some_and(|f| f.content.week == n)
        });
        if asked && again {
            rt.store.again(now, offset)?
        }
        if brief.weekly {
            rt.store.picks_started(now, offset)
        }
        persist(rt);
        let (tone, voice, about) = person(rt);
        let prompts: Vec<String> = brief
            .each()
            .iter()
            .map(|b| picks::prompt(b, tone, &voice, &about))
            .collect();
        Ok((prompts, brief))
    });
    let (prompts, brief) = match ready {
        Ok(v) => v,
        Err(e) => {
            free(app);
            return Err(e);
        }
    };
    let app = app.clone();
    std::thread::spawn(move || {
        let _ = app.emit(REFRESH, "picking");
        let job = picks::week();
        let outcome = picks::by_product(&brief, &prompts, |prompt| {
            written(&app, (kind, &program), &job, prompt, picks::TIMEOUT)
                .and_then(|answer| picks::read(answer).ok_or_else(|| unread(kind)))
                .inspect_err(|_| handled(Operation::WritePost))
        })
        .and_then(|(brief, reply)| {
            access(&app, |rt| {
                let home = rt.home.clone();
                let new = rt.store.take_week(&brief, &reply, clock().0, &home);
                persist(rt);
                Ok(new)
            })
        });
        if let Ok(new) = &outcome {
            // The covers are part of it, so the person is told when they hang.
            let _ = app.emit(REFRESH, "content");
            content::covers(&app, new.clone());
            content::sweep(&app)
        }
        free(&app);
        let word = match outcome {
            Ok(new) => {
                if !new.is_empty() {
                    tell(&app, new.len())
                }
                "picked".to_owned()
            }
            Err(why) => {
                let _ = access(&app, |rt| {
                    rt.store.picks_failed(&why);
                    persist(rt);
                    Ok(())
                });
                if asked {
                    format!("write-failed:{why}")
                } else {
                    "picked".into()
                }
            }
        };
        let _ = app.emit(REFRESH, word);
        status_now(&app);
    });
    Ok(())
}

/// One notice that this week's proposals are there.
fn tell(app: &AppHandle, n: usize) {
    let title = access(app, |rt| {
        let all = rt.store.folders.iter().filter(|f| f.on);
        let first = all.flat_map(|f| &f.content.offers).find(|o| !o.seen);
        Ok(first.map(|o| o.title.clone()))
    });
    if let Ok(Some(first)) = title {
        content::notice(
            app,
            &buddy::i18n::trn(
                n as i64,
                "{n} idea for content this week",
                "{n} ideas for content this week",
                &[],
            ),
            &first,
        )
    }
}

/// Writes a post from one request the person chose, whatever the week's
/// reading thought of it.
pub(super) fn write_from(app: &AppHandle, id: u64, event: &str) -> Result<()> {
    let (kind, program) = tool(app)?;
    let (prompt, brief) = access(app, |rt| {
        let brief = rt.store.brief(clock().0, Ask::Record(id, event));
        require(
            !brief.records.is_empty(),
            tr("That request can't be turned into a post."),
        )?;
        let (tone, voice, about) = person(rt);
        Ok((picks::prompt(&brief, tone, &voice, &about), brief))
    })?;
    hold(app, id)?;
    let app = app.clone();
    std::thread::spawn(move || {
        let _ = app.emit(REFRESH, "writing");
        let outcome = written(
            &app,
            (kind, &program),
            &picks::job(),
            &prompt,
            picks::TIMEOUT,
        )
        .and_then(|answer| picks::read(answer).ok_or_else(|| unread(kind)))
        .inspect_err(|_| handled(Operation::WritePost))
        .and_then(|reply| {
            access(&app, |rt| {
                let home = rt.home.clone();
                let none = mask::clip(&mask::mask(reply.none.trim(), &home), 200);
                let added = rt.store.take_picks(&brief, reply, clock().0, &home);
                persist(rt);
                require(
                    added > 0,
                    if none.is_empty() || !mask::clean(&none) {
                        tr("Couldn't write it without going past what the record says.")
                    } else {
                        &none
                    },
                )
            })
        });
        done(&app, outcome)
    });
    Ok(())
}

/// Rewrites both drafts on one project's editor, the way the person asked
/// for in their own words or as a whole.
pub(super) fn write(app: &AppHandle, id: u64, wish: &str) -> Result<()> {
    require(
        wish.chars().count() <= 300,
        tr("Say it in under 300 characters."),
    )?;
    let (kind, program) = tool(app)?;
    let (project, voice, about, home) = access(app, |rt| {
        let (now, offset) = clock();
        let project = rt
            .store
            .report(now, offset, &rt.home, buddy::Live::default())
            .projects
            .into_iter()
            .find(|p| p.id == id && p.drafts.iter().any(|d| !d.text.trim().is_empty()))
            .ok_or(tr("There's no draft here yet."))?;
        let (_, voice, about) = person(rt);
        Ok((project, voice, about, rt.home.clone()))
    })?;
    hold(app, id)?;
    let tone = project.drafts[0].tone as usize;
    let wish = mask::mask(wish.trim(), &home);
    let text = writer::prompt(&project, tone, &voice, &about, &wish);
    let app = app.clone();
    std::thread::spawn(move || {
        let _ = app.emit(REFRESH, "writing");
        let outcome = written(
            &app,
            (kind, &program),
            &writer::job(),
            &text,
            writer::TIMEOUT,
        )
        .and_then(|answer| writer::posts(kind, &answer))
        .and_then(|texts| writer::finish(texts, &home))
        .inspect_err(|_| handled(Operation::WritePost))
        .and_then(|texts| {
            access(&app, |rt| {
                let evidence = writer::evidence(&project, &wish);
                rt.store
                    .save_rewrite(&project, &evidence, texts, clock().0, &home)?;
                persist(rt);
                Ok(())
            })
        });
        done(&app, outcome)
    });
    Ok(())
}
fn done(app: &AppHandle, outcome: Result<()>) {
    free(app);
    let word = match outcome {
        Ok(()) => "written".to_owned(),
        Err(e) => format!("write-failed:{e}"),
    };
    let _ = app.emit(REFRESH, word);
}

/// Drafts what a product is from the notes in its folders, only when the
/// person asks. Nothing is kept until they save it themselves.
pub(super) fn introduce(app: &AppHandle, id: u64) -> Result<serde_json::Value> {
    let (kind, program) = tool(app)?;
    let project = report(app)?
        .projects
        .into_iter()
        .find(|p| p.id == id)
        .ok_or(tr("Couldn't find that project."))?;
    let (folders, home) = access(app, |rt| {
        let folders: Vec<PathBuf> = rt
            .store
            .parts(id)
            .into_iter()
            .map(|f| PathBuf::from(&f.path))
            .collect();
        Ok((folders, rt.home.clone()))
    })?;
    hold(app, INTRODUCING)?;
    let read = picks::documents(&folders, &home);
    let titles: Vec<String> = project
        .sessions
        .iter()
        .take(12)
        .map(|s| s.title.clone())
        .collect();
    let outcome = require(
        !read.trim().is_empty() || !titles.is_empty(),
        tr("Couldn't find anything that describes this project. Write a line or two yourself."),
    )
    .and_then(|()| {
        written(
            app,
            (kind, &program),
            &picks::intro_job(),
            &picks::intro_prompt(&project.name, &read, &titles),
            writer::TIMEOUT,
        )
        .inspect_err(|_| handled(Operation::WritePost))
    })
    .and_then(|answer| {
        Ok(serde_json::json!({
            "about": picks::intro(&answer, &home)?,
            "site": picks::site(&answer, &read),
        }))
    });
    free(app);
    outcome
}

/// Drafts an answer to a post the person pasted. Neither is kept.
pub(super) fn answer(app: &AppHandle, id: u64, post: &str, before: &str) -> Result<String> {
    let (kind, program) = tool(app)?;
    let (brief, voice, home) = access(app, |rt| {
        Ok((
            rt.store.brief(clock().0, Ask::One(id)),
            rt.store.voice.clone(),
            rt.home.clone(),
        ))
    })?;
    require(
        brief.products.first().is_some_and(|p| !p.about.is_empty()),
        tr("Say what your product is first."),
    )?;
    let post = mask::mask(post.trim(), &home);
    require(
        (10..=pieces::PASTED).contains(&post.chars().count()),
        tr("Paste the post you want to answer."),
    )?;
    hold(app, ANSWERING)?;
    let outcome = written(
        app,
        (kind, &program),
        &pieces::reply_job(),
        &pieces::reply_prompt(&brief, &post, before, &voice),
        writer::TIMEOUT,
    )
    .inspect_err(|_| handled(Operation::WritePost))
    .and_then(|answer| pieces::reply(&answer, &brief, &post, &home));
    if outcome.is_ok() {
        let _ = access(app, |rt| {
            if let Some(f) = rt.store.folders.iter_mut().find(|f| f.id == id) {
                f.content.heard(&post);
                persist(rt)
            }
            Ok(())
        });
    }
    free(app);
    outcome
}

/// Tells the story on the editor for a place with its own form.
pub(super) fn piece(app: &AppHandle, id: u64, idea: &str, place: &str) -> Result<()> {
    let (kind, program) = tool(app)?;
    let job = pieces::piece_job(place).ok_or(tr("Choose where to post."))?;
    let (folder, voice, home) = access(app, |rt| {
        let folder = rt
            .store
            .folders
            .iter()
            .find(|f| f.id == id && f.on)
            .cloned()
            .ok_or(tr("Couldn't find that project."))?;
        Ok((folder, rt.store.voice.clone(), rt.home.clone()))
    })?;
    let told = folder
        .ideas
        .iter()
        .find(|i| i.id == idea && i.drafts.iter().any(|d| !d.text.trim().is_empty()))
        .ok_or(tr("There's no draft here yet."))?;
    let week = {
        let (now, offset) = clock();
        folder.week(now, offset, true)
    };
    let avoid: Vec<String> = buddy::promo::words(&folder.promo.avoid);
    let story = pieces::Story {
        name: &folder.name,
        about: &folder.about,
        idea: told,
        release: &week.release,
        changes: &week.changes,
        avoid: &avoid,
    };
    hold(app, ANSWERING)?;
    let outcome = written(
        app,
        (kind, &program),
        &job,
        &story.prompt(&voice),
        writer::TIMEOUT,
    )
    .inspect_err(|_| handled(Operation::WritePost))
    .and_then(|answer| story.read(&answer, &home));
    free(app);
    let (title, body) = outcome?;
    access(app, |rt| {
        let kept = rt
            .store
            .folders
            .iter_mut()
            .find(|f| f.id == id)
            .and_then(|f| f.ideas.iter_mut().find(|i| i.id == idea))
            .ok_or(tr("That idea is no longer here."))?;
        kept.pieces.insert(
            place.to_owned(),
            Piece {
                title,
                body,
                at: clock().0,
            },
        );
        persist(rt);
        Ok(())
    })
}
