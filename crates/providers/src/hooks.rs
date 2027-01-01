//! Two-phase installation. A preview contains the proposed events, never the user's JSON.
use crew_core::{digest, key, require, Provider, Result};
use crew_platform::{atomic, is_link, read_file};
use fs2::FileExt;
use jsonc_parser::{
    cst::{CstInputValue as In, CstRootNode},
    parse_to_serde_value,
};
use serde::Serialize;
use serde_json::Value;
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

const CODEX: &[&str] = &[
    "SessionStart",
    "UserPromptSubmit",
    "PostToolUse",
    "PermissionRequest",
    "PostModelRequest",
    "Stop",
    "Interrupt",
    "SessionEnd",
];
const CLAUDE: &[&str] = &[
    "SessionStart",
    "UserPromptSubmit",
    "PermissionRequest",
    "PostToolUse",
    "PostToolUseFailure",
    "PermissionDenied",
    "Notification",
    "Stop",
    "StopFailure",
    "Interrupt",
    "SessionEnd",
    "PreCompact",
    "PostCompact",
    "SubagentStop",
];
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub tool: Provider,
    pub plan: String,
    pub remove: bool,
    pub file: String,
    pub events: Vec<String>,
    pub state: String,
    pub needs_review: bool,
}
pub fn settings(home: &Path, tool: Provider) -> PathBuf {
    match tool {
        Provider::Codex => std::env::var_os("CODEX_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".codex"))
            .join("hooks.json"),
        Provider::Claude => std::env::var_os("CLAUDE_CONFIG_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".claude"))
            .join("settings.json"),
    }
}
fn hook(tool: Provider, exe: &Path) -> Result<In> {
    let path = exe.to_str().ok_or("Unsupported path")?;
    require(
        exe.is_absolute() && !path.chars().any(|c| matches!(c, '\n' | '\r' | '\0' | '"')),
        "Choose a local application path",
    )?;
    let mut props = vec![
        ("type".into(), "command".into()),
        ("timeout".into(), 2i64.into()),
    ];
    if tool == Provider::Claude {
        props.push(("command".into(), path.into()));
        props.push(("args".into(), In::Array(vec!["claude".into()])));
    } else {
        #[cfg(unix)]
        let command = format!("'{}' codex", path.replace('\'', "'\\''"));
        #[cfg(windows)]
        let command = {
            require(
                !path.chars().any(|c| "%!&|^<>$`".contains(c)),
                "Choose a simple local installation path",
            )?;
            format!("\"{}\" codex", path.replace('\\', "/"))
        };
        props.push(("command".into(), command.into()));
    }
    Ok(In::Object(vec![(
        "hooks".into(),
        In::Array(vec![In::Object(props)]),
    )]))
}
fn snapshot(path: &Path) -> Result<String> {
    match read_file(path, 2_097_152) {
        Ok(bytes) => String::from_utf8(bytes).map_err(|_| "Check settings encoding".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok("{}".into()),
        _ => Err("Could not read a regular settings file".into()),
    }
}
fn parse(s: &str) -> Result<Value> {
    parse_to_serde_value(s, &Default::default())
        .map_err(|_| "Check the existing hook format".into())
}
fn old(s: &str) -> bool {
    let lower = s.to_lowercase();
    (lower.contains("vibemon")
        && ["notify.py", "notify.sh", "notify.ps1", "vibemon-relay"]
            .iter()
            .any(|v| lower.contains(v)))
        || lower.contains("vibemon-hook")
}
pub fn conflicts(project: &Path, tool: Provider) -> Result<bool> {
    let candidates: &[&str] = match tool {
        Provider::Claude => &[".claude/settings.json", ".claude/settings.local.json"],
        Provider::Codex => &[".codex/hooks.json", ".codex/config.toml"],
    };
    for candidate in candidates {
        let p = project.join(candidate);
        if p.symlink_metadata().is_ok() {
            require(
                crew_platform::inside(project, &p),
                "Project configuration crosses the selected folder",
            )?;
            if old(&snapshot(&p)?) {
                return Ok(true);
            }
        }
    }
    Ok(false)
}
fn generate(
    path: &Path,
    exe: &Path,
    tool: Provider,
    remove: bool,
) -> Result<(Preview, String, String)> {
    require(
        path.is_absolute() && !crew_platform::network_path(path.to_str().unwrap_or("")),
        "Settings must be local",
    )?;
    let parent = path.parent().ok_or("Invalid settings location")?;
    if let Ok(m) = parent.symlink_metadata() {
        require(
            m.is_dir() && !is_link(&m),
            "Choose a regular configuration directory",
        )?;
    }
    let input = snapshot(path)?;
    let parsed = parse(&input)?;
    require(parsed.is_object(), "Settings must be a JSON object")?;
    let root = CstRootNode::parse(&input, &Default::default())
        .map_err(|_| "Check the existing hook format")?;
    let obj = root.object_value().ok_or("Unsupported settings")?;
    for object in [Some(obj.clone()), obj.object_value("hooks")]
        .into_iter()
        .flatten()
    {
        let mut seen = BTreeSet::new();
        for v in object.properties() {
            let label = v
                .name()
                .and_then(|v| v.decoded_value().ok())
                .ok_or("Invalid property")?;
            require(seen.insert(label), "Duplicate configuration key")?;
        }
    }
    let hooks = obj
        .object_value_or_create("hooks")
        .ok_or("Leave unsupported hook settings unchanged")?;
    let template = hook(tool, exe)?;
    let mine = parsed_hook(tool, exe)?;
    let mut block = false;
    if let Some(entries) = parsed.get("hooks").and_then(Value::as_object) {
        for entries in entries.values() {
            let list = entries.as_array().ok_or("Unexpected hook shape")?;
            for entry in list {
                if *entry != mine && old(&entry.to_string()) {
                    block = true;
                }
            }
        }
    }
    if tool == Provider::Codex && !remove {
        let inline = path.with_file_name("config.toml");
        if inline.exists() && old(&snapshot(&inline)?) {
            block = true;
        }
    }
    let mut delta = Vec::new();
    if !block || remove {
        for &ev in if tool == Provider::Codex {
            CODEX
        } else {
            CLAUDE
        } {
            let array = if remove {
                hooks.array_value(ev)
            } else {
                hooks.array_value_or_create(ev)
            };
            let Some(array) = array else {
                require(remove, "Invalid hook group")?;
                continue;
            };
            let mut matches = 0;
            for entry in array.elements() {
                if parse(&entry.to_string())? == mine {
                    matches += 1;
                    if remove || matches > 1 {
                        entry.remove();
                    }
                }
            }
            if !remove && matches == 0 {
                array.append(template.clone());
            }
            if (remove && matches > 0) || (!remove && matches != 1) {
                delta.push(ev.to_owned())
            }
            if remove && matches > 0 && array.elements().is_empty() {
                if let Some(prop) = hooks.get(ev) {
                    prop.remove()
                }
            }
        }
    }
    let after = if delta.is_empty() {
        input.clone()
    } else {
        root.to_string()
    };
    let _ = parse(&after)?;
    let state = if block && !remove {
        "existingCollector"
    } else if delta.is_empty() {
        if remove {
            "absent"
        } else {
            "installed"
        }
    } else if remove {
        "remove"
    } else {
        "install"
    };
    let plan = key(&[
        tool.name(),
        state,
        &digest(&input),
        &digest(&after),
        exe.to_str().unwrap(),
    ]);
    Ok((
        Preview {
            plan,
            events: delta,
            tool,
            remove,
            state: state.into(),
            file: match tool {
                Provider::Codex => "Codex hooks.json",
                Provider::Claude => "Claude Code settings.json",
            }
            .into(),
            needs_review: !remove && !block,
        },
        input,
        after,
    ))
}
pub fn preview(path: &Path, exe: &Path, tool: Provider, remove: bool) -> Result<Preview> {
    generate(path, exe, tool, remove).map(|v| v.0)
}
/// A program that is being started at this moment may hold a copy of the open
/// file for an instant, so the lock is given back by hand.
struct Held(fs::File);
impl Drop for Held {
    fn drop(&mut self) {
        let _ = FileExt::unlock(&self.0);
    }
}
pub fn apply(
    path: &Path,
    exe: &Path,
    tool: Provider,
    remove: bool,
    agreed: &str,
) -> Result<Preview> {
    require(
        path.is_absolute() && !crew_platform::network_path(path.to_str().unwrap_or("")),
        "Settings must be local",
    )?;
    let parent = path.parent().ok_or("Invalid settings location")?;
    let (before, _, _) = generate(path, exe, tool, remove)?;
    require(
        before.plan == agreed && before.state != "existingCollector",
        "Check the current settings before changing them",
    )?;
    if before.events.is_empty() {
        return Ok(before);
    }
    fs::create_dir_all(parent).map_err(|_| "Cannot prepare settings")?;
    require(
        parent
            .symlink_metadata()
            .is_ok_and(|m| m.is_dir() && !is_link(&m)),
        "Choose a regular configuration directory",
    )?;
    if let Ok(m) = parent.join(".crew-lock").symlink_metadata() {
        require(m.is_file() && !is_link(&m), "Invalid settings lock")?;
    }
    let lock = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(parent.join(".crew-lock"))
        .map_err(|_| "Settings unavailable")?;
    lock.try_lock_exclusive()
        .map_err(|_| "Settings are being edited")?;
    let _held = Held(lock);
    let (changes, original, replacement) = generate(path, exe, tool, remove)?;
    require(
        changes.plan == agreed && snapshot(path)? == original,
        "Settings changed. Review again.",
    )?;
    atomic(path, replacement.as_bytes()).map_err(|_| "Cannot update settings")?;
    preview(path, exe, tool, remove)
}
/// Read-only diagnostics. A definition may be present on disk but still
/// require a review in the coding tool. This never edits a trust record.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Inspection {
    pub state: Health,
    pub expected: usize,
    pub found: usize,
    pub trusted: Option<usize>,
    pub disabled: usize,
}
#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Health {
    Missing,
    Conflict,
    Disabled,
    NeedsReview,
    Reviewed,
    Configured,
}
fn parsed_hook(tool: Provider, exe: &Path) -> Result<Value> {
    let example = CstRootNode::parse("{}", &Default::default()).map_err(|_| "Invalid template")?;
    example.set_value(hook(tool, exe)?);
    parse(&example.to_string())
}
fn group<'a>(doc: &'a Value, event: &str) -> &'a [Value] {
    doc.get("hooks")
        .and_then(|h| h.get(event))
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}
fn summarize(
    expected: usize,
    found: usize,
    trusted: Option<usize>,
    disabled: usize,
    conflict: bool,
) -> Inspection {
    let state = if conflict {
        Health::Conflict
    } else if disabled > 0 {
        Health::Disabled
    } else if found != expected {
        Health::Missing
    } else if let Some(n) = trusted {
        if n == expected {
            Health::Reviewed
        } else {
            Health::NeedsReview
        }
    } else {
        Health::Configured
    };
    Inspection {
        state,
        expected,
        found,
        trusted,
        disabled,
    }
}
/// Claude has no corresponding server trust count. Report only declarations
/// and local opt-outs. A delivery is separately observed by the runtime.
pub fn claude_status(project: &Path, path: &Path, exe: &Path) -> Result<Inspection> {
    require(
        crew_platform::exact(project, project),
        "Choose this project again",
    )?;
    let mut conflict = preview(path, exe, Provider::Claude, false)?.state == "existingCollector";
    let doc = parse(&snapshot(path)?)?;
    let blocked = |v: &Value| v["disableAllHooks"] == true || v["allowManagedHooksOnly"] == true;
    let mut off = blocked(&doc);
    for candidate in [".claude/settings.json", ".claude/settings.local.json"] {
        let file = project.join(candidate);
        if file.symlink_metadata().is_ok() {
            require(
                crew_platform::inside(project, &file),
                "Check the scope of this project",
            )?;
            let raw = snapshot(&file)?;
            conflict |= old(&raw);
            off |= blocked(&parse(&raw)?);
        }
    }
    let mine = parsed_hook(Provider::Claude, exe)?;
    let mut found = 0;
    for &name in CLAUDE {
        let n = group(&doc, name).iter().filter(|g| **g == mine).count();
        conflict |= n > 1;
        found += usize::from(n > 0);
    }
    Ok(summarize(
        CLAUDE.len(),
        found,
        None,
        if off { CLAUDE.len() } else { 0 },
        conflict,
    ))
}
pub(crate) fn codex_status(
    project: &Path,
    path: &Path,
    exe: &Path,
    raw: &Value,
) -> Result<Inspection> {
    let error = "No matching Codex hook information was returned";
    let data = raw["data"].as_array().ok_or(error)?;
    require(
        data.len() == 1
            && data[0]["cwd"]
                .as_str()
                .is_some_and(|p| crew_platform::exact(project, Path::new(p))),
        error,
    )?;
    let records = data[0]["hooks"].as_array().ok_or(error)?;
    require(
        records.len() <= 4096
            && data[0]
                .get("errors")
                .is_none_or(|v| v.as_array().is_some_and(Vec::is_empty)),
        error,
    )?;
    let mine = parsed_hook(Provider::Codex, exe)?;
    let wanted = mine["hooks"][0]["command"].as_str().ok_or(error)?;
    let mut seen = BTreeSet::new();
    let (mut trusted, mut disabled, mut conflict) = (0, 0, false);
    for h in records {
        let Some(command) = h["command"].as_str() else {
            continue;
        };
        if command != wanted {
            conflict |= old(command);
            continue;
        }
        let name = h["eventName"].as_str().ok_or(error)?;
        if h["source"] != "user"
            || h["sourcePath"].as_str().map(Path::new) != Some(path)
            || h["isManaged"] != false
            || h["handlerType"] != "command"
            || h["timeoutSec"] != 2
            || h["async"] != false
            || !h["matcher"].is_null()
            || !CODEX.iter().any(|ev| ev.eq_ignore_ascii_case(name))
            || !seen.insert(name.to_ascii_lowercase())
        {
            conflict = true;
            continue;
        }
        if h["enabled"] != true {
            disabled += 1
        } else if h["trustStatus"] == "trusted" {
            trusted += 1
        }
    }
    Ok(summarize(
        CODEX.len(),
        seen.len(),
        Some(trusted),
        disabled,
        conflict,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    #[test]
    fn redirecting_a_settings_folder_or_lock_blocks_changes() {
        let t = tempfile::tempdir().unwrap();
        let exe = t.path().join("vibemon-relay");
        let path = t.path().join("hooks.json");
        let tool = Provider::Codex;
        let plan = preview(&path, &exe, tool, false).unwrap();
        std::os::unix::fs::symlink(t.path().join("other"), t.path().join(".crew-lock")).unwrap();
        assert!(apply(&path, &exe, tool, false, &plan.plan).is_err());
        assert!(!path.exists() && !t.path().join("other").exists());
        let alias = t.path().join("linked");
        std::os::unix::fs::symlink(t.path(), &alias).unwrap();
        assert!(preview(&alias.join("hooks.json"), &exe, tool, false).is_err());
    }
    #[test]
    fn coexist_reinstall_remove_and_races() {
        for tool in [Provider::Codex, Provider::Claude] {
            let root = tempfile::tempdir().unwrap();
            let exe = root.path().join("New file/VibeMon/vibemon-relay");
            let path = root.path().join("settings.json");
            let original = r#"{// team comment
"trust":false,"hooks":{"Stop":[{"hooks":[{"command":"another-tool","type":"command"}]}]}}"#;
            fs::write(&path, original).unwrap();
            let plan = preview(&path, &exe, tool, false).unwrap();
            assert_eq!(plan.state, "install");
            assert_eq!(snapshot(&path).unwrap(), original);
            fs::write(&path, format!("{original}\n")).unwrap();
            assert!(apply(&path, &exe, tool, false, &plan.plan).is_err());
            let next = preview(&path, &exe, tool, false).unwrap();
            let done = apply(&path, &exe, tool, false, &next.plan).unwrap();
            assert_eq!(done.state, "installed");
            assert!(done.needs_review);
            let once = snapshot(&path).unwrap();
            assert!(once.contains("// team comment"));
            assert_eq!(parse(&once).unwrap()["trust"], false);
            apply(&path, &exe, tool, false, &done.plan).unwrap();
            assert_eq!(once, snapshot(&path).unwrap());
            assert_eq!(
                parse(&once).unwrap()["hooks"]["Stop"]
                    .as_array()
                    .unwrap()
                    .len(),
                2
            );
            let plan = preview(&path, &exe, tool, true).unwrap();
            apply(&path, &exe, tool, true, &plan.plan).unwrap();
            assert_eq!(
                parse(&snapshot(&path).unwrap()).unwrap(),
                parse(original).unwrap()
            );
            for cmd in [
                "bash ~/.vibemon/notify.sh prompt claude",
                "python ~/.vibemon/notify.py prompt codex",
            ] {
                let old = original.replace("another-tool", cmd);
                fs::write(&path, &old).unwrap();
                let plan = preview(&path, &exe, tool, false).unwrap();
                assert_eq!(plan.state, "existingCollector");
                assert!(apply(&path, &exe, tool, false, &plan.plan).is_err());
                assert_eq!(snapshot(&path).unwrap(), old);
            }
            for damaged in ["{bad", "[]", "{\"hooks\":1}", "{\"hooks\":{},\"hooks\":{}}"] {
                fs::write(&path, damaged).unwrap();
                assert!(preview(&path, &exe, tool, false).is_err());
                assert_eq!(snapshot(&path).unwrap(), damaged);
            }
        }
    }
    #[test]
    fn a_program_started_meanwhile_does_not_keep_the_settings_locked() {
        let temp = tempfile::tempdir().unwrap();
        let open = || fs::File::create(temp.path().join(".crew-lock")).unwrap();
        let held = Held(open());
        held.0.try_lock_exclusive().unwrap();
        let copy = held.0.try_clone().unwrap();
        assert!(open().try_lock_exclusive().is_err());
        drop(held);
        assert!(open().try_lock_exclusive().is_ok());
        drop(copy)
    }
    #[test]
    fn trust_never_equals_receipt_and_only_our_exact_rows_count() {
        use serde_json::json;
        let t = tempfile::tempdir().unwrap();
        let project = crew_platform::canonical(t.path()).unwrap();
        let codex = project.join("hooks.json");
        let exe = project.join("app folder").join("vibemon-relay");
        let mine = parsed_hook(Provider::Codex, &exe).unwrap();
        let rows=CODEX.iter().map(|name|json!({"source":"user","sourcePath":codex,"eventName":name,"enabled":true,"command":mine["hooks"][0]["command"],"handlerType":"command","trustStatus":"trusted","async":false,"timeoutSec":2,"isManaged":false})).collect::<Vec<_>>();
        let ok = json!({"data":[{"cwd":project,"hooks":rows}]});
        let read = |v: &Value| codex_status(&project, &codex, &exe, v);
        assert_eq!(read(&ok).unwrap().state, Health::Reviewed);
        for (name, value, want) in [
            ("trustStatus", json!("untrusted"), Health::NeedsReview),
            ("trustStatus", json!("future"), Health::NeedsReview),
            ("enabled", json!(false), Health::Disabled),
            ("source", json!("project"), Health::Conflict),
            ("handlerType", json!("other"), Health::Conflict),
            ("sourcePath", json!("different"), Health::Conflict),
            ("matcher", json!("Bash"), Health::Conflict),
            ("timeoutSec", json!(12), Health::Conflict),
            ("command", json!("another tool"), Health::Missing),
            (
                "command",
                json!("python ~/.vibemon/notify.py"),
                Health::Conflict,
            ),
        ] {
            let mut data = ok.clone();
            data["data"][0]["hooks"][1][name] = value;
            assert_eq!(read(&data).unwrap().state, want);
        }
        let mut extra = ok.clone();
        extra["data"][0]["hooks"]
            .as_array_mut()
            .unwrap()
            .push(json!({"command":"UNRELATED_PRIVATE_COMMAND"}));
        let summary = read(&extra).unwrap();
        assert_eq!(summary.state, Health::Reviewed);
        let text = serde_json::to_string(&summary).unwrap();
        assert!(!text.contains("UNRELATED") && !text.contains("app folder"));
        extra["data"][0]["hooks"]
            .as_array_mut()
            .unwrap()
            .push(rows[0].clone());
        assert_eq!(read(&extra).unwrap().state, Health::Conflict);
        extra["data"][0]["cwd"] = json!(project.join("other"));
        assert!(read(&extra).is_err());

        let cl = project.join("user-settings.json");
        let tool = Provider::Claude;
        let plan = preview(&cl, &exe, tool, false).unwrap();
        apply(&cl, &exe, tool, false, &plan.plan).unwrap();
        let before = snapshot(&cl).unwrap();
        let setup = claude_status(&project, &cl, &exe).unwrap();
        assert_eq!(
            (setup.state, setup.found, setup.trusted),
            (Health::Configured, 14, None)
        );
        let dir = project.join(".claude");
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("settings.json"), r#"{"disableAllHooks":true}"#).unwrap();
        assert_eq!(
            claude_status(&project, &cl, &exe).unwrap().state,
            Health::Disabled
        );
        assert_eq!(snapshot(&cl).unwrap(), before);
    }
}
