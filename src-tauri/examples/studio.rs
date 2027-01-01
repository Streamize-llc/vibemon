//! Live check of making a piece: `studio <claude|codex> <folder> <offer.json>`
//! has the person's own tool make one proposal from beginning to end, with the
//! same words, tools and engine as the app and without a window. What the tool
//! asked and what it was told go to standard output, the pictures it saw and
//! the finished files into the folder named by `VIBEMON_TRIAL`, which has to be
//! a short path: a socket lies in it. `VIBEMON_ABOUT` introduces the product,
//! `VIBEMON_SITE` is where it opens, `VIBEMON_ACCOUNT` the folder of the
//! account. The folder of the product has to be one the tool trusts already.
use base64::{engine::general_purpose::STANDARD, Engine};
use buddy::{
    content::{Change, Stage},
    picks::Ask,
    state, Action, Store,
};
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc, Arc, Mutex,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use vibemon_desktop::{
    content::{self, begin, paint},
    picks,
    workshop::{self, Answer, Call},
    writer::{self, Writer},
};

const WAIT: Duration = Duration::from_secs(46);
fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_secs() as i64
}
struct Host {
    store: Mutex<Store>,
    pieces: PathBuf,
    shown: PathBuf,
    browser: PathBuf,
    codex: Option<PathBuf>,
    user: String,
    /// What is under way, and what went wrong while nobody waited.
    under: Mutex<Vec<String>>,
    late: Mutex<Vec<(String, Answer)>>,
    calls: AtomicUsize,
    started: Instant,
}
impl Host {
    fn aside(
        self: &Arc<Self>,
        key: String,
        work: impl FnOnce(&Host) -> Answer + Send + 'static,
    ) -> Answer {
        self.under.lock().unwrap().push(key.clone());
        let (send, hear) = mpsc::sync_channel(1);
        let host = self.clone();
        std::thread::spawn(move || {
            let said = work(&host);
            host.under.lock().unwrap().retain(|k| *k != key);
            if let Err(mpsc::TrySendError::Disconnected(said)) = send.try_send(said) {
                if said.failed {
                    host.late.lock().unwrap().push((key, said))
                }
            }
        });
        hear.recv_timeout(WAIT).unwrap_or_else(|_| {
            Answer::says("It is still being worked on. Look again in half a minute.")
        })
    }
    fn answer(self: &Arc<Self>, call: Call) -> Result<Answer, Answer> {
        if call.tool == "content_guide" {
            return Ok(content::guide(call.args));
        }
        if call.tool == "content_open" {
            let store = self.store.lock().unwrap();
            return Ok(content::open(
                &store,
                &self.pieces,
                call.args,
                &call.place,
                now(),
                540,
            ));
        }
        let id = content::about(&call.args).to_owned();
        let (folder, piece) = {
            let mut store = self.store.lock().unwrap();
            content::find(&store, &id)?;
            content::heard(&mut store, &id, &call.client, now());
            content::story(
                &mut store,
                &id,
                call.args["story"].as_str().unwrap_or_default(),
                &self.user,
            );
            let (f, p) = content::find(&store, &id)?;
            (f.clone(), p.clone())
        };
        let at = content::folder(&self.pieces, &id).ok_or_else(|| Answer::fails("No such id."))?;
        let name = call.args["name"].as_str().unwrap_or_default().to_owned();
        let key = format!("{id}/{name}");
        let busy = || self.under.lock().unwrap().contains(&key);
        let late = || {
            let mut late = self.late.lock().unwrap();
            let n = late.iter().position(|(k, _)| *k == key)?;
            Some(late.remove(n).1)
        };
        match call.tool.as_str() {
            "content_film" => {
                let f: content::Filming = workshop::read(call.args.clone())?;
                if call.args["address"].as_str().unwrap_or_default().is_empty() {
                    let until = Instant::now() + WAIT;
                    while busy() && Instant::now() < until {
                        std::thread::sleep(Duration::from_millis(300))
                    }
                    if let Some(why) = late() {
                        return Ok(why);
                    }
                }
                Ok(self.aside(key, move |h| content::film(&h.browser, &at, &f)))
            }
            "content_add" => {
                let a: content::Adding = workshop::read(call.args)?;
                Ok(self.aside(key, move |h| {
                    content::add(&h.browser, &at, &a).map_or_else(|why| why, |(_, said)| said)
                }))
            }
            "content_paint" => {
                let p: content::Painting = workshop::read(call.args)?;
                let wish = content::painting(&at, &p)?;
                let program = self
                    .codex
                    .clone()
                    .ok_or_else(|| Answer::fails("There is no Codex on this computer."))?;
                let host = self.clone();
                host.under.lock().unwrap().push(key.clone());
                std::thread::spawn(move || {
                    let done = paint::paint(&program, None, &wish).and_then(|data| {
                        content::give(&at, &name, &data).map_err(|e| e.to_string())
                    });
                    host.under.lock().unwrap().retain(|k| *k != key);
                    if let Err(why) = done {
                        host.late.lock().unwrap().push((key, Answer::fails(why)))
                    }
                });
                Ok(Answer::says("It is being drawn and takes about a minute. Go on with something else. Look at it with content_film, this id and its name alone."))
            }
            "content_draw" => {
                let d: content::Drawing = workshop::read(call.args)?;
                let (page, moment) = content::drawing(&at, piece.medium, &d)?;
                Ok(self.aside(key, move |h| {
                    content::draw(&h.browser, &at, page, moment, |texts, proofs| {
                        let open = folder.unproved(&piece, texts, proofs);
                        open.into_iter().map(str::to_owned).collect()
                    })
                }))
            }
            _ => {
                let f: content::Finishing = workshop::read(call.args)?;
                let end = content::ending(&folder, &piece, &at, &f, &self.user)?;
                Ok(self.aside(
                    key,
                    move |h| match content::make(&h.browser, &at, &end.page, &|_| true) {
                        Ok(made) => {
                            content::done(&mut h.store.lock().unwrap(), &id, made, end, now());
                            Answer::says(
                                "The file is there and waits for the person in VibeMon. You are done.",
                            )
                        }
                        Err(why) => Answer::fails(why),
                    },
                ))
            }
        }
    }
    /// Answers, and writes down what was asked and said.
    fn hear(self: &Arc<Self>, call: Call) -> Answer {
        let n = self.calls.fetch_add(1, Ordering::SeqCst) + 1;
        let asked = call.args.to_string();
        let tool = call.tool.clone();
        let at = self.started.elapsed().as_secs();
        fs::write(self.shown.join(format!("{n:02}-{tool}.json")), &asked).ok();
        let said = self.answer(call).unwrap_or_else(|why| why);
        println!(
            "\n[{n:02}] {at} s · {tool} · {} s\n  asked: {}\n  {}: {}",
            self.started.elapsed().as_secs() - at,
            asked.chars().take(700).collect::<String>(),
            if said.failed { "REFUSED" } else { "said" },
            said.text.chars().take(900).collect::<String>(),
        );
        for (i, p) in said.pictures.iter().enumerate() {
            let ending = if p.starts_with("/9j/") { "jpg" } else { "png" };
            if let Ok(data) = STANDARD.decode(p) {
                fs::write(self.shown.join(format!("{n:02}-{i}.{ending}")), data).ok();
            }
        }
        said
    }
}

/// The helper looks for the app below the home folder, so it gets another one.
fn helper(home: &Path) -> PathBuf {
    let me = std::env::current_exe().expect("program");
    let file = home.join("helper.sh");
    let text = format!(
        "#!/bin/sh\nHOME='{}' exec '{}' \"$@\"\n",
        home.display(),
        me.display()
    );
    fs::write(&file, text).expect("helper");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).expect("helper");
    }
    file
}
fn main() {
    if let Some(code) = workshop::cli() {
        std::process::exit(code)
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [tool, folder, offer] = args.as_slice() else {
        panic!("studio <claude|codex> <folder> <offer.json>")
    };
    let tool = match tool.as_str() {
        "codex" => Writer::Codex,
        _ => Writer::Claude,
    };
    let user = std::env::var("HOME").expect("HOME");
    let path = std::env::var("PATH").ok();
    let find = |w| writer::find(w, Path::new(&user), path.as_deref());
    let account = std::env::var_os("VIBEMON_ACCOUNT").map(PathBuf::from);
    buddy::i18n::set(buddy::i18n::Lang::Ko);
    let trial = PathBuf::from(std::env::var_os("VIBEMON_TRIAL").expect("VIBEMON_TRIAL"));
    let base = trial.join("Library/Application Support/com.vibemon.crew/buddy");
    let shown = trial.join("shown");
    fs::create_dir_all(&shown).expect("folder");

    let mut store = Store {
        setup: state::DONE,
        engine: 1,
        ..Store::default()
    };
    let id = store.add(folder, &user);
    store.folders[0].posts = true;
    store.folders[0].promo.site = std::env::var("VIBEMON_SITE").unwrap_or_default();
    store.folders[0].about = std::env::var("VIBEMON_ABOUT").unwrap_or_default();
    let raw: Value =
        serde_json::from_str(&fs::read_to_string(offer).expect("offer")).expect("offer");
    let reply = picks::read(json!({"offers": [raw], "products": [], "none": ""})).expect("offer");
    let brief = store.brief(now(), Ask::One(id));
    let kept = store.take_week(&brief, &reply, now(), &user);
    let (_, offer) = kept.first().expect("the proposal was set aside").clone();
    let pick = Change::Pick { offer };
    store
        .act(Action::Content { id, change: pick }, now(), &user)
        .expect("pick");
    let piece = store.folders[0].content.pieces[0].clone();

    let host = Arc::new(Host {
        store: Mutex::new(store),
        pieces: base.join("pieces"),
        shown,
        browser: vibemon_studio::find(Path::new(&user)).expect("a browser"),
        codex: find(Writer::Codex),
        user: user.clone(),
        under: Mutex::default(),
        late: Mutex::default(),
        calls: AtomicUsize::new(0),
        started: Instant::now(),
    });
    let (theirs, dir) = (host.clone(), base.join("maker"));
    std::thread::spawn(move || {
        crew_platform::serve_wide(&dir, move |raw| {
            let call: Call = serde_json::from_slice(raw).ok()?;
            serde_json::to_vec(&theirs.hear(call)).ok()
        })
        .expect("the place to talk")
    });
    let order = begin::Order {
        tool,
        program: find(tool).expect("the tool"),
        dir: account.clone(),
        at: folder.into(),
        binary: helper(&trial),
        config: host.pieces.join(&piece.id).join("tool.json"),
        piece: piece.id.clone(),
        title: piece.title.clone(),
    };
    let mut begun = begin::begin(&order).unwrap_or_else(|why| panic!("{why}"));
    println!("{} · {} · session {}", piece.id, piece.title, begun.job);
    let most = std::env::var("VIBEMON_MINUTES")
        .ok()
        .and_then(|m| m.parse().ok());
    let until = Duration::from_secs(60 * most.unwrap_or(25));
    while host.started.elapsed() < until {
        std::thread::sleep(Duration::from_secs(1));
        let store = host.store.lock().unwrap();
        let p = store.folders[0].content.piece(&piece.id).expect("piece");
        if p.stage == Stage::Ready {
            println!(
                "\nREADY in {} s, {} calls\n{:?}\n[words] {}\n[seen] {}\n[checks] {:#?}\n[numbers] {:?}\n{}",
                host.started.elapsed().as_secs(),
                host.calls.load(Ordering::SeqCst),
                p.made,
                p.caption,
                p.alt,
                p.checks,
                p.proofs,
                host.pieces.join(&piece.id).join("made").display()
            );
            return;
        }
        drop(store);
        if let Some(Ok(Some(status))) = begun.child.as_mut().map(|c| c.try_wait()) {
            println!("\nThe tool ended with {status} before it was done.");
            std::process::exit(1)
        }
    }
    begin::stop(tool, &order.program, account.as_deref(), &begun.job);
    println!("\nNOT READY in time");
    std::process::exit(1)
}
