//! A stand-in for the Vibemon account and SNS server, for the browser test
//! only. It answers at once with invented accounts and posts and never
//! touches the network or a browser. The real client is tested against a
//! local HTTP stand-in in `src/social.rs`.
use serde_json::{json, Value};
use std::sync::Mutex;
use vibemon_desktop::{
    account::AccountView,
    social::{self, Channel, Post, SignNumber, SnsAccount, SocialView},
};

static VIEW: Mutex<Option<SocialView>> = Mutex::new(None);

pub const OPS: [&str; 22] = [
    "team",
    "assistant",
    "near",
    "phoneBoard",
    "phoneApps",
    "account",
    "intent",
    "seek",
    "login",
    "loginStop",
    "logout",
    "snsRefresh",
    "snsLink",
    "snsLinkStop",
    "number",
    "numberNo",
    "snsUnlink",
    "snsPublish",
    "snsCancel",
    "snsClaim",
    "contentPost",
    "contentSee",
];

fn signed_out() -> SocialView {
    SocialView {
        account: AccountView {
            available: true,
            ..AccountView::default()
        },
        server: "ok".into(),
        ..SocialView::default()
    }
}

fn account(channel: Channel, state: &str, handle: &str) -> SnsAccount {
    SnsAccount {
        linked_at: 1,
        binding: format!("{:032x}", channel.slot() + 1),
        channel,
        state: state.into(),
        handle: handle.into(),
        used_today: if handle.is_empty() { 0 } else { 2 },
        daily_limit: if state == "linked" { 10 } else { 0 },
        media: false,
    }
}

/// Sets the whole view, for a test that needs one state.
pub fn set(view: Value) -> Result<Value, String> {
    let view: SocialView =
        serde_json::from_value(view).map_err(|_| "SNS 상태를 읽지 못했어요.".to_string())?;
    *VIEW.lock().map_err(|_| "잠겨 있어요.")? = Some(view);
    Ok(Value::Null)
}

pub fn reset() {
    if let Ok(mut v) = VIEW.lock() {
        *v = None
    }
}

const TEAM: &str = "10000000-0000-4000-8000-000000000001";
const NEW: &str = "10000000-0000-4000-8000-000000000002";
const WHO: [&str; 4] = [
    "20000000-0000-4000-8000-000000000001",
    "20000000-0000-4000-8000-000000000002",
    "20000000-0000-4000-8000-000000000003",
    "20000000-0000-4000-8000-000000000004",
];

/// An invented team: the person at this computer owns it, one teammate is
/// working, one is stuck and one shows nothing yet.
fn team(id: &str, name: &str, now: i64) -> Value {
    let person = |i: usize, name: &str, role: &str| {
        json!({ "id": WHO[i], "name": name, "role": role, "me": i == 0, "shares": [], "working": 0,
            "waiting": [], "doing": "", "seen": 0 })
    };
    let mut members = vec![person(0, "예시 사용자", "owner")];
    let full = id == TEAM;
    if full {
        let mut busy = person(1, "예시 동료 1", "admin");
        busy["shares"] = json!(["예시 상점"]);
        busy["working"] = json!(2);
        busy["doing"] = json!("장바구니 수량 고치기");
        busy["seen"] = json!(now - 120);
        busy["products"] = json!([{ "id": "p1", "name": "예시 상점", "stand": "ready" }]);
        let mut stuck = person(2, "예시 동료 2", "member");
        stuck["shares"] = json!(["예시 상점", "예시 관리 화면"]);
        stuck["waiting"] = json!([{ "title": "환불 문구를 어느 쪽으로 할지", "project": "예시 상점", "since": now - 5400 }]);
        stuck["seen"] = json!(now - 5400);
        stuck["products"] = json!([{ "id": "p2", "name": "예시 상점", "stand": "asked" },
            { "id": "p3", "name": "예시 관리 화면", "stand": "" }]);
        members.extend([busy, stuck, person(3, "예시 동료 3", "member")]);
    }
    json!({ "id": id, "name": name, "role": "owner", "members": members, "open": full, "edit": "all", "alarm": "asked", "mine": [],
        "asks": if full { json!([{ "id": "30000000-0000-4000-8000-000000000001", "name": "예시 지원자", "at": now - 600 }]) } else { json!([]) },
        "invite": if full { json!({ "url": "https://vibemon.dev/join/H3W6ND", "code": "H3W 6ND", "days": 7, "approve": true, "expires": now + 6 * 86400 }) } else { Value::Null },
        "board": { "rev": if full { 1 } else { 0 }, "tiles": if full { json!([
            { "plugin": "tnow", "span": 1, "scope": "all", "fresh": "open" },
            { "plugin": "twait", "span": 1, "scope": "all", "fresh": "now" },
            { "plugin": "fails-shared", "span": 1, "scope": "all", "fresh": "open", "name": "동료가 만든 숫자", "by": WHO[1],
              "page": "<style>body{margin:0;padding:24px;background:#302e43;color:#ffda61;font:700 40px sans-serif}</style><div>12번</div><script>document.body.textContent='script ran'</script>" }
        ]) } else { json!([]) } } })
}

/// Answers for the team service, with the same rules a screen can run into.
fn teams(view: &mut SocialView, value: &str, now: i64) -> Result<Value, String> {
    let ask: Value = serde_json::from_str(value).map_err(|_| "요청을 확인해 주세요.")?;
    let what = ask["do"].as_str().unwrap_or_default();
    let mut all = serde_json::to_value(&view.teams).unwrap_or_default();
    let mut out = json!(true);
    let id = ask["team"].as_str().unwrap_or_default().to_string();
    let list = all["list"].as_array().cloned().unwrap_or_default();
    let at = list.iter().position(|t| t["id"] == id.as_str());
    match what {
        "list" if list.is_empty() && all["state"] == "" => {
            all["list"] = json!([team(TEAM, "예시 팀", now)])
        }
        "list" => {}
        "create" => {
            let mut made = team(NEW, ask["name"].as_str().unwrap_or_default(), now);
            made["mine"] = ask["shares"].clone();
            all["list"].as_array_mut().ok_or("없어요.")?.push(made);
            out = json!({ "id": NEW })
        }
        "look" if ask["code"] == "ABC234" => {
            all["guest"] = json!({ "code": "ABC234", "name": "예시 초대 팀", "from": "예시 동료 4", "members": ["예시 동료 4", "예시 동료 5"], "approve": true })
        }
        "look" => return Err("그 코드로는 들어갈 수 없어요. 새 링크를 받아 주세요.".into()),
        "join" => {
            all["guest"] = Value::Null;
            out = json!({ "id": NEW, "waiting": true })
        }
        "decline" => all["guest"] = Value::Null,
        "leave" | "delete" => all["list"]
            .as_array_mut()
            .ok_or("없어요.")?
            .retain(|t| t["id"] != id.as_str()),
        _ => {
            let t = &mut all["list"][at.ok_or("그 팀은 없어졌어요.")?];
            let person = |t: &Value| {
                t["members"]
                    .as_array()
                    .and_then(|m| m.iter().position(|m| m["id"] == ask["user"]))
            };
            match what {
                "show" => t["mine"] = ask["projects"].clone(),
                "rename" => t["name"] = ask["name"].clone(),
                "rules" => {
                    t["edit"] = ask["edit"].clone();
                    t["alarm"] = ask["alarm"].clone()
                }
                "role" => {
                    if let Some(i) = person(t) {
                        t["members"][i]["role"] = ask["role"].clone()
                    }
                }
                "kick" => {
                    if let Some(i) = person(t) {
                        t["members"].as_array_mut().ok_or("없어요.")?.remove(i);
                    }
                }
                "answer" => t["asks"] = json!([]),
                "invite" if t["open"] != true => {
                    return Err("사람을 초대하려면 Pro 구독이 필요해요.".into())
                }
                "invite" => {
                    t["invite"]["days"] = ask["days"].clone();
                    t["invite"]["approve"] = ask["approve"].clone()
                }
                "board" => {
                    if ask["rev"] != t["board"]["rev"] {
                        return Err("다른 사람이 보드를 먼저 바꿨어요. 한 번 더 해 주세요.".into());
                    }
                    let rev = ask["rev"].as_i64().unwrap_or(0) + 1;
                    t["board"] = json!({ "rev": rev, "tiles": ask["tiles"] })
                }
                "picture" => {
                    for x in t["board"]["tiles"].as_array_mut().ok_or("없어요.")? {
                        if x["plugin"] == ask["plugin"] {
                            x["page"] = ask["page"].clone()
                        }
                    }
                }
                _ => return Err("지원하지 않는 동작이에요.".into()),
            }
        }
    }
    all["state"] = json!("ok");
    view.teams = serde_json::from_value(all).map_err(|e| e.to_string())?;
    Ok(out)
}

/// Answers for the assistant connection. The service only knows projects that
/// sync, and forgets the ones that stopped.
fn assistant(view: &mut SocialView, value: &str, report: &Value) -> Result<Value, String> {
    use vibemon_desktop::assistant::{Assistant, Known};
    let ask: Value = serde_json::from_str(value).map_err(|_| "요청을 확인해 주세요.")?;
    let mine = &mut view.assistant;
    let word = |key: &str| ask[key].as_str().unwrap_or_default();
    let mut projects: Vec<Known> = report["projects"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|p| p["sync"] == true)
        .map(|p| {
            let local = p["identity"].as_str().unwrap_or_default().to_string();
            Known {
                device: "dev-1".into(),
                computer: "예시 Mac".into(),
                name: p["name"].as_str().unwrap_or_default().into(),
                on: mine
                    .projects
                    .iter()
                    .any(|x| x.here && x.local == local && x.on),
                here: true,
                local,
            }
        })
        .collect();
    projects.extend(mine.projects.iter().filter(|p| !p.here).cloned());
    if ["none", "offline"].contains(&mine.state.as_str()) {
        return match word("do") {
            "list" => Ok(Value::Null),
            _ => Err("서버에 연결하지 못했어요.".into()),
        };
    }
    let mut out = json!(true);
    match word("do") {
        "list" => {}
        "open" => {
            mine.waiting = true;
            out = json!({ "browser": "" })
        }
        "stop" => mine.waiting = false,
        "allow" => {
            let device = if word("device").is_empty() {
                "dev-1"
            } else {
                word("device")
            };
            projects
                .iter_mut()
                .find(|p| p.device == device && p.local == word("local"))
                .ok_or("이 프로젝트가 아직 계정에 올라가지 않았어요. 잠시 뒤에 다시 해 주세요.")?
                .on = ask["on"] == true
        }
        "leave" => {
            *mine = Assistant::default();
        }
        _ => return Err("지원하지 않는 동작이에요.".into()),
    }
    mine.projects = projects;
    mine.state = "ok".into();
    Ok(out)
}

/// The boards the service holds for the person's teams.
pub fn layouts() -> Vec<(String, Vec<buddy::board::Spot>)> {
    let Ok(view) = VIEW.lock() else {
        return Vec::new();
    };
    let list = view
        .as_ref()
        .map(|v| v.teams.list.clone())
        .unwrap_or_default();
    list.into_iter()
        .map(|t| {
            let spots = t.board.tiles.into_iter().map(|x| buddy::board::Spot {
                plugin: x.plugin,
                span: x.span,
                fresh: x.fresh,
            });
            (format!("t-{}", t.id), spots.collect())
        })
        .collect()
}
/// A teammate's picture, the way the app hands it to a frame.
pub fn picture(path: &str) -> Option<String> {
    let view = VIEW.lock().ok()?;
    vibemon_desktop::teams::picture(&view.as_ref()?.teams, path).map(vibemon_desktop::maker::still)
}

fn draft(report: &Value, query: &Value) -> Result<(Channel, String), String> {
    let value: Value = serde_json::from_str(query["value"].as_str().unwrap_or("{}"))
        .map_err(|_| "요청을 확인해 주세요.".to_string())?;
    let channel = value["channel"]
        .as_str()
        .and_then(Channel::parse)
        .ok_or("올릴 곳을 확인해 주세요.")?;
    let project = report["projects"]
        .as_array()
        .and_then(|l| l.iter().find(|p| p["id"] == value["project"]))
        .ok_or("프로젝트를 확인해 주세요.")?;
    let d = &project["drafts"][channel.slot()];
    let text = d["text"].as_str().unwrap_or_default().to_string();
    if text.trim().is_empty() {
        return Err("올릴 내용이 없어요.".into());
    }
    if let Some(problem) = d["problem"].as_str() {
        return Err(problem.into());
    }
    if value["approved"] != true {
        return Err("먼저 게시 내용을 확인해 주세요.".into());
    }
    if value["rev"] != d["rev"] {
        return Err("본문이 바뀌었어요. 게시 전에 다시 확인해 주세요.".into());
    }
    Ok((channel, text))
}

/// Pieces that are out, the way the app hears of them from the service.
pub fn heard() -> Vec<buddy::carry::Told> {
    let Ok(guard) = VIEW.lock() else {
        return Vec::new();
    };
    let posts = guard.as_ref().map(|v| v.posts.clone()).unwrap_or_default();
    let out = posts.iter().filter(|p| p.state == "published");
    out.filter_map(|p| {
        let r = p.results.last();
        Some(buddy::carry::Told {
            piece: p.draft_ref.strip_prefix("piece:")?.into(),
            place: p.channel.name(),
            post: p.id.clone(),
            url: p.url.clone(),
            at: p.published_at,
            numbers: r.map(|r| buddy::content::Numbers {
                at: r.checked_at,
                views: r.values.get("views").copied().unwrap_or(0),
                ..Default::default()
            }),
        })
    })
    .collect()
}

/// The name of the post just sent, or None when the network turned it down.
pub fn taken() -> Option<String> {
    let guard = VIEW.lock().ok()?;
    let post = guard.as_ref()?.posts.first()?;
    post.counts().then(|| post.id.clone())
}

pub fn act(report: Value, query: &Value) -> Result<Value, String> {
    let mut guard = VIEW.lock().map_err(|_| "잠겨 있어요.")?;
    let view = guard.get_or_insert_with(signed_out);
    let value = query["value"].as_str().unwrap_or_default();
    let signed = view.account.signed_in;
    let need = |ok: bool| -> Result<(), String> {
        if ok {
            Ok(())
        } else {
            Err("다시 로그인해 주세요.".into())
        }
    };
    match query["operation"].as_str().unwrap_or_default() {
        "account" => {
            let out = serde_json::to_value(&*view).unwrap_or_default();
            view.message.clear();
            return Ok(out);
        }
        "contentSee" => {
            let value: Value = serde_json::from_str(value).unwrap_or_default();
            return social::own_post(value["place"].as_str().unwrap_or_default(), "")
                .map(|url| json!(url))
                .ok_or_else(|| "열 수 없는 주소예요.".into());
        }
        "seek" => {
            let value: Value = serde_json::from_str(value).unwrap_or_default();
            let word = |key: &str| value[key].as_str().unwrap_or_default();
            return social::page(word("place"), word("to"), word("words"))
                .map(|url| json!(url))
                .ok_or_else(|| "열 수 없는 주소예요.".into());
        }
        "intent" => {
            let value: Value = serde_json::from_str(value).unwrap_or_default();
            let channel = value["channel"]
                .as_str()
                .and_then(Channel::parse)
                .ok_or("올릴 곳을 확인해 주세요.")?;
            let text = value["text"].as_str().unwrap_or_default();
            if let Some(problem) = buddy::rules::problem(text, channel.slot()) {
                return Err(problem.into());
            }
            let url = social::intent(channel, text);
            return if social::intent_ok(&url) {
                Ok(json!(url))
            } else {
                Err("열 수 없는 주소예요.".into())
            };
        }
        "login" => {
            if !view.account.available {
                return Err("이 빌드에서는 로그인을 쓸 수 없어요.".into());
            }
            view.account = AccountView {
                available: true,
                signed_in: true,
                name: "예시 사용자".into(),
                email: "e*@example.com".into(),
                provider: value.into(),
                waiting: false,
            };
            view.accounts = vec![
                account(Channel::Threads, "none", ""),
                account(Channel::X, "unavailable", ""),
            ];
            view.message = "로그인했어요.".into();
            view.number = None;
        }
        "number" => {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs() as i64);
            view.number = Some(SignNumber {
                code: "048291".into(),
                until: now + 272,
            });
        }
        // Only here: the phone says no.
        "numberNo" => {
            if let Some(n) = view.number.as_mut() {
                n.until = 0
            }
        }
        "logout" => *view = signed_out(),
        "loginStop" | "snsLinkStop" | "snsRefresh" => view.linking.clear(),
        // Only here: the browser is open and nothing has come back yet.
        "snsLink" if value.ends_with(":open") => {
            need(signed)?;
            view.linking = value.trim_end_matches(":open").into()
        }
        "snsLink" => {
            need(signed)?;
            let channel = Channel::parse(value).ok_or("연결할 곳을 확인해 주세요.")?;
            view.accounts.retain(|a| a.channel != channel);
            view.accounts.push(account(channel, "linked", "sample_dev"));
            view.message = "@sample_dev 계정을 연결했어요.".into();
        }
        "snsUnlink" => {
            need(signed)?;
            let channel = Channel::parse(value).ok_or("해제할 곳을 확인해 주세요.")?;
            for a in view.accounts.iter_mut().filter(|a| a.channel == channel) {
                *a = account(channel, "none", "")
            }
            for p in view
                .posts
                .iter_mut()
                .filter(|p| p.channel == channel && p.state == "scheduled")
            {
                p.state = "cancelled".into()
            }
            view.message = "연결을 해제했어요.".into();
        }
        "snsPublish" => {
            need(signed)?;
            let (channel, text) = draft(&report, query)?;
            let ask = serde_json::from_str::<Value>(value).unwrap_or_default();
            let at = ask["at"].as_i64().unwrap_or(0);
            let n = view.posts.len() + 1;
            let idea = report["projects"]
                .as_array()
                .and_then(|l| l.iter().find(|p| p["id"] == ask["project"]))
                .and_then(|p| p["idea"].as_str())
                .unwrap_or_default();
            // A post that says so is turned down by the network.
            let refused = text.contains("거절될 글");
            // The same checks as the app, and an account that takes none says so.
            let picture = match ask.get("picture").filter(|p| !p.is_null()) {
                Some(p) => {
                    if !view
                        .accounts
                        .iter()
                        .any(|a| a.channel == channel && a.media)
                    {
                        return Err("그림을 받지 않는 계정이에요.".into());
                    }
                    social::Picture::new(
                        p["png"].as_str().unwrap_or_default(),
                        p["alt"].as_str().unwrap_or_default(),
                    )?;
                    true
                }
                None => false,
            };
            view.posts.insert(
                0,
                Post {
                    draft_ref: format!("{}:{}:{idea}", ask["project"], channel.slot()),
                    id: format!("post-{n}"),
                    request_id: format!("00000000-0000-4000-8000-{n:012}"),
                    channel,
                    state: if refused {
                        "failed"
                    } else if at > 0 {
                        "scheduled"
                    } else {
                        "published"
                    }
                    .into(),
                    url: if refused || at > 0 {
                        String::new()
                    } else {
                        format!("https://www.threads.net/@sample_dev/post/{n}")
                    },
                    error: if refused { "provider_failed" } else { "" }.into(),
                    scheduled_at: at,
                    published_at: if refused || at > 0 { 0 } else { 1_797_570_000 },
                    picture,
                    results: vec![],
                },
            );
            view.message = if refused {
                "올리지 못했어요. 이번 주에서 이유를 볼 수 있어요."
            } else if at > 0 {
                "예약했어요. \"올린 글\"에서 볼 수 있어요."
            } else {
                "게시를 요청했어요. \"올린 글\"에서 결과를 볼 수 있어요."
            }
            .into();
        }
        // A finished piece: the same words, file and account, or nothing.
        "contentPost" => {
            need(signed)?;
            let ask: Value = serde_json::from_str(value).unwrap_or_default();
            let channel = ask["place"].as_str().and_then(Channel::parse);
            let channel = channel.ok_or("올릴 곳을 확인해 주세요.")?;
            let piece = report["projects"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|p| p["content"]["pieces"].as_array())
                .flatten()
                .find(|x| x["id"] == ask["piece"])
                .ok_or("작품이 없어요.")?;
            let of = view.accounts.iter().find(|a| a.channel == channel);
            let of = of
                .filter(|a| a.state == "linked" && a.media)
                .ok_or("먼저 계정을 연결해 주세요.")?;
            if ask["approved"] != true
                || piece["stage"] != "ready" && piece["stage"] != "posted"
                || ask["text"] != piece["caption"]
                || ask["version"] != piece["made"]["version"]
                || ask["handle"] != of.handle.as_str()
            {
                return Err("내용이 바뀌었어요. 다시 확인해 주세요.".into());
            }
            let at = ask["at"].as_i64().unwrap_or(0);
            let refused = ask["text"]
                .as_str()
                .unwrap_or_default()
                .contains("거절될 글");
            let n = view.posts.len() + 1;
            let state = match (refused, at > 0) {
                (true, _) => "failed",
                (_, true) => "scheduled",
                _ => "published",
            };
            view.posts.insert(
                0,
                Post {
                    draft_ref: format!("piece:{}", ask["piece"].as_str().unwrap_or_default()),
                    id: format!("post-{n}"),
                    request_id: format!("00000000-0000-4000-8000-{n:012}"),
                    channel,
                    state: state.into(),
                    url: if state == "published" {
                        format!("https://www.instagram.com/reel/example{n}/")
                    } else {
                        String::new()
                    },
                    error: if refused { "provider_failed" } else { "" }.into(),
                    scheduled_at: at,
                    published_at: if state == "published" {
                        report["now"].as_i64().unwrap_or(0)
                    } else {
                        0
                    },
                    picture: false,
                    results: vec![],
                },
            );
        }
        "snsCancel" => {
            need(signed)?;
            let p = view
                .posts
                .iter_mut()
                .find(|p| p.id == value)
                .ok_or("예약을 확인해 주세요.")?;
            p.state = "cancelled".into();
            view.message = "예약을 취소했어요.".into();
        }
        "team" => {
            need(signed)?;
            return teams(view, value, report["now"].as_i64().unwrap_or(0));
        }
        "assistant" => {
            need(signed)?;
            return assistant(view, value, &report);
        }
        "near" => {
            need(signed)?;
            return super::near::act(view, value, report["now"].as_i64().unwrap_or(0));
        }
        "phoneBoard" => return Ok(json!(signed)),
        "phoneApps" => return Ok(json!(if signed { "sent" } else { "" })),
        "snsClaim" => {
            need(signed)?;
            return Ok(json!({ "code": "SAMPLE-2412", "expiresAt": 1_797_570_600 }));
        }
        _ => return Err("지원하지 않는 동작이에요.".into()),
    }
    Ok(Value::Null)
}
