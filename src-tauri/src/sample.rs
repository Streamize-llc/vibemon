//! Invented projects for the offline smoke run and the browser test. No file
//! on this machine is read to build them. They are written in the language
//! shown when the run starts, like real sessions would be.
use buddy::{
    content::{self, Back, Format, Made, Medium, Numbers, Out, Piece, Proof, Stage, Steps},
    history::{Session, Tests, Tool, Touch, Turn},
    i18n::tr,
    limits::Gauge,
    now::{Seat, Source, Status, Visit},
    picks::{Ask, Note, Raw, Reply, TERMS},
    promo::Sent,
    readings::{
        Deploys, Edited, Lines, Money, Reach, Readings, Shipped, Spent, Stand, Starred, Stars,
        Went, What,
    },
    state::{Found, Kept, Scanned, Store, DONE},
};

pub const HOME: &str = "/Users/example";

struct Work<'a> {
    asked: &'a str,
    report: &'a str,
    ago: i64,
    edits: u32,
    tested: bool,
    committed: bool,
    /// Seconds the agent worked on it.
    took: u32,
}
fn session(now: i64, key: &str, tool: Tool, title: &str, branch: &str, work: &[Work]) -> Session {
    let turns: Vec<Turn> = work
        .iter()
        .map(|w| Turn {
            at: now - w.ago,
            asked: w.asked.into(),
            report: w.report.into(),
            edits: w.edits,
            commands: 2,
            tested: w.tested,
            tests: if w.tested { Tests::Passed } else { Tests::None },
            checked: now - w.ago,
            committed: w.committed,
            took: w.took,
            ..Turn::default()
        })
        .collect();
    let ended = turns.iter().map(|t| t.at).max().unwrap_or(now) + 60;
    Session {
        id: buddy::history::session_key(tool, key),
        tool,
        branch: branch.into(),
        title: title.into(),
        model: "sample-model".into(),
        started: turns.iter().map(|t| t.at).min().unwrap_or(now) - 300,
        ended,
        requests: turns.len() as u32,
        edits: turns.iter().map(|t| t.edits).sum(),
        commands: turns.len() as u32 * 2,
        worked: turns.iter().map(|t| i64::from(t.took)).sum(),
        hours: turns
            .iter()
            .map(|t| (t.at - t.at.rem_euclid(3_600), t.took))
            .collect(),
        turns,
        ..Session::default()
    }
}

/// Three chosen projects and one folder that was found but not chosen.
pub fn store(now: i64) -> Store {
    let hour = 3_600;
    let projects = [
        (
            "/Users/example/work/framekit",
            vec![
                session(
                    now,
                    "00000000-0000-4000-8000-000000000001",
                    Tool::Claude,
                    tr("Find the duplicate conversion"),
                    "perf/render",
                    &[Work {
                        asked: tr("Find out why rendering is slow"),
                        report: tr("Each frame was being converted twice right before rendering."),
                        ago: 8 * hour,
                        edits: 0,
                        tested: false,
                        committed: false,
                        took: 14 * 60,
                    }],
                ),
                session(
                    now,
                    "framekit-2",
                    Tool::Codex,
                    tr("Cut render time"),
                    "perf/render",
                    &[Work {
                        asked: tr("Reuse frames that were already converted"),
                        report: tr("Frames that were already converted are now reused. One video went from 100 seconds to 57.\n- Videos of other lengths are not verified yet.\n- You should measure again with three videos of different lengths and codecs."),
                        ago: hour / 2,
                        edits: 3,
                        tested: true,
                        committed: true,
                        took: 41 * 60,
                    }],
                ),
                // A run a script started. It is folded away, not counted.
                Session {
                    auto: true,
                    ..session(
                        now,
                        "framekit-3",
                        Tool::Codex,
                        tr("Nightly check"),
                        "main",
                        &[Work {
                            asked: tr("Run the nightly check"),
                            report: tr("The nightly check finished."),
                            ago: 6 * hour,
                            edits: 0,
                            tested: false,
                            committed: false,
                            took: 3 * 60,
                        }],
                    )
                },
            ],
        ),
        (
            "/Users/example/notes-app",
            vec![session(
                now,
                "notes-1",
                Tool::Claude,
                tr("Compare share images"),
                "design/share",
                &[Work {
                    asked: tr("Make two designs for the share card"),
                    report: tr("Made a text-first option A and a picture-first option B. Which one to use is still unknown."),
                    ago: 3 * hour,
                    edits: 2,
                    tested: false,
                    committed: false,
                    took: 22 * 60,
                }],
            )],
        ),
        (
            "/Users/example/work/pocket-run",
            // Old enough that the tool compressed its record.
            vec![Session {
                packed: true,
                ..session(
                    now,
                    "pocket-1",
                    Tool::Codex,
                    tr("Combat balance"),
                    "balance",
                    &[Work {
                        asked: tr("Shorten the default round time"),
                        report: tr("Made a test build with the default round time cut from 90 seconds to 60."),
                        ago: 4 * 24 * hour,
                        edits: 1,
                        tested: false,
                        committed: false,
                        took: 9 * 60,
                    }],
                )
            }],
        ),
    ];
    let mut projects = projects;
    // The note the tool wrote for the person coming back to the newest session.
    let newest = &mut projects[0].1[1];
    newest.recap = tr("Reusing converted frames cut one video from 100 seconds to 57. Next: measure again with three videos of different lengths and codecs.").into();
    newest.recap_at = newest.ended;
    // What the record of this week holds beyond the requests themselves: a
    // file the work kept coming back to, failed test runs and agreement.
    let touch = |file: &str, rounds, ago: i64| Touch {
        file: file.into(),
        rounds,
        edits: rounds * 2,
        at: now - ago,
    };
    let day = 24 * hour;
    newest.asks = vec![
        (now - 3 * day, tr("Open it in Chrome").into()),
        (now - day, tr("Commit and push it").into()),
        (now - 5 * hour, tr("Open it in Chrome").into()),
        (now - 2 * hour, tr("Commit and push it").into()),
        (now - hour, tr("Open it in Chrome").into()),
    ];
    newest.touched = vec![touch("render.ts", 5, hour), touch("frames.ts", 2, 2 * hour)];
    newest.checks = [(3 * day, 4), (2 * day, 2), (day, 1), (hour, 2)]
        .iter()
        .flat_map(|(ago, times)| (0..*times).map(move |i| (now - ago - i * 60, false)))
        .chain([(now - hour / 2, true)])
        .collect();
    newest.agreed = vec![now - day - 90, now - 5 * hour, now - hour - 90];
    projects[2].1[0].asks = vec![(now - 4 * day, tr("Open it in Chrome").into())];
    projects[0].1[0].touched = vec![touch("render.ts", 1, 2 * hour)];
    let mut store = Store::default();
    let mut scanned = Scanned {
        found: vec![Found {
            path: "/Users/example/work/client-app".into(),
            sessions: 2,
            last: now - 2 * 24 * hour,
            claude: 0,
            codex: 2,
        }],
        ..Scanned::default()
    };
    for (path, sessions) in projects {
        store.add(path, HOME);
        scanned.found.push(Found {
            path: path.into(),
            sessions: sessions.iter().filter(|s| !s.auto).count() as u32,
            last: sessions.iter().map(|s| s.ended).max().unwrap_or(now),
            claude: sessions.iter().filter(|s| s.tool == Tool::Claude).count() as u32,
            codex: sessions.iter().filter(|s| s.tool == Tool::Codex).count() as u32,
        });
        for s in sessions {
            scanned.read.push((
                s.id.clone(),
                Kept {
                    root: path.into(),
                    size: 1,
                    modified: s.ended,
                    rule: buddy::history::RULES,
                    session: Some(s),
                    ..Kept::default()
                },
            ));
        }
    }
    store.absorb(now, scanned);
    store.setup = DONE;
    ideas(&mut store, now);
    store
}

/// What a week's reading brought for the first project, taken in the same
/// way as an answer from a coding tool.
fn ideas(store: &mut Store, now: i64) {
    let first = store.folders[0].id;
    store.folders[0].posts = true;
    store.folders[0].about = tr("Framekit turns a written script into a short video. It's for people who want to post clips but don't edit, and it's still being made.").into();
    store.engine = 1;
    store.picks.on = true;
    store.picks.agreed = now;
    store.picks.terms = TERMS;
    let brief = store.brief(now, Ask::Week);
    let record = |part: &str| {
        brief
            .records
            .iter()
            .find(|r| r.product == first && r.basis.asked == part)
            .map(|r| r.name.clone())
            .into_iter()
            .collect()
    };
    let reply = Reply {
        ideas: vec![
            Raw {
                product: 1,
                kind: "number".into(),
                title: tr("One video in 57 seconds").into(),
                why: tr("Everyone who makes videos knows the wait, and the number is easy to picture.").into(),
                from: record(tr("Reuse frames that were already converted")),
                threads: tr("The worst part of making a short video is watching the progress bar.\n\nMine took 100 seconds for one clip. I stopped converting the same frames twice, and now it takes 57.\n\nI'm building framekit, which turns a script into a short video.").into(),
                x: tr("Rendering one clip took 100 seconds. I stopped converting the same frames twice, and now it takes 57. I'm building framekit, which turns a script into a short video.").into(),
                picture: tr("A screen recording with the old and the new progress bar side by side").into(),
            },
            Raw {
                product: 1,
                kind: "problem".into(),
                title: tr("Slow for a silly reason").into(),
                why: tr("Anyone who has hunted for a slow spot has found one this simple.").into(),
                from: record(tr("Find out why rendering is slow")),
                threads: tr("I was sure my video tool was slow because rendering is hard.\n\nIt was converting every frame twice right before rendering. That was all.\n\nHave you ever looked for a deep reason and found a silly one?").into(),
                x: tr("I thought my video tool was slow because rendering is hard. It was converting every frame twice. That was all.").into(),
                picture: tr("The two conversion steps, circled in a simple drawing").into(),
            },
        ],
        products: vec![Note {
            product: 1,
            search: vec![
                tr("video rendering slow").into(),
                tr("turn script into video").into(),
            ],
            ..Note::default()
        }],
        none: String::new(),
        ..Reply::default()
    };
    store.take_picks(&brief, reply, now, HOME);
}

fn film(at: i64) -> Made {
    Made {
        at,
        version: 1,
        files: 1,
        width: 1080,
        height: 1920,
        seconds: 15,
        sound: true,
        bytes: 2_400_000,
    }
}
/// The invented film of the two roads, done and waiting to be watched.
pub fn finished(piece: Piece, now: i64) -> Piece {
    Piece {
        stage: Stage::Ready,
        heard: now - 300,
        made: film(now - 300),
        caption: tr("A storm behind you and two roads ahead. Which one do you take?\n\nWe ran both a hundred times in One Thumb, a game you play with one hand.").into(),
        alt: tr("A small runner stands at a fork while a storm comes closer.").into(),
        checks: vec![
            tr("Filmed in the real game, 11 scenes").into(),
            tr("The sounds are made in the video itself").into(),
        ],
        proofs: vec![Proof {
            number: "100".into(),
            from: tr("runs on each road, counted by a script").into(),
        }],
        ..piece
    }
}

/// This week's proposals for the three projects, and pieces at every point
/// between a pick and its results. Every name and number is invented.
pub fn contents(store: &mut Store, now: i64) {
    weeks(store, now);
    store.folders[2].promo.site = "https://onethumb.example".into();
    let brief = store.brief(now, Ask::Week);
    let number = |id: u64| {
        brief
            .products
            .iter()
            .position(|p| p.id == id)
            .map_or(1, |n| n + 1)
    };
    let ids: Vec<u64> = store.folders.iter().take(3).map(|f| f.id).collect();
    let offers = vec![
        content::Raw {
            product: number(ids[2]),
            title: tr("Left or right? One lives").into(),
            viewer: tr("people who play games on the train").into(),
            reason: tr("Two friends will pick different sides and want to know who was right.").into(),
            format: "pick".into(),
            medium: "video".into(),
            seconds: 15,
            source: "scene".into(),
            scene: tr("The runner reaches a fork with the storm behind. Both roads are shown at once, the viewer picks, then both runs play out side by side.").into(),
            back: "product".into(),
            ..content::Raw::default()
        },
        content::Raw {
            product: number(ids[1]),
            title: tr("You said you’d remember").into(),
            viewer: tr("people with forty open tabs").into(),
            reason: tr("Everybody has one friend who says this, and sends it to them.").into(),
            format: "feel".into(),
            medium: "picture".into(),
            source: "asked".into(),
            scene: tr("A kitchen wall full of old notes, and one fresh note in the middle that only says “that thing”.").into(),
            back: "drawing".into(),
            drawing: "a kitchen wall covered in old paper notes, one fresh note in the middle".into(),
            ..content::Raw::default()
        },
        content::Raw {
            product: number(ids[0]),
            title: tr("Which one did a person cut?").into(),
            viewer: tr("people who edit their own clips").into(),
            reason: tr("They are sure they can tell, and want to see whether a friend can.").into(),
            format: "guess".into(),
            medium: "video".into(),
            seconds: 18,
            source: "field".into(),
            scene: tr("The same script as two clips, one cut by hand and one by the app. Ten seconds to guess, then the answer.").into(),
            back: "words".into(),
            ..content::Raw::default()
        },
    ];
    let reply = Reply {
        offers,
        ..Reply::default()
    };
    store.take_week(&brief, &reply, now, HOME);
    for f in &mut store.folders {
        for o in &mut f.content.offers {
            if o.cover.back != Back::Words {
                o.cover.at = now
            }
        }
    }
    let piece = |id: &str, title: &str, format: Format, ago: i64| Piece {
        id: format!("{id:0>24}"),
        created: now - ago,
        title: title.into(),
        viewer: tr("people who play games on the train").into(),
        reason: tr("Two friends will pick different sides and want to know who was right.").into(),
        format,
        medium: Medium::Video,
        tool: 1,
        ..Piece::default()
    };
    let out = |place: &str, ago: i64, views: u64, reach: u64, likes: u64, replies: u64| Out {
        place: place.into(),
        at: now - ago,
        numbers: Numbers {
            at: now - 3_600,
            views,
            reach,
            likes,
            replies,
            shares: replies / 2,
        },
        ..Out::default()
    };
    let made = |ago: i64| film(now - ago);
    let day = 86_400;
    let f = &mut store.folders[2];
    f.content.pieces = vec![
        Piece {
            stage: Stage::Making,
            heard: now - 20,
            steps: Steps {
                story: tr("A storm comes. Two roads. Ten seconds to pick. Both run. One makes it. Which one did you take?").into(),
                scenes: 6,
                looks: 2,
                ..Steps::default()
            },
            ..piece("a3", tr("The storm is ten seconds away"), Format::WhatIf, 600)
        },
        finished(piece("a2", tr("Two roads, one storm"), Format::Pick, 4_000), now),
        Piece {
            stage: Stage::Posted,
            made: made(4 * day),
            caption: tr("How many of these jumps would you make?").into(),
            out: vec![out("threads", 3 * day, 1_240, 0, 31, 9)],
            ..piece("a1", tr("How many can you clear?"), Format::Guess, 5 * day)
        },
        Piece {
            stage: Stage::Posted,
            made: made(11 * day),
            out: vec![out("instagram", 10 * day, 310, 280, 4, 0)],
            ..piece("a0", tr("The jump that felt late"), Format::Change, 12 * day)
        },
        Piece {
            stage: Stage::Posted,
            made: made(18 * day),
            out: vec![out("threads", 17 * day, 520, 0, 12, 3)],
            ..piece("af", tr("One life in 60 seconds"), Format::Number, 19 * day)
        },
    ];
}

/// The other two projects as products at other points of the same week: one
/// with nothing worth a post, and one whose post went out.
pub fn weeks(store: &mut Store, now: i64) {
    store.folders[1].posts = true;
    store.folders[1].about =
        tr("A notes app that reminds you of what you wrote down, for people who forget.").into();
    store.folders[1].promo.read = now;
    store.folders[1].promo.none = tr(
        "Buttons moved and text sizes were evened out. Only the person who made it would notice.",
    )
    .into();
    store.folders[2].posts = true;
    store.folders[2].about = tr("A running game you play with one thumb.").into();
    store.folders[2].promo.goal = 2;
    store.folders[2].promo.read = now;
    let sent = |title: &str, place: &str, weeks: i64| Sent {
        idea: format!("sample-{weeks}"),
        title: title.into(),
        place: place.into(),
        at: now - weeks * 7 * 24 * 3_600,
        text: title.into(),
        post: String::new(),
    };
    store.folders[2].promo.sent = vec![
        sent(tr("Why the jump felt late"), "x", 3),
        sent(tr("A course that changes with the weather"), "threads", 1),
        sent(tr("One thumb, one more run"), "threads", 0),
    ];
}

/// Three weeks of earlier sessions in the three chosen projects, for the
/// work type screens: two sessions at a time most days, long agent turns
/// with short replies in between, and commits without a test run first.
pub fn history(store: &mut Store, now: i64) {
    invented(store, now, 21, 14, false)
}

/// The last week, after the person confirmed: the same work, with a passing
/// test before every commit and nothing fixed after. Finishing turns from
/// shipping first to checking first.
pub fn checked_week(store: &mut Store, now: i64) {
    invented(store, now, 7, 7, true)
}

/// Two overlapping sessions a day for `days` days, the first `from` days ago.
fn invented(store: &mut Store, now: i64, from: i64, days: i64, checks: bool) {
    let day = 24 * 3_600;
    let paths = [
        "/Users/example/work/framekit",
        "/Users/example/notes-app",
        "/Users/example/work/pocket-run",
    ];
    let mut scanned = Scanned {
        found: store.found.clone(),
        ..Scanned::default()
    };
    for d in 0..days {
        for k in 0..2i64 {
            let start = now - (from - d) * day + k * 300;
            let at = |i: i64| now - (start + i * 900);
            let work = [
                Work {
                    asked: tr("Write a plan for the import first"),
                    report: tr("Wrote the plan and started on the first step."),
                    ago: at(0),
                    edits: 1,
                    tested: false,
                    committed: false,
                    took: 540,
                },
                Work {
                    asked: tr("Keep going"),
                    report: tr("Finished the next step."),
                    ago: at(1),
                    edits: 3,
                    tested: checks,
                    committed: checks || d % 3 != 0,
                    took: 660,
                },
                Work {
                    asked: tr("Keep going"),
                    report: if checks {
                        tr("Ran the tests and committed.")
                    } else {
                        tr("Fixed what the last step broke.")
                    },
                    ago: at(2),
                    edits: if checks { 0 } else { 2 },
                    tested: checks || d % 3 == 0,
                    committed: checks || d % 3 == 0,
                    took: 480,
                },
            ];
            let first = if checks || d % 2 == 0 {
                &work[..]
            } else {
                &work[1..]
            };
            let key = format!("{}-{d}-{k}", if checks { "checked" } else { "history" });
            let path = paths[((d + k) % 3) as usize];
            let s = session(
                now,
                &key,
                if k == 0 { Tool::Claude } else { Tool::Codex },
                tr("Earlier work"),
                "main",
                first,
            );
            scanned.read.push((
                s.id.clone(),
                Kept {
                    root: path.into(),
                    size: 1,
                    modified: s.ended,
                    rule: buddy::history::RULES,
                    session: Some(s),
                    ..Kept::default()
                },
            ));
        }
    }
    store.retention = 2;
    store.absorb(now, scanned);
}

/// What the invented account has left.
pub fn limits(now: i64) -> Vec<Gauge> {
    vec![
        Gauge {
            tool: Tool::Claude,
            left: 62,
            window: 5,
            resets: now + 2 * 3_600,
            read: now - 120,
        },
        Gauge {
            tool: Tool::Codex,
            left: 23,
            window: 168,
            resets: now + 2 * 24 * 3_600,
            read: now - 720,
        },
    ]
}

/// What is read on demand, for the sample.
pub fn facts(now: i64, offset: i32) -> Readings {
    let day = (now + i64::from(offset) * 60).div_euclid(86_400);
    let spent = |project, model: &str, usd, hour, unpriced| Spent {
        project,
        model: model.into(),
        usd,
        hour,
        unpriced,
    };
    let shipped = |project, name: &str, what, state, ago| Shipped {
        project,
        name: name.into(),
        what,
        reach: Reach::Ok,
        state,
        at: now - ago,
    };
    Readings {
        money: Money {
            state: Stand::Ok,
            day,
            prices: buddy::money::PRICES,
            rows: vec![
                spent(1, "claude-opus-5-6", 21.4, 3.1, 0),
                spent(1, "claude-haiku-5-5", 0.35, 0.02, 0),
                spent(2, "gpt-6.3-astra", 6.8, 0.0, 0),
                spent(3, "a-new-model", 0.0, 0.0, 2),
            ],
        },
        tokens: seats(now)
            .iter()
            .zip([286_000, 41_000, 153_000])
            .map(|(s, tokens)| (buddy::history::session_key(s.tool, &s.session), tokens))
            .collect(),
        lines: Lines {
            state: Stand::Ok,
            day,
            rows: vec![
                Edited {
                    project: 1,
                    days: [
                        [0, 0, 0],
                        [320, 40, 2],
                        [610, 205, 4],
                        [95, 310, 3],
                        [480, 120, 5],
                        [0, 0, 0],
                        [214, 66, 2],
                    ],
                },
                Edited {
                    project: 2,
                    days: [
                        [40, 5, 1],
                        [0, 0, 0],
                        [120, 18, 1],
                        [260, 90, 2],
                        [0, 0, 0],
                        [75, 12, 1],
                        [30, 4, 1],
                    ],
                },
            ],
        },
        deploys: Deploys {
            state: Stand::Ok,
            rows: vec![
                shipped(1, "framekit", What::Check, Went::Ok, 1_900),
                shipped(1, "framekit-web", What::Deploy, Went::Run, 70),
                shipped(2, "notes-app", What::Check, Went::Bad, 5_400),
            ],
        },
        stars: Stars {
            state: Stand::Ok,
            rows: vec![Starred {
                project: 1,
                repo: "framekit".into(),
                reach: Reach::Ok,
                stars: 128,
                since: "2026-03-02".into(),
            }],
        },
    }
}

/// Open sessions for the sample: one that needs an approval, one that
/// finished and was not visited, one at work, and one in the folder that was
/// not chosen.
pub fn seats(now: i64) -> Vec<Seat> {
    let seat = |tool, key: &str, path: &str, name: &str, status, ago: i64, visit| Seat {
        tool,
        session: key.into(),
        pid: None,
        proc_start: String::new(),
        cwd: path.into(),
        root: path.into(),
        name: name.into(),
        status,
        since: now - ago,
        opened: now - 5 * 3_600,
        auto: false,
        source: Source::Direct,
        visit,
    };
    vec![
        seat(
            Tool::Claude,
            "00000000-0000-4000-8000-000000000001",
            "/Users/example/work/framekit",
            tr("Measure three more videos"),
            Status::Approval,
            190,
            Visit::No,
        ),
        seat(
            Tool::Claude,
            "notes-1",
            "/Users/example/notes-app",
            tr("Compare share images"),
            Status::Done,
            25 * 60,
            Visit::No,
        ),
        seat(
            Tool::Codex,
            "pocket-1",
            "/Users/example/work/pocket-run",
            tr("Combat balance"),
            Status::Working,
            40,
            Visit::Unknown,
        ),
        seat(
            Tool::Codex,
            "client",
            "/Users/example/work/client-app",
            "",
            Status::Working,
            15,
            Visit::Unknown,
        ),
        // A window left open since the day before yesterday.
        seat(
            Tool::Claude,
            "old",
            "/Users/example/notes-app",
            tr("Compare share images"),
            Status::Done,
            2 * 86_400,
            Visit::Yes,
        ),
    ]
}

/// The menu bar mark at two pixels per unit: body, eye white and pupil.
pub const MARK: [&str; 40] = [
    "..........####..................######........",
    "..........####..................######........",
    "..........########..............######........",
    "..........########..............######........",
    "..........########..........##########........",
    "..........########..........##########........",
    "..............####..........######............",
    "..............####..........######............",
    "..............####################............",
    "..............####################............",
    "........##############################........",
    "........##############################........",
    "........##############################........",
    "........##############################........",
    "....######################################....",
    "....######################################....",
    "....########oooooooooo####oooooooooo######....",
    "....########oooooooooo####oooooooooo######....",
    "############oooooooooo####oooooooooo##########",
    "############ooooppppoo####ooooppppoo##########",
    "############ooooppppoo####ooooppppoo##########",
    "############ooooppppoo####ooooppppoo##########",
    "############ooooppppoo####ooooppppoo##########",
    "############oooooooooo####oooooooooo##########",
    "############oooooooooo####oooooooooo##########",
    "############oooooooooo####oooooooooo##########",
    "##############################################",
    "##############################################",
    "##############################################",
    "##############################################",
    "##############################################",
    "##############################################",
    "....######################################....",
    "....######################################....",
    "....######################################....",
    "....######################################....",
    "........########..............########........",
    "........########..............########........",
    "........########..............########........",
    "........########..............########........",
];

#[cfg(test)]
mod tests {
    use super::*;
    use buddy::state::Live;

    #[test]
    fn sample_projects_are_complete_and_hold_no_real_path() {
        // The expected text below is the Korean wording.
        buddy::i18n::pin(buddy::i18n::Lang::Ko);
        let now = 1_800_000_000;
        let report = store(now).report(now, 540, HOME, Live::default());
        assert_eq!(report.projects.len(), 3);
        assert_eq!(report.found.iter().filter(|f| !f.on).count(), 1);
        let first = &report.projects[0];
        assert_eq!(
            (first.name.as_str(), first.state, first.count),
            ("framekit", "커밋됨", 2)
        );
        // Both ideas pass the same check as a real answer.
        assert_eq!(first.ideas.len(), 2);
        assert_eq!((report.picks.on, report.picks.held), (true, 0));
        assert_eq!(first.idea, first.ideas[0].id);
        assert!(first.story.metric.is_some());
        assert!(report.projects[1..].iter().all(|p| p.ideas.is_empty()));
        assert_eq!(first.found, [true, true, true]);
        assert!(first
            .drafts
            .iter()
            .all(|d| d.problem.is_none() && d.text.contains("57초")));
        assert_eq!(report.projects[2].state, "확인 필요");
        // The same words in two projects are one request asked in both.
        let asks = |rows: &[buddy::asks::Repeat]| -> Vec<_> {
            rows.iter()
                .map(|a| (a.text.clone(), a.times, a.sessions))
                .collect()
        };
        assert_eq!(
            asks(&report.asks),
            [
                ("크롬으로 열어줘".to_owned(), 4, 2),
                ("커밋하고 푸시해줘".to_owned(), 2, 1)
            ]
        );
        assert_eq!(asks(&first.asks)[0].1, 3);
        assert!(report.projects[2].asks.is_empty());
        assert!(!serde_json::to_string(&report).unwrap().contains("/Users/"));
    }

    #[test]
    fn sample_facts_are_of_today_and_of_the_sample_projects() {
        let now = 1_800_000_000;
        let live = Live {
            facts: facts(now, 540),
            ..Live::default()
        };
        let report = store(now).report(now, 540, HOME, live);
        // Nothing of it is of another day or of a project that is not shown.
        assert_eq!(report.live.facts, facts(now, 540));
        let open: Vec<_> = seats(now)
            .iter()
            .map(|s| buddy::history::session_key(s.tool, &s.session))
            .collect();
        assert!(!open.is_empty());
        assert!(report.live.facts.tokens.keys().all(|k| open.contains(k)));
        // The screens show the names of both to everyone who looks at them.
        let names: Vec<_> = report.projects.iter().map(|p| p.name.as_str()).collect();
        assert!(report
            .live
            .facts
            .stars
            .rows
            .iter()
            .all(|r| names.contains(&r.repo.as_str())));
        assert!(!serde_json::to_string(&report).unwrap().contains("/Users/"));
    }
}
