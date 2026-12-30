use super::*;
use serde_json::json;

#[test]
fn only_the_first_party_envelope_endpoint() {
    let raw = format!(
        "https://{}@events.streamize.net/v1/errors/73",
        "a".repeat(32)
    );
    assert_eq!(
        destination(&raw).unwrap().envelope_api_url().as_str(),
        "https://events.streamize.net/v1/errors/api/73/envelope/"
    );
    for invalid in [
        raw.replace("https:", "http:"),
        raw.replace(".net/", ".net.attacker.org/"),
        raw.replace("/73", "/0"),
        format!("{raw}?token=x"),
        raw.replace("aaa@", ":password@"),
    ] {
        assert!(destination(&invalid).is_none());
    }
}

#[test]
fn no_free_text_in_webview_reports_or_retries() {
    let known = json!({"kind":"TypeError","source":"script","line":10,"column":4});
    let fault = serde_json::from_value::<WebFault>(known.clone()).unwrap();
    for (k, v) in [
        ("source", "/private/path"),
        ("kind", "name@example.org"),
        ("message", "prompt"),
        ("line", "token"),
    ] {
        let mut bad = known.clone();
        bad[k] = json!(v);
        assert!(serde_json::from_value::<WebFault>(bad).is_err())
    }
    let mut record = Pending::new(Fault::Ui {
        fault,
        popup: false,
    });
    record.version = "sensitive-text".into();
    assert!(!record.valid(now()));
    assert_eq!(
        source_id("/Users/example/desktop/file.rs"),
        source_id(r"C:\Bob\file.rs")
    );
}

#[test]
fn envelope_distinguishes_handled_errors_from_crashes() {
    for (fault, fatal) in [
        (Fault::Handled(Operation::SaveStore), false),
        (
            Fault::Panic {
                site: 1,
                line: 3,
                column: 9,
            },
            true,
        ),
        (Fault::Startup, true),
        (
            Fault::Ui {
                popup: true,
                fault: WebFault {
                    source: WebSource::Promise,
                    kind: WebKind::TypeError,
                    line: Some(4),
                    column: Some(6),
                },
            },
            false,
        ),
    ] {
        for os in ["macOS", "Windows"] {
            let record = Pending::new(fault);
            let raw = record.envelope(os).unwrap();
            let lines: Vec<serde_json::Value> = raw
                .split(|b| *b == b'\n')
                .filter(|l| !l.is_empty())
                .map(|l| serde_json::from_slice(l).unwrap())
                .collect();
            assert_eq!(lines.len(), 3);
            assert_eq!(lines[1]["type"], "event");
            let event = &lines[2];
            assert_eq!(event["event_id"], record.id.simple().to_string());
            // The protocol omits the default level (error).
            assert_eq!(
                event["level"].as_str().unwrap_or("error"),
                if fatal { "fatal" } else { "error" }
            );
            let unhandled = fatal || matches!(fault, Fault::Ui { .. });
            assert_eq!(
                event["exception"]["values"][0]["mechanism"]["handled"],
                !unhandled
            );
            assert_eq!(event["tags"]["os"], os);
            assert_eq!(event["contexts"]["os"]["name"], os);
            for key in [
                "user",
                "request",
                "breadcrumbs",
                "extra",
                "server_name",
                "message",
            ] {
                assert!(event.get(key).is_none());
            }
            if let (Fault::Panic { .. }, Some(path)) =
                (fault, std::env::var_os("VIBEMON_TEST_ENVELOPES"))
            {
                // Explicit, offline fixture export for interoperability checks.
                fs::write(Path::new(&path).join(format!("{os}.envelope")), raw).unwrap();
            }
        }
    }
}

#[test]
fn offline_retries_are_bounded_expire_and_keep_the_id() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let mut record = Pending::new(Fault::Startup);
    assert!(save(dir, &record));
    assert_eq!(load(dir)[0].id, record.id);
    record.date -= TTL;
    assert!(save(dir, &record));
    fs::write(dir.join(format!("{}.json", Uuid::new_v4())), "token").unwrap();
    assert!(load(dir).is_empty());
    assert_eq!(fs::read_dir(dir).unwrap().count(), 0);
    for _ in 0..CAP + 2 {
        assert!(save(
            dir,
            &Pending::new(Fault::Handled(Operation::LockStore))
        ));
    }
    assert_eq!(load(dir).len(), CAP);
    assert_eq!(fs::read_dir(dir).unwrap().count(), CAP);
}

#[test]
fn worker_retries_the_same_envelope_and_drops_repeated_reports() {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::thread;

    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    server.set_nonblocking(true).unwrap();
    let dsn: Dsn = format!("http://test@{}/v1/errors/33", server.local_addr().unwrap())
        .parse()
        .unwrap();
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().to_owned();
    let (tx, rx) = mpsc::sync_channel(CAP);
    let run = thread::spawn(move || worker(dsn, Some(&dir), rx, vec![]));
    let fault = Fault::Handled(Operation::SaveStore);
    let first = Pending::new(fault);
    let id = first.id;
    tx.send(Message::Report(first)).unwrap();
    tx.send(Message::Report(Pending::new(fault))).unwrap();

    let receive = |response: &str| {
        let start = Instant::now();
        let mut socket = loop {
            if let Ok((socket, _)) = server.accept() {
                break socket;
            }
            assert!(
                start.elapsed() < Duration::from_secs(15),
                "worker did not POST"
            );
            thread::sleep(Duration::from_millis(10));
        };
        socket.set_nonblocking(false).unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut input = BufReader::new(&socket);
        let mut headers = String::new();
        while !headers.ends_with("\r\n\r\n") {
            assert!(input.read_line(&mut headers).unwrap() > 0);
        }
        let headers = headers.to_ascii_lowercase();
        assert!(headers.starts_with("post /v1/errors/api/33/envelope/ "));
        assert!(headers.contains("x-sentry-auth: sentry sentry_version=7, sentry_key=test"));
        let len = headers
            .lines()
            .find_map(|s| s.strip_prefix("content-length: "))
            .unwrap()
            .parse()
            .unwrap();
        let mut body = vec![0; len];
        input.read_exact(&mut body).unwrap();
        write!(
            socket,
            "HTTP/1.1 {response}\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
        )
        .unwrap();
        body
    };
    let sent = receive("429 Too Many Requests\r\nretry-after: 5");
    assert_eq!(load(temp.path())[0].id, id);
    assert_eq!(sent, receive("200 OK"));
    drop(tx);
    run.join().unwrap();
    assert!(load(temp.path()).is_empty());
    assert!(server.accept().is_err());
}

#[test]
fn retry_only_transient_responses() {
    assert_eq!(retry(429, Some("123")), Some(Duration::from_secs(123)));
    assert_eq!(retry(503, None), Some(COOLDOWN));
    for status in [200, 301, 400, 401, 403, 413] {
        assert_eq!(retry(status, None), None);
    }
}
