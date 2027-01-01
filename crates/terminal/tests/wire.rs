//! The messages as they are written down for both sides.
use serde_json::{from_value, json, to_value};
use vibemon_terminal::wire::{Answer, Name, Op, Request, State, Widget};

#[test]
fn every_question_reads_and_writes_as_agreed() {
    for (text, op) in [
        (
            json!({"v": 1, "op": "show", "ids": ["cost"], "have": "a.b"}),
            Op::Show {
                ids: vec!["cost".into()],
                have: "a.b".into(),
            },
        ),
        (json!({"v": 1, "op": "names"}), Op::Names { of: "".into() }),
        (
            json!({"v": 1, "op": "names", "of": "to do"}),
            Op::Names { of: "to do".into() },
        ),
        (
            json!({"v": 1, "op": "place", "id": "my-1"}),
            Op::Place { id: "my-1".into() },
        ),
        (
            json!({"v": 1, "op": "keep", "id": "todo", "kept": {"list": [1]}, "base": {"list": []}}),
            Op::Keep {
                id: "todo".into(),
                kept: json!({"list": [1]}),
                base: Some(json!({"list": []})),
            },
        ),
        (
            json!({"v": 1, "op": "open", "id": "4:9f2c"}),
            Op::Open {
                id: "4:9f2c".into(),
            },
        ),
    ] {
        assert_eq!(from_value::<Request>(text.clone()).unwrap().op, op);
        assert_eq!(to_value(Request::new(op)).unwrap(), text);
    }
    // What may be left out.
    let bare = |v| from_value::<Request>(v).unwrap().op;
    assert_eq!(
        bare(json!({"v": 1, "op": "show"})),
        Op::Show {
            ids: vec![],
            have: String::new()
        }
    );
    assert_eq!(
        bare(json!({"v": 1, "op": "keep", "id": "todo", "kept": {}, "base": null})),
        Op::Keep {
            id: "todo".into(),
            kept: json!({}),
            base: None
        }
    );
    assert!(from_value::<Request>(json!({"v": 1, "op": "format"})).is_err());
    assert!(from_value::<Request>(json!({"op": "names"})).is_err());
}

#[test]
fn an_answer_leaves_out_what_is_empty_and_reads_what_a_later_app_adds() {
    let answer = Answer {
        v: 1,
        lang: "ko".into(),
        stamp: "a.b".into(),
        widgets: vec![Widget {
            id: "cost".into(),
            title: "Cost".into(),
            code: "dots(() => ({}))".into(),
            kept: None,
            placed: true,
        }],
        ..Answer::default()
    };
    let text = to_value(&answer).unwrap();
    assert_eq!(
        text,
        json!({"v": 1, "state": "ok", "lang": "ko", "stamp": "a.b", "widgets":
            [{"id": "cost", "title": "Cost", "code": "dots(() => ({}))", "kept": null, "placed": true}]})
    );
    assert_eq!(from_value::<Answer>(text).unwrap(), answer);
    let later = json!({"v": 2, "state": "resting", "lang": "en", "payload": null, "more": [1],
        "names": [{"id": "cost", "title": "Cost", "ask": "", "placed": false, "since": 3}]});
    let read: Answer = from_value(later).unwrap();
    assert_eq!((read.state, read.payload), (State::Other, None));
    assert_eq!(
        read.names,
        [Name {
            id: "cost".into(),
            title: "Cost".into(),
            ..Name::default()
        }]
    );
    for (state, word) in [
        (State::Signin, "signin"),
        (State::Setup, "setup"),
        (State::Update, "update"),
        (State::Paused, "paused"),
        (State::Off, "off"),
        (State::Unknown, "unknown"),
        (State::Busy, "busy"),
        (State::Newer, "newer"),
    ] {
        assert_eq!(to_value(state).unwrap(), json!(word));
    }
}
