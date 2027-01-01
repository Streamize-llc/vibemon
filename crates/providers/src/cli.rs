use crate::history::Codex;
use crew_core::{key, require, Provider, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    process::Command,
    time::timeout,
};
use zeroize::Zeroizing;
pub fn home() -> Result<PathBuf> {
    directories::BaseDirs::new()
        .map(|v| v.home_dir().to_path_buf())
        .ok_or("No local user directory".into())
}
fn node_bins(home: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(home.join(".nvm/versions/node")) else {
        return vec![];
    };
    let mut versions = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name();
            let mut parts = name.to_str()?.strip_prefix('v')?.split('.');
            let version: [u32; 3] = [
                parts.next()?.parse().ok()?,
                parts.next()?.parse().ok()?,
                parts.next()?.parse().ok()?,
            ];
            if parts.next().is_some() {
                return None;
            }
            Some((std::cmp::Reverse(version), entry.path().join("bin")))
        })
        .collect::<Vec<_>>();
    versions.sort_unstable();
    versions.into_iter().map(|(_, bin)| bin).collect()
}
fn locations() -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(home) = home() {
        for suffix in [
            ".local/bin",
            "bin",
            ".volta/bin",
            ".cargo/bin",
            "AppData/Local/Programs",
            "AppData/Roaming/npm",
            "scoop/shims",
        ] {
            candidates.push(home.join(suffix))
        }
        candidates.extend(node_bins(&home));
    }
    #[cfg(unix)]
    for path in [
        "/opt/homebrew/bin",
        "/usr/local/bin",
        "/usr/bin",
        "/bin",
        "/Applications/Codex.app/Contents/Resources",
    ] {
        candidates.push(path.into())
    }
    if let Some(path) = std::env::var_os("PATH") {
        candidates.extend(
            std::env::split_paths(&path)
                .filter(|p| p.is_absolute() && !crew_platform::network_path(&p.to_string_lossy())),
        )
    }
    candidates
}
/// A Mac without these has a `git` that only opens a window to install them.
#[cfg(target_os = "macos")]
fn developer_tools() -> bool {
    [
        "/Library/Developer/CommandLineTools/usr/bin/git",
        "/var/db/xcode_select_link/usr/bin/git",
        "/Applications/Xcode.app/Contents/Developer/usr/bin/git",
    ]
    .iter()
    .any(|p| Path::new(p).is_file())
}
pub fn locate(program: &str, selected: Option<&Path>) -> Result<PathBuf> {
    require(
        ["codex", "claude", "node", "git"].contains(&program),
        "Unknown application",
    )?;
    let names = if cfg!(windows) {
        vec![format!("{program}.exe")]
    } else {
        vec![program.into()]
    };
    let mut dirs = locations();
    if let Some(dir) = selected.and_then(Path::parent) {
        dirs = vec![dir.to_path_buf()]
    }
    for dir in dirs {
        for name in &names {
            let p = dir.join(name);
            if selected.is_some_and(|s| s != p) {
                continue;
            }
            if p.to_str().is_none()
                || !p.is_absolute()
                || crew_platform::network_path(&p.to_string_lossy())
            {
                continue;
            }
            if p.is_file() {
                #[cfg(target_os = "macos")]
                if p == Path::new("/usr/bin/git") && !developer_tools() {
                    continue;
                }
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    if !p
                        .metadata()
                        .is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
                    {
                        continue;
                    }
                }
                return Ok(p);
            }
        }
        #[cfg(windows)]
        if program == "codex" && selected.is_none() {
            let bundled=dir.join("node_modules/@openai/codex/node_modules/@openai/codex-win32-x64/vendor/x86_64-pc-windows-msvc/bin/codex.exe");
            if bundled.to_str().is_some() && bundled.is_file() {
                return Ok(bundled);
            }
        }
    }
    Err(format!("Install {program} or choose its executable"))
}
pub fn command(path: &Path) -> Result<Command> {
    require(
        path.is_absolute() && path.is_file(),
        "Check the selected application",
    )?;
    let mut cmd = Command::new(path);
    let mut dirs = vec![path.parent().unwrap().to_path_buf()];
    dirs.extend(locations());
    cmd.env_clear()
        .kill_on_drop(true)
        .current_dir(home()?)
        .env(
            "PATH",
            std::env::join_paths(dirs).map_err(|_| "Invalid tool path")?,
        )
        .env("DISABLE_TELEMETRY", "1")
        .env("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "1")
        .env("NO_COLOR", "1")
        .env("LANG", "en_US.UTF-8")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    for k in [
        "HOME",
        "USER",
        "USERPROFILE",
        "SystemRoot",
        "WINDIR",
        "TEMP",
        "TMP",
        "TMPDIR",
        "APPDATA",
        "LOCALAPPDATA",
        "PROGRAMDATA",
        "ProgramFiles",
        "ComSpec",
        "CODEX_HOME",
        "CLAUDE_CONFIG_DIR",
    ] {
        if let Some(value) = std::env::var_os(k) {
            cmd.env(k, value);
        }
    }
    #[cfg(windows)]
    cmd.creation_flags(0x08000000);
    Ok(cmd)
}
pub async fn output(
    cmd: &mut Command,
    input: Option<&[u8]>,
    max: usize,
    seconds: u64,
) -> Result<Zeroizing<Vec<u8>>> {
    let (status, data) = bounded_output(cmd, input, max, seconds).await?;
    require(status.success(), "Tool signed out, unavailable or managed")?;
    Ok(data)
}
async fn bounded_output(
    cmd: &mut Command,
    input: Option<&[u8]>,
    max: usize,
    seconds: u64,
) -> Result<(std::process::ExitStatus, Zeroizing<Vec<u8>>)> {
    let mut child = cmd.spawn().map_err(|_| "Could not start local tool")?;
    let mut stdin = child.stdin.take().ok_or("Request pipe unavailable")?;
    let mut stdout = child
        .stdout
        .take()
        .ok_or("Result pipe unavailable")?
        .take(max as u64 + 1);
    let work = async {
        if let Some(data) = input {
            stdin.write_all(data).await.map_err(|_| "Request failed")?
        }
        drop(stdin);
        let mut buffer = Zeroizing::new(Vec::new());
        stdout
            .read_to_end(&mut buffer)
            .await
            .map_err(|_| "Result unavailable")?;
        require(buffer.len() <= max, "Narrow the input scope")?;
        let status = child.wait().await.map_err(|_| "Tool unavailable")?;
        Ok((status, buffer))
    };
    let result = timeout(Duration::from_secs(seconds), work).await;
    if !matches!(result, Ok(Ok(_))) {
        let _ = child.kill().await;
    }
    result.map_err(|_| "Local tool timed out".to_owned())?
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Probe {
    pub tool: Provider,
    pub version: Option<String>,
    pub location: Option<String>,
    pub installed: bool,
    pub supported: bool,
    pub signed_in: bool,
    pub state: String,
    #[serde(skip)]
    pub account: Option<String>,
}
pub fn identity(tool: Provider, raw: &Value) -> Option<String> {
    let profile = match tool {
        Provider::Codex => raw.get("account")?,
        Provider::Claude => {
            if raw.get("loggedIn")?.as_bool() != Some(true) {
                return None;
            }
            raw
        }
    };
    let field = |k: &str| profile.get(k).and_then(Value::as_str).unwrap_or("").trim();
    let subjects = [field("accountId"), field("userId"), field("email")];
    if subjects.iter().all(|v| v.is_empty()) {
        return None;
    }
    let kind = profile
        .get("type")
        .or_else(|| profile.get("authMethod"))
        .and_then(Value::as_str)
        .unwrap_or("");
    Some(key(&[
        tool.name(),
        kind,
        subjects[0],
        subjects[1],
        subjects[2],
        field("orgId"),
        field("workspaceId"),
        field("organizationId"),
    ]))
}
pub(crate) fn classify_codex(value: &Value) -> Result<Option<String>> {
    match value.get("account") {
        Some(Value::Null) => Ok(None),
        Some(Value::Object(_)) => identity(Provider::Codex, value)
            .map(Some)
            .ok_or("Codex account unavailable".into()),
        _ => Err("Unsupported Codex status format".into()),
    }
}
fn classify_claude(code: Option<i32>, raw: &[u8]) -> Result<Option<String>> {
    let value: Value =
        serde_json::from_slice(raw).map_err(|_| "Unsupported Claude status format")?;
    // Some releases return exit 1 together with an explicit negative login.
    // Never infer a login from a failed command, malformed output or a timeout.
    if matches!(code, Some(0 | 1)) && value.get("loggedIn").and_then(Value::as_bool) == Some(false)
    {
        return Ok(None);
    }
    require(code == Some(0), "Claude login unavailable")?;
    require(
        value.get("loggedIn").and_then(Value::as_bool) == Some(true),
        "Unsupported Claude status format",
    )?;
    identity(Provider::Claude, &value)
        .map(Some)
        .ok_or("Claude account unavailable".into())
}
async fn claude_session(path: &Path) -> Result<Option<String>> {
    let (status, raw) = bounded_output(
        command(path)?.args(["auth", "status", "--json"]),
        None,
        131_072,
        18,
    )
    .await?;
    classify_claude(status.code(), &raw)
}
pub async fn claude_identity(path: &Path) -> Result<String> {
    claude_session(path)
        .await?
        .ok_or("Use Claude Code to sign in first".into())
}
// A local marker is a reason to show organization guidance. Its absence
// says nothing about policy delivered by a remote administrator.
fn policy_marker(paths: &[PathBuf]) -> bool {
    paths.iter().any(|p| {
        p.is_absolute()
            && !crew_platform::network_path(&p.to_string_lossy())
            && p.symlink_metadata().is_ok()
    })
}
fn managed(tool: Provider) -> bool {
    #[cfg(target_os = "macos")]
    let paths = match tool {
        Provider::Codex => vec![
            PathBuf::from("/etc/codex/requirements.toml"),
            "/etc/codex/managed_config.toml".into(),
        ],
        Provider::Claude => vec![
            PathBuf::from("/Library/Application Support/ClaudeCode/managed-settings.json"),
            "/Library/Managed Preferences/com.anthropic.claudecode.plist".into(),
        ],
    };
    #[cfg(windows)]
    let paths = match tool {
        Provider::Codex => std::env::var_os("ProgramData")
            .map(PathBuf::from)
            .map(|p| {
                vec![
                    p.join("OpenAI/Codex/requirements.toml"),
                    p.join("OpenAI/Codex/managed_config.toml"),
                ]
            })
            .unwrap_or_default(),
        Provider::Claude => std::env::var_os("ProgramFiles")
            .map(PathBuf::from)
            .map(|p| vec![p.join("ClaudeCode/managed-settings.json")])
            .unwrap_or_default(),
    };
    #[cfg(not(any(windows, target_os = "macos")))]
    let paths = Vec::new();
    policy_marker(&paths)
}
/// Passive discovery must never execute a file or query a vendor account.
pub fn detect(tool: Provider, selection: Option<&Path>) -> Probe {
    let mut result = Probe {
        tool,
        version: None,
        location: None,
        installed: false,
        supported: false,
        signed_in: false,
        state: "missing".into(),
        account: None,
    };
    let Ok(path) = locate(tool.name(), selection) else {
        return result;
    };
    result.location = Some(path.to_string_lossy().into_owned());
    result.installed = true;
    result.state = "detected".into();
    result
}

fn login_failure(reason: &str) -> &'static str {
    match reason {
        "Local tool timed out" | "Codex read timed out" => "loginTimeout",
        "Claude account unavailable" | "Codex account unavailable" => "accountUnavailable",
        "Unsupported Claude status format"
        | "Unsupported Codex status format"
        | "Codex schema changed"
        | "Empty RPC result" => "loginFormat",
        _ => "checkLogin",
    }
}

/// Hand the provider its own interactive login. Do not pipe credentials, scrape
/// URLs, or treat the exit status as proof of identity. The caller must verify
/// the same CLI again after a successful process exit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignInError {
    Failed,
    Timeout,
}

pub async fn sign_in(tool: Provider, path: &Path) -> std::result::Result<(), SignInError> {
    sign_in_with_limit(tool, path, Duration::from_secs(180)).await
}

// The Unix npm launcher starts a second process for the native CLI. Stopping
// only the launcher would leave a browser callback listener alive after cancel.
// Windows discovery accepts the native .exe directly, never a shell wrapper.
struct LoginChild(tokio::process::Child);
impl Drop for LoginChild {
    fn drop(&mut self) {
        #[cfg(unix)]
        if let Some(id) = self
            .0
            .id()
            .and_then(|v| libc::pid_t::try_from(v).ok())
            .filter(|&id| id > 1)
        {
            // SAFETY: process_group(0) below creates a private group. id() is
            // absent after wait has reaped our child. We never use a supplied PID.
            unsafe {
                libc::killpg(id, libc::SIGKILL);
            }
        }
    }
}

async fn sign_in_with_limit(
    tool: Provider,
    path: &Path,
    limit: Duration,
) -> std::result::Result<(), SignInError> {
    let path = locate(tool.name(), Some(path)).map_err(|_| SignInError::Failed)?;
    let mut cmd = command(&path).map_err(|_| SignInError::Failed)?;
    match tool {
        Provider::Claude => cmd.args(["auth", "login"]),
        Provider::Codex => cmd.arg("login"),
    };
    // The CLI handles the browser round trip. Never collect a code or link in
    // this process. Keep stdin open but unwritten while it waits for a browser.
    #[cfg(unix)]
    cmd.process_group(0);
    let mut child = LoginChild(
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .map_err(|_| SignInError::Failed)?,
    );
    let _input = child.0.stdin.take();
    match timeout(limit, child.0.wait()).await {
        Ok(Ok(status)) if status.success() => Ok(()),
        Ok(_) => Err(SignInError::Failed),
        Err(_) => Err(SignInError::Timeout),
    }
}

pub async fn probe(tool: Provider, selection: Option<&Path>, verify: bool) -> Probe {
    let mut result = detect(tool, selection);
    if !verify || !result.installed {
        return result;
    }
    result.state = "versionUnavailable".into();
    let Some(path) = result.location.as_deref().map(PathBuf::from) else {
        return result;
    };
    let Ok(mut cmd) = command(&path) else {
        return result;
    };
    let bytes = match output(cmd.arg("--version"), None, 4096, 6).await {
        Ok(v) => v,
        Err(reason) => {
            if reason == "Local tool timed out" {
                result.state = "versionTimeout".into();
            }
            return result;
        }
    };
    result.state = "versionFormat".into();
    let Ok(text) = std::str::from_utf8(&bytes) else {
        return result;
    };
    let Some(v) = text.split_whitespace().find(|x| {
        x.len() < 32
            && x.matches('.').count() == 2
            && x.split('.').all(|p| {
                !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()) && p.parse::<u32>().is_ok()
            })
    }) else {
        return result;
    };
    result.state = "unsupported".into();
    result.version = Some(v.into());
    let mut ver = v.split('.').map(|x| x.parse::<u32>().unwrap_or_default());
    let triple = (
        ver.next().unwrap_or_default(),
        ver.next().unwrap_or_default(),
        ver.next().unwrap_or_default(),
    );
    if triple
        < if tool == Provider::Codex {
            (0, 177, 4)
        } else {
            (2, 1, 347)
        }
    {
        return result;
    }
    result.supported = true;
    let state = match tool {
        Provider::Codex => {
            async {
                let mut rpc = Codex::open(&path).await?;
                let out = rpc.identity().await;
                rpc.close().await;
                out
            }
            .await
        }
        Provider::Claude => claude_session(&path).await,
    };
    let managed = managed(tool);
    result.state = match state {
        Ok(Some(id)) => {
            result.account = Some(id);
            result.signed_in = true;
            if managed {
                "managed"
            } else {
                "connected"
            }
        }
        _ if managed => "managedUnverified",
        Ok(None) => "signedOut",
        Err(e) => login_failure(&e),
    }
    .into();
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    #[tokio::test]
    async fn login_has_fixed_arguments_rejects_the_wrong_executable_and_times_out() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let exe = tmp.path().join("codex");
        std::fs::write(&exe, "#!/bin/sh\n[ \"$*\" = login ] || exit 9\nexit 0\n").unwrap();
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(
            sign_in(Provider::Claude, &exe).await,
            Err(SignInError::Failed)
        );
        assert_eq!(sign_in(Provider::Codex, &exe).await, Ok(()));
        std::fs::write(&exe, "#!/bin/sh\nexit 1\n").unwrap();
        assert_eq!(
            sign_in(Provider::Codex, &exe).await,
            Err(SignInError::Failed)
        );
        std::fs::write(&exe, "#!/bin/sh\nexec /bin/sleep 3\n").unwrap();
        assert_eq!(
            sign_in_with_limit(Provider::Codex, &exe, Duration::from_millis(100)).await,
            Err(SignInError::Timeout)
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn cancelled_login_terminates_our_wrapper_and_its_private_child() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let exe = tmp.path().join("codex");
        std::fs::write(
            &exe,
            r#"#!/bin/sh
cd "${0%/*}" || exit 1
(sleep 0.6; touch leftover) &
touch started
wait
"#,
        )
        .unwrap();
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o700)).unwrap();
        let guard = tokio::spawn(async move { sign_in(Provider::Codex, &exe).await });
        timeout(Duration::from_secs(4), async {
            while !tmp.path().join("started").exists() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        guard.abort();
        assert!(guard.await.unwrap_err().is_cancelled());
        tokio::time::sleep(Duration::from_millis(780)).await;
        assert!(!tmp.path().join("leftover").exists());
    }

    #[test]
    fn claude_status_distinguishes_explicit_logout_and_failed_commands() {
        let out = br#"{"loggedIn":false}"#;
        let valid = br#"{"loggedIn":true,"accountId":"sample"}"#;
        assert!(classify_claude(Some(0), valid).unwrap().is_some());
        for code in [Some(0), Some(1)] {
            assert_eq!(classify_claude(code, out).unwrap(), None)
        }
        for code in [Some(1), Some(2), None] {
            assert!(classify_claude(code, valid).is_err())
        }
        for bytes in [
            b"{}".as_slice(),
            b"error",
            br#"{"loggedIn":true}"#,
            br#"{"loggedIn":"false"}"#,
        ] {
            assert!(classify_claude(Some(0), bytes).is_err());
        }
        assert!(classify_claude(None, out).is_err());
        assert!(classify_claude(Some(2), out).is_err());
    }
    #[test]
    fn explicit_logout_requires_valid_status_and_timeouts_stay_separate() {
        use serde_json::json;
        assert_eq!(classify_codex(&json!({"account": null})).unwrap(), None);
        assert_eq!(
            login_failure(&classify_codex(&json!({})).unwrap_err()),
            "loginFormat"
        );
        assert_eq!(
            login_failure(&classify_codex(&json!({"account":{"type":"apiKey"}})).unwrap_err()),
            "accountUnavailable"
        );
        assert_eq!(
            login_failure(&classify_claude(Some(0), br#"{"loggedIn":true}"#).unwrap_err()),
            "accountUnavailable"
        );
        assert_eq!(
            login_failure(&classify_claude(Some(0), b"{}").unwrap_err()),
            "loginFormat"
        );
        assert_eq!(login_failure("Codex read timed out"), "loginTimeout");
        assert_eq!(login_failure("Local tool timed out"), "loginTimeout");
        assert_eq!(login_failure("opaque CLI error"), "checkLogin");
    }
    #[test]
    fn identity_distinguishes_members_and_workspaces() {
        for tool in [Provider::Codex, Provider::Claude] {
            let id = |mail: &str, space: &str| {
                let entry = serde_json::json!({"loggedIn":true,"accountId":"shared","email":mail,"workspaceId":space});
                let profile = if tool == Provider::Codex {
                    serde_json::json!({"account":entry})
                } else {
                    entry
                };
                identity(tool, &profile).unwrap()
            };
            assert_ne!(
                id("one@example.invalid", "work"),
                id("two@example.invalid", "work")
            );
            assert_ne!(
                id("one@example.invalid", "work"),
                id("one@example.invalid", "home")
            );
        }
    }
    #[test]
    fn finder_style_path_prefers_newer_node_versions() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join(".nvm/versions/node");
        for version in [
            "v9.9.9",
            "v26.9.1",
            "v26.11.0",
            "v26.11.12",
            "v26.11.2",
            "alias",
            "v27.1.x",
            "v27.0.0.bak",
        ] {
            std::fs::create_dir_all(root.join(version).join("bin")).unwrap();
        }
        let versions = node_bins(tmp.path())
            .into_iter()
            .map(|p| {
                p.parent()
                    .unwrap()
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect::<Vec<_>>();
        assert_eq!(
            versions,
            ["v26.11.12", "v26.11.2", "v26.11.0", "v26.9.1", "v9.9.9"]
        );
    }
    #[test]
    fn policy_markers_are_advisory_and_only_require_metadata() {
        let t = tempfile::tempdir().unwrap();
        let paths = [
            t.path().join("requirements.toml"),
            t.path().join("managed-settings.json"),
        ];
        for p in &paths {
            assert!(!policy_marker(&paths));
            std::fs::write(p, b"opaque policy contents").unwrap();
            assert!(policy_marker(&paths));
            std::fs::remove_file(p).unwrap();
        }
    }
}
