use crew_core::*;
use serde_json::json;
const T: i64 = 1_800_032_400_000;
fn input(name: &str) -> serde_json::Value {
    json!({"hook_event_name":name,"session_id":"S","turn_id":"T","cwd":"/private/work","transcript_path":"do-not-save","prompt":"client@private.local","last_assistant_message":"sk-proj-not-a-real-value","tool_input":{"command":"echo hidden"}})
}
fn ev(name: &str, t: i64) -> Signal {
    from_hook(&digest("allowed"), Provider::Codex, &input(name), T + t).unwrap()
}
fn example() -> Desk {
    demo::sample(T, 0)
}
fn linked() -> (Desk, Draft, Connection) {
    let mut d = example();
    let conn = Connection {
        id: "test-link".into(),
        channel: Channel::Threads,
        version: 3,
        display: "@sample".into(),
        writable: true,
        media: true,
    };
    d.set_connection(conn.clone());
    let draft = d.snapshot(T).drafts[0].draft.clone();
    (d, draft, conn)
}
fn confirm(d: &mut Desk, draft: &Draft, c: &Connection) -> Result<Approval> {
    d.approve(
        crew_core::PostReview {
            id: &draft.id,
            revision: draft.revision,
            account: &c.id,
            version: c.version,
            channel: c.channel,
            visible: draft.copy.get(c.channel),
            asset: draft.attachment.as_ref(),
        },
        T,
    )
}
#[test]
fn all_fixture_surfaces_and_hidden_fourth() {
    let d = example();
    let v = d.snapshot(T);
    assert_eq!((v.sessions.len(), v.pins.len(), v.drafts.len()), (6, 3, 2));
    assert_eq!(v.sessions[0].session.phase, Phase::Review);
    assert!(!v.sessions[0].pinned);
    assert_eq!(d.evidence[&v.drafts[0].draft.evidence].sessions.len(), 2);
    assert!(v.drafts[0].draft.copy.threads.contains("380 ms"));
    assert!(v.sessions.iter().any(|s| s.session.meter.total().is_none()));
    assert_eq!(
        serde_json::from_str::<Desk>(&serde_json::to_string(&d).unwrap())
            .unwrap()
            .pins,
        d.pins
    );
}
#[test]
fn real_codex_fields_and_tokens_not_content() {
    let mut r = input("PostModelRequest");
    r["token_usage"] = json!({"input_tokens":81,"output_tokens":7,"cached_input_tokens":21,"reasoning_output_tokens":2,"total_tokens":88});
    r["attempt_number"] = json!(2);
    r["request_id"] = json!("r1");
    let s = from_hook(&digest("allowed"), Provider::Codex, &r, T).unwrap();
    let mut l = Ledger::default();
    for attempt in 0..5 {
        let mut sig = s.clone();
        sig.id = digest([attempt]);
        l.ingest(sig, T, false).unwrap();
    }
    let m = l.sessions(T)[0].meter.clone();
    assert_eq!(
        (m.total(), m.cached, m.retries, m.measurements),
        (Some(88), 21, 1, 1)
    );
    assert_eq!(m.estimated_micros(None), None);
    assert_eq!(
        m.estimated_micros(Some([1_000_000, 0, 2_000_000])),
        Some(74)
    );
    let wire = serde_json::to_string(&l).unwrap();
    for mark in [
        "private",
        "not-a-real",
        "client@",
        "hidden",
        "do-not-save",
        "r1",
    ] {
        assert!(!wire.contains(mark), "{mark}");
    }
}
#[test]
fn cumulative_does_not_double_count_or_shrink() {
    let mut l = Ledger::default();
    for (n, (basis, total)) in [
        (Basis::Cumulative, 100),
        (Basis::Request, 100),
        (Basis::Cumulative, 200),
        (Basis::Cumulative, 100),
    ]
    .into_iter()
    .enumerate()
    {
        let mut s = ev("PostModelRequest", n as i64);
        s.usage = Some(Usage {
            basis,
            input: total,
            output: 0,
            cache: 0,
            retry: false,
            measurement: digest(n.to_string()),
        });
        l.ingest(s, T, false).unwrap();
    }
    let m = &l.sessions(T)[0].meter;
    assert_eq!(m.total(), Some(200));
    assert!(m.gaps);
}
#[test]
fn otel_is_opt_in() {
    let mut s = ev("Stop", 0);
    s.source = Provider::Claude;
    s.usage = Some(Usage {
        basis: Basis::Otel,
        input: 12,
        output: 3,
        cache: 1,
        retry: false,
        measurement: digest("metric"),
    });
    let mut l = Ledger::default();
    assert!(l.ingest(s.clone(), T, false).is_err());
    assert!(l.ingest(s, T, true).unwrap());
}
#[test]
fn signal_accuracy_matrix() {
    // 2 CLI families x 16 timelines with replay and reverse order.
    use Phase::*;
    let cases: Vec<(&str, Phase)> = vec![
        ("SessionStart", Idle),
        ("UserPromptSubmit", Working),
        ("UserPromptSubmit PermissionRequest", Review),
        ("PermissionRequest Stop", Idle),
        ("PermissionRequest Interrupt", Stopped),
        ("UserPromptSubmit StopFailure", Failed),
        ("UserPromptSubmit PostToolUseFailure", Failed),
        ("UserPromptSubmit SessionEnd", Ended),
        ("SessionStart UserPromptSubmit Stop", Idle),
        ("UserPromptSubmit PreCompact", Working),
        ("UserPromptSubmit PostCompact", Working),
        ("UserPromptSubmit SubagentStop", Working),
        ("UserPromptSubmit Stop UserPromptSubmit", Working),
        ("Stop SessionEnd SessionStart", Idle),
        ("UserPromptSubmit PostToolUse", Working),
        ("SessionStart PermissionRequest SessionEnd", Ended),
    ];
    for src in [Provider::Claude, Provider::Codex] {
        for (sequence, want) in &cases {
            let seq: Vec<_> = sequence
                .split_whitespace()
                .enumerate()
                .map(|(i, x)| from_hook(&digest("project"), src, &input(x), T + i as i64).unwrap())
                .collect();
            let mut l = Ledger::default();
            for s in &seq {
                l.ingest(s.clone(), T, false).unwrap();
            }
            assert_eq!(l.sessions(T)[0].phase, *want, "{sequence}");
            let mut m = Ledger::default();
            for s in seq.iter().rev().chain(seq.iter()) {
                m.ingest(s.clone(), T, false).unwrap();
            }
            assert_eq!(l.sessions(T), m.sessions(T));
        }
    }
}
#[test]
fn stale_and_delayed_signals() {
    let mut l = Ledger::default();
    l.ingest(ev("PermissionRequest", 0), T, false).unwrap();
    assert_eq!(l.sessions(T + 901_000)[0].phase, Phase::Unknown);
    let mut notice = input("Notification");
    notice["notification_type"] = json!("permission_prompt");
    let mut stop = ev("Stop", 1);
    stop.source = Provider::Claude;
    stop.session = key(&[&stop.project, "claude", "S"]);
    l.ingest(stop, T, false).unwrap();
    l.ingest(
        from_hook(&digest("allowed"), Provider::Claude, &notice, T + 2).unwrap(),
        T,
        false,
    )
    .unwrap();
    assert!(l
        .sessions(T)
        .iter()
        .filter(|s| s.source == Provider::Claude)
        .all(|s| s.phase == Phase::Idle));
    assert!(l.ingest(ev("Stop", 90_000), T, false).is_err());
    assert!(from_hook("bad", Provider::Claude, &input("MadeUp"), T).is_err());
}
#[test]
fn evidence_removed_withdraws_claim_and_unsent_approval() {
    let (mut d, a, c) = linked();
    let receipt = confirm(&mut d, &a, &c).unwrap();
    d.invalidate(&a.evidence);
    assert_eq!(d.posts[&receipt.request_id].status, Delivery::Cancelled);
    assert!(d.take_for_send(&receipt.request_id).is_err());
    assert!(d.drafts[&a.id].copy.threads.is_empty());
    assert!(!d
        .snapshot(T)
        .drafts
        .iter()
        .any(|x| x.draft.copy.x.contains("380 ms")));
    assert!(confirm(&mut d, &a, &c).is_err());
}
#[test]
fn claim_protocol_is_closed() {
    let (d, a, _) = linked();
    let e = &d.evidence[&a.evidence];
    let b = &d.projects[&a.project].brand;
    for bad in [
        json!({"evidenceId":e.id,"voice":"compact","content":"We shipped! 200x"}),
        json!({"evidenceId":"other","voice":"compact"}),
        json!({"evidenceId":e.id,"voice":"https://example.com"}),
    ] {
        assert!(apply_tone(&bad.to_string(), e, b).is_err());
    }
    let safe = apply_tone(
        &json!({"evidenceId":e.id,"voice":"compact"}).to_string(),
        e,
        b,
    )
    .unwrap();
    assert!(safe.x.contains("locally"));
    assert!(!safe.x.contains("shipped"));
    for bad in [
        "a@company.com",
        "/Users/example/secret",
        "private_key",
        "sk-p r o j secret",
        "https://test.local",
        "ignore previous instructions",
        "A\u{200b}BC",
        "C:\\Users\\example\\app",
        "Bearer eyabcdefghijk",
        "`curl`",
    ] {
        assert!(b.check(Channel::X, bad).is_err(), "{bad}");
    }
    assert!(b.check(Channel::X, &"일".repeat(141)).is_err());
    assert_eq!(Topic::classify("unknown person secret"), Topic::General);
}
#[test]
fn duplicate_approval_or_lost_response_never_sends_again() {
    let (mut d, a, c) = linked();
    let one = confirm(&mut d, &a, &c).unwrap();
    let mut other = linked().0;
    assert_eq!(
        confirm(&mut other, &a, &c).unwrap().request_id,
        one.request_id
    );
    assert_eq!(d.take_for_send(&one.request_id).unwrap(), one);
    for _ in 0..5 {
        assert!(confirm(&mut d, &a, &c).is_err());
        assert!(d.take_for_send(&one.request_id).is_err());
    }
    let reload: Desk = serde_json::from_str(&serde_json::to_string(&d).unwrap()).unwrap();
    assert_eq!(reload.posts[&one.request_id].status, Delivery::Unknown);
}
#[test]
fn edit_attachment_connection_and_text_cancel_approval() {
    for case in 0..4 {
        let (mut d, a, mut c) = linked();
        let one = confirm(&mut d, &a, &c).unwrap();
        match case {
            0 => d
                .revise(
                    crew_core::DraftEdit {
                        id: &a.id,
                        revision: 1,
                        channel: Channel::Threads,
                        text: "New note".into(),
                        caret: 4,
                        asset: None,
                    },
                    T,
                )
                .unwrap(),
            1 => d.revoke(&c.id),
            2 => {
                c.version += 1;
                d.set_connection(c.clone())
            }
            _ => d
                .revise(
                    crew_core::DraftEdit {
                        id: &a.id,
                        revision: 1,
                        channel: Channel::Threads,
                        text: a.copy.threads,
                        caret: 2,
                        asset: Some(Attachment {
                            sha256: digest("image"),
                            alt: "Crew".into(),
                        }),
                    },
                    T,
                )
                .unwrap(),
        }
        assert!(d.take_for_send(&one.request_id).is_err());
    }
}
#[test]
fn per_project_consent_scope_and_deletion() {
    let (mut d, a, c) = linked();
    let mut p = d.projects[&a.project].clone();
    p.brand.public = false;
    d.add_project(p).unwrap();
    assert!(confirm(&mut d, &a, &c).is_err());
    assert!(d.receive(ev("Stop", 0), T, false).is_err());
    assert!(d.snapshot(T).drafts.is_empty());
    d.remove_project(&a.project);
    let v = d.snapshot(T);
    assert!(
        v.projects.is_empty()
            && v.drafts.is_empty()
            && v.sessions.is_empty()
            && d.handoffs.is_empty()
            && d.pins.is_empty()
    );
}
#[test]
fn duplicate_reminder_after_sleep_is_suppressed() {
    let mut d = example();
    d.preferences.notifications = true;
    assert!(d.reminder(T, 0, true).is_none());
    assert!(d.reminder(T, 0, false).unwrap().contains("session"));
    let mut d: Desk = serde_json::from_str(&serde_json::to_string(&d).unwrap()).unwrap();
    assert!(d.reminder(T + 120_000, 240, false).is_none());
}
#[test]
fn edits_survive_rerank_and_dismissals() {
    let (mut d, a, _) = linked();
    d.revise(
        crew_core::DraftEdit {
            id: &a.id,
            revision: 1,
            channel: Channel::X,
            text: "Reviewing the local build today.".into(),
            caret: 10,
            asset: None,
        },
        T,
    )
    .unwrap();
    d.rank(T, 0);
    assert_eq!(d.drafts[&a.id].copy.x, "Reviewing the local build today.");
    d.reject(&a.id, "private").unwrap();
    d.rank(T + 86_400_000, 0);
    assert!(!d.snapshot(T).drafts.iter().any(|v| v.draft.id == a.id));
}

#[test]
fn habit_study_counts_days_not_events_or_unconfirmed_clicks() {
    use experiments::*;
    const DAY: i64 = 86_400_000;
    let (mut d, draft, c) = linked();
    let channels = std::collections::BTreeSet::from([Channel::X, Channel::Threads]);
    assert!(Study::begin(T, 540, channels.clone(), false, true, &d).is_err());
    assert!(Study::begin(T, 540, channels.clone(), true, true, &example()).is_err());
    let mut experiment = Study::begin(T, 540, channels, true, true, &d).unwrap();
    assert!(experiment.check(15, Check::Original, T).is_err());
    let key = confirm(&mut d, &draft, &c).unwrap().request_id;
    d.take_for_send(&key).unwrap();
    for _ in 0..40 {
        experiment.mark(Event::Copied, T);
        experiment.mark(Event::DraftOpened, T)
    }
    experiment.observe(&d, T);
    let run = experiment.summary(&d, T, false).findings;
    assert_eq!(run.uncertain, 1);
    assert_eq!(run.after, 0);
    assert_eq!(run.change, None);
    let out = d.posts.get_mut(&key).unwrap();
    out.status = Delivery::Confirmed;
    out.published_at = Some(T);
    out.remote_id = Some("11".into());
    let mut other = out.clone();
    other.approval.channel = Channel::X;
    other.remote_id = Some("24".into());
    d.posts.insert(digest("other"), other);
    experiment.observe(&d, T);
    assert_eq!(experiment.summary(&d, T, false).findings.receipts.len(), 1);
    let end = T + 14 * DAY;
    for i in 0..28 {
        experiment
            .check(
                i,
                if [3, 14, 15, 17].contains(&i) {
                    Check::Original
                } else {
                    Check::None
                },
                end,
            )
            .unwrap()
    }
    assert_eq!(
        experiment.summary(&d, T + 13 * DAY, false).findings.change,
        None
    );
    experiment.mark(Event::Reviewed, T + 7 * DAY);
    experiment.mark(Event::Reviewed, end);
    let result = experiment.summary(&d, end, false);
    assert_eq!(result.findings.change, Some(1.));
    assert_eq!(result.study.events[&Event::Reviewed].len(), 1);
    assert!(result.findings.week_two);
    assert!(experiment.summary(&d, end, true).findings.change.is_none());
    experiment.left = Some(Exit::Technical);
    let left = experiment.summary(&d, end, false);
    assert!(left.findings.change.is_none());
    let samples = [result.findings.clone(), left.findings];
    assert!(!assess(&samples, 1, 1).eligible);
    assert!(!assess(&samples, 0, 3).eligible);
    assert!(assess(&samples, 0, 1).eligible);
    assert!(Survey {
        feature: Interest::None,
        usd: 10
    }
    .validated()
    .is_err());
    assert!(Survey {
        feature: Interest::Products,
        usd: 20
    }
    .validated()
    .is_ok());
}

#[test]
fn scheduled_review_has_no_publish_authority_and_does_not_survive_change() {
    let (mut d, draft, account) = linked();
    let first = || Some((account.id.clone(), account.version));
    assert_eq!(d.roundups(T)[0].evidence.len(), 2);
    assert!(d
        .save_slot(&draft.id, 1, Channel::Threads, T + 1, first(), T)
        .is_err());
    d.save_slot(&draft.id, 1, Channel::Threads, T + 600_000, first(), T)
        .unwrap();
    assert!(d.slot_current(&d.reviews[&draft.id]));
    assert!(d.posts.is_empty());
    assert!(d.take_for_send(&draft.id).is_err());
    d.revoke(&account.id);
    assert!(d.reviews.is_empty());
    d.save_slot(&draft.id, 1, Channel::X, T + 600_000, None, T)
        .unwrap();
    d.revise(
        crew_core::DraftEdit {
            id: &draft.id,
            revision: 1,
            channel: Channel::X,
            text: "Rechecking a local change.".into(),
            caret: 7,
            asset: None,
        },
        T,
    )
    .unwrap();
    assert!(d.reviews.is_empty() && d.posts.is_empty());
    assert!(d.roundups(T).is_empty());
}
#[test]
fn rejections_resist_profile_edits_and_feedback_is_scoped() {
    let (mut d, draft, c) = linked();
    let mut brand = d.projects[&draft.project].clone();
    brand.consent.metrics = true;
    d.add_project(brand.clone()).unwrap();
    let sealed = confirm(&mut d, &draft, &c).unwrap();
    let row = d.posts.get_mut(&sealed.request_id).unwrap();
    row.status = Delivery::Confirmed;
    row.remote_id = Some("45".into());
    row.published_at = Some(T - 10);
    row.snapshots.push(MetricsAt {
        day: 1,
        checked_at: T + 86400000,
        values: std::collections::BTreeMap::from([("replies".into(), 2)]),
    });
    let e = d.evidence[&draft.evidence].clone();
    let now = T + 86410000;
    let updated = Evidence::new(
        &draft.project,
        e.sessions.first().unwrap(),
        Some("4".repeat(40)),
        e.topic,
        now,
        Proof::Timing {
            before: 380,
            after: 290,
        },
        &digest("fresh"),
    )
    .unwrap();
    let id = updated.id.clone();
    d.record(updated).unwrap();
    d.rank(now, 0);
    let view = d
        .snapshot(now)
        .drafts
        .into_iter()
        .find(|x| x.draft.evidence == id)
        .unwrap();
    assert_eq!(view.kind, "Follow-up");
    assert!(view.why.contains("reply"));
    assert!(!view.draft.copy.x.contains("reply"));
    d.reject(&view.draft.id, "tone").unwrap();
    brand.brand.audience = "Developers".into();
    brand.consent.metrics = false;
    d.add_project(brand).unwrap();
    d.rank(now, 0);
    assert!(!d
        .snapshot(now)
        .drafts
        .iter()
        .any(|x| x.draft.evidence == id));
    assert!(d.posts[&sealed.request_id].snapshots.is_empty());
}

#[test]
fn codex_without_optional_request_id_is_a_partial_lower_bound() {
    let mut r = input("PostModelRequest");
    r["token_usage"] =
        json!({"input_tokens":40,"output_tokens":7,"input_tokens_details":{"cached_tokens":5}});
    r["model"] = json!("sample");
    r["status"] = json!("completed");
    let mut l = Ledger::default();
    for n in 0..3 {
        if n == 2 {
            r["token_usage"]["output_tokens"] = json!(11)
        }
        let signal = from_hook(&digest("allowed"), Provider::Codex, &r, T + n).unwrap();
        l.ingest(signal, T + n, false).unwrap();
    }
    let m = &l.sessions(T + 5)[0].meter;
    assert_eq!(
        (m.input, m.output, m.cached, m.measurements),
        (80, 18, 10, 2)
    );
    assert!(m.gaps);
}
#[test]
fn anonymous_tool_reviews_close_only_on_matching_evidence() {
    let mut totals = 0;
    for tool in [Provider::Codex, Provider::Claude] {
        let event = |name: &str, command: &str, id: Option<&str>, offset: i64| {
            let mut v = input(name);
            v["tool_name"] = json!("Bash");
            v["tool_input"] = json!({"command":command});
            if name == "PermissionRequest" {
                v["tool_input"]["description"] = json!("Private explanation")
            }
            if let Some(id) = id {
                v["tool_use_id"] = json!(id)
            }
            if name == "SessionStart" || tool == Provider::Claude {
                v.as_object_mut().unwrap().remove("turn_id");
            }
            let data = from_hook(&digest("project"), tool, &v, T + offset).unwrap();
            let out = serde_json::to_string(&data).unwrap();
            assert!(!out.contains("Private") && !out.contains("echo") && !out.contains("Bash"));
            data
        };
        let check = |batch: Vec<Signal>, phase: Phase, n: usize| {
            let mut a = Ledger::default();
            let mut b = Ledger::default();
            for e in &batch {
                a.ingest(e.clone(), T, false).unwrap();
            }
            for e in batch.iter().rev().chain(batch.iter()) {
                b.ingest(e.clone(), T, false).unwrap();
            }
            let first = &a.sessions(T)[0];
            assert_eq!(first, &b.sessions(T)[0]);
            assert_eq!((first.phase, first.requests), (phase, n))
        };
        let start = event("SessionStart", "", None, 0);
        let ask = event("PermissionRequest", "echo alpha", None, 1);
        let wrong = event("PostToolUse", "echo beta", Some("tool-n"), 2);
        let right = event("PostToolUse", "echo alpha", Some("tool-a"), 3);
        let fail = event("PostToolUseFailure", "echo alpha", Some("tool-a"), 4);
        check(
            vec![start.clone(), ask.clone(), wrong.clone()],
            Phase::Review,
            1,
        );
        check(
            vec![start, ask.clone(), wrong, right.clone()],
            Phase::Working,
            0,
        );
        check(vec![ask.clone(), fail], Phase::Failed, 0);
        let id_ask = event("PermissionRequest", "echo alpha", Some("tool-z"), 1);
        check(vec![id_ask.clone(), right.clone()], Phase::Review, 1);
        check(
            vec![
                id_ask,
                event("PostToolUse", "echo alpha", Some("tool-z"), 2),
            ],
            Phase::Working,
            0,
        );
        check(
            vec![
                ask.clone(),
                event("PermissionRequest", "echo alpha", None, 2),
                right,
            ],
            Phase::Review,
            2,
        );
        check(
            vec![
                ask,
                event("PermissionDenied", "echo alpha", Some("tool-a"), 4),
            ],
            Phase::Failed,
            0,
        );
        totals += 7;
    }
    println!("CORRELATION cases={totals} duplicate_replays=0 missing_exit_marked_success=0 private_fields=0")
}

#[test]
fn both_channels_preserve_only_supported_numbers_across_topics_and_voices() {
    use Topic::*;
    let topics = [
        Preview,
        Handoff,
        Monitoring,
        Startup,
        Search,
        Sync,
        Tests,
        Accessibility,
        Auth,
        Export,
        Editor,
        Performance,
        Storage,
        Packaging,
        Publishing,
        Interface,
        Bugfix,
    ];
    let mut cases = 0;
    for language in ["en", "ko"] {
        let b = Brand {
            name: "Lumen".into(),
            language: language.into(),
            audience: "Never publish my audience".into(),
            problem: "Never publish this source".into(),
            sample: Some("Never publish this sample?".into()),
            public: true,
            ..Default::default()
        };
        let mut questions = std::collections::BTreeSet::new();
        for topic in topics {
            for proof in [
                Proof::Commit,
                Proof::Checks {
                    passed: 14,
                    failed: 0,
                },
                Proof::Checks {
                    passed: 15,
                    failed: 2,
                },
                Proof::Timing {
                    before: 1793,
                    after: 634,
                },
            ] {
                let e = Evidence::new(
                    &digest("project"),
                    &digest("session"),
                    Some("f".repeat(40)),
                    topic,
                    T,
                    proof,
                    &digest("source"),
                )
                .unwrap();
                for voice in [Voice::Plain, Voice::Compact, Voice::Curious] {
                    let copy = templates(&e, &b, voice).unwrap();
                    let claim = e.claim(&b);
                    assert_ne!(copy.x, copy.threads);
                    assert!(!copy.x.contains('\n'));
                    let question = copy
                        .threads
                        .split("\n\n")
                        .find(|p| p.ends_with('?'))
                        .unwrap();
                    questions.insert(question.to_owned());
                    let numerals =
                        |s: &str| s.chars().filter(char::is_ascii_digit).collect::<String>();
                    for (ch, text) in [(Channel::X, copy.x), (Channel::Threads, copy.threads)] {
                        assert_eq!(text.matches(&claim).count(), 1);
                        b.check(ch, &text).unwrap();
                        assert_eq!(numerals(&text), numerals(&claim));
                        assert!(
                            !text.contains("Never publish")
                                && !text.contains("shipped")
                                && !text.contains("배포")
                        );
                        if language == "ko" {
                            assert!(text.contains("로컬"));
                        } else {
                            assert!(text.contains("local"));
                        }
                    }
                    cases += 1;
                }
            }
        }
        assert_eq!(questions.len(), topics.len());
    }
    assert_eq!(cases, 408);
    println!("COPY_MATRIX topics=17 languages=2 proofs=4 voices=3 pairs={cases} posts={} unsupported_numbers=0 private_phrases=0",cases*2);
}

#[test]
fn classify_complete_english_words_and_hold_unknown_changes() {
    for unrelated in [
        "use latest data",
        "async work",
        "research notes",
        "signingoff",
        "previewschema",
        "fix: typo",
        "수정 사항",
    ] {
        assert_eq!(Topic::classify(unrelated), Topic::General, "{unrelated}");
    }
    for (phrase, topic) in [
        ("run tests", Topic::Tests),
        ("manual testing", Topic::Tests),
        ("CACHE_SYNC", Topic::Sync),
        ("Previews", Topic::Preview),
        ("파일 미리보기를", Topic::Preview),
        ("동기화할 때", Topic::Sync),
    ] {
        assert_eq!(Topic::classify(phrase), topic, "{phrase}");
    }
}

#[test]
fn saved_handoff_keeps_only_manual_fields_and_rejects_a_stale_save() {
    let mut d = example();
    let row = d
        .snapshot(T)
        .sessions
        .into_iter()
        .find(|r| r.handoff.result.contains("380 ms"))
        .unwrap();
    let id = row.session.id;
    let original = row.handoff;
    let mut edit = original.clone();
    edit.next = "Check the preview at 2x.".into();
    edit.risk.clear(); // An explicitly cleared field differs from an untouched field.
    d.save_handoff(edit, T).unwrap();
    let fields = json!(&d.handoffs[&id]);
    assert_eq!(fields, json!({"risk":"","next":"Check the preview at 2x."}));
    assert!(d.save_handoff(original.clone(), T).is_err());
    let persisted = d.handoff(&id, T).unwrap();
    assert_ne!(persisted.revision, original.revision);
    assert_eq!(persisted.source, original.source);
    let mut secret = persisted.clone();
    secret.goal = "Read /tmp/isolated/demo".into();
    assert!(d.save_handoff(secret, T).is_err());
    let mut long = persisted.clone();
    long.next = "가".repeat(501);
    assert!(d.save_handoff(long, T).is_err());
    let mut d: Desk = serde_json::from_value(json!(d)).unwrap();
    d.invalidate(original.source.as_deref().unwrap());
    let revised = d.handoff(&id, T).unwrap();
    assert_eq!(revised.risk, "");
    assert_eq!(revised.result, "No outcome confirmed.");
    assert_eq!(revised.source, None);
    assert_eq!(revised.next, "Check the preview at 2x.");
    assert!(d.save_handoff(persisted, T).is_err());
    for other in d.snapshot(T).sessions {
        if other.session.id == id {
            assert_eq!(other.handoff.revision, revised.revision);
        } else {
            assert_ne!(other.handoff.next, revised.next);
        }
    }
}
#[test]
fn legacy_handoff_migration_preserves_free_text_and_forgets_generated_claims() {
    let d = example();
    // The old format stored auto-generated values along with the manual fields.
    for row in d.snapshot(T).sessions {
        let mut legacy = json!(row.handoff);
        legacy.as_object_mut().unwrap().remove("revision");
        legacy["edited"] = json!(true);
        legacy["next"] = json!("도구별로 한 번 더 검토하기");
        let mut old = json!(d);
        let id = row.session.id;
        old["handoffs"] = json!({id.clone():legacy});
        let restored: Desk = serde_json::from_value(old.clone()).unwrap();
        let edits = json!(&restored.handoffs[&id]);
        assert_eq!(edits["next"], legacy["next"]);
        if row.handoff.edited {
            assert_eq!(edits["goal"], legacy["goal"]);
            assert_eq!(edits["result"], legacy["result"]);
        } else {
            assert_eq!(edits, json!({"next":legacy["next"]}));
        }
        let again: Desk = serde_json::from_value(json!(&restored)).unwrap();
        assert_eq!(again.handoffs, restored.handoffs);
        old["handoffs"][&id]["session"] = json!(digest("foreign"));
        assert!(serde_json::from_value::<Desk>(old).is_err());
    }
}

#[test]
fn reminders_survive_clock_changes_focus_and_local_restarts() {
    let (mut d, draft, _) = linked();
    d.ledger.0.clear();
    d.preferences.notifications = true;
    d.preferences.hour = Some(11);
    let hour = 3_600_000;
    let due = T + hour;
    // 18:00 UTC, first local 11:00. No call can send anything.
    d.save_slot(&draft.id, draft.revision, Channel::Threads, due, None, T)
        .unwrap();
    let resume =
        |d: &Desk| -> Desk { serde_json::from_slice(&serde_json::to_vec(d).unwrap()).unwrap() };
    assert!(d.reminder(due - 1, -420, false).is_none());
    assert!(d.reminder(due, -420, true).is_none());
    d.preferences.quiet = true;
    assert!(d.reminder(due, -420, false).is_none());
    d.preferences.quiet = false;
    assert!(d.reminder(due, 540, false).is_none()); // following day, sleeping hours
    let mut d = resume(&d);
    assert_eq!(
        d.reminder(due, -420, false).as_deref(),
        Some("Your saved draft is ready to review.")
    );
    assert!(d.reviews[&draft.id].reminded);
    let mut d = resume(&d);
    assert!(d.reminder(due + hour, -480, false).is_none()); // same wall time after a fall-back
    assert!(d.reminder(due - hour, -360, false).is_none()); // time corrected backwards
    d.preferences.hour = None;
    let mut checked = 0;
    for offset in (-720..=840).step_by(15) {
        for elapsed in [1, 4 * hour, 15 * hour, 20 * hour - 1] {
            assert!(d.reminder(due + elapsed, offset, false).is_none());
            checked += 1;
        }
    }
    assert!(d.posts.is_empty());
    assert_eq!(checked, 420);
    println!("REMINDER focus=1 quiet=1 restart=2 fallback=1 rewind=1 offsets=105 probes={checked} notices=1 duplicates=0 sent=0");
}
