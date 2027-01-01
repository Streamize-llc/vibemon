//! Finished pieces on their way out of this computer: to the networks, after
//! the person approved the words, the account and the time of each, and to
//! their own phone, for the products that sync. What they decided on the phone
//! comes back the same way.
use super::{access, clock, content, online, persist, Shell, REFRESH};
use buddy::{
    carry::{File as Kept, Files, Told},
    content::{Medium, Numbers, Piece, Stage},
    i18n::{tr, trf},
};
use crew_core::{require, Result};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicI64, Ordering},
        Mutex,
    },
    time::Duration,
};
use tauri::{AppHandle, Emitter, Manager};
use vibemon_desktop::{
    account::Failure,
    browser, content as made,
    social::{own_post, Api, Channel, File, Post, Publish, Shown},
};

/// Rows go up when they change, and at least this often.
const EVERY: i64 = 300;
/// How long to wait after one that failed, and after finding that the service
/// does not take them.
const AGAIN: i64 = 60;
const ASK: i64 = 3600;
/// Files that go up in one turn, so that a turn has an end.
const TURN: usize = 6;
/// A post with files takes its time at the network. It is asked about this
/// often, for so many times; after that the usual look at the posts goes on.
const LOOK: Duration = Duration::from_secs(8);
const LOOKS: usize = 40;

#[derive(Default)]
pub struct Carry {
    sent: Mutex<String>,
    at: AtomicI64,
    hold: AtomicI64,
    busy: AtomicBool,
    /// When the posts were last asked about.
    read: AtomicI64,
    /// Files by where they are and when they were made, so that none is read
    /// again only to learn its name.
    known: Mutex<HashMap<(PathBuf, i64), File>>,
}
fn carry(app: &AppHandle) -> &Carry {
    &app.state::<Shell>().inner().carry
}

// ---- files ----------------------------------------------------------------------

fn about(app: &AppHandle, path: &Path) -> Option<File> {
    let meta = std::fs::metadata(path).ok()?;
    let stamp = meta.modified().ok()?.duration_since(std::time::UNIX_EPOCH);
    let key = (path.to_owned(), stamp.ok()?.as_millis() as i64);
    if let Some(f) = carry(app).known.lock().ok()?.get(&key) {
        return Some(f.clone());
    }
    let file = File::of(path, &std::fs::read(path).ok()?)?;
    let mut known = carry(app).known.lock().ok()?;
    known.retain(|(p, _), _| p != path && p.exists());
    known.insert(key, file.clone());
    Some(file)
}
/// What is on the disk of a proposal or a piece, with where each lies.
fn on_disk(app: &AppHandle, home: &Path, id: &str, piece: Option<&Piece>) -> (Files, Vec<PathBuf>) {
    let keep = |f: &File| Kept {
        sha256: f.sha256.clone(),
        size: f.size,
        kind: f.kind,
    };
    let Some(at) = made::folder(home, id) else {
        return Default::default();
    };
    let cover = match piece {
        None => made::cover(home, id),
        Some(p) if p.medium == Medium::Video => Some(at.join("made").join("cover.jpg")),
        Some(_) => Some(at.join("made").join("1.jpg")),
    };
    let mut paths = Vec::new();
    let mut of = |path: PathBuf| {
        let f = about(app, &path)?;
        paths.push(path);
        Some(keep(&f))
    };
    let files = Files {
        cover: cover.and_then(&mut of),
        all: piece
            .map(|p| made::files(&at, p))
            .unwrap_or_default()
            .into_iter()
            .filter_map(&mut of)
            .collect(),
    };
    (files, paths)
}

// ---- to the networks ----------------------------------------------------------------

/// The name of a piece and a place while it is on its way, as the screens know
/// it.
fn sending(piece: &str, channel: Channel) -> String {
    format!("piece:{piece}:{}", channel.name())
}

/// Posts a finished piece the person approved: these words, these files, this
/// account, now or at the time they picked.
fn post(app: &AppHandle, value: Option<&str>) -> Result<()> {
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Ask {
        piece: String,
        place: String,
        /// The file and the words that were on the screen.
        version: u32,
        text: String,
        /// The account it was approved for.
        handle: String,
        approved: bool,
        #[serde(default)]
        at: i64,
    }
    require(
        !app.state::<Shell>().smoke,
        tr("The sample doesn't connect to an account, X or Threads."),
    )?;
    let ask: Ask = super::asked(value, 4_000)?;
    require(ask.approved, tr("Review the post first."))?;
    let channel = Channel::parse(&ask.place)
        .filter(|c| *c != Channel::X)
        .ok_or(tr("Choose where to post."))?;
    let home = made::home().map_err(|_| tr("Couldn't find your user folder."))?;
    let piece = access(app, |rt| {
        made::find(&rt.store, &ask.piece)
            .map(|(_, p)| p.clone())
            .map_err(|_| tr("That piece is no longer here.").into())
    })?;
    require(
        matches!(piece.stage, Stage::Ready | Stage::Posted) && piece.made.at > 0,
        tr("It isn't finished yet."),
    )?;
    require(
        piece.made.version == ask.version && piece.caption == ask.text,
        tr("The post changed. Check it again before posting."),
    )?;
    if let Some(problem) = buddy::rules::problem(&piece.caption, channel.slot()) {
        return Err(problem.into());
    }
    require(
        !piece.out.iter().any(|o| o.place == ask.place),
        tr("It's posted there already."),
    )?;
    let (now, _) = clock();
    require(
        ask.at == 0 || (ask.at > now + 60 && ask.at < now + 60 * 86_400),
        tr("Pick a time within the next 60 days."),
    )?;
    let view = online::view(app);
    let account = view.accounts.iter().find(|a| a.channel == channel);
    let account = account
        .filter(|a| a.state == "linked")
        .ok_or(tr("Connect the account first."))?;
    require(
        account.media,
        tr("This account doesn't take videos and pictures from here yet."),
    )?;
    require(
        account.handle == ask.handle,
        tr("The post changed. Check it again before posting."),
    )?;
    require(view.sending.is_empty(), tr("Try again in a moment."))?;
    let at = made::folder(&home, &piece.id).ok_or(tr("That piece is no longer here."))?;
    let paths = made::files(&at, &piece);
    require(
        !paths.is_empty(),
        tr("The file is no longer here. Have it made again."),
    )?;
    let mut files = Vec::new();
    for path in &paths {
        let data = std::fs::read(path)
            .map_err(|_| tr("The file is no longer here. Have it made again."))?;
        let file = File::of(path, &data).ok_or(tr(
            "The file is too large to post from here. Save it and post it yourself.",
        ))?;
        files.push((file, data))
    }
    // What the picture says in words is public too.
    let alt = match buddy::rules::problem(&piece.alt, channel.slot()) {
        None => piece.alt.chars().take(300).collect(),
        Some(_) => String::new(),
    };
    let mut new = Publish::new(
        channel,
        &piece.caption,
        &format!("piece:{}", piece.id),
        (ask.at > 0).then_some(ask.at),
    );
    new.files = files
        .iter()
        .map(|(f, _)| Shown {
            sha256: f.sha256.clone(),
            alt: alt.clone(),
        })
        .collect();
    let mut key = Sha256::new();
    for part in [
        new.draft_ref.as_str(),
        channel.name(),
        &new.text,
        &ask.handle,
    ] {
        key.update(part);
        key.update([0])
    }
    key.update(ask.at.to_le_bytes());
    for f in &new.files {
        key.update(&f.sha256)
    }
    let new = online::same(app, hex::encode(key.finalize()), new)?;
    online::changed(app, |v| v.sending = sending(&ask.piece, channel));
    online::later(app, move |app, api, device| {
        for (file, data) in &files {
            api.file(device, file, data)?
        }
        let done = api.publish(&new)?;
        online::forget(app, &new.request_id);
        let id = done.id.clone();
        let going = open(&done);
        online::changed(app, |v| {
            v.sending.clear();
            v.message = match done.state.as_str() {
                "scheduled" => tr("Scheduled.").into(),
                _ if !done.counts() => {
                    tr("It wasn't posted. The reason is next to the place.").into()
                }
                "published" => trf("Posted on {place}.", &[("place", name(channel))]),
                _ => trf(
                    "On its way to {place}. It takes a minute or two.",
                    &[("place", name(channel))],
                ),
            };
            v.posts.retain(|p| p.id != done.id);
            v.posts.insert(0, done);
        });
        online::refresh_lists(app, api)?;
        for _ in 0..if going { LOOKS } else { 0 } {
            std::thread::sleep(LOOK);
            if app.state::<Shell>().exiting.load(Ordering::Acquire) {
                break;
            }
            // One question that got no answer does not end it.
            let _ = online::refresh_lists(app, api);
            let now = online::view(app).posts;
            let Some(p) = now.iter().find(|p| p.id == id).filter(|p| !open(p)) else {
                continue;
            };
            online::changed(app, |v| {
                v.message = if p.counts() {
                    trf("Posted on {place}.", &[("place", name(channel))])
                } else {
                    tr("It wasn't posted. The reason is next to the place.").into()
                }
            });
            break;
        }
        Ok(())
    });
    Ok(())
}
fn name(channel: Channel) -> &'static str {
    match channel {
        Channel::X => "X",
        Channel::Threads => "Threads",
        Channel::Instagram => "Instagram",
    }
}
/// Not out yet, and not refused either.
fn open(p: &Post) -> bool {
    matches!(p.state.as_str(), "queued" | "publishing")
}
/// The pieces among the posts that are out, with their newest numbers.
pub(super) fn heard(posts: &[Post]) -> Vec<Told> {
    posts
        .iter()
        .filter(|p| p.state == "published")
        .filter_map(|p| {
            let piece = p.draft_ref.strip_prefix("piece:")?;
            let numbers = p.results.iter().max_by_key(|r| r.day).map(|r| {
                let of = |key: &str| r.values.get(key).copied().unwrap_or(0);
                Numbers {
                    at: r.checked_at,
                    views: of("views"),
                    reach: of("reach"),
                    likes: of("likes"),
                    replies: of("replies"),
                    // Every way somebody passed it on.
                    shares: of("shares") + of("reposts") + of("quotes"),
                }
            });
            Some(Told {
                piece: piece.into(),
                place: p.channel.name(),
                post: p.id.clone(),
                url: p.url.clone(),
                at: p.published_at,
                numbers,
            })
        })
        .collect()
}
/// What the service said about the posts, for the pieces among them.
pub(super) fn told(app: &AppHandle, posts: &[Post]) {
    carry(app).read.store(clock().0, Ordering::Release);
    let all = heard(posts);
    let new = access(app, |rt| {
        let new = rt.store.told(&all, clock().0);
        if new {
            persist(rt)
        }
        Ok(new)
    });
    if new == Ok(true) {
        let _ = app.emit(REFRESH, "content");
    }
}
/// Whether the posts are to be asked about now: one is on its way, a first
/// reading is there by now, or a piece may have been posted from the phone.
pub(super) fn ask_again(app: &AppHandle) -> bool {
    let now = clock().0;
    let waits = |p: &Post| {
        let due = p.state == "scheduled" && p.scheduled_at <= now;
        p.draft_ref.starts_with("piece:") && (open(p) || due)
    };
    if online::view_kept(app).iter().any(waits) {
        return true;
    }
    now - carry(app).read.load(Ordering::Acquire) > ASK
        && access(app, |rt| {
            let mut pieces = rt.store.folders.iter().flat_map(|f| &f.content.pieces);
            Ok(rt.store.reading_due(now) || pieces.any(|p| p.stage == Stage::Ready))
        })
        .unwrap_or(false)
}

pub fn act(
    app: &AppHandle,
    operation: &str,
    value: Option<&str>,
) -> Option<Result<serde_json::Value>> {
    let done = match operation {
        "contentPost" => post(app, value),
        "contentSee" => see(app, value),
        _ => return None,
    };
    Some(done.map(|()| serde_json::Value::Null))
}
/// Opens what the person posted, to read and answer what people wrote there.
fn see(app: &AppHandle, value: Option<&str>) -> Result<()> {
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct One {
        piece: String,
        place: String,
    }
    require(
        !app.state::<Shell>().smoke,
        tr("The sample doesn't open the browser."),
    )?;
    let one: One = super::asked(value, 400)?;
    let url = access(app, |rt| {
        let mut pieces = rt.store.folders.iter().flat_map(|f| &f.content.pieces);
        let piece = pieces.find(|p| p.id == one.piece);
        let out = piece.and_then(|p| p.out.iter().find(|o| o.place == one.place));
        Ok(out.map(|o| o.url.clone()))
    })?;
    let url = url.and_then(|url| own_post(&one.place, &url));
    browser::open_account(&url.ok_or(tr("That address can't be opened."))?)
        .map_err(|_| tr("Couldn't open the browser."))?;
    Ok(())
}

// ---- to the phone ----------------------------------------------------------------------

/// Hands over this week's proposals and the pieces when they changed or every
/// few minutes, with the files the service asks for, and takes what was decided
/// on the phone. Only products that sync leave this computer. `heard` says that
/// something waits there.
pub(super) fn tick(app: &AppHandle, heard: bool) {
    let c = carry(app);
    if clock().0 < c.hold.load(Ordering::Acquire) || c.busy.swap(true, Ordering::AcqRel) {
        return;
    }
    // A film takes a while on a slow line, and nothing else waits for it.
    let app = app.clone();
    std::thread::spawn(move || {
        turn(&app, heard);
        carry(&app).busy.store(false, Ordering::Release)
    });
}
fn turn(app: &AppHandle, heard: bool) {
    let c = carry(app);
    let now = clock().0;
    let Ok(home) = made::home() else { return };
    let mut places: HashMap<String, PathBuf> = HashMap::new();
    let Ok((store, done)) = access(app, |rt| Ok((rt.store.clone(), rt.store.decided.clone())))
    else {
        return;
    };
    let mut upload = store.carry(now, &mut |id, piece| {
        let (files, paths) = on_disk(app, &home, id, piece);
        let all = files.cover.iter().chain(&files.all);
        places.extend(all.map(|f| f.sha256.clone()).zip(paths));
        files
    });
    drop(store);
    let Ok(bytes) = serde_json::to_vec(&upload.contents) else {
        return;
    };
    let hash = hex::encode(Sha256::digest(&bytes));
    let same = c.sent.lock().map(|h| *h == hash).unwrap_or(false);
    if same && !heard && done.is_empty() && now - c.at.load(Ordering::Acquire) < EVERY {
        return;
    }
    // Nothing was there and nothing is: the service need not know.
    let first = c.sent.lock().map(|h| h.is_empty()).unwrap_or(true);
    if first && upload.contents.is_empty() && done.is_empty() && !heard {
        return;
    }
    upload.done = done;
    let outcome = online::with_api(app, |api, device| -> std::result::Result<_, Failure> {
        let Some((need, marks)) = api.contents(device, &upload)? else {
            return Ok(None);
        };
        let whole = give(api, device, &need, &places);
        Ok(Some((marks, whole)))
    });
    match outcome {
        Ok(Some((marks, whole))) => {
            if let Ok(mut h) = c.sent.lock() {
                // With a file missing there, the next turn goes on with it.
                *h = if whole { hash } else { "part".into() }
            }
            c.at.store(now, Ordering::Release);
            let taken = access(app, |rt| {
                rt.store.undecide(&upload.done);
                let taken = rt.store.decide(&marks, clock().0);
                if taken.0 || !upload.done.is_empty() {
                    persist(rt)
                }
                Ok(taken)
            });
            if let Ok((true, make)) = taken {
                let _ = app.emit(REFRESH, "content");
                for id in make {
                    content::from_phone(app, &id)
                }
            }
        }
        Ok(None) => c.hold.store(now + ASK, Ordering::Release),
        Err(_) => c.hold.store(now + AGAIN, Ordering::Release),
    }
}
/// True when the service has everything it asked for.
fn give(api: &Api, device: &str, need: &[String], places: &HashMap<String, PathBuf>) -> bool {
    let mut left = need.len();
    for (path, sha) in need
        .iter()
        .filter_map(|s| Some((places.get(s)?, s)))
        .take(TURN)
    {
        let Ok(data) = std::fs::read(path) else {
            continue;
        };
        // Made again meanwhile, it is another file.
        let Some(file) = File::of(path, &data).filter(|f| f.sha256 == *sha) else {
            continue;
        };
        match api.file(device, &file, &data) {
            Ok(()) => left -= 1,
            Err(_) => break,
        }
    }
    left == 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use vibemon_desktop::social::Reading;

    #[test]
    fn only_a_piece_that_is_out_is_heard_of_with_its_newest_numbers() {
        let post = |draft: &str, state: &str| Post {
            draft_ref: draft.into(),
            id: "a1".into(),
            request_id: "r1".into(),
            channel: Channel::Instagram,
            state: state.into(),
            url: "https://www.instagram.com/reel/a/".into(),
            error: String::new(),
            scheduled_at: 0,
            published_at: 50,
            picture: false,
            results: [(1, 900), (7, 2053)]
                .map(|(day, views)| Reading {
                    day,
                    checked_at: i64::from(day) * 100,
                    values: [
                        ("views", views),
                        ("reach", 1860),
                        ("shares", 1),
                        ("reposts", 2),
                    ]
                    .map(|(k, n)| (k.to_owned(), n))
                    .into(),
                })
                .into(),
        };
        let all = heard(&[
            post("piece:0a1b2c3d", "published"),
            post("piece:0a1b2c3d", "publishing"),
            post("12:1:idea", "published"),
        ]);
        assert_eq!(all.len(), 1);
        let n = all[0].numbers.unwrap();
        assert_eq!((n.at, n.views, n.reach, n.shares), (700, 2053, 1860, 3));
        assert_eq!((all[0].place, all[0].at), ("instagram", 50));
    }
}
