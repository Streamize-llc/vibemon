//! Cross-platform fake CLI subprocesses. No third-party account, keychain or server.
use crew_core::{digest, Provider, Topic};
use crew_providers::{
    cli,
    history::{Bound, ClaudeReader, Codex},
};
use serde_json::{json, Value};
use std::{
    fs,
    io::{self, BufRead, Write},
    path::{Path, PathBuf},
};
const ID: &str = "11111111-1111-4111-8111-111111111111";
const OTHER: &str = "22222222-2222-4222-8222-222222222222";
const ARCHIVE: &str = "33333333-3333-4333-8333-333333333333";
fn scenario(root: &Path) -> String {
    fs::read_to_string(root.join("scenario")).unwrap()
}
fn choose(root: &Path, value: &str) {
    fs::write(root.join("scenario"), value).unwrap();
}
fn record(root: &Path, operation: &str) {
    let mut f = fs::OpenOptions::new()
        .append(true)
        .open(root.join("calls"))
        .unwrap();
    writeln!(f, "{operation}").unwrap()
}
fn child(exe: &Path, tool: Provider) {
    let root = exe.parent().unwrap();
    assert!(root
        .canonicalize()
        .unwrap()
        .starts_with(std::env::temp_dir().canonicalize().unwrap()));
    assert_eq!(fs::read(root.join("fixture.guard")).unwrap(), b"v1");
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if args == ["--version"] {
        println!(
            "{} {}",
            tool.name(),
            if scenario(root) == "old" {
                "0.1.0"
            } else if tool == Provider::Claude {
                "2.1.351"
            } else {
                "0.177.4"
            }
        );
        return;
    }
    let person = || {
        if scenario(root) == "other" {
            "other"
        } else {
            "member"
        }
    };
    if tool == Provider::Claude {
        assert_eq!(args, ["auth", "status", "--json"]);
        println!(
            "{}",
            json!({"loggedIn":scenario(root)!="logout","email":person(),"orgId":"company"})
        );
        return;
    }
    assert_eq!(args, ["app-server", "--listen", "stdio://"]);
    for line in io::stdin().lock().lines().map_while(Result::ok) {
        let q: Value = serde_json::from_str(&line).unwrap();
        let p = &q["params"];
        let method = q["method"].as_str().unwrap();
        record(root, method);
        let result = match method {
            "initialize" => json!({"userAgent":"synthetic"}),
            "initialized" => continue,
            "account/read" => {
                assert_eq!(p["refreshToken"], false);
                if scenario(root) == "logout" {
                    json!({"account":null})
                } else {
                    json!({"account":{"email":person(),"type":"chatgpt","workspaceId":"scope"}})
                }
            }
            "thread/list" => {
                assert_eq!(p["currentAccountOnly"], true);
                let cwd = root.join("A 한글");
                assert_eq!(p["cwd"], json!(cwd));
                let id = if p["archived"] == true { ARCHIVE } else { ID };
                let seconds = jiff::Timestamp::now().as_second();
                json!({"data":[{"id":id,"cwd":cwd,"updatedAt":seconds},{"id":OTHER,"cwd":root.join("A 한글 sibling"),"updatedAt":seconds}]})
            }
            "thread/read" => {
                assert_eq!(p["includeTurns"], false);
                assert!(p["threadId"] == ID || p["threadId"] == ARCHIVE);
                let dir = if scenario(root) == "moved" {
                    "A 한글 sibling"
                } else {
                    "A 한글"
                };
                json!({"thread":{"id":p["threadId"],"cwd":root.join(dir)}})
            }
            "thread/turns/list" => {
                assert!(p["threadId"] == ID || p["threadId"] == ARCHIVE);
                assert_eq!(p["itemsView"], "full");
                if scenario(root) == "switch" {
                    choose(root, "other");
                }
                json!({"data":[{"id":"sample","items":[{"type":"reasoning","text":"UNRELATED"},{"type":"agentMessage","id":"one","text":"Improve file preview RAW_NEVER_RETAIN"},{"type":"contextCompaction"}]}]})
            }
            _ => panic!("Unexpected command"),
        };
        println!("{}", json!({"id":q["id"],"result":result}));
        io::stdout().flush().unwrap()
    }
    record(root, "eof");
}
fn calls(root: &Path, method: &str) -> usize {
    fs::read_to_string(root.join("calls"))
        .unwrap()
        .lines()
        .filter(|line| *line == method)
        .count()
}
async fn run(exe: &Path, node: PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    let path = crew_platform::canonical(tmp.path()).unwrap();
    let work = path.join("A 한글");
    fs::create_dir(&work).unwrap();
    fs::create_dir(path.join("A 한글 sibling")).unwrap();
    fs::write(root.join("fixture.guard"), "v1").unwrap();
    fs::write(root.join("calls"), "").unwrap();
    let sdk = path.join("sdk");
    fs::create_dir(&sdk).unwrap();
    fs::write(
        sdk.join("sdk.mjs"),
        include_bytes!("../../tests/contract/fixture-sdk.mjs"),
    )
    .unwrap();
    fs::write(
        sdk.join("package.json"),
        r#"{"name":"@anthropic-ai/claude-agent-sdk","version":"0.3.351"}"#,
    )
    .unwrap();
    let reader = path.join("reader.mjs");
    fs::write(&reader, include_bytes!("../../readers/claude/reader.mjs")).unwrap();
    for tool in [Provider::Codex, Provider::Claude] {
        let entry = path.join(format!("{}{}", tool.name(), std::env::consts::EXE_SUFFIX));
        assert!(!cli::probe(tool, Some(&entry), true).await.installed);
        fs::copy(exe, &entry).unwrap();
        choose(&root, "old");
        assert!(!cli::probe(tool, Some(&entry), true).await.supported);
        choose(&root, "logout");
        assert!(!cli::probe(tool, Some(&entry), true).await.signed_in);
        choose(&root, "valid");
        let valid = cli::probe(tool, Some(&entry), true).await;
        assert!(valid.installed && valid.supported && valid.signed_in);
        let mut b = Bound {
            project: digest("product"),
            path: work.clone(),
            tool,
            account: valid.account.unwrap(),
            selected: [OTHER.to_string()].into(),
            seen: Default::default(),
        };
        let c = ClaudeReader {
            node: node.clone(),
            reader: reader.clone(),
            sdk: sdk.clone(),
            cli: entry.clone(),
        };
        let measure = if tool == Provider::Codex {
            "thread/turns/list"
        } else {
            "claude.messages"
        };
        let scan = async |b: &mut Bound, archive: bool| {
            if tool == Provider::Codex {
                let mut rpc = Codex::open(&entry).await.unwrap();
                let result = rpc.scan(b, archive).await;
                rpc.close().await;
                result
            } else {
                c.scan(b, archive).await
            }
        };
        assert!(scan(&mut b, false).await.unwrap().is_empty());
        assert_eq!(calls(&root, measure), 0);
        b.selected = [ID.to_string(), ARCHIVE.to_string()].into();
        choose(&root, "other");
        assert!(scan(&mut b, false).await.is_err());
        assert_eq!(calls(&root, measure), 0);
        if tool == Provider::Codex {
            choose(&root, "moved");
            assert!(scan(&mut b, false).await.is_err());
            assert_eq!(calls(&root, measure), 0);
        }
        choose(&root, "switch");
        assert!(scan(&mut b, false).await.is_err());
        assert!(b.seen.is_empty());
        choose(&root, "valid");
        for archive in [false, true] {
            let events = scan(&mut b, archive).await.unwrap();
            assert_eq!(events.len(), 1);
            assert_eq!(events[0].topic, Topic::Preview);
            assert_eq!(events[0].fresh, 1);
            assert!(events[0].boundary);
            assert!(scan(&mut b, archive).await.unwrap().is_empty());
        }
        assert_eq!(b.seen.len(), 2);
        if tool == Provider::Codex {
            assert!(calls(&root, "initialize") > 0);
            assert_eq!(calls(&root, "initialize"), calls(&root, "eof"));
        }
        let private = serde_json::to_string(&b.seen).unwrap();
        assert!(
            !private.contains("RAW_NEVER_RETAIN")
                && !private.contains("UNRELATED")
                && !private.contains(OTHER)
        );
        println!("READER_FIXTURE tool={} missing=1 old=1 logout=1 wrong_account_reads=0 wrong_dir_reads=0 changed_account_cursors=0 active=1 archived=1 duplicates=0",tool.name());
    }
}
#[tokio::main(flavor = "current_thread")]
async fn main() {
    let raw = std::env::current_exe().unwrap();
    let exe = crew_platform::canonical(raw.parent().unwrap())
        .unwrap()
        .join(raw.file_name().unwrap());
    match exe.file_stem().and_then(|x| x.to_str()).unwrap() {
        "codex" => child(&exe, Provider::Codex),
        "claude" => child(&exe, Provider::Claude),
        _ => {
            run(
                &exe,
                std::env::args_os()
                    .nth(1)
                    .expect("Provide a Node path")
                    .into(),
            )
            .await
        }
    }
}
