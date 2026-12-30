//! Two independent providers share one workspace. These fixtures never
//! execute the user's tools or access a real sign-in page.
use super::*;
use crew_providers::cli::SignInError;
use vibemon_desktop::pairing::{Phase, ResultOfCheck};
use Provider::{Claude, Codex};

fn signed_out(tool: Provider) -> Probe {
    Probe {
        tool,
        signed_in: false,
        state: "signedOut".into(),
        account: None,
        ..account("unused")
    }
}

#[test]
fn require_an_explicit_signed_out_check_and_never_trust_a_login_exit() {
    let tmp = tempfile::tempdir().unwrap();
    let mut s = open(tmp.path(), false);
    s.probes.clear();
    assert!(s.start_checks([].into()).is_err());
    assert!(s.start_sign_in(Claude).is_err());
    s.tool_status(
        Probe {
            state: "detected".into(),
            ..signed_out(Claude)
        },
        false,
    )
    .unwrap();
    assert!(s.start_checks([Codex, Claude].into()).is_err());
    assert!(!s.pairing.busy(Claude));
    assert!(s.start_sign_in(Claude).is_err());
    s.tool_status(
        Probe {
            state: "loginTimeout".into(),
            ..signed_out(Claude)
        },
        true,
    )
    .unwrap();
    assert!(s.start_sign_in(Claude).is_err());
    s.tool_status(signed_out(Codex), true).unwrap();
    s.tool_status(signed_out(Claude), true).unwrap();
    let login = s.start_sign_in(Claude).unwrap();
    assert!(s.start_sign_in(Codex).is_err());
    assert!(s.start_checks([Codex, Claude].into()).is_err());
    assert!(!s.pairing.busy(Codex));
    assert!(s.confirming(&login));
    assert_eq!(
        s.report(clock().0).pairing[&Claude].phase,
        Phase::Confirming
    );
    assert!(!s.checked.contains(&Claude));
    s.finish_pair(login, ResultOfCheck::Checked(signed_out(Claude)))
        .unwrap();
    assert!(s.checked.is_empty());
    for (err, status) in [
        (SignInError::Timeout, Phase::SignInTimeout),
        (SignInError::Failed, Phase::SignInFailed),
    ] {
        let login = s.start_sign_in(Claude).unwrap();
        s.finish_pair(login, ResultOfCheck::CouldNotSignIn(err))
            .unwrap();
        assert_eq!(s.report(clock().0).pairing[&Claude].phase, status);
        assert!(!s.pairing.busy(Claude));
        assert!(s.checked.is_empty());
    }
    let login = s.start_sign_in(Codex).unwrap();
    assert!(s.confirming(&login));
    s.finish_pair(login, ResultOfCheck::Checked(account("A")))
        .unwrap();
    assert!(s.start_sign_in(Codex).is_err());
    assert!(s.checked.contains(&Codex));
    assert!(s.data.listening.is_empty());
}

#[tokio::test]
async fn cancellations_cannot_overwrite_a_new_check_a_changed_path_or_a_locked_workspace() {
    let tmp = tempfile::tempdir().unwrap();
    let mut s = open(tmp.path(), false);
    s.tool_status(signed_out(Codex), true).unwrap();
    let mut cancelled = s.start_sign_in(Codex).unwrap();
    s.cancel_pair(Codex);
    assert!(matches!(
        cancelled
            .run(|_| panic!("cancelled job reached confirmation"))
            .await,
        ResultOfCheck::Cancelled
    ));
    let current = s.start_checks([Codex].into()).unwrap().pop().unwrap();
    s.finish_pair(cancelled, ResultOfCheck::Checked(account("late")))
        .unwrap();
    assert!(s.pairing.busy(Codex));
    s.probes.get_mut(&Codex).unwrap().location = Some("other".into());
    s.finish_pair(current, ResultOfCheck::Checked(account("wrong path")))
        .unwrap();
    assert!(!s.pairing.busy(Codex));
    assert!(s.checked.is_empty());
    s.tool_status(signed_out(Codex), true).unwrap();
    let forgotten = s.start_sign_in(Codex).unwrap();
    s.act(Action::ForgetTool { tool: Codex }).unwrap();
    s.finish_pair(forgotten, ResultOfCheck::Checked(account("late")))
        .unwrap();
    assert!(!s.probes.contains_key(&Codex));
    assert!(s.journal.entries.iter().all(|e| e.tool != Some(Codex)));
    s.tool_status(account("A"), true).unwrap();
    s.tool_status(signed_out(Claude), true).unwrap();
    let mut jobs = s.start_checks([Codex, Claude].into()).unwrap();
    let i = jobs.iter().position(|j| j.tool() == Codex).unwrap();
    assert!(s
        .finish_pair(jobs.remove(i), ResultOfCheck::Checked(account("B")))
        .is_err());
    assert!(s.mode == Mode::Welcome);
    s.finish_pair(
        jobs.pop().unwrap(),
        ResultOfCheck::Checked(signed_out(Claude)),
    )
    .unwrap();
    assert!(s.checked.is_empty());
    assert!(s.pairing.status().is_empty());
    assert!(s.probes.is_empty());
}

#[cfg(unix)]
fn fixture(dir: &Path, tool: Provider, script: &str) -> Probe {
    use std::os::unix::fs::PermissionsExt;
    let path = dir.join(tool.name());
    std::fs::write(
        &path,
        format!("#!/bin/sh\nset -eu\ncd \"${{0%/*}}\"\n{script}\n"),
    )
    .unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
    crew_providers::cli::detect(tool, Some(&path))
}

#[cfg(unix)]
#[tokio::test]
async fn a_fast_result_allows_project_selection_before_the_other_cli_and_sign_in_rechecks() {
    use std::time::Duration;
    use vibemon_desktop::journal::{Outcome, Step};
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let mut s = open(dir, false);
    let codex = fixture(
        dir,
        Codex,
        r#"case "$*" in
    --version) echo "codex-cli 0.177.4";;
    "app-server --listen stdio://")
        read -r init
        echo '{"id":1,"result":{}}'
        read -r ready
        read -r check
        echo '{"id":2,"result":{"account":{"email":"synthetic@example.invalid"}}}' ;;
    login) touch wrong-login; exit 1;;
    *) exit 9;;
esac"#,
    );
    let claude = fixture(
        dir,
        Claude,
        r#"case "$*" in
    --version) echo "2.1.351 (Claude Code)";;
    "auth status --json")
        touch waiting
        until test -f continue; do sleep 0.02; done
        if test -f signed; then
          echo '{"loggedIn":true,"email":"synthetic@example.invalid"}'
        else
          echo '{"loggedIn":false}'
          exit 1
        fi ;;
    "auth login") echo 'auth-stdout-canary'; echo 'auth-stderr-canary' >&2; touch signed;;
    *) exit 9;;
esac"#,
    );
    s.tool_status(codex, false).unwrap();
    s.tool_status(claude, false).unwrap();
    let mut jobs = s.start_checks([Codex, Claude].into()).unwrap();
    assert_eq!(s.pairing.status().len(), 2);
    let i = jobs.iter().position(|j| j.tool() == Claude).unwrap();
    let mut slow = jobs.remove(i);
    let delayed = tokio::spawn(async move {
        let result = slow.run(|_| panic!("unexpected login")).await;
        (slow, result)
    });
    tokio::time::timeout(Duration::from_secs(5), async {
        while !dir.join("waiting").is_file() {
            tokio::time::sleep(Duration::from_millis(15)).await;
        }
    })
    .await
    .unwrap();
    let mut fast = jobs.pop().unwrap();
    let result = fast.run(|_| panic!("unexpected login")).await;
    s.finish_pair(fast, result).unwrap();
    assert_eq!(s.checked, [Codex].into());
    assert!(s.pairing.busy(Claude));
    assert!(!dir.join("wrong-login").exists() && !dir.join("signed").exists());
    let folder = dir.join("Project");
    std::fs::create_dir(&folder).unwrap();
    s.new_project(
        &folder,
        "Example".into(),
        Consent {
            tools: [Codex].into(),
            ..Default::default()
        },
        Brand::default(),
    )
    .unwrap();
    std::fs::write(dir.join("continue"), "").unwrap();
    let (slow, result) = delayed.await.unwrap();
    s.finish_pair(slow, result).unwrap();
    assert_eq!(s.probes[&Claude].state, "signedOut");
    let mut login = s.start_sign_in(Claude).unwrap();
    let result = login.run(|j| s.confirming(j)).await;
    assert_eq!(s.pairing.status()[&Claude].phase, Phase::Confirming);
    s.finish_pair(login, result).unwrap();
    assert_eq!(s.checked, [Codex, Claude].into());
    assert!(s
        .journal
        .entries
        .iter()
        .any(|e| e.step == Step::SignIn && e.outcome == Outcome::Verified));
    let report = serde_json::to_string(&s.report(clock().0)).unwrap();
    for value in [
        "auth-stdout-canary",
        "auth-stderr-canary",
        "synthetic@example.invalid",
    ] {
        assert!(!report.contains(value));
    }
    assert!(s.data.listening.is_empty());
    assert_eq!(
        s.data.desk.projects.values().next().unwrap().consent.tools,
        [Codex].into()
    );
    println!("QUICK_PAIR checks=2 first_ready=1 project_while_waiting=1 sign_in=1 rechecked=1 output_leaks=0 monitoring=0");
}
