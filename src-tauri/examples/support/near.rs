//! Invented people who code now, for the browser test and the pictures of the
//! screens. It follows the same rules as the service: two hellos first.
use serde_json::{json, Value};
use std::sync::Mutex;
use vibemon_desktop::{
    near::{Greeting, Hidden, Near, Open, Person, Said, Talk, Who},
    social::SocialView,
};

/// What was said, by person.
static SAID: Mutex<Vec<(String, Vec<Said>)>> = Mutex::new(Vec::new());

const DAY: i64 = 86_400;
fn id(n: usize) -> String {
    format!("70000000-0000-4000-8000-{n:012}")
}
fn who(n: usize, name: &str, zone: &str, country: &str, tool: &str, seen: i64, now: bool) -> Who {
    Who {
        id: id(n),
        name: name.into(),
        country: country.into(),
        zone: zone.into(),
        tool: tool.into(),
        seen,
        now,
    }
}
fn said(n: usize, text: &str, mine: bool, at: i64) -> Said {
    Said {
        id: format!("said-{n}"),
        text: text.into(),
        mine,
        at: at as f64,
        ..Said::default()
    }
}
/// The page before anyone chose where to appear, and everyone after that.
fn people(now: i64) -> Near {
    let mina = who(1, "예시 민서", "Asia/Seoul", "KR", "codex", now, true);
    let tab = who(
        2,
        "Sample Thabo",
        "Africa/Johannesburg",
        "ZA",
        "claude",
        now,
        true,
    );
    let ha = who(
        3,
        "예시 하람",
        "Asia/Seoul",
        "KR",
        "claude",
        now - 6 * 3600,
        false,
    );
    let wei = who(4, "Sample Wei", "Asia/Singapore", "SG", "cursor", 0, false);
    Near {
        state: "ok".into(),
        greetings: vec![Greeting {
            who: mina,
            at: now - 20,
        }],
        talks: vec![
            Talk {
                who: tab,
                open: true,
                unread: 1,
                text: "What are you building today?".into(),
                at: now - 40,
                ..Talk::default()
            },
            Talk {
                who: ha,
                open: true,
                text: "그럼 내일 또 봐요".into(),
                at: now - DAY,
                ..Talk::default()
            },
            Talk {
                who: wei,
                open: false,
                line: "go_go".into(),
                at: now - 4 * DAY,
                ..Talk::default()
            },
        ],
        people: vec![
            Person {
                who: who(5, "Sample Nok", "", "TH", "gemini", now - 120, false),
                greeted: false,
            },
            Person {
                who: who(
                    6,
                    "Sample Femke",
                    "Europe/Amsterdam",
                    "NL",
                    "claude",
                    now,
                    true,
                ),
                greeted: false,
            },
            Person {
                who: who(7, "Sample Owen", "", "US", "codex", now - 1500, false),
                greeted: true,
            },
        ],
        ..Near::default()
    }
}
fn talks(now: i64) -> Vec<(String, Vec<Said>)> {
    vec![
        (
            id(2),
            vec![
                said(
                    1,
                    "Payment alerts keep failing. Any idea?",
                    false,
                    now - DAY - 900,
                ),
                said(
                    2,
                    "서명 확인하기 전에 본문을 읽고 있지 않아요?",
                    true,
                    now - DAY - 600,
                ),
                said(3, "That was it. Thank you!!", false, now - 5400),
                said(
                    4,
                    "다행이에요. 저도 어제 두 시간 헤맸어요",
                    true,
                    now - 5100,
                ),
                said(5, "What are you building today?", false, now - 40),
            ],
        ),
        (id(3), vec![said(6, "그럼 내일 또 봐요", false, now - DAY)]),
        (
            id(4),
            vec![Said {
                line: "go_go".into(),
                ..said(7, "", false, now - 4 * DAY)
            }],
        ),
    ]
}
fn day(at: i64) -> String {
    let d = chrono(at / DAY);
    format!("{:04}-{:02}-{:02}", d.0, d.1, d.2)
}
/// Days since 1970 as a date.
fn chrono(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (
        yoe + era * 400 + i64::from(month <= 2),
        month,
        doy - (153 * mp + 2) / 5 + 1,
    )
}

/// Everyone the page knows, whichever part of the list they are in.
fn find(near: &Near, id: &str) -> Option<Who> {
    let all = near.greetings.iter().map(|x| &x.who);
    let all = all.chain(near.talks.iter().map(|x| &x.who));
    all.chain(near.people.iter().map(|x| &x.who))
        .find(|w| w.id == id)
        .cloned()
}
fn drop_out(near: &mut Near, id: &str) {
    near.greetings.retain(|x| x.who.id != id);
    near.talks.retain(|x| x.who.id != id);
    near.people.retain(|x| x.who.id != id);
}
fn add(id: &str, item: Said) {
    if let Ok(mut all) = SAID.lock() {
        match all.iter_mut().find(|x| x.0 == id) {
            Some(x) => {
                x.1.push(item);
                x.1.sort_by(|a, b| a.at.total_cmp(&b.at))
            }
            None => all.push((id.into(), vec![item])),
        }
    }
}
fn talk(near: &Near, id: &str, now: i64, before: f64) -> Result<Value, String> {
    let Some(who) = find(near, id) else {
        return Ok(json!({ "state": "gone" }));
    };
    let all = SAID.lock().map_err(|_| "잠겨 있어요.")?;
    let all = all.iter().find(|x| x.0 == id).map(|x| x.1.clone());
    let mut items = all.unwrap_or_default();
    items.retain(|x| before == 0.0 || x.at < before);
    // The service answers with sixty at a time.
    let more = items.len() > 60;
    let items = items.split_off(items.len().saturating_sub(60));
    let known = near.talks.iter().find(|x| x.who.id == id);
    let state = if near.greetings.iter().any(|x| x.who.id == id) {
        "greeting"
    } else if let Some(t) = known {
        if t.open {
            "talk"
        } else {
            "left"
        }
    } else if near.people.iter().any(|x| x.who.id == id && x.greeted) {
        "greeted"
    } else {
        "new"
    };
    let days: Vec<String> = [0, 1, 3, 4, 6, 9, 10, 11, 13, 16, 18, 19]
        .iter()
        .filter(|_| known.is_some() && who.seen > 0)
        .map(|n| day(now + 9 * 3600 - n * DAY))
        .collect();
    let open = Open {
        met: known.map_or(0, |_| now - 24 * DAY),
        together: days.len() as u32,
        state: state.into(),
        who,
        items,
        more,
        days,
    };
    serde_json::to_value(open).map_err(|e| e.to_string())
}

/// Answers one request the way the app's native side does.
pub fn act(view: &mut SocialView, value: &str, now: i64) -> Result<Value, String> {
    let ask: Value = serde_json::from_str(value).map_err(|_| "요청을 확인해 주세요.")?;
    let word = |key: &str| ask[key].as_str().unwrap_or_default();
    let id = word("id");
    let near = &mut view.near;
    // Only here: the service without these routes, away, or with nobody in it.
    if word("do") == "test" && !word("text").is_empty() {
        // The other person writes `count` times.
        let count = ask["count"].as_i64().unwrap_or(1);
        for n in 0..count {
            let text = if count > 1 {
                format!("{} {n}", word("text"))
            } else {
                word("text").into()
            };
            let at = now - 3600 * i64::from(count > 1) + n;
            let id_ = format!("theirs-{at}-{n}");
            add(
                id,
                Said {
                    id: id_,
                    ..said(0, &text, false, at)
                },
            );
        }
        for t in near.talks.iter_mut().filter(|x| x.who.id == id) {
            (t.text, t.line, t.mine, t.at) = (word("text").into(), String::new(), false, now);
            t.unread += 1
        }
        return Ok(Value::Null);
    }
    if word("do") == "test" {
        let me = std::mem::take(&mut near.me);
        *near = match word("as") {
            "none" | "offline" => Near {
                state: word("as").into(),
                ..Near::default()
            },
            "empty" => Near {
                state: "ok".into(),
                me,
                ..Near::default()
            },
            "hello" => {
                let mut all = people(now);
                all.me = me;
                // A name is what someone typed, whatever it looks like.
                let name = "<img src=x onerror=alert(1)>";
                all.greetings[0].who = who(8, name, "", "KR", "claude", now, true);
                all
            }
            _ => Near::default(),
        };
        return Ok(Value::Null);
    }
    if ["none", "offline"].contains(&near.state.as_str()) {
        return if ask["quiet"] == true || word("do") == "list" {
            Ok(Value::Null)
        } else {
            Err("서버에 연결하지 못했어요.".into())
        };
    }
    if near.state.is_empty() {
        *near = people(now);
        near.me.name = "예시 사용자".into();
        near.me.country = "KR".into();
        *SAID.lock().map_err(|_| "잠겨 있어요.")? = talks(now);
    }
    match word("do") {
        "list" => {}
        "talk" => return talk(near, id, now, ask["before"].as_f64().unwrap_or(0.0)),
        "show" => {
            near.me.shown = word("shown").into();
            near.me.on = word("shown") != "off";
            near.me.zone = word("zone").into();
            if !word("country").is_empty() {
                near.me.country = word("country").into()
            }
        }
        "greet" => {
            let who = find(near, id).ok_or("이제 연락할 수 없는 사람이에요.")?;
            let line = word("line").to_string();
            if near.greetings.iter().any(|x| x.who.id == id) {
                drop_out(near, id);
                for (mine, line, at) in [
                    (false, "hello".to_string(), now - 20),
                    (true, line.clone(), now),
                ] {
                    let id = format!("hi-{}-{mine}", who.id);
                    add(
                        &who.id,
                        Said {
                            id,
                            line,
                            mine,
                            at: at as f64,
                            ..Said::default()
                        },
                    );
                }
                near.talks.insert(
                    0,
                    Talk {
                        who,
                        open: true,
                        line,
                        mine: true,
                        at: now,
                        ..Talk::default()
                    },
                );
            } else if let Some(p) = near.people.iter_mut().find(|x| x.who.id == id) {
                p.greeted = true
            }
        }
        "send" => {
            let text = word("text").trim().to_string();
            // Only here: words that never arrive.
            if text.is_empty() || text == "실패" {
                return Err("서버에 연결하지 못했어요.".into());
            }
            let n = SAID
                .lock()
                .map_or(0, |x| x.iter().map(|x| x.1.len()).sum::<usize>());
            add(id, said(100 + n, &text, true, now + n as i64));
            let t = near.talks.iter_mut().find(|x| x.who.id == id && x.open);
            let t = t.ok_or("서로 인사한 뒤에 이야기할 수 있어요.")?;
            (t.text, t.line, t.mine, t.at) = (text, String::new(), true, now)
        }
        "read" => {
            for t in near.talks.iter_mut().filter(|x| x.who.id == id) {
                t.unread = 0
            }
        }
        "leave" => near.talks.retain(|x| x.who.id != id),
        "hide" | "report" => {
            let name = find(near, id).map(|w| w.name).unwrap_or_default();
            drop_out(near, id);
            near.hidden.insert(
                0,
                Hidden {
                    id: id.into(),
                    name,
                },
            );
        }
        "unhide" => near.hidden.retain(|x| x.id != id),
        _ => return Err("지원하지 않는 동작이에요.".into()),
    }
    Ok(json!(true))
}
