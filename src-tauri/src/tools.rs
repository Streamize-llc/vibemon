//! Optional project connections. A helper never unlocks the vault. It asks
//! the running app for one authorized, masked view through user-local IPC.
use buddy::{
    i18n::tr,
    mask,
    state::{Connection, Folder, Store, DONE},
};
use crew_core::{require, Result};
use crew_platform as os;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub(crate) mod install;
pub(crate) mod rpc;

pub use rpc::cli;
const COMMAND: u8 = 0;
const MCP: u8 = 1;
const HOOK: u8 = 2;
const NAMES: [&str; 4] = [
    "list_projects",
    "get_progress",
    "get_handoff",
    "get_context",
];

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Change {
    kind: u8,
    grants: Vec<u8>,
    hours: u16,
    links: Vec<Target>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(deny_unknown_fields)]
struct Target {
    project: u64,
    tool: u8,
}

#[derive(Serialize)]
pub struct Binding {
    project: u64,
    kind: u8,
    tool: u8,
    hours: u16,
    expires: i64,
    grants: Vec<u8>,
    status: &'static str,
}

fn denied() -> String {
    tr("Check the project folder and existing coding tool settings. No other configuration can be replaced.").into()
}

fn target(folder: &Folder, connection: &Connection) -> Target {
    Target {
        project: folder.id,
        tool: connection.tool,
    }
}

fn active(store: &Store, folder: &Folder, connection: &Connection, now: i64) -> bool {
    folder.on
        && store.sources.get(connection.tool as usize) == Some(&true)
        && (connection.kind != MCP || now < connection.expires)
        && install::intact(folder, connection)
}

/// Only enumerate existing local grants. Opening Settings never reads
/// unrelated tool configuration or creates a file.
pub fn status(store: &Store, now: i64) -> Vec<Binding> {
    let mut list = Vec::new();
    for folder in &store.folders {
        for connection in &folder.connections {
            let status = if connection.kind == MCP && now >= connection.expires {
                "expired"
            } else if !folder.on || store.sources.get(connection.tool as usize) != Some(&true) {
                "paused"
            } else if install::intact(folder, connection) {
                "linked"
            } else {
                "conflict"
            };
            list.push(Binding {
                project: folder.id,
                tool: connection.tool,
                kind: connection.kind,
                grants: connection.grants.clone(),
                hours: connection.hours,
                expires: connection.expires,
                status,
            });
        }
    }
    list
}

pub fn parse(raw: &str) -> Result<Change> {
    require(raw.len() <= 32768, &denied())?;
    let change: Change = serde_json::from_str(raw).map_err(|_| denied())?;
    require(
        change.kind <= HOOK
            && matches!(change.hours, 24 | 168 | 720)
            && change.links.len() <= 256
            && change.links.iter().all(|t| t.tool <= 1)
            && change.grants.len() <= 4
            && change.grants.iter().all(|&g| (g as usize) < NAMES.len())
            && (change.links.is_empty() || (change.kind == MCP) != change.grants.is_empty()),
        &denied(),
    )?;
    Ok(change)
}

type Plan = (install::Transaction, Vec<(u64, Connection)>);

/// Preflight may inspect fixed configuration locations after the user
/// requests review. It cannot create, remove, or change any file.
pub fn preview(store: &Store, change: &Change, now: i64, home: &Path, binary: &Path) -> Result<()> {
    plan(store, change, now, home, binary).map(|_| ())
}

fn plan(store: &Store, change: &Change, now: i64, home: &Path, executable: &Path) -> Result<Plan> {
    use std::collections::BTreeSet;
    let requested: BTreeSet<Target> = change.links.iter().copied().collect();
    require(requested.len() == change.links.len(), &denied())?;
    let mut changes = install::Transaction::default();
    let mut next = Vec::new();
    for wanted in &requested {
        let f = store
            .folders
            .iter()
            .find(|f| f.id == wanted.project && f.on)
            .ok_or_else(denied)?;
        let tool = wanted.tool as usize;
        require(
            store.sources[tool]
                && store
                    .found
                    .iter()
                    .any(|d| d.path == f.path && [d.claude, d.codex][tool] > 0),
            &denied(),
        )?;
        let connection = changes.connect(f, *wanted, change, home, executable, now)?;
        next.push((wanted.project, connection));
    }
    for f in &store.folders {
        for c in &f.connections {
            if c.kind == change.kind && !requested.contains(&target(f, c)) {
                changes.disconnect(f, c)?;
            }
        }
    }

    Ok((changes, next))
}
/// Apply the complete selection for one connection kind. Preflight every
/// target, including removals. Keep the previous state on I/O or vault errors.
pub fn apply(
    store: &mut Store,
    change: Change,
    now: i64,
    home: &Path,
    executable: &Path,
    save: impl FnOnce(&Store) -> Result<()>,
) -> Result<Vec<Binding>> {
    let (mut changes, next) = plan(store, &change, now, home, executable)?;
    changes.commit()?;
    let mut old = Vec::new();
    for f in &mut store.folders {
        old.push(std::mem::take(&mut f.connections));
        f.connections = old
            .last()
            .expect("saved connections")
            .iter()
            .filter(|c| c.kind != change.kind)
            .cloned()
            .collect();
        f.connections.extend(
            next.iter()
                .filter(|(id, _)| *id == f.id)
                .map(|(_, c)| c.clone()),
        );
    }
    if let Err(e) = save(store) {
        for (f, previous) in store.folders.iter_mut().zip(old) {
            f.connections = previous
        }
        changes.undo();
        return Err(e);
    }
    Ok(status(store, now))
}

/// Forgetting a project or erasing the local workspace always revokes
/// grants. Remove only files whose current bytes still match the installation.
pub fn forget(folder: &Folder) {
    for c in &folder.connections {
        let mut changes = install::Transaction::default();
        if changes.disconnect(folder, c).is_ok() {
            let _ = changes.commit();
        }
    }
}

pub fn endpoint() -> std::io::Result<PathBuf> {
    Ok(os::root()?.join("buddy").join("tools"))
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Query {
    binding: String,
    folder: String,
    name: String,
}

pub enum Answer {
    Signal,
    Data(Vec<u8>),
}

pub fn answer(store: &Store, now: i64, raw: &[u8]) -> Option<Answer> {
    if store.paused || store.setup != DONE || raw.len() > os::MAX_PACKET {
        return None;
    }
    let q: Query = serde_json::from_slice(raw).ok()?;
    let (f, c) = store.folders.iter().find_map(|f| {
        f.connections
            .iter()
            .find(|c| c.id == q.binding)
            .map(|c| (f, c))
    })?;
    if os::path_tag(Path::new(&f.path)).ok()? != q.folder || !active(store, f, c, now) {
        return None;
    }
    if q.name == "refresh" && c.kind == HOOK {
        return Some(Answer::Signal);
    }
    if c.kind != MCP {
        return None;
    }
    let value = if q.name == "tools/list" {
        json!(NAMES
            .iter()
            .enumerate()
            .filter_map(|(i, &name)| c.grants.contains(&(i as u8)).then_some(name))
            .collect::<Vec<_>>())
    } else {
        let index = NAMES.iter().position(|name| *name == q.name)?;
        if !c.grants.contains(&(index as u8)) {
            return None;
        }
        project_data(f, index)
    };
    let bytes = serde_json::to_vec(&value).ok()?;
    (bytes.len() <= os::MAX_REPLY).then_some(Answer::Data(bytes))
}

fn project_data(f: &Folder, index: usize) -> Value {
    let safe = |s: &str| mask::clip(&mask::mask(s, ""), 1000);
    let name = safe(&f.name);
    let summary = &f.summary;
    let mut data = json!({"project":name,"at":summary.at,"revision":f.ver});
    match index {
        0 => return json!({"projects":[name]}),
        1 => {
            data["state"] = json!(summary.state);
            data["observed"] = json!(safe(&summary.observed));
        }
        2 => {
            data["next"] = json!(safe(&summary.next));
        }
        _ => {
            data["summary"] = json!(safe(&summary.confirmed));
        }
    }
    data["unknown"] = json!(safe(&summary.unknown));
    data
}

#[cfg(test)]
mod tests;
