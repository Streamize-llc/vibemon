//! Posts, written by the coding tool the person already uses: the reading of
//! a week of work once a day, a post from one request they chose, a rewrite
//! of the one on the editor, and the introduction of a product. One of them
//! runs at a time, in the background, and the windows are told when it ends.
use super::{access, clock, persist, report, status_now, Runtime, Shell, REFRESH};
use buddy::{
    i18n::{tr, trf},
    mask,
    picks::{Ask, Piece},
    state::DONE,
};
use crew_core::{require, Result};
use std::{
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_notification::NotificationExt;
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

/// Reads the week and takes in what is worth a post. `asked` when the person
/// pressed the button: only then does a failure interrupt them.
pub(super) fn pick(app: &AppHandle, ask: Ask<'static>, asked: bool) -> Result<()> {
    let (kind, program) = tool(app)?;
    hold(app, PICKING)?;
    let ready = access(app, |rt| {
        require(!rt.store.paused, tr("Reading is paused."))?;
        let (now, offset) = clock();
        let brief = rt.store.brief(now, ask);
        require(
            !brief.records.is_empty(),
            if brief.earlier {
                tr("There's no earlier work on this computer to look at.")
            } else {
                tr("There's no finished work from the last seven days yet.")
            },
        )?;
        if brief.daily {
            rt.store.picks_started(now, offset)
        }
        persist(rt);
        let (tone, voice, about) = person(rt);
        Ok((picks::prompt(&brief, tone, &voice, &about), brief))
    });
    let (prompt, brief) = match ready {
        Ok(v) => v,
        Err(e) => {
            free(app);
            return Err(e);
        }
    };
    let app = app.clone();
    std::thread::spawn(move || {
        let _ = app.emit(REFRESH, "picking");
        let outcome = writer::ask(kind, &program, &picks::job(), &prompt, picks::TIMEOUT)
            .and_then(|answer| picks::read(answer).ok_or_else(|| unread(kind)))
            .inspect_err(|_| handled(Operation::WritePost))
            .and_then(|reply| {
                access(&app, |rt| {
                    let home = rt.home.clone();
                    let added = rt.store.take_picks(&brief, reply, clock().0, &home);
                    persist(rt);
                    Ok(added)
                })
            });
        free(&app);
        let word = match outcome {
            Ok(added) => {
                if added > 0 {
                    tell(&app)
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

/// One notice that something is worth posting, unless a window is in front.
fn tell(app: &AppHandle) {
    let front = ["main", "pop"].iter().any(|label| {
        app.get_webview_window(label)
            .is_some_and(|w| w.is_focused().unwrap_or(false))
    });
    if front {
        return;
    }
    let Ok(Some((name, title, private))) = access(app, |rt| {
        let s = &rt.store;
        let time = jiff::ZonedDateTime::now();
        if s.setup != DONE || !s.notify || !s.topics[1] || s.resting(time.hour(), time.minute()) {
            return Ok(None);
        }
        Ok(s.folders.iter().filter(|f| f.on).find_map(|f| {
            let idea = f.ideas.iter().find(|i| i.waits() && !i.seen)?;
            Some((f.name.clone(), idea.story.title.clone(), s.private_alerts))
        }))
    }) else {
        return;
    };
    let _ = app
        .notification()
        .builder()
        .title(if private {
            "Vibemon".into()
        } else {
            trf("This week's post for {name} is ready", &[("name", &name)])
        })
        .body(if private {
            tr("You have a notification.").to_string()
        } else {
            title
        })
        .show();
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
        let outcome = writer::ask(kind, &program, &picks::job(), &prompt, picks::TIMEOUT)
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
        let outcome = writer::run(kind, &program, &text, writer::TIMEOUT)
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
        writer::ask(
            kind,
            &program,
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
    let outcome = writer::ask(
        kind,
        &program,
        &pieces::reply_job(),
        &pieces::reply_prompt(&brief, &post, before, &voice),
        writer::TIMEOUT,
    )
    .inspect_err(|_| handled(Operation::WritePost))
    .and_then(|answer| pieces::reply(&answer, &brief, &post, &home));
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
    let outcome = writer::ask(kind, &program, &job, &story.prompt(&voice), writer::TIMEOUT)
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
