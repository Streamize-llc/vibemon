use crew_core::{fingerprint, key, opaque, Approval};
use crew_platform::{decode, Packet};
use crew_providers::api::Acknowledged;

#[test]
fn wire_examples_are_accepted_by_the_same_types_used_in_the_app() {
    let incoming = include_bytes!("../../contracts/fixtures/packet.json");
    let mut example: Packet = serde_json::from_slice(incoming).unwrap();
    example.signal.validate(example.signal.at).unwrap();
    // The receiver also enforces a bounded clock-skew window at ingress.
    example.signal.at = jiff::Timestamp::now().as_millisecond();
    let packet = decode(&serde_json::to_vec(&example).unwrap()).unwrap();
    assert_eq!(packet.signal.usage.as_ref().unwrap().cache, 21);
    let json: serde_json::Value =
        serde_json::from_slice(include_bytes!("../../contracts/fixtures/request.json")).unwrap();
    let a: Approval = serde_json::from_value(json["approval"].clone()).unwrap();
    let body = fingerprint(&a.body, a.attachment.as_ref());
    assert_eq!(body, a.content_hash);
    assert_eq!(
        a.request_id,
        key(&[
            "post-v1",
            &a.connection_id,
            &a.connection_version.to_string(),
            &a.draft_id,
            &a.draft_version.to_string(),
            a.channel.label(),
            &body
        ])
    );
    let receipt: Acknowledged =
        serde_json::from_slice(include_bytes!("../../contracts/fixtures/response.json")).unwrap();
    assert_eq!(a.request_id, receipt.request_id);
    assert!(opaque(&receipt.job_id));
}

#[test]
fn embedded_reader_pin_blocks_substitution_and_missing_resources() {
    use vibemon_desktop::sources::{component, verify_sdk};
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("reader.mjs");
    let digest = env!("CREW_READER_DIGEST");
    assert!(component(&target, digest, 65536).is_err());
    std::fs::write(&target, include_bytes!("../../readers/claude/reader.mjs")).unwrap();
    component(&target, digest, 65536).unwrap();
    std::fs::write(&target, "changed").unwrap();
    assert!(component(&target, digest, 65536).is_err());
    std::fs::write(
        dir.path().join("package.json"),
        r#"{"name":"@anthropic-ai/claude-agent-sdk","version":"0.3.351"}"#,
    )
    .unwrap();
    std::fs::write(dir.path().join("sdk.mjs"), "imitation").unwrap();
    assert!(verify_sdk(dir.path()).is_err());
}
