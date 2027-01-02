//! Isolated, offline stdin adapter used only by the browser test. It applies
//! the same state rules as the app to invented projects. The shipped webview
//! has no network, shell, or test-bridge capability.
use buddy::{
    board::{Errand, Kept, Stroke},
    i18n::Lang,
    limits::{Account, Signed},
    picks::{Ask, Piece},
    readings::{Readings, Stand},
    state::{Drawing, Spot, UpdateView, Workshop},
    Action, Live, Store,
};
use serde_json::{json, Value};
use std::io::{self, BufRead, Write};
use std::sync::{
    atomic::{AtomicI64, Ordering},
    LazyLock, Mutex,
};
use vibemon_desktop::{
    locale, maker, picks,
    sample::{self, HOME},
    workshop, writer,
};
#[path = "support/near.rs"]
mod near;
#[path = "support/social.rs"]
mod social;
#[path = "support/terminal.rs"]
mod terminal;

/// 2026-12-18 05:00 UTC, a Friday afternoon in the test's time zone.
const NOW: i64 = 1_797_570_000;
/// How long after that it is by now, as a test sets it.
static LATER: AtomicI64 = AtomicI64::new(0);
fn now() -> i64 {
    NOW + LATER.load(Ordering::Relaxed)
}
/// Minutes east of UTC.
const OFFSET: i32 = 9 * 60;

/// Who can draw, and what is being drawn, as a test sets it.
struct Stage {
    accounts: Vec<Account>,
    signing: String,
    making: String,
    draft: Drawing,
    bells: i8,
    /// A drawing stays under way until the test says it is done.
    hold: bool,
    held: Option<Value>,
    /// Reads as a computer with records of its own, so things leave for the
    /// phone, and what left last.
    real: bool,
    carried: Value,
    /// What a coding tool drew last, and what the window saw in it.
    drawn: Option<workshop::Drawn>,
    proof: Option<workshop::Proof>,
    /// What is read only for a page that asks was not read yet.
    unread: bool,
}
fn stage() -> Stage {
    let account = |id: &str, tool: &str, who: &str, plan: &str, left, resets| Account {
        id: id.into(),
        tool: tool.into(),
        who: who.into(),
        plan: plan.into(),
        state: Signed::In,
        left: Some(left),
        resets,
    };
    Stage {
        accounts: vec![
            account("claude", "claude", "me@example.com", "max", 62, NOW + 9_000),
            account(
                "claude-2",
                "claude",
                "team@example.com",
                "pro",
                0,
                NOW + 14_400,
            ),
            account("codex", "codex", "me@example.com", "plus", 23, NOW + 86_400),
        ],
        signing: String::new(),
        making: String::new(),
        draft: Drawing::default(),
        bells: 1,
        hold: false,
        held: None,
        real: false,
        carried: Value::Null,
        drawn: None,
        proof: None,
        unread: false,
    }
}
static STAGE: LazyLock<Mutex<Stage>> = LazyLock::new(|| Mutex::new(stage()));
fn on_stage<T>(run: impl FnOnce(&mut Stage) -> T) -> T {
    run(&mut STAGE.lock().unwrap_or_else(|e| e.into_inner()))
}

/// The app's own update as the screens see it. The test sets it directly;
/// the real checks, downloads and installs are covered by the Rust tests.
fn idle() -> UpdateView {
    UpdateView {
        phase: "off".into(),
        current: env!("CARGO_PKG_VERSION").into(),
        ..UpdateView::default()
    }
}

/// The invented projects as the app would start on a system in `lang`, or in
/// the language `VIBEMON_LANG` asks for.
fn fresh(lang: Option<Lang>) -> Store {
    let system = lang.unwrap_or_else(locale::system);
    buddy::i18n::set(system);
    let mut store = sample::store(NOW);
    store.system = system;
    store.offset = OFFSET;
    store.apply_language(NOW, HOME);
    store
}

fn facts() -> Readings {
    let mut facts = sample::facts(NOW, OFFSET);
    if on_stage(|s| s.unread) {
        facts.money.state = Stand::Reading;
        facts.money.rows.clear()
    }
    facts
}
fn report(store: &Store, update: &UpdateView) -> Value {
    json!(store.report(
        now(),
        OFFSET,
        HOME,
        Live {
            scanning: false,
            error: String::new(),
            claude: 1,
            codex: 1,
            protected: false,
            sample: on_stage(|s| !s.real),
            writers: [true, false],
            writing: 0,
            picking: false,
            update: update.clone(),
            now: vibemon_desktop::live::board(store, &sample::seats(NOW), HOME, NOW),
            limits: sample::limits(NOW),
            facts: facts(),
            making: on_stage(|s| s.making.clone()),
            draft: on_stage(|s| s.draft.clone()),
            accounts: on_stage(|s| s.accounts.clone()),
            signing: on_stage(|s| s.signing.clone()),
            bells: on_stage(|s| s.bells),
            fitting: false,
            able: [true, true],
        },
    ))
}

fn dispatch(store: &mut Store, update: &mut UpdateView, query: Value) -> Result<Value, String> {
    match query["op"].as_str() {
        Some("load") => Ok(report(store, update)),
        Some("reset") => {
            *store = fresh(query["lang"].as_str().map(Lang::from_tag));
            *update = idle();
            LATER.store(0, Ordering::Relaxed);
            on_stage(|s| *s = stage());
            social::reset();
            terminal::reset();
            Ok(report(store, update))
        }
        // Someone who never opened the content tab: no products, nothing agreed to.
        Some("newcomer") => {
            store.picks = Default::default();
            store.act(Action::Products { ids: vec![] }, NOW, HOME)?;
            Ok(report(store, update))
        }
        Some("social") => social::set(query["view"].clone()),
        // The apps as they last left for the phone, and what was changed there.
        Some("carried") => Ok(on_stage(|s| s.carried.clone())),
        Some("phone") => {
            let edits: Vec<Stroke> =
                serde_json::from_value(query["edits"].clone()).map_err(|e| e.to_string())?;
            Ok(json!(store.board.take(&edits)))
        }
        // What is under way: `hold` keeps the next drawing going, `shows`,
        // `press` and `keeps` are what the tool said it understood.
        Some("stage") => {
            let v = &query["view"];
            if let Some(later) = v["later"].as_i64() {
                LATER.store(later, Ordering::Relaxed)
            }
            // The app sets the rhythm as soon as the tool said it.
            if let Some(again) = v["again"].as_str().and_then(buddy::pace::heard) {
                store.board.pace(&on_stage(|s| s.making.clone()), &again)?
            }
            on_stage(|s| {
                let text = |k: &str| v[k].as_str().map(str::to_owned);
                if let Some(hold) = v["hold"].as_bool() {
                    s.hold = hold
                }
                if let Some(real) = v["real"].as_bool() {
                    s.real = real
                }
                if let Some(unread) = v["unread"].as_bool() {
                    s.unread = unread
                }
                if let Some(bells) = v["bells"].as_i64() {
                    s.bells = bells as i8
                }
                if let Some(signing) = text("signing") {
                    s.signing = signing
                }
                if v["accounts"] == "none" {
                    s.accounts.clear()
                }
                if v["accounts"] == "checking" {
                    for a in &mut s.accounts {
                        a.state = Signed::Checking;
                        a.who.clear()
                    }
                }
                if v["accounts"] == "out" {
                    for a in &mut s.accounts {
                        a.state = Signed::Out
                    }
                }
                if let Some(shows) = text("shows") {
                    s.draft.shows = shows
                }
                if let Some(press) = text("press") {
                    s.draft.press = press
                }
                if let Some(keeps) = text("keeps") {
                    s.draft.keeps = keeps
                }
                if let Some(instead) = text("instead") {
                    s.draft.instead = instead
                }
                if let Some(ago) = v["ago"].as_i64() {
                    s.draft.since = NOW - ago
                }
            });
            // Work that was handed over goes on.
            if let Some(state) = v["work"].as_str() {
                let facts = buddy::alerts::Facts {
                    now: NOW,
                    offset: OFFSET,
                    ..Default::default()
                };
                let open: Vec<_> = store
                    .board
                    .own
                    .iter()
                    .flat_map(|o| o.errands.iter().map(|e| (o.id.clone(), e.id.clone())))
                    .collect();
                for (own, id) in open {
                    store.board.went(&own, &id, state, "", &facts);
                }
            }
            Ok(report(store, update))
        }
        // The held drawing arrives.
        Some("drawn") => {
            if let Some(ask) = on_stage(|s| {
                s.hold = false;
                s.held.take()
            }) {
                draw(store, ask)?
            }
            Ok(report(store, update))
        }
        // Earlier invented sessions, enough for the work type screens.
        Some("history") => {
            sample::history(store, NOW);
            Ok(report(store, update))
        }
        // Three products at different points of the same week.
        Some("contents") => {
            sample::contents(store, NOW);
            Ok(report(store, update))
        }
        // For the moving picture in the README: nothing in the making yet, then
        // the piece that was picked, step by step until it is finished.
        Some("contentStep") => {
            use buddy::content::{Stage, Steps};
            let pieces = &mut store.folders[2].content.pieces;
            match query["step"].as_u64().unwrap_or(0) {
                0 => pieces.retain(|p| p.stage == Stage::Posted),
                step => {
                    let p = pieces
                        .iter_mut()
                        .find(|p| matches!(p.stage, Stage::Making | Stage::Waiting))
                        .ok_or("nothing is being made")?;
                    p.steps = Steps {
                        story: p.steps.story.clone(),
                        scenes: [4, 11, 11, 11][(step as usize - 1).min(3)],
                        looks: step.saturating_sub(2) as u16,
                        ..Steps::default()
                    };
                    if step > 4 {
                        *p = sample::finished(p.clone(), NOW)
                    }
                }
            }
            Ok(report(store, update))
        }
        Some("weeks") => {
            sample::weeks(store, NOW);
            Ok(report(store, update))
        }
        // A week of checking before shipping, after the type was confirmed.
        Some("checkedWeek") => {
            sample::checked_week(store, NOW);
            Ok(report(store, update))
        }
        // The answer a coding tool would have given to a week of work.
        Some("picked") => {
            let brief = store.brief(NOW, Ask::Week);
            let reply = picks::read(query["reply"].clone()).ok_or("답을 읽지 못했어요.")?;
            store.take_week(&brief, &reply, NOW, HOME);
            Ok(report(store, update))
        }
        Some("update") => {
            *update = serde_json::from_value(query["view"].clone())
                .map_err(|_| "업데이트 상태를 읽지 못했어요.".to_string())?;
            Ok(report(store, update))
        }
        Some("act") => {
            let mut action: Action = serde_json::from_value(query["action"].clone())
                .map_err(|_| "알 수 없는 요청이에요.".to_string())?;
            vibemon_desktop::maker::fill(&mut action);
            if update.required {
                return Err(
                    "이 버전은 더 이상 지원하지 않아요. 업데이트한 뒤에 다시 해 주세요.".into(),
                );
            }
            store.act(action, now(), HOME)?;
            Ok(report(store, update))
        }
        Some("shell") if social::OPS.contains(&query["operation"].as_str().unwrap_or_default()) => {
            if update.required
                && !["logout", "snsUnlink"]
                    .contains(&query["operation"].as_str().unwrap_or_default())
            {
                return Err(
                    "이 버전은 더 이상 지원하지 않아요. 업데이트한 뒤에 다시 해 주세요.".into(),
                );
            }
            let out = social::act(report(store, update), &query)?;
            if query["operation"] == "phoneApps" {
                let sheets = query["value"].as_str().unwrap_or_default();
                let sheets = serde_json::from_str(sheets).map_err(|e| e.to_string())?;
                let (body, pages) = vibemon_desktop::carry::pack(&store.board, sheets);
                on_stage(|s| s.carried = json!({ "body": body, "pages": pages }));
            }
            store.told(&social::heard(), NOW);
            // The app notes for the week that a post went out.
            if query["operation"] == "snsPublish" {
                let ask: Value = serde_json::from_str(query["value"].as_str().unwrap_or_default())
                    .unwrap_or_default();
                let place = ask["channel"].as_str().unwrap_or_default();
                let id = ask["project"].as_u64();
                if let Some(f) = store.folders.iter_mut().find(|f| Some(f.id) == id) {
                    let now = ask["at"].is_null();
                    if let (true, Some(post), Some(idea)) =
                        (now, social::taken(), f.at_hand().map(|i| i.id.clone()))
                    {
                        f.sent_as(&idea, place, &post, NOW);
                    }
                }
            }
            // The app lays out team boards as the service reports them.
            if query["operation"] == "team" {
                let boards = social::layouts();
                for (name, spots) in &boards {
                    store.board.lay(name, spots)
                }
                let kept: Vec<String> = boards.into_iter().map(|(name, _)| name).collect();
                store.board.keep_teams(&kept);
            }
            Ok(out)
        }
        Some("shell") => match query["operation"].as_str().unwrap_or_default() {
            // A rewrite, a post from one request and an introduction, as a
            // coding tool would answer, through the same checks as the app.
            "write" => {
                let ask: Value = serde_json::from_str(query["value"].as_str().unwrap_or_default())
                    .map_err(|_| "알 수 없는 요청이에요.".to_string())?;
                let id = ask["id"].as_u64();
                let wish = ask["wish"].as_str().unwrap_or_default();
                let view = store.report(NOW, OFFSET, HOME, Live::default());
                let p = view
                    .projects
                    .iter()
                    .find(|p| Some(p.id) == id)
                    .ok_or("프로젝트가 없어요.")?;
                let texts = [0, 1].map(|c| format!("다시 쓴 글이에요. {}", p.drafts[c].text));
                store.save_rewrite(p, &writer::evidence(p, wish), texts, NOW, HOME)?;
                Ok(Value::Null)
            }
            // Others are asked for.
            "look" => {
                let ask: Value = serde_json::from_str(query["value"].as_str().unwrap_or_default())
                    .map_err(|_| "알 수 없는 요청이에요.".to_string())?;
                let brief = store.brief(
                    NOW,
                    match ask["id"].as_u64().unwrap_or_default() {
                        0 => Ask::Week,
                        id => Ask::One(id),
                    },
                );
                store.again(NOW, OFFSET)?;
                let asks = [
                    ("둘 중 하나만 살아요", "pick"),
                    ("어디가 틀렸을까요", "find"),
                    ("만약 비가 멈추면", "whatIf"),
                ];
                let offers: Vec<Value> = asks
                    .iter()
                    .enumerate()
                    .map(|(n, (title, form))| {
                        json!({
                            "product": n % brief.products.len().max(1) + 1, "title": title,
                            "viewer": "지하철에서 게임하는 사람", "reason": "친구와 답이 갈려요",
                            "format": form, "medium": "video", "seconds": 15,
                            "source": "scene", "scene": "두 갈래 길을 함께 보여 줘요.", "from": [],
                            "back": "words", "drawing": "", "threads": "", "x": "",
                        })
                    })
                    .collect();
                let reply = picks::read(json!({"offers": offers, "products": [], "none": ""}))
                    .ok_or("답을 읽지 못했어요.")?;
                store.take_week(&brief, &reply, NOW, HOME);
                Ok(Value::Null)
            }
            // The tool begins at once and is never done here.
            "contentMake" | "contentWish" | "contentStop" | "contentDrop" | "contentSave" => {
                let ask: Value = serde_json::from_str(query["value"].as_str().unwrap_or_default())
                    .map_err(|_| "알 수 없는 요청이에요.".to_string())?;
                let id = ask["id"].as_u64().unwrap_or_default();
                let word = |key: &str| ask[key].as_str().unwrap_or_default().to_owned();
                let mut piece = word("piece");
                let change = match query["operation"].as_str().unwrap_or_default() {
                    "contentSave" => return Ok(true.into()),
                    "contentMake" if piece.is_empty() => {
                        Some(json!({"do": "pick", "offer": word("offer")}))
                    }
                    "contentMake" => None,
                    "contentWish" => {
                        Some(json!({"do": "wish", "piece": piece, "text": word("text")}))
                    }
                    "contentStop" => Some(json!({"do": "stop", "piece": piece})),
                    _ => Some(json!({"do": "drop", "piece": piece})),
                };
                if let Some(change) = change {
                    let change = serde_json::from_value(change).map_err(|e| e.to_string())?;
                    store.act(Action::Content { id, change }, NOW, HOME)?;
                }
                let f = store
                    .folders
                    .iter_mut()
                    .find(|f| f.id == id)
                    .ok_or("없어요.")?;
                if piece.is_empty() {
                    let of = f.content.offers.iter().find(|o| o.id == word("offer"));
                    piece = of.map(|o| o.piece.clone()).unwrap_or_default();
                }
                let begins = matches!(
                    query["operation"].as_str(),
                    Some("contentMake" | "contentWish")
                );
                let Some(p) = f.content.piece_mut(&piece).filter(|_| begins) else {
                    return Ok(Value::Null);
                };
                p.started(1, "sample", NOW);
                Ok(piece.into())
            }
            "answer" => {
                let ask: Value = serde_json::from_str(query["value"].as_str().unwrap_or_default())
                    .map_err(|_| "알 수 없는 요청이에요.".to_string())?;
                let again = ask["before"].as_str().is_some_and(|b| !b.is_empty());
                Ok(json!(if again {
                    "기다리는 동안 딴 일을 하게 되죠. 보통 몇 분짜리를 만드세요?"
                } else {
                    "저도 그 시간이 제일 아까웠어요. 어떤 길이를 자주 만드세요?"
                }))
            }
            "piece" => {
                let ask: Value = serde_json::from_str(query["value"].as_str().unwrap_or_default())
                    .map_err(|_| "알 수 없는 요청이에요.".to_string())?;
                let id = ask["id"].as_u64().unwrap_or_default();
                let idea = store
                    .folders
                    .iter_mut()
                    .filter(|f| f.id == id)
                    .flat_map(|f| &mut f.ideas)
                    .find(|i| Some(i.id.as_str()) == ask["idea"].as_str())
                    .ok_or("그 글이 없어요.")?;
                idea.pieces.insert(
                    ask["place"].as_str().unwrap_or_default().into(),
                    Piece {
                        title: "변환을 기다리는 시간 줄이기".into(),
                        body: "같은 장면을 두 번 바꾸고 있었어요.\n\n한 번만 바꾸게 고쳤어요."
                            .into(),
                        at: NOW,
                    },
                );
                Ok(Value::Null)
            }
            "writeFrom" => {
                let ask: Value = serde_json::from_str(query["value"].as_str().unwrap_or_default())
                    .map_err(|_| "알 수 없는 요청이에요.".to_string())?;
                let id = ask["id"].as_u64().unwrap_or_default();
                let brief = store.brief(
                    NOW,
                    Ask::Record(id, ask["source"].as_str().unwrap_or_default()),
                );
                let from: Vec<_> = brief.records.iter().map(|r| r.name.clone()).collect();
                let reply = picks::read(json!({"ideas": [{
                    "product": 1, "kind": "new", "title": "이 작업으로 쓴 글", "why": "직접 고른 작업이에요.",
                    "from": from, "threads": "고른 작업으로 쓴 글이에요.", "x": "고른 작업으로 쓴 글이에요.",
                    "picture": "",
                }], "none": ""}))
                .ok_or("답을 읽지 못했어요.")?;
                store.take_picks(&brief, reply, NOW, HOME);
                Ok(Value::Null)
            }
            "introduce" => Ok(json!({
                "about": "할 일을 적으면 알림으로 챙겨 주는 메모 앱이에요.",
                "site": "https://notes.example.com",
            })),
            // The page a closed frame draws. The app serves it from its own
            // address; the test hands the same page over directly.
            "tilePage" => social::picture(query["value"].as_str().unwrap_or_default())
                .or_else(|| maker::page(&store.board, query["value"].as_str().unwrap_or_default()))
                .map(|page| json!(page))
                .ok_or_else(|| "그 플러그인은 없어요.".into()),
            // Stands in for a coding tool: a fixed page, no program.
            "pluginMake" => {
                let ask: Value = serde_json::from_str(query["value"].as_str().unwrap_or_default())
                    .map_err(|_| "알 수 없는 요청이에요.".to_string())?;
                let account = ask["account"].as_str().unwrap_or_default().to_owned();
                if !account.is_empty() {
                    store.board.ai = account
                }
                if on_stage(|s| {
                    if s.hold {
                        s.making = ask["id"].as_str().unwrap_or_default().into();
                        s.draft = Drawing {
                            since: NOW,
                            account: store.board.ai.clone(),
                            fixing: ask["faults"].as_array().is_some_and(|f| !f.is_empty()),
                            ..Drawing::default()
                        };
                        s.held = Some(ask.clone());
                    }
                    s.hold
                }) {
                    return Ok(Value::Null);
                }
                draw(store, ask)?;
                Ok(Value::Null)
            }
            // The switch, without a coding tool to put the command into.
            "workshop" => {
                let on = query["value"] == "on";
                let spot = |tool| Spot {
                    tool,
                    dir: String::new(),
                };
                store.workshop = Workshop {
                    on,
                    settled: true,
                    given: String::new(),
                    spots: if on {
                        vec![spot(0), spot(1)]
                    } else {
                        Vec::new()
                    },
                };
                Ok(Value::Null)
            }
            "terminal" => {
                store.terminal = terminal::switch(query["value"] == "on")?;
                Ok(Value::Null)
            }
            "terminalStage" => {
                terminal::stage(&query["view"]);
                Ok(Value::Null)
            }
            "terminalFacts" => terminal::facts(query["value"].as_str().unwrap_or_default()),
            // What a terminal asks for, answered by the code the app uses.
            "terminalAsk" => Ok(terminal::ask(store, &query["args"])),
            // What a coding tool asks for, answered by the code the app uses.
            // The window is told to photograph the drawing, as in the app.
            "toolDraw" => {
                let last = on_stage(|s| s.drawn.clone());
                let fresh = format!("my-tool{}", store.board.own.len());
                match workshop::draw(
                    &mut store.board,
                    query["args"].clone(),
                    last.as_ref().map(|d| &d.last),
                    &fresh,
                    NOW,
                ) {
                    Ok(d) => {
                        on_stage(|s| (s.drawn, s.proof) = (Some(d.clone()), None));
                        Ok(workshop::wish("t", &d))
                    }
                    Err(a) => Ok(json!({ "failed": a.text })),
                }
            }
            "pluginProof" => {
                let proof = serde_json::from_str(query["value"].as_str().unwrap_or_default())
                    .map_err(|e| e.to_string())?;
                on_stage(|s| s.proof = Some(proof));
                Ok(Value::Null)
            }
            "toolSees" => {
                let (drawn, proof) = on_stage(|s| (s.drawn.clone(), s.proof.clone()));
                let (Some(drawn), Some(proof)) = (drawn, proof) else {
                    return Ok(Value::Null);
                };
                Ok(json!(workshop::judged(&drawn, Some(proof))))
            }
            "toolFinish" => match workshop::finish(&mut store.board, query["args"].clone(), NOW) {
                Ok((name, a)) => Ok(json!({"name": name, "text": a.text})),
                Err(a) => Ok(json!({ "failed": a.text })),
            },
            "pluginKeep" => {
                let ask: Value = serde_json::from_str(query["value"].as_str().unwrap_or_default())
                    .map_err(|_| "알 수 없는 요청이에요.".to_string())?;
                let id = ask["id"].as_str().unwrap_or_default();
                let how = store.board.keep(id, ask.get("base"), ask["kept"].clone())?;
                Ok(match how {
                    Kept::Joined => json!({ "kept": store.board.own(id).map(|o| &o.kept) }),
                    _ => Value::Null,
                })
            }
            "pluginWork" => {
                let ask: Value = serde_json::from_str(query["value"].as_str().unwrap_or_default())
                    .map_err(|_| "알 수 없는 요청이에요.".to_string())?;
                let text = |k: &str| ask[k].as_str().unwrap_or_default().to_owned();
                store.board.hand(
                    &text("own"),
                    Errand {
                        id: text("id"),
                        text: text("text"),
                        project: ask["project"].as_u64().unwrap_or_default(),
                        session: text("session"),
                        title: text("title"),
                        tool: "Claude Code".into(),
                        state: "sent".into(),
                        at: NOW,
                        ..Errand::default()
                    },
                )?;
                Ok(Value::Null)
            }
            "pluginRing" => Ok(
                json!({ "mac": true, "phone": on_stage(|s| if s.bells > 0 { "sent" } else { "soon" }) }),
            ),
            "pluginWindow" | "accounts" => Ok(Value::Null),
            "accountAdd" => {
                let ask: Value = serde_json::from_str(query["value"].as_str().unwrap_or_default())
                    .map_err(|_| "알 수 없는 요청이에요.".to_string())?;
                on_stage(|s| s.signing = ask["tool"].as_str().unwrap_or_default().into());
                Ok(Value::Null)
            }
            "accountStop" => {
                on_stage(|s| s.signing.clear());
                Ok(Value::Null)
            }
            "pluginChat" => Ok(Value::Null),
            "tools" => Ok(json!([])),
            "previewTools" => Ok(json!({"binary":"Vibemon.app"})),
            "addFolder" => {
                store.add("/Users/example/work/side-quest", HOME);
                Ok(Value::Null)
            }
            "erase" => {
                *store = Store::default();
                Ok(Value::Null)
            }
            "resumeText" => Ok(json!(vibemon_desktop::live::resume_command(
                store,
                &sample::seats(NOW),
                HOME,
                NOW,
                query["value"].as_str().unwrap_or_default()
            ))),
            "savePng" => {
                use base64::Engine;
                let bytes = base64::engine::general_purpose::STANDARD
                    .decode(query["value"].as_str().ok_or("이미지가 없어요.")?)
                    .map_err(|_| "이미지를 읽지 못했어요.".to_string())?;
                if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
                    return Err("PNG 이미지만 저장할 수 있어요.".into());
                }
                Ok(json!(bytes.len()))
            }
            "export" => Ok(store.export()),
            "updateCheck" => {
                if !update.channel {
                    return Err("이 빌드에는 업데이트 채널이 없어요.".into());
                }
                update.checked = NOW;
                if update.version.is_empty() {
                    update.phase = "latest".into()
                }
                Ok(Value::Null)
            }
            "updateLater" => {
                (update.later, update.going) = (true, false);
                Ok(Value::Null)
            }
            "updateSeen" => {
                update.after = false;
                Ok(Value::Null)
            }
            "download" => Ok(Value::Null),
            "updateInstall" => match update.phase.as_str() {
                "ready" => {
                    update.phase = "installing".into();
                    Ok(Value::Null)
                }
                "available" | "failed" if !update.version.is_empty() => {
                    update.phase = "downloading".into();
                    update.going = true;
                    update.error.clear();
                    update.progress = 0;
                    Ok(Value::Null)
                }
                _ => Err("설치할 업데이트가 없어요. 먼저 업데이트를 확인해 주세요.".into()),
            },
            "diagnose" => Ok(json!(true)),
            "ready" | "hide" | "minimize" | "zoom" | "main" | "pop" | "quit" | "scan" => {
                Ok(Value::Null)
            }
            _ => Err("지원하지 않는 동작이에요.".into()),
        },
        _ => Err("알 수 없는 요청이에요.".into()),
    }
}

fn draw(store: &mut Store, ask: Value) -> Result<(), String> {
    on_stage(|s| {
        s.making.clear();
        s.draft = Drawing::default()
    });
    let ask: maker::Ask =
        serde_json::from_value(ask).map_err(|_| "알 수 없는 요청이에요.".to_string())?;
    let own = store
        .board
        .own(&ask.id)
        .ok_or("그 플러그인은 없어요.")?
        .clone();
    let spoken = maker::spoken(&own);
    let mut made = canned(own.versions.len(), own.free, !ask.point.is_empty(), spoken);
    // A page a real tool drew, to look at it on the screens (see make.rs).
    if let Ok(file) = std::env::var("VIBEMON_MADE") {
        let text = std::fs::read_to_string(file).map_err(|e| e.to_string())?;
        // One answer, or a list of them for one request after another.
        let mut all: Vec<buddy::board::Made> = serde_json::from_str(&text)
            .or_else(|_| serde_json::from_str(&text).map(|one| vec![one]))
            .map_err(|e| e.to_string())?;
        let turn = own.versions.len();
        let made = all.swap_remove(turn.min(all.len().saturating_sub(1)));
        return store.board.made(&ask.id, made, false, NOW + turn as i64);
    }
    let said = |word: &str| own.says.iter().any(|s| s.mine && s.text.contains(word));
    // Asked for a bigger view, it draws a page that has one.
    if ask.full || said("크게 볼") {
        made.html = include_str!("support/full.html").into();
        made.full = true;
    }
    // Asked for something every day, it looks back over all of them.
    if said("하루에") || said("every day") {
        made.html = include_str!("support/past.html").into();
        if own.free {
            // It names its colours just as the app does.
            made.html = made.html.replace("<style>", "<style>:root{--ink:#243b53;--sub:#52606d;--line:#d9e2ec}html,body{margin:0;background:#fff8e7;color:var(--ink);font-family:system-ui}")
        }
        made.full = true;
    }
    // Asked to be told about something, it writes two reasons to.
    if said("알려") || said("tell me") {
        let ko = spoken == Lang::Ko;
        let t = |en: &str, ko_text: &str| if ko { ko_text } else { en }.to_owned();
        made.alerts_changed = true;
        made.alerts = serde_json::from_value(json!([
            { "id": "morning", "kind": "clock", "time": "09:00", "days": [1, 2, 3, 4, 5], "title": t("The morning list", "아침에 오늘 할 일"), "text": t("Three things are left for today.", "오늘 할 일이 3개 남았어요."), "asked": true },
            { "id": "still", "kind": "still", "key": "left", "minutes": 4320, "title": t("Three days without finishing one", "3일 동안 하나도 못 끝냈을 때"), "how": t("When nothing was finished for three days", "사흘 동안 끝낸 일이 없으면"), "text": t("Nothing was finished for three days. Shall we do a small one first?", "사흘 동안 끝낸 일이 없어요. 작은 것부터 하나 할까요?") },
        ]))
        .map_err(|e| e.to_string())?;
    }
    store
        .board
        // Each look has a moment of its own, as in the app.
        .made(
            &ask.id,
            made,
            !ask.faults.is_empty(),
            NOW + own.versions.len() as i64,
        )
}

/// What a coding tool would have drawn, by how far the conversation went.
fn canned(turn: usize, free: bool, pointed: bool, spoken: Lang) -> buddy::board::Made {
    let ko = spoken == Lang::Ko;
    let t = |en: &str, ko_text: &str| if ko { ko_text } else { en }.to_owned();
    let html = include_str!("support/fails.html");
    let html = if free {
        html.replace("<style>", "<style>html,body{background:#14122b;color:#f4f0ff}i{background:#ff7ad9!important}b{color:#ffe08a!important}")
    } else if turn > 0 {
        html.replace("height:58px", "height:66px")
    } else {
        html.into()
    };
    buddy::board::Made {
        say: if pointed {
            t("That day stands out now.", "그 날만 눈에 띄게 바꿨어요.")
        } else if turn == 0 {
            t(
                "I counted this week's failed tests by day.",
                "이번 주에 실패한 테스트를 날짜별로 세었어요.",
            )
        } else {
            t("Made the bars taller.", "막대를 더 크게 그렸어요.")
        },
        name: t("Fail map", "날짜별 실패 지도"),
        label: if turn == 0 {
            t("First", "처음")
        } else {
            t("Taller", "막대 크게")
        },
        html,
        chips: vec![
            t("Add project names", "프로젝트 이름도 적어 줘"),
            t("Weekdays only", "평일만 보여 줘"),
        ],
        drawn: true,
        lang: if ko { "ko" } else { "en" }.into(),
        ..Default::default()
    }
}

fn main() {
    let mut store = fresh(None);
    let mut update = idle();
    let stdin = io::stdin();
    let mut out = io::stdout().lock();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let reply = match serde_json::from_str::<Value>(&line) {
            Ok(query) => match dispatch(&mut store, &mut update, query) {
                Ok(value) => json!({ "value": value }),
                Err(error) => json!({ "error": error }),
            },
            Err(_) => json!({ "error": "알 수 없는 요청이에요." }),
        };
        if writeln!(out, "{reply}").and_then(|_| out.flush()).is_err() {
            break;
        }
    }
}
