//! Only new project-local files are created. Files belonging to a person
//! or another integration are never parsed and rewritten as a side effect.
use super::*;
use std::{
    fs,
    io::{ErrorKind, Write},
};
use uuid::Uuid;

const CLAUDE_SKILL: &str = ".claude/skills/vibemon/SKILL.md";
const CODEX_SKILL: &str = ".agents/skills/vibemon/SKILL.md";
const CODEX_POLICY: &str = ".agents/skills/vibemon/agents/openai.yaml";
/// The command for every project has these words too.
pub(crate) const HANDOFF: &str = r#"On an explicit handoff request, use only this conversation and completed tool results for the current project. Write a plain-text reply in the user's language, one short line per field. Preserve these four field labels and the vertical bars exactly. The values below describe the content to write.

Title | A short, specific title for this change
Done | The concrete result, including measured before and after values in the same units if available
Unverified | What remains unverified, or a single dash if unknown
Next | One concrete next action, or a single dash if unknown

Never invent measurements, test outcomes or completed work. Do not include private identifiers, secrets, home paths or raw logs. Only return the reply in the chat. Do not change files, execute commands, publish, or contact external services."#;
const ELSE: &str = "If the user did not request a handoff, explain how to invoke it.";
const POLICY: &str = "policy:\n  allow_implicit_invocation: false\n";

#[derive(Clone)]
struct File {
    root: PathBuf,
    identity: String,
    path: PathBuf,
    body: Vec<u8>,
}

fn files(f: &Folder, c: &Connection) -> Result<Vec<File>> {
    require(c.tool < 2 && Uuid::parse_str(&c.id).is_ok(), &denied())?;
    let root = Path::new(&f.path);
    require(
        os::FolderId::check(root).is_ok_and(|id| id.tag() == c.directory),
        &denied(),
    )?;
    let part = |path: &str, body: String| File {
        root: root.to_owned(),
        identity: c.directory.clone(),
        path: root.join(path),
        body: body.into_bytes(),
    };
    let codex = c.tool == 1;
    let id = &c.id;
    let binary = &c.executable;
    match c.kind {
        COMMAND => {
            let (path, flags, args) = if codex {
                (CODEX_SKILL, "", "Usage: $vibemon handoff")
            } else {
                (
                    CLAUDE_SKILL,
                    "disable-model-invocation: true\nargument-hint: handoff\n",
                    "Usage: /vibemon handoff\nRequested action: $ARGUMENTS",
                )
            };
            let skill=format!("---\nname: vibemon\ndescription: Summarize verified work for an explicit Vibemon project handoff.\n{flags}---\n\n<!-- Vibemon project connection {id} -->\n{args}\n\n{HANDOFF} {ELSE}\n");
            let mut entries = vec![part(path, skill)];
            if codex {
                entries.push(part(
                    CODEX_POLICY,
                    format!("# Vibemon project connection {id}\n{POLICY}"),
                ))
            }
            Ok(entries)
        }
        MCP => {
            let args = ["--vibemon-mcp", id.as_str()];
            // TOML basic strings and ordinary JSON strings use the same
            // escapes for these absolute paths (control bytes are refused).
            let file = if codex {
                part(
                    ".codex/config.toml",
                    format!(
                        "[mcp_servers.vibemon]\ncommand = {}\nargs = {}\n",
                        json!(binary),
                        json!(args)
                    ),
                )
            } else {
                part(
                    ".mcp.json",
                    format!(
                        "{:#}\n",
                        json!({"mcpServers":{"vibemon":{"type":"stdio","command":binary,"args":args}}})
                    ),
                )
            };
            Ok(vec![file])
        }
        HOOK => {
            // A command hook has a shell string, unlike MCP's argv array.
            // Never embed user-supplied project paths, prompts or arguments.
            let path = if codex {
                ".codex/hooks.json"
            } else {
                ".claude/settings.local.json"
            };
            let program = binary.replace('\\', "/");
            require(
                !program
                    .chars()
                    .any(|ch| ch.is_control() || "\"$`%!&|<>^".contains(ch)),
                &denied(),
            )?;
            let command = format!("\"{program}\" --vibemon-signal {id}");
            Ok(vec![part(
                path,
                format!(
                    "{:#}\n",
                    json!({"hooks":{"Stop":[{"hooks":[{"type":"command","command":command,"timeout":3}]}]}})
                ),
            )])
        }
        _ => Err(denied()),
    }
}

impl File {
    fn parent(&self, create: bool) -> Result<bool> {
        let id = os::FolderId::check(&self.root).map_err(|_| denied())?;
        require(id.tag() == self.identity, &denied())?;
        let parent = self.path.parent().ok_or_else(denied)?;
        let mut here = self.root.clone();
        for part in parent
            .strip_prefix(&here)
            .map_err(|_| denied())?
            .components()
        {
            here.push(part);
            if missing(&here)? {
                if !create {
                    return Ok(false);
                }
                fs::create_dir(&here).map_err(|_| denied())?;
            }
            require(os::inside(&self.root, &here) && here.is_dir(), &denied())?;
        }
        Ok(true)
    }
    fn available(&self) -> Result<bool> {
        if !self.parent(false)? {
            return Ok(true);
        }
        missing(&self.path)
    }
    fn matches(&self) -> bool {
        self.parent(false) == Ok(true)
            && os::read_file(&self.path, self.body.len()).is_ok_and(|s| s == self.body)
    }
    fn create(&self) -> Result<()> {
        self.parent(true)?;
        let mut options = fs::OpenOptions::new();
        options.create_new(true).write(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&self.path).map_err(|_| denied())?;
        if file
            .write_all(&self.body)
            .and_then(|_| file.sync_all())
            .is_err()
        {
            drop(file);
            if self.matches() {
                let _ = fs::remove_file(&self.path);
            }
            return Err(denied());
        }
        Ok(())
    }
    fn remove(&self) -> Result<()> {
        require(self.matches(), &denied())?;
        fs::remove_file(&self.path).map_err(|_| denied())
    }
}

fn missing(path: &Path) -> Result<bool> {
    match path.symlink_metadata() {
        Ok(_) => Ok(false),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(true),
        Err(_) => Err(denied()),
    }
}

/// Existing Vibemon collector installs already receive Stop. Do not register
/// a second source, even though this client uses the event only as a wake-up.
fn collector(home: &Path, root: &Path, tool: u8) -> Result<bool> {
    if [".vibemon/notify.sh", ".vibemon/notify.py"]
        .iter()
        .any(|name| !matches!(missing(&home.join(name)), Ok(true)))
    {
        return Ok(true);
    }
    let (variable, base, paths) = if tool == 0 {
        (
            "CLAUDE_CONFIG_DIR",
            ".claude",
            ["settings.json", "settings.local.json"],
        )
    } else {
        ("CODEX_HOME", ".codex", ["config.toml", "hooks.json"])
    };
    let mut dirs = vec![home.join(base), root.join(base)];
    if let Some(dir) = std::env::var_os(variable)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute() && p.starts_with(home))
    {
        dirs.push(dir);
    }
    for dir in dirs {
        if missing(&dir)? {
            continue;
        }
        require(os::canonical(&dir).is_ok_and(|p| p == dir), &denied())?;
        for relative in paths {
            let path = dir.join(relative);
            if missing(&path)? {
                continue;
            }
            let data = os::read_file(&path, 1024 * 1024).map_err(|_| denied())?;
            let text = String::from_utf8_lossy(&data).to_ascii_lowercase();
            if text.contains("vibemon")
                && (text.contains("notify.sh")
                    || text.contains("notify.py")
                    || text.contains("--vibemon-signal"))
            {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

pub(super) fn intact(folder: &Folder, connection: &Connection) -> bool {
    files(folder, connection).is_ok_and(|entries| entries.iter().all(File::matches))
}

#[derive(Default)]
pub(super) struct Transaction {
    add: Vec<File>,
    remove: Vec<File>,
    created: usize,
    removed: usize,
}

impl Transaction {
    pub(super) fn connect(
        &mut self,
        folder: &Folder,
        wanted: Target,
        change: &Change,
        home: &Path,
        binary: &Path,
        now: i64,
    ) -> Result<Connection> {
        let root = Path::new(&folder.path);
        let directory = os::FolderId::check(root).map_err(|_| denied())?.tag();
        let executable = binary.to_str().ok_or_else(denied)?;
        require(
            binary.is_absolute() && !executable.chars().any(char::is_control) && root != home,
            &denied(),
        )?;
        let previous = folder
            .connections
            .iter()
            .find(|c| c.kind == change.kind && c.tool == wanted.tool);
        let mut link = Connection {
            id: previous
                .map(|c| c.id.clone())
                .unwrap_or_else(|| Uuid::new_v4().to_string()),
            kind: change.kind,
            tool: wanted.tool,
            grants: change.grants.clone(),
            hours: change.hours,
            expires: if change.kind == MCP {
                now.saturating_add(change.hours as i64 * 3600)
            } else {
                0
            },
            executable: if change.kind == COMMAND {
                String::new()
            } else {
                executable.to_owned()
            },
            directory,
        };
        link.grants.sort_unstable();
        link.grants.dedup();
        let new_files = files(folder, &link)?;
        if let Some(c) = previous {
            // An unchanged installation only needs a vault grant update.
            // Moving the app requires explicitly disconnecting the old path.
            require(
                c.executable == link.executable && c.directory == link.directory,
                &denied(),
            )?;
            for file in new_files {
                if file.available()? {
                    self.add.push(file)
                } else {
                    require(file.matches(), &denied())?;
                }
            }
        } else {
            if link.kind == HOOK && collector(home, root, wanted.tool)? {
                return Err(tr(
                    "Another Vibemon hook is already installed. Keep using local history.",
                )
                .into());
            }
            if link.kind == COMMAND && wanted.tool == 0 {
                require(
                    missing(&root.join(".claude/commands/vibemon.md"))?,
                    &denied(),
                )?;
            }
            for entry in new_files {
                require(entry.available()?, &denied())?;
                self.add.push(entry);
            }
        }
        Ok(link)
    }
    pub(super) fn disconnect(&mut self, f: &Folder, c: &Connection) -> Result<()> {
        // A user edit must never prevent revocation. Leave modified files
        // and unavailable or replaced folders alone.
        if let Ok(entries) = files(f, c) {
            self.remove
                .extend(entries.into_iter().filter(File::matches));
        }
        Ok(())
    }

    pub(super) fn commit(&mut self) -> Result<()> {
        for file in &self.add {
            if let Err(err) = file.create() {
                self.undo();
                return Err(err);
            }
            self.created += 1;
        }
        for file in &self.remove {
            if let Err(err) = file.remove() {
                self.undo();
                return Err(err);
            }
            self.removed += 1;
        }
        Ok(())
    }
    pub(super) fn undo(&mut self) {
        for file in self.remove.iter().take(self.removed).rev() {
            let _ = file.create();
        }
        for file in self.add.iter().take(self.created).rev() {
            let _ = file.remove();
        }
    }
}
