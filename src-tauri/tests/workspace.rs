use crew_core::{Channel, Voice};
use vibemon_desktop::workspace::*;
#[test]
fn demo_has_no_authority_and_preserves_review() {
    let mut app = Runtime {
        smoke: true,
        ..Default::default()
    };
    assert!(app.act(Action::Unlock {}).is_err());
    app.act(Action::Demo {}).unwrap();
    assert!(app.require_live().is_err());
    assert!(app.map().grants.is_empty());
    let view = app.report(clock().0).view;
    assert_eq!(view.sessions.len(), 6);
    assert_eq!(view.drafts.len(), 2);
    let id = view.selected_draft.unwrap();
    app.act(Action::Card {
        id: id.clone(),
        revision: 1,
        attach: true,
    })
    .unwrap();
    assert!(app
        .asset(&id, 2)
        .unwrap()
        .starts_with("data:image/png;base64,"));
    let edit = || Action::Edit {
        id: id.clone(),
        revision: 2,
        channel: Channel::X,
        body: "Local sample, reviewed.".into(),
        caret: 9,
    };
    app.act(edit()).unwrap();
    assert!(app.act(edit()).is_err());
    app.act(Action::Select {
        session: view.pins[1].clone(),
    })
    .unwrap();
    app.act(Action::Channel {
        channel: Channel::Threads,
    })
    .unwrap();
    assert!(app
        .act(Action::Retone {
            id: id.clone(),
            revision: 3,
            voice: Voice::Plain
        })
        .is_err());
    let saved = serde_json::to_vec(&app.data).unwrap();
    let restored: Private = serde_json::from_slice(&saved).unwrap();
    assert_eq!(restored.desk.selected_draft, Some(id.clone()));
    assert_eq!(restored.desk.caret(&id, Channel::X), 9);
    assert_eq!(restored.desk.drafts[&id].copy.x, "Local sample, reviewed.");
    assert!(restored.desk.drafts[&id].attachment.is_some());
    assert_eq!(restored.desk.channel, Channel::Threads);
    assert!(app
        .act(Action::Erase {
            confirmation: "DELETE".into()
        })
        .is_err());
    app.act(Action::Leave {}).unwrap();
    assert!(app.data.desk.projects.is_empty());
    assert!(app.vault.is_none());
}
#[test]
fn ipc_is_closed_and_paths_never_come_from_javascript() {
    for bad in [
        r#"{"kind":"unlock","path":"/"}"#,
        r#"{"kind":"exec","command":"hello"}"#,
        r#"{"kind":"erase"}"#,
        r#"{"kind":"pin","session":"" ,"args":[]}"#,
    ] {
        assert!(serde_json::from_str::<Action>(bad).is_err(), "{bad}");
    }
}
#[test]
fn redaction_private_to_view() {
    let mut app = Runtime::default();
    app.act(Action::Demo {}).unwrap();
    let token = "NOT_FOR_THE_WEBVIEW";
    app.data.directories.insert("x".into(), token.into());
    app.data
        .selected_accounts
        .insert(crew_core::Provider::Codex, token.into());
    assert!(!serde_json::to_string(&app.report(clock().0))
        .unwrap()
        .contains(token));
}
