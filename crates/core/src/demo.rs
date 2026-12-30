//! Entirely synthetic workspace. The shell disallows live commands in this mode.
use crate::*;
use std::collections::BTreeSet;
pub fn sample(now: i64, offset: i32) -> Desk {
    let mut desk = Desk::default();
    let project = digest("orbit-fictional");
    desk.add_project(Project {
        id: project.clone(),
        alias: "Framekit".into(),
        since: now - 86_400_000,
        paused: false,
        brand: Brand {
            name: "Framekit".into(),
            public: true,
            audience: "Photographers who edit RAW files".into(),
            problem: "Waiting to preview a large photo".into(),
            ..Default::default()
        },
        consent: Consent {
            tools: BTreeSet::from([Provider::Codex, Provider::Claude]),
            history: true,
            hooks: true,
            usage: true,
            otel: true,
            git: true,
            ..Default::default()
        },
    })
    .unwrap();
    let entries = [
        (
            Provider::Claude,
            Topic::Preview,
            EventKind::Stop,
            Proof::Timing {
                before: 1200,
                after: 380,
            },
            26120,
        ),
        (
            Provider::Codex,
            Topic::Search,
            EventKind::Activity,
            Proof::Conversation,
            8047,
        ),
        (
            Provider::Claude,
            Topic::Export,
            EventKind::Stop,
            Proof::Checks {
                passed: 18,
                failed: 0,
            },
            0,
        ),
        (
            Provider::Codex,
            Topic::Accessibility,
            EventKind::Permission,
            Proof::Conversation,
            9620,
        ),
        (
            Provider::Codex,
            Topic::Preview,
            EventKind::Stop,
            Proof::Timing {
                before: 1200,
                after: 380,
            },
            1243,
        ),
        (
            Provider::Claude,
            Topic::Startup,
            EventKind::End,
            Proof::Conversation,
            0,
        ),
    ];
    for (n, (source, topic, kind, proof, total)) in entries.into_iter().enumerate() {
        let session = digest(format!("fiction-{n}"));
        let at = now - [295_000, 30_000, 1_420_000, 57_000, 540_000, 1_740_000][n];
        let s = Signal {
            correlation: None,
            id: key(&[&session, "last"]),
            project: project.clone(),
            source,
            session: session.clone(),
            turn: key(&[&session, "turn"]),
            at,
            kind,
            request: (n == 3).then(|| digest("question")),
            usage: (total > 0).then(|| Usage {
                measurement: key(&[&session, "usage"]),
                input: total * 4 / 5,
                output: total - total * 4 / 5,
                cache: total / 5,
                retry: false,
                basis: if source == Provider::Claude {
                    Basis::Otel
                } else {
                    Basis::Request
                },
            }),
        };
        let sid = s.session_key();
        desk.receive(s, now, false).unwrap();
        if n < 3 {
            desk.toggle_pin(&sid).unwrap()
        }
        let commit = (proof != Proof::Conversation).then(|| digest(topic.label())[..40].to_owned());
        desk.record(Evidence::new(&project, &sid, commit, topic, at, proof, &session).unwrap())
            .unwrap();
        if n == 3 {
            desk.selected = Some(sid.clone());
            let mut h = desk.handoff(&sid, now).unwrap();
            h.goal = "Make the preview toolbar usable without a mouse.".into();
            h.change = "Moved the crop controls into the keyboard focus order.".into();
            h.result = "Focus now reaches the crop controls in the sample build.".into();
            h.risk = "The agent is waiting for permission to run a keyboard check.".into();
            h.next = "Review the request in Codex, then try Tab and Shift + Tab.".into();
            desk.save_handoff(h, now).unwrap();
        }
    }
    desk.preferences.weekly_goal = 3;
    desk.rank(now, offset);
    desk
}
