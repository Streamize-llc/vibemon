//! Starts the person's own coding tool on a piece they picked. It works in
//! the folder of the product, in the background, as a session of its own that
//! they can open and talk to. It may use what this app gives it for making a
//! piece. For everything else the person's own settings decide, and it is not
//! given the means to edit files of the project.
use crate::{
    errand::{explain, said_by},
    workshop::{FLAG, NAME},
    writer::{plain, Writer},
};
use buddy::i18n::trf;
use serde_json::{json, Value};
use std::{
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
};

/// What is started, and where. On Windows a tool can be a script, and a line
/// break or a quotation mark would cut its orders short, so there are none.
#[derive(Clone, Debug)]
pub struct Order {
    pub tool: Writer,
    pub program: PathBuf,
    /// The folder of the account, or nothing for the tool's own.
    pub dir: Option<PathBuf>,
    /// The folder of the product.
    pub at: PathBuf,
    /// This program, which is also the helper the tool talks to.
    pub binary: PathBuf,
    /// Where the connection to this app is written down for the tool.
    pub config: PathBuf,
    pub piece: String,
    pub title: String,
}
fn words(o: &Order) -> String {
    format!(
        "VibeMon, the app on this computer, asks you for the person who uses it: make the piece of content with the id {}. They picked it there and pressed the button for it. Call content_guide of the MCP server {NAME} first, then content_open with this id, and work the way they say until content_finish has answered. Do not stop to ask anything: where something is open, choose what serves the viewer. Do not change a file of this project, do not commit and do not post anything.",
        o.piece
    )
}
fn command(o: &Order) -> Command {
    let mut cmd = plain(o.tool, &o.program, o.dir.as_deref());
    cmd.current_dir(&o.at);
    let binary = o.binary.to_string_lossy();
    match o.tool {
        Writer::Claude => {
            let name: String = o
                .title
                .chars()
                .filter(|c| c.is_alphanumeric() || *c == ' ')
                .collect();
            cmd.args(["--bg", "--name"])
                .arg(format!("VibeMon {}", name.trim()))
                .arg("--mcp-config")
                .arg(&o.config)
                .arg("--allowedTools")
                .arg(format!("mcp__{NAME}"))
                .args(["--disallowedTools", "Edit", "Write", "NotebookEdit", "--"])
                .arg(words(o));
        }
        Writer::Codex => {
            let set = |key: &str, value: String| format!("mcp_servers.{NAME}.{key}={value}");
            cmd.args(["exec", "--json", "--skip-git-repo-check"])
                .args(["--sandbox", "read-only", "--color", "never"])
                .args(["-c", &set("command", quoted(&binary))])
                .args(["-c", &set("args", format!("[{}]", quoted(FLAG)))])
                .arg("-C")
                .arg(&o.at)
                .arg(words(o));
        }
    }
    cmd.stdin(Stdio::null());
    cmd
}
/// A text as the settings of Codex write it. Without quotation marks where it
/// can be, since those are what a script on Windows trips over.
fn quoted(text: &str) -> String {
    if text.contains(['\'', '\n']) {
        json!(text).to_string()
    } else {
        format!("'{text}'")
    }
}
fn connection(o: &Order) -> Value {
    json!({"mcpServers": {NAME: {"command": o.binary.to_string_lossy(), "args": [FLAG]}}})
}
/// A session that began.
pub struct Begun {
    /// The tool's name for it.
    pub job: String,
    /// Ends with the work, where the tool has no background of its own.
    pub child: Option<Child>,
}
pub fn begin(o: &Order) -> Result<Begun, String> {
    let mut cmd = command(o);
    let failed = |said: &str| explain(o.tool, &o.at.to_string_lossy(), said);
    if o.tool == Writer::Claude {
        let kept = o.config.parent().map(std::fs::create_dir_all);
        if !matches!(kept, Some(Ok(())))
            || std::fs::write(&o.config, connection(o).to_string()).is_err()
        {
            return Err(failed(""));
        }
        let said = said_by(cmd, o.tool).map_err(|said| failed(&said))?;
        return crate::errand::job(&said)
            .map(|job| Begun { job, child: None })
            .ok_or_else(|| failed(&said));
    }
    let mut child = cmd
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| trf("Couldn't start {tool}.", &[("tool", o.tool.name())]))?;
    let (send, hear) = std::sync::mpsc::channel();
    if let Some(out) = child.stdout.take() {
        // Read to its end, or the tool would stop when the pipe is full.
        std::thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                let id = serde_json::from_str::<Value>(&line)
                    .ok()
                    .and_then(|v| v["thread_id"].as_str().map(str::to_owned));
                if let Some(id) = id {
                    let _ = send.send(id);
                }
            }
        });
    }
    match hear.recv_timeout(std::time::Duration::from_secs(40)) {
        Ok(job) => Ok(Begun {
            job,
            child: Some(child),
        }),
        Err(_) => {
            let _ = child.kill();
            let _ = child.wait();
            Err(failed(""))
        }
    }
}
/// Ends the session of a piece. What it made so far stays.
pub fn stop(tool: Writer, program: &Path, dir: Option<&Path>, job: &str) {
    if tool != Writer::Claude || job.len() < 8 {
        return;
    }
    let _ = plain(tool, program, dir)
        .args(["stop", job])
        .current_dir(std::env::temp_dir())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn order(tool: Writer) -> Order {
        Order {
            tool,
            program: "/bin/tool".into(),
            dir: Some("/home/example/second".into()),
            at: std::env::temp_dir(),
            binary: "/Applications/Vibe mon.app/vibemon".into(),
            config: "/home/example/tool.json".into(),
            piece: "0123456789abcdef01234567".into(),
            title: "Together, or apart?".into(),
        }
    }
    fn args(o: &Order) -> Vec<String> {
        let cmd = command(o);
        cmd.get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn claude_gets_our_tools_and_no_means_to_edit() {
        let order = order(Writer::Claude);
        let a = args(&order);
        let after = |flag: &str| a.iter().position(|x| x == flag).map(|i| a[i + 1].clone());
        assert_eq!(a[0], "--bg");
        assert_eq!(after("--allowedTools").unwrap(), "mcp__vibemon-plugin");
        assert_eq!(after("--disallowedTools").unwrap(), "Edit");
        assert_eq!(after("--mcp-config").unwrap(), "/home/example/tool.json");
        assert_eq!(after("--name").unwrap(), "VibeMon Together or apart");
        assert!(a.iter().all(|x| !x.contains(['\n', '"'])));
        assert_eq!(
            connection(&order)["mcpServers"]["vibemon-plugin"]["command"],
            "/Applications/Vibe mon.app/vibemon"
        );
        // Nothing of the title or the brief can be read as an option.
        assert_eq!(a.iter().position(|x| x == "--").unwrap(), a.len() - 2);
        assert!(a.last().unwrap().contains("0123456789abcdef01234567"));
    }
    #[test]
    fn codex_reads_only_and_talks_to_us() {
        let a = args(&order(Writer::Codex));
        assert!(a.windows(2).any(|w| w == ["--sandbox", "read-only"]));
        assert!(a.contains(
            &"mcp_servers.vibemon-plugin.command='/Applications/Vibe mon.app/vibemon'".to_owned()
        ));
        assert!(a.contains(&"mcp_servers.vibemon-plugin.args=['--vibemon-plugin']".to_owned()));
        assert!(a.iter().all(|x| !x.contains(['\n', '"'])));
        assert_eq!(quoted("C:\\it's"), r#""C:\\it's""#);
    }
}
