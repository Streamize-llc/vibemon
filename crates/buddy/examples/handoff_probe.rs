//! Generate deterministic records for the companion app contract check.
//! Reads no local sessions, credentials or application state.
use buddy::{
    history::{Session, Tests, Tool, Turn},
    key,
    snapshot::{linked_snapshot, snapshot},
    state::{Action, Found, Kept, Live, Scanned, Store},
};
use serde_json::json;

fn main() {
    const HOME: &str = "/Users/example";
    const NOW: i64 = 1_797_638_400;
    let path = format!("{HOME}/work/framekit");
    let found = Found {
        path: path.clone(),
        sessions: 1,
        claude: 0,
        codex: 1,
        last: NOW - 3,
    };
    let mut store = Store {
        found: vec![found.clone()],
        ..Store::default()
    };
    store
        .act(
            Action::Pick {
                id: key(&["found", &path]),
                on: true,
            },
            NOW,
            HOME,
        )
        .unwrap();
    let turns=vec![
   Turn{at:NOW-800,asked:"/vibemon handoff".into(), report:"Title | 렌더링 시간 단축\nDone | 영상 한 편을 140초에서 100초로 단축했어요.\nUnverified | 메모리 사용량\nNext | 캐시 적용하기".into(),..Turn::default()},
   Turn{at:NOW-320,asked:"테스트 실행".into(),report:"Testing stopped.".into(),tested:true,tests:Tests::Failed,..Turn::default()},
   Turn{at:NOW-220,asked:"실행".into(),report:"Tests started.".into(),tested:true,tests:Tests::Ran,..Turn::default()},
   Turn{at:NOW-100,asked:"$vibemon handoff".into(),report:"Title | 렌더링 시간 단축\nDone | 영상 한 편을 100초에서 57초로 단축했어요.\nUnverified | 긴 영상의 화질\nNext | 긴 영상 세 편으로 확인해요.".into(),..Turn::default()},
   Turn{at:NOW-5,asked:"렌더링 시간 단축".into(),report:"진행 중입니다.".into(),open:true,tested:true,tests:Tests::Passed,..Turn::default()},
 ];
    let session = Session {
        id: "opaque-private-conversation".into(),
        tool: Tool::Codex,
        title: "Framekit".into(),
        started: NOW - 900,
        ended: NOW - 3,
        requests: turns.len() as u32,
        turns,
        ..Session::default()
    };
    store.absorb(
        NOW,
        Scanned {
            found: vec![found],
            read: vec![(
                "entry".into(),
                Kept {
                    root: path,
                    size: 120,
                    modified: NOW - 3,
                    session: Some(session),
                    ..Kept::default()
                },
            )],
            ..Scanned::default()
        },
    );
    let folder = store.folders[0].id;
    store
        .act(
            Action::Mark {
                id: folder,
                key: "sync".into(),
                on: true,
            },
            NOW,
            HOME,
        )
        .unwrap();
    let report = store.report(NOW, 540, HOME, Live::default());
    println!(
        "{}",
        json!({"legacy":snapshot(&report),"linked":linked_snapshot(&report)})
    );
}
