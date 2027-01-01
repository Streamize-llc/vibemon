//! The app's end of making content: it answers the coding tool while that
//! tells a story, starts the tool on a piece the person picked, makes the
//! covers of the week's proposals, and shows and hands over the files. Nothing
//! here posts anything.
use super::{
    access, asked, board, clock, persist, save_as, status_now, workshop, Shell, DONE, REFRESH,
};
use buddy::{
    content::{Back, Change, Piece, Stage},
    i18n::{tr, trf},
    now::Status,
    state::Folder,
    Action,
};
use crew_core::{require, Result};
use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc, Mutex,
    },
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_notification::NotificationExt;
use vibemon_desktop::{
    content::{self, begin, paint},
    diagnostics::{handled, Operation},
    live,
    workshop::{read as args_of, Answer, Call},
    writer::Writer,
};
use vibemon_studio as studio;

/// The coding tool itself waits a minute, and then it is told to look again.
const WAIT: Duration = Duration::from_secs(46);
/// Browsers at work at the same time.
const SIDE: usize = 3;
/// Pictures an image model may draw for one piece.
const DRAWINGS: u16 = 6;
/// How long a session may be quiet before it counts as gone.
const QUIET: i64 = 45;
pub const SCHEME: &str = "made";

type Key = (String, String);
#[derive(Default)]
pub struct Bench {
    /// What is being filmed, drawn or put together: the piece and the name.
    under: Mutex<Vec<Key>>,
    /// What went wrong after the tool had stopped waiting.
    late: Mutex<Vec<(Key, Answer)>>,
    browsers: AtomicUsize,
    /// The account a session was started with, to end it again.
    begun: Mutex<Vec<(String, Option<PathBuf>)>>,
}
fn bench(app: &AppHandle) -> &Bench {
    &app.state::<Shell>().inner().studio
}
fn browser(app: &AppHandle) -> Option<PathBuf> {
    let home = access(app, |rt| Ok(rt.home.clone())).ok()?;
    studio::find(Path::new(&home))
}
/// Whether this computer can film and draw, and whether an image model can be
/// asked for a picture.
pub fn able(app: &AppHandle) -> [bool; 2] {
    if app.state::<Shell>().smoke {
        return [true, true];
    }
    let [_, codex] = board::programs(app);
    [browser(app).is_some(), codex.is_some()]
}
fn told(app: &AppHandle) {
    let _ = app.emit(REFRESH, "content");
}
fn change<T>(app: &AppHandle, id: &str, f: impl FnOnce(&mut Piece) -> T) -> Option<T> {
    let out = access(app, |rt| {
        let all = rt.store.folders.iter_mut();
        let piece = all.filter_map(|f| f.content.piece_mut(id)).next();
        let out = piece.map(f);
        if out.is_some() {
            persist(rt)
        }
        Ok(out)
    })
    .ok()
    .flatten();
    told(app);
    out
}

// ---- answers to the coding tool -----------------------------------------------

/// The piece a call is about, and where its files are.
struct Spot {
    id: String,
    at: PathBuf,
    browser: PathBuf,
    folder: Folder,
    piece: Piece,
    user: String,
}
fn spot(app: &AppHandle, call: &Call, story: &str) -> std::result::Result<Spot, Answer> {
    let id = content::about(&call.args).to_owned();
    let browser = browser(app).ok_or_else(|| {
        Answer::fails("There is no Chrome, Edge, Brave or Chromium on this computer, and the app needs one to film and draw. Tell the person to install one of them, then go on.")
    })?;
    let found = access(app, |rt| {
        if let Err(why) = content::find(&rt.store, &id) {
            return Ok(Err(why));
        }
        content::heard(&mut rt.store, &id, &call.client, clock().0);
        content::story(&mut rt.store, &id, story, &rt.home);
        persist(rt);
        Ok(content::find(&rt.store, &id).map(|(f, p)| (f.clone(), p.clone(), rt.home.clone())))
    })
    .map_err(Answer::fails)?;
    let (folder, piece, user) = found?;
    let home = content::home().map_err(|_| Answer::fails("The app has no folder to work in."))?;
    let at = content::folder(&home, &id)
        .ok_or_else(|| Answer::fails("There is no piece with this id."))?;
    told(app);
    Ok(Spot {
        id,
        at,
        browser,
        folder,
        piece,
        user,
    })
}
pub fn answer(app: &AppHandle, call: Call) -> Answer {
    let done = match call.tool.as_str() {
        "content_guide" => Ok(content::guide(call.args)),
        "content_open" => open(app, call),
        "content_start" => start(app, call),
        "content_film" => film(app, call),
        "content_add" => add(app, call),
        "content_paint" => paint(app, call),
        "content_draw" => draw(app, call),
        _ => finish(app, call),
    };
    done.unwrap_or_else(|why| why)
}
type Said = std::result::Result<Answer, Answer>;

fn open(app: &AppHandle, call: Call) -> Said {
    let id = content::about(&call.args).to_owned();
    let home = content::home().map_err(|_| Answer::fails("The app has no folder to work in."))?;
    let (now, offset) = clock();
    let said = access(app, |rt| {
        let said = content::open(
            &rt.store,
            &home,
            call.args.clone(),
            &call.place,
            now,
            offset,
        );
        // Reading a brief to work on it is the first sign of life.
        if !id.is_empty() && !said.failed {
            let posted = content::find(&rt.store, &id).is_ok_and(|(_, p)| p.stage == Stage::Posted);
            if !posted {
                content::heard(&mut rt.store, &id, &call.client, now);
                persist(rt)
            }
        }
        Ok(said)
    })
    .map_err(Answer::fails)?;
    told(app);
    Ok(said)
}
fn start(app: &AppHandle, call: Call) -> Said {
    let done = access(app, |rt| {
        let user = rt.home.clone();
        let done = content::start(
            &mut rt.store,
            call.args,
            &call.place,
            &call.client,
            clock().0,
            &user,
        );
        persist(rt);
        Ok(done)
    })
    .map_err(Answer::fails)?;
    told(app);
    done.map(|(_, said)| said)
}

/// Work that may take longer than the tool waits. It goes on either way; what
/// came of it is read with the next call.
fn aside(
    app: &AppHandle,
    key: Key,
    later: &str,
    work: impl FnOnce(&AppHandle) -> Answer + Send + 'static,
) -> Said {
    let b = bench(app);
    if b.browsers.load(Ordering::Acquire) >= SIDE {
        return Err(Answer::fails(
            "The app is busy with other pictures. Try the same call again in ten seconds.",
        ));
    }
    if let Ok(mut under) = b.under.lock() {
        if under.contains(&key) {
            return Err(Answer::fails(
                "That is still being worked on. Try again in half a minute.",
            ));
        }
        under.push(key.clone())
    }
    b.browsers.fetch_add(1, Ordering::AcqRel);
    let (send, hear) = mpsc::sync_channel::<Answer>(1);
    let (theirs, mine) = (app.clone(), key.clone());
    std::thread::spawn(move || {
        let said = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(&theirs)))
            .unwrap_or_else(|_| Answer::fails("The app could not do that. Try it another way."));
        let b = bench(&theirs);
        b.browsers.fetch_sub(1, Ordering::AcqRel);
        if let Ok(mut under) = b.under.lock() {
            under.retain(|k| *k != mine)
        }
        // Nobody waits any more: what went wrong is kept for the next look.
        if let Err(mpsc::TrySendError::Disconnected(said)) = send.try_send(said) {
            keep(&theirs, mine, said)
        }
    });
    match hear.recv_timeout(WAIT) {
        Ok(said) => Ok(said),
        Err(_) => {
            drop(hear);
            Ok(Answer::says(later))
        }
    }
}
fn keep(app: &AppHandle, key: Key, said: Answer) {
    if !said.failed {
        return;
    }
    if let Ok(mut late) = bench(app).late.lock() {
        late.retain(|(k, _)| *k != key);
        late.push((key, said));
        let extra = late.len().saturating_sub(20);
        late.drain(..extra);
    }
}
fn late(app: &AppHandle, key: &Key) -> Option<Answer> {
    let mut late = bench(app).late.lock().ok()?;
    let at = late.iter().position(|(k, _)| k == key)?;
    Some(late.remove(at).1)
}
fn under(app: &AppHandle, key: &Key) -> bool {
    let under = bench(app).under.lock();
    under.is_ok_and(|u| u.contains(key))
}

fn film(app: &AppHandle, call: Call) -> Said {
    let f: content::Filming = args_of(call.args.clone())?;
    let s = spot(app, &call, &f.story)?;
    let key = (s.id.clone(), f.name.clone());
    if f.address.trim().is_empty() {
        let until = Instant::now() + WAIT;
        while under(app, &key) && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(300))
        }
        if under(app, &key) {
            return Ok(Answer::says(
                "That is still being made. Look again in half a minute.",
            ));
        }
        if let Some(why) = late(app, &key) {
            return Ok(why);
        }
        return Ok(content::film(&s.browser, &s.at, &f));
    }
    let _ = late(app, &key);
    let id = s.id.clone();
    aside(
        app,
        key,
        "It is still being filmed. Call content_film with the same id and name and nothing else in half a minute to see it.",
        move |app| {
            let said = content::film(&s.browser, &s.at, &f);
            if !said.failed {
                count(app, &id, &s.at, false)
            }
            said
        },
    )
}
/// How much there is to work with now, as the person sees it.
fn count(app: &AppHandle, id: &str, at: &Path, drawn: bool) {
    let scenes = studio::clips(at).len() as u16;
    change(app, id, |p| {
        p.steps.scenes = scenes;
        p.steps.drawings += u16::from(drawn);
        p.heard = clock().0
    });
}
fn add(app: &AppHandle, call: Call) -> Said {
    let a: content::Adding = args_of(call.args.clone())?;
    let s = spot(app, &call, &a.story)?;
    let id = s.id.clone();
    aside(
        app,
        (s.id.clone(), a.name.clone()),
        "It is still being taken in. Call content_film with the same id and name and nothing else in half a minute to see it.",
        move |app| match content::add(&s.browser, &s.at, &a) {
            Ok((_, said)) => {
                count(app, &id, &s.at, false);
                said
            }
            Err(why) => why,
        },
    )
}
fn paint(app: &AppHandle, call: Call) -> Said {
    let p: content::Painting = args_of(call.args.clone())?;
    let s = spot(app, &call, &p.story)?;
    let wish = content::painting(&s.at, &p)?;
    let [_, codex] = board::programs(app);
    let program = codex.ok_or_else(|| {
        Answer::fails("There is no Codex on this computer, so no image model can draw here. Film the product, draw the scene with code, or ask the person for a picture and give it with content_add.")
    })?;
    if s.piece.steps.drawings >= DRAWINGS {
        return Err(Answer::fails(format!("{DRAWINGS} pictures were drawn for this piece already, and each uses up the person's allowance. Go on with those.")));
    }
    let key = (s.id.clone(), p.name.clone());
    let _ = late(app, &key);
    if let Ok(mut under) = bench(app).under.lock() {
        if under.contains(&key) {
            return Err(Answer::fails(
                "A picture with this name is being drawn already.",
            ));
        }
        under.push(key.clone())
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let done = painted(&app, &program, &wish).and_then(|data| {
            content::give(&s.at, &p.name, &data)
                .map_err(|_| "The picture could not be kept. Try again.".to_owned())
        });
        if let Ok(mut under) = bench(&app).under.lock() {
            under.retain(|k| *k != key)
        }
        match done {
            Ok(()) => count(&app, &s.id, &s.at, true),
            Err(why) => keep(&app, key, Answer::fails(why)),
        }
    });
    Ok(Answer::says(format!("It is being drawn and takes about a minute. Go on with something else. Look at it with content_film, this id and the name \"{}\" alone.", call.args["name"].as_str().unwrap_or_default())))
}
/// A picture from Codex, with an account of the person's that is signed in.
fn painted(app: &AppHandle, program: &Path, wish: &paint::Wish) -> Result<Vec<u8>> {
    let mut dirs = board::accounts_of(app, Writer::Codex);
    if dirs.is_empty() {
        dirs.push(None)
    }
    let out = vibemon_desktop::writer::signed_out(Writer::Codex);
    for dir in dirs {
        match paint::paint(program, dir.as_deref(), wish) {
            Err(why) if why == out => {}
            other => return other,
        }
    }
    Err(out)
}
fn draw(app: &AppHandle, call: Call) -> Said {
    let d: content::Drawing = args_of(call.args.clone())?;
    let s = spot(app, &call, &d.story)?;
    let (page, moment) = content::drawing(&s.at, s.piece.medium, &d)?;
    let key = (s.id.clone(), String::new());
    if let Some(why) = late(app, &key) {
        return Ok(why);
    }
    aside(
        app,
        key,
        "It takes long to draw. Call content_draw with the same id and \"at\" in half a minute to see one moment of it.",
        move |app| {
            let said = content::draw(&s.browser, &s.at, page, moment, |texts, proofs| {
                let open = s.folder.unproved(&s.piece, texts, proofs);
                open.into_iter().map(str::to_owned).collect()
            });
            if !said.failed {
                change(app, &s.id, |p| {
                    p.steps.looks += 1;
                    p.heard = clock().0
                });
            }
            said
        },
    )
}
fn finish(app: &AppHandle, call: Call) -> Said {
    let f: content::Finishing = args_of(call.args.clone())?;
    let s = spot(app, &call, "")?;
    let end = content::ending(&s.folder, &s.piece, &s.at, &f, &s.user)?;
    change(app, &s.id, |p| p.steps.joining = true);
    let key = (s.id.clone(), "made".to_owned());
    let id = s.id.clone();
    let out = aside(
        app,
        key,
        "The file is still being put together, and the person is told when it is there. You are done. Tell them so in one short sentence.",
        move |app| {
            let last = Mutex::new(Instant::now());
            // Stopped or deleted by the person, it does not go on.
            let went = |_: f64| {
                let Ok(mut last) = last.lock() else { return true };
                if last.elapsed() < Duration::from_secs(1) {
                    return true;
                }
                *last = Instant::now();
                access(app, |rt| {
                    let mut all = rt.store.folders.iter_mut();
                    let piece = all.find_map(|f| f.content.piece_mut(&s.id));
                    Ok(piece.is_some_and(|p| {
                        p.heard = clock().0;
                        p.stage == Stage::Making
                    }))
                })
                .unwrap_or(false)
            };
            let made = content::make(&s.browser, &s.at, &end.page, &went);
            let title = made.and_then(|made| {
                access(app, |rt| {
                    let title = content::done(&mut rt.store, &s.id, made, end, clock().0);
                    persist(rt);
                    title.ok_or_else(|| tr("That piece is no longer here.").to_owned())
                })
            });
            match title {
                Ok(title) => {
                    tell(app, &title);
                    let _ = app.emit(REFRESH, format!("content:{}", s.id));
                    status_now(app);
                    Answer::says("The file is there and waits for the person in VibeMon. You are done: tell them in one or two short sentences what it shows and that it waits under \"Content\" (\"콘텐츠\" in Korean).") // i18n-ok
                }
                Err(why) => {
                    change(app, &s.id, |p| p.steps.joining = false);
                    Answer::fails(why)
                }
            }
        },
    );
    if out.is_err() {
        change(app, &id, |p| p.steps.joining = false);
    }
    out
}
/// The person does something else meanwhile.
fn tell(app: &AppHandle, title: &str) {
    notice(
        app,
        &trf("“{title}” is finished", &[("title", title)]),
        tr("Watch it to the end, then decide whether it goes out."),
    )
}
pub(super) fn notice(app: &AppHandle, title: &str, body: &str) {
    let front = ["main", "pop"].iter().any(|label| {
        app.get_webview_window(label)
            .is_some_and(|w| w.is_focused().unwrap_or(false))
    });
    let now = jiff::ZonedDateTime::now();
    let how = access(app, |rt| {
        let s = &rt.store;
        let quiet =
            s.setup != DONE || !s.notify || !s.topics[1] || s.resting(now.hour(), now.minute());
        Ok((!quiet).then_some(s.private_alerts))
    });
    let (false, Ok(Some(private))) = (front, how) else {
        return;
    };
    let note = app.notification().builder();
    let _ = if private {
        note.title("Vibemon").body(tr("You have a notification."))
    } else {
        note.title(title).body(body)
    }
    .show();
}

// ---- starting the tool ------------------------------------------------------------

/// Has the person's own tool make a piece, or change it the way they said.
fn make(app: &AppHandle, id: &str) -> Result<()> {
    require(
        !app.state::<Shell>().smoke,
        tr("The sample run doesn't start a coding tool."),
    )?;
    require(
        browser(app).is_some(),
        tr("Making this needs Chrome, Edge or Brave on this computer."),
    )?;
    let engine = access(app, |rt| Ok(rt.store.engine))?;
    let [claude, codex] = board::programs(app);
    let tool = match (Writer::from_engine(engine), &claude, &codex) {
        (Some(Writer::Codex), _, Some(_)) => Writer::Codex,
        (_, Some(_), _) => Writer::Claude,
        (_, _, Some(_)) => Writer::Codex,
        _ => return Err(tr("Connect Claude Code or Codex first.").into()),
    };
    let program = match tool {
        Writer::Claude => claude,
        Writer::Codex => codex,
    }
    .ok_or(tr("Connect Claude Code or Codex first."))?;
    let number = 1 + u8::from(tool == Writer::Codex);
    let binary = std::env::current_exe().map_err(|_| tr("Try again in a moment."))?;
    let config = content::home()
        .ok()
        .and_then(|home| content::folder(&home, id))
        .ok_or(tr("Try again in a moment."))?
        .join("tool.json");
    let now = clock().0;
    let (at, title) = access(app, |rt| {
        let found = rt
            .store
            .folders
            .iter_mut()
            .find(|f| f.on && f.content.piece(id).is_some())
            .ok_or(tr("That piece is no longer here."))?;
        let at = PathBuf::from(&found.path);
        let p = found
            .content
            .piece_mut(id)
            .ok_or(tr("That piece is no longer here."))?;
        require(p.stage != Stage::Making, tr("It is being made already."))?;
        p.started(number, "", now);
        let title = p.title.clone();
        persist(rt);
        Ok((at, title))
    })?;
    told(app);
    // The helper the tool starts talks to this app over the socket.
    workshop::start(app);
    let (app, id) = (app.clone(), id.to_owned());
    std::thread::spawn(move || {
        let mut dirs = board::accounts_of(&app, tool);
        if dirs.is_empty() {
            dirs.push(None)
        }
        let out = trf(
            "The account of this session isn't signed in to {tool}.",
            &[("tool", tool.name())],
        );
        let mut first = None;
        for dir in dirs {
            let order = begin::Order {
                tool,
                program: program.clone(),
                dir: dir.clone(),
                at: at.clone(),
                binary: binary.clone(),
                config: config.clone(),
                piece: id.clone(),
                title: title.clone(),
            };
            match begin::begin(&order) {
                Ok(begun) => {
                    let job = begun.job.clone();
                    if let Ok(mut all) = bench(&app).begun.lock() {
                        all.push((job.clone(), dir.clone()))
                    }
                    let on = change(&app, &id, |p| {
                        // Stopped while it started.
                        let on = p.stage == Stage::Making;
                        p.job = job.clone();
                        on
                    });
                    if on != Some(true) {
                        begin::stop(tool, &program, dir.as_deref(), &job)
                    }
                    if let Some(child) = begun.child {
                        follow(&app, &id, &job, child)
                    }
                    return;
                }
                Err(why) if why == out => first = first.or(Some(why)),
                Err(why) => {
                    handled(Operation::WritePost);
                    change(&app, &id, |p| p.stop(&why));
                    return;
                }
            }
        }
        let why = first.unwrap_or(out);
        change(&app, &id, |p| p.stop(&why));
    });
    Ok(())
}
/// Waits for a tool that has no background of its own, and ends it when the
/// person stopped it.
fn follow(app: &AppHandle, id: &str, job: &str, mut child: std::process::Child) {
    loop {
        std::thread::sleep(Duration::from_millis(600));
        let over = !matches!(child.try_wait(), Ok(None));
        let on = access(app, |rt| {
            let mut all = rt.store.folders.iter().filter_map(|f| f.content.piece(id));
            Ok(all
                .next()
                .is_some_and(|p| p.stage == Stage::Making && p.job == job))
        })
        .unwrap_or(false);
        if over {
            // The file may still be put together after the last word.
            if on && !under(app, &(id.to_owned(), "made".into())) {
                gone(app, id)
            }
            return;
        }
        let exiting = app.state::<Shell>().exiting.load(Ordering::Acquire);
        if !on && !exiting && !ready(app, id) {
            let _ = child.kill();
            let _ = child.wait();
            return;
        }
    }
}
/// Made meanwhile: the tool only says its last words.
fn ready(app: &AppHandle, id: &str) -> bool {
    access(app, |rt| {
        let mut all = rt.store.folders.iter().filter_map(|f| f.content.piece(id));
        Ok(all
            .next()
            .is_some_and(|p| matches!(p.stage, Stage::Ready | Stage::Posted)))
    })
    .unwrap_or(false)
}
fn gone(app: &AppHandle, id: &str) {
    change(app, id, |p| {
        p.stop(tr("The tool stopped before it was done. Start it again."))
    });
}
/// Looks after the pieces being made, with the sessions that are open now: one
/// that asks the person something, and one whose session is over.
pub fn mind(app: &AppHandle) {
    let seats = app.state::<live::Shared>().seats();
    let now = clock().0;
    let Ok((turned, over)) = access(app, |rt| {
        let lost = rt.store.content_lost(now);
        let (mut turned, mut over) = (lost, Vec::new());
        for p in rt
            .store
            .folders
            .iter_mut()
            .flat_map(|f| &mut f.content.pieces)
            .filter(|p| p.stage == Stage::Making && p.tool == 1 && !p.job.is_empty())
        {
            let seat = seats.iter().find(|s| s.session.starts_with(&p.job));
            let asks = seat.is_some_and(|s| s.status.blocked());
            turned |= p.steps.asks != asks;
            p.steps.asks = asks;
            let idle = now - p.heard > QUIET && !p.steps.joining;
            let ended = seat.is_some_and(|s| s.status == Status::Done && s.since >= p.heard);
            if idle && (ended || (seat.is_none() && now - p.heard > 4 * QUIET)) {
                over.push(p.id.clone())
            }
        }
        if turned {
            persist(rt)
        }
        Ok((turned, over))
    }) else {
        return;
    };
    for id in over {
        if !bench(app)
            .under
            .lock()
            .is_ok_and(|u| u.iter().any(|k| k.0 == id))
        {
            gone(app, &id)
        }
    }
    if turned {
        told(app)
    }
}
/// Something picked or asked for on the person's own phone. Nobody looks at
/// this screen, so what stands in the way is said where the piece is.
pub(super) fn from_phone(app: &AppHandle, id: &str) {
    if let Err(why) = make(app, id) {
        change(app, id, |p| {
            if p.stage != Stage::Making {
                p.stop(&why)
            }
        });
    }
}
/// The person does not want it to go on.
fn stop(app: &AppHandle, id: &str) -> Result<()> {
    let (tool, job) = access(app, |rt| {
        let all = rt.store.folders.iter_mut();
        let p = all
            .filter_map(|f| f.content.piece_mut(id))
            .next()
            .ok_or(tr("That piece is no longer here."))?;
        let job = (p.tool, p.job.clone());
        if p.stage == Stage::Making {
            p.stop("")
        }
        persist(rt);
        Ok(job)
    })?;
    told(app);
    let program = board::programs(app)[0].clone();
    if let (1, false, Some(program)) = (tool, job.is_empty(), program) {
        let dir = bench(app).begun.lock().ok().and_then(|all| {
            let mine = all.iter().find(|(j, _)| *j == job);
            mine.and_then(|(_, d)| d.clone())
        });
        std::thread::spawn(move || begin::stop(Writer::Claude, &program, dir.as_deref(), &job));
    }
    Ok(())
}

// ---- covers -------------------------------------------------------------------------

/// Makes what stands behind the words of each new proposal: a picture of the
/// product itself, or one that Codex draws. Where neither can be had, the
/// words stand alone.
pub(super) fn covers(app: &AppHandle, new: Vec<(u64, String)>) {
    let Ok(home) = content::home() else { return };
    let Ok(wanted) = access(app, |rt| {
        let store = &rt.store;
        Ok(new
            .iter()
            .filter_map(|(id, offer)| {
                let f = store.folders.iter().find(|f| f.id == *id)?;
                let o = f.content.offers.iter().find(|o| o.id == *offer)?;
                Some((o.id.clone(), o.cover.clone(), f.promo.site.clone()))
            })
            .collect::<Vec<_>>())
    }) else {
        return;
    };
    let [_, codex] = board::programs(app);
    let browser = browser(app);
    std::thread::scope(|all| {
        for (offer, cover, site) in &wanted {
            let (home, codex, browser) = (&home, &codex, &browser);
            all.spawn(move || {
                let Some(browser) = browser else {
                    return plain(app, offer);
                };
                let picture = match (cover.back, codex) {
                    (Back::Product, _) if !site.is_empty() => {
                        studio::still(browser, site, studio::Screen::Phone)
                            .map_err(|e| e.to_string())
                    }
                    (Back::Drawing, Some(codex)) => painted(
                        app,
                        codex,
                        &paint::Wish {
                            what: cover.brief.clone(),
                            shape: paint::Shape::Portrait,
                        },
                    ),
                    _ => return plain(app, offer),
                };
                let kept = picture
                    .and_then(|data| studio::shrink(browser, &data, 720).map_err(|e| e.to_string()))
                    .ok()
                    .and_then(|data| {
                        let to = content::cover(home, offer)?;
                        std::fs::create_dir_all(home).ok()?;
                        std::fs::write(to, data).ok()
                    });
                match kept {
                    Some(()) => on_cover(app, offer, |c| c.at = clock().0),
                    None => plain(app, offer),
                }
            });
        }
    });
}
fn plain(app: &AppHandle, offer: &str) {
    on_cover(app, offer, |c| c.back = Back::Words)
}
fn on_cover(app: &AppHandle, offer: &str, f: impl FnOnce(&mut buddy::content::Cover)) {
    let _ = access(app, |rt| {
        let mut all = rt
            .store
            .folders
            .iter_mut()
            .flat_map(|f| &mut f.content.offers);
        if let Some(o) = all.find(|o| o.id == offer) {
            f(&mut o.cover);
            persist(rt)
        }
        Ok(())
    });
    told(app)
}
/// Files of pieces and proposals that are gone go too.
pub fn sweep(app: &AppHandle) {
    let shell = app.state::<Shell>();
    if shell.smoke || shell.memory {
        return;
    }
    let Ok(home) = content::home() else { return };
    let _ = access(app, |rt| {
        if rt.vault.is_some() {
            content::sweep(&home, &rt.store)
        }
        Ok(())
    });
}
/// Everything, with the rest of what is stored.
pub fn forget() {
    if let Ok(home) = content::home() {
        let _ = std::fs::remove_dir_all(home);
    }
}

// ---- showing and handing over ------------------------------------------------------------

/// The one file an address is about. Nothing but what was made can be asked
/// for, and only by a window of the app itself.
fn asked_for(app: &AppHandle, path: &str) -> Option<PathBuf> {
    let home = content::home().ok()?;
    let path = path.trim_start_matches('/');
    let Some((id, name)) = path.split_once('/') else {
        return content::cover(&home, path.strip_suffix(".jpg")?);
    };
    let at = content::folder(&home, id)?;
    let known = access(app, |rt| Ok(content::find(&rt.store, id).is_ok())).unwrap_or(false);
    let number = name
        .strip_suffix(".jpg")
        .is_some_and(|n| matches!(n.parse::<u8>(), Ok(1..=10)));
    let made = number || matches!(name, "video.mp4" | "cover.jpg");
    match (known, made) {
        (true, true) => Some(at.join("made").join(name)),
        (true, false) if name == content::LOOK => Some(at.join(name)),
        _ => None,
    }
}
pub fn serve(
    app: &AppHandle,
    window: &str,
    request: &tauri::http::Request<Vec<u8>>,
) -> tauri::http::Response<Vec<u8>> {
    let none = || {
        tauri::http::Response::builder()
            .status(404)
            .body(Vec::new())
            .unwrap_or_default()
    };
    let file = (request.method() == "GET" && matches!(window, "main" | "pop"))
        .then(|| asked_for(app, request.uri().path()))
        .flatten();
    let Some((file, data)) = file.and_then(|f| std::fs::read(&f).ok().map(|d| (f, d))) else {
        return none();
    };
    let all = data.len();
    let range = request
        .headers()
        .get("range")
        .and_then(|r| r.to_str().ok())
        .and_then(|r| part(r, all));
    let kind = if file.extension().is_some_and(|e| e == "mp4") {
        "video/mp4"
    } else {
        "image/jpeg"
    };
    let mut answer = tauri::http::Response::builder()
        .header("Content-Type", kind)
        .header("Accept-Ranges", "bytes")
        .header("X-Content-Type-Options", "nosniff")
        .header("Cache-Control", "no-store");
    let body = match range {
        Some((from, to)) => {
            answer = answer
                .status(206)
                .header("Content-Range", format!("bytes {from}-{to}/{all}"));
            data[from..=to].to_vec()
        }
        None => data,
    };
    answer
        .header("Content-Length", body.len())
        .body(body)
        .unwrap_or_else(|_| none())
}
/// The first and last byte a player asked for.
fn part(range: &str, all: usize) -> Option<(usize, usize)> {
    let (from, to) = range.strip_prefix("bytes=")?.split_once('-')?;
    let last = all.checked_sub(1)?;
    let (from, to) = match (from.trim(), to.trim()) {
        ("", n) => (all.saturating_sub(n.parse().ok()?), last),
        (n, "") => (n.parse().ok()?, last),
        (n, m) => (n.parse().ok()?, m.parse::<usize>().ok()?.min(last)),
    };
    (from <= to).then_some((from, to))
}
/// Hands the files to the person, to post them somewhere by hand.
async fn save(app: &AppHandle, id: &str) -> Result<bool> {
    let home = content::home().map_err(|_| tr("Couldn't find your user folder."))?;
    let (piece, name) = access(app, |rt| {
        let (f, p) =
            content::find(&rt.store, id).map_err(|_| tr("That piece is no longer here."))?;
        Ok((p.clone(), f.name.clone()))
    })?;
    let at = content::folder(&home, id).ok_or(tr("That piece is no longer here."))?;
    let files = content::files(&at, &piece);
    let failed = |_| {
        handled(Operation::SaveFile);
        tr("Couldn't save the file.").to_owned()
    };
    let safe: String = format!("{name} {}", piece.title)
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    match files.as_slice() {
        [] => Err(tr("The file is no longer here. Have it made again.").into()),
        [one] => {
            let extension = one
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("jpg")
                .to_owned();
            let data = std::fs::read(one).map_err(failed)?;
            save_as(
                &format!("{safe}.{extension}"),
                &extension.to_uppercase(),
                &extension,
                data,
            )
            .await
        }
        many => {
            let Some(folder) = rfd::AsyncFileDialog::new().pick_folder().await else {
                return Ok(false);
            };
            for (n, file) in many.iter().enumerate() {
                let to = folder.path().join(format!("{safe}-{}.jpg", n + 1));
                std::fs::copy(file, to).map_err(failed)?;
            }
            Ok(true)
        }
    }
}

// ---- what a window asks for --------------------------------------------------------------

/// What the person pressed. Nothing when it is not about a piece.
pub async fn act(
    app: &AppHandle,
    operation: &str,
    value: Option<&str>,
) -> Option<Result<serde_json::Value>> {
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct One {
        /// The product.
        #[serde(default)]
        id: u64,
        #[serde(default)]
        offer: String,
        #[serde(default)]
        piece: String,
        #[serde(default)]
        text: String,
    }
    if !matches!(
        operation,
        "contentMake" | "contentWish" | "contentStop" | "contentSave" | "contentDrop"
    ) {
        return None;
    }
    let one: One = match asked(value, 4_000) {
        Ok(one) => one,
        Err(why) => return Some(Err(why)),
    };
    let store = |change: Change| {
        access(app, |rt| {
            let home = rt.home.clone();
            let id = one.id;
            rt.store
                .act(Action::Content { id, change }, clock().0, &home)?;
            persist(rt);
            Ok(())
        })
    };
    let done = match operation {
        // Picks a proposal and has it made, or goes on with a piece.
        "contentMake" => {
            let id = if one.offer.is_empty() {
                Ok(Some(one.piece.clone()))
            } else {
                store(Change::Pick {
                    offer: one.offer.clone(),
                })
                .and_then(|()| {
                    access(app, |rt| {
                        let f = rt.store.folders.iter().find(|f| f.id == one.id);
                        Ok(f.and_then(|f| {
                            let o = f.content.offers.iter().find(|o| o.id == one.offer)?;
                            // A text needs nothing made.
                            f.content.piece(&o.piece).map(|p| p.id.clone())
                        }))
                    })
                })
            };
            match id {
                Ok(Some(id)) => make(app, &id).map(|()| id.into()),
                Ok(None) => Ok(serde_json::Value::Null),
                Err(why) => Err(why),
            }
        }
        "contentWish" => store(Change::Wish {
            piece: one.piece.clone(),
            text: one.text.clone(),
        })
        .and_then(|()| make(app, &one.piece))
        .map(|()| serde_json::Value::Null),
        "contentStop" => stop(app, &one.piece).map(|()| serde_json::Value::Null),
        "contentDrop" => stop(app, &one.piece)
            .and_then(|()| {
                store(Change::Drop {
                    piece: one.piece.clone(),
                })
            })
            .map(|()| {
                sweep(app);
                serde_json::Value::Null
            }),
        _ => save(app, &one.piece).await.map(Into::into),
    };
    told(app);
    status_now(app);
    Some(done)
}

#[cfg(test)]
mod tests {
    use super::part;

    #[test]
    fn a_player_gets_the_part_it_asks_for() {
        for (range, got) in [
            ("bytes=0-1", Some((0, 1))),
            ("bytes=0-", Some((0, 99))),
            ("bytes=40-400", Some((40, 99))),
            ("bytes=-10", Some((90, 99))),
            ("bytes=100-", None),
            ("bytes=9-3", None),
            ("items=0-1", None),
        ] {
            assert_eq!(part(range, 100), got, "{range}")
        }
        assert_eq!(part("bytes=0-", 0), None);
    }
}
