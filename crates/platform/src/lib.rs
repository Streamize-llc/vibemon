//! OS boundary for scoped filesystem access, vault keys and local IPC.
use crew_core::{digest, key, opaque, Provider, Signal};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Read, Write},
    path::{Component, Path, PathBuf},
};
use zeroize::Zeroizing;
mod folder;
pub use folder::FolderId;

#[cfg(unix)]
mod unix;
#[cfg(unix)]
pub use unix::{exchange, exchange_wide, listen, send, serve, serve_many, serve_wide};
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::{forget_key, master_key};
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::{
    exchange, exchange_wide, forget_key, listen, master_key, send, serve, serve_many, serve_wide,
};
#[cfg(not(any(windows, target_os = "macos")))]
pub fn master_key(_: &Path, _: bool) -> io::Result<Zeroizing<[u8; 32]>> {
    Err(denied())
}
#[cfg(not(any(windows, target_os = "macos")))]
pub fn forget_key(_: &Path) -> io::Result<()> {
    Err(denied())
}
pub mod queue;

pub fn denied() -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, "Local data unavailable")
}
pub fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "Unrecognized local data")
}
pub fn root() -> io::Result<PathBuf> {
    let base = directories::BaseDirs::new().ok_or_else(denied)?;
    Ok(base.data_local_dir().join("com.vibemon.crew"))
}
pub fn ensure_private(dir: &Path) -> io::Result<()> {
    if dir.symlink_metadata().is_ok_and(|m| m.is_symlink()) {
        return Err(denied());
    }
    fs::create_dir_all(dir)?;
    let meta = dir.symlink_metadata()?;
    if !meta.is_dir() || is_link(&meta) {
        return Err(denied());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        // SAFETY: geteuid has no caller preconditions.
        if meta.uid() != unsafe { libc::geteuid() } {
            return Err(denied());
        }
        if meta.permissions().mode() & 0o077 != 0 {
            fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
        }
    }
    Ok(())
}
pub fn atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let parent = path.parent().ok_or_else(denied)?;
    if path.symlink_metadata().is_ok_and(|m| is_link(&m)) {
        return Err(denied());
    }
    let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
    tmp.write_all(bytes)?;
    tmp.as_file().sync_all()?;
    tmp.persist(path).map_err(|e| e.error)?;
    Ok(())
}
pub fn is_link(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        meta.is_symlink()
    }
}
pub fn read_file(path: &Path, max: usize) -> io::Result<Vec<u8>> {
    let meta = path.symlink_metadata()?;
    if !meta.is_file() || is_link(&meta) || meta.len() > max as u64 {
        return Err(invalid());
    }
    let mut opts = fs::OpenOptions::new();
    opts.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        opts.custom_flags(0x0020_0000); // FILE_FLAG_OPEN_REPARSE_POINT
    }
    let f = opts.open(path)?;
    let meta = f.metadata()?;
    if !meta.is_file() || is_link(&meta) {
        return Err(denied());
    }
    let mut buf = Vec::new();
    f.take(max as u64 + 1).read_to_end(&mut buf)?;
    if buf.len() > max {
        return Err(invalid());
    }
    Ok(buf)
}
pub fn network_path(s: &str) -> bool {
    let normalized = s.replace('\\', "/").to_lowercase();
    normalized.starts_with("//")
        || normalized.starts_with("/mnt/")
        || normalized.contains("wsl$/")
        || normalized.contains("wsl.localhost/")
        || normalized.starts_with("file:")
}
/// Store a canonical project identity. Reject network namespaces before any OS probe.
pub fn canonical(path: &Path) -> io::Result<PathBuf> {
    if !path.is_absolute()
        || path.components().any(|c| c == Component::ParentDir)
        || network_path(path.to_str().ok_or_else(denied)?)
    {
        return Err(denied());
    }
    #[cfg(windows)]
    {
        let mut check = PathBuf::new();
        for part in path.components() {
            check.push(part);
            if matches!(part, Component::Normal(_)) && is_link(&check.symlink_metadata()?) {
                return Err(denied());
            }
        }
    }
    if is_link(&path.symlink_metadata()?) {
        return Err(denied());
    }
    let p = dunce::canonicalize(path)?;
    if !p.is_dir() || p.parent().is_none() || network_path(p.to_str().ok_or_else(denied)?) {
        return Err(denied());
    }
    Ok(p)
}
pub fn exact(root: &Path, path: &Path) -> bool {
    match (canonical(root), canonical(path)) {
        (Ok(a), Ok(b)) => a == root && a == b,
        _ => false,
    }
}
/// Strict descendant check. Never cross an unapproved worktree or symlink.
pub fn inside(root: &Path, path: &Path) -> bool {
    let Ok(actual) = canonical(root) else {
        return false;
    };
    if actual != root {
        return false;
    }
    let Ok(tail) = path.strip_prefix(root) else {
        return false;
    };
    let mut check = root.to_path_buf();
    for part in tail.components() {
        if !matches!(part, Component::Normal(_)) {
            return false;
        }
        check.push(part);
        if !check.symlink_metadata().is_ok_and(|m| !is_link(&m))
            || check.is_dir() && check.join(".git").symlink_metadata().is_ok()
        {
            return false;
        }
    }
    dunce::canonicalize(path).is_ok_and(|p| p.starts_with(root))
}
pub fn new_key() -> Zeroizing<[u8; 32]> {
    use rand::RngCore;
    let mut key = Zeroizing::new([0u8; 32]);
    rand::rngs::OsRng.fill_bytes(&mut *key);
    key
}
pub fn path_tag(root: &Path) -> io::Result<String> {
    Ok(key(&["folder-v1", root.to_str().ok_or_else(denied)?]))
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Grant {
    pub folder: String,
    pub project: String,
    pub tool: Provider,
    pub usage: bool,
    pub since: i64,
}
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Map {
    pub epoch: String,
    pub grants: Vec<Grant>,
}
impl Map {
    pub fn build(grants: Vec<Grant>) -> Self {
        let epoch = digest(serde_json::to_vec(&grants).unwrap());
        Self { epoch, grants }
    }
    pub fn write(&self, dir: &Path) -> io::Result<()> {
        ensure_private(dir)?;
        let path = dir.join("capture-v1.json");
        let bytes = serde_json::to_vec(self)?;
        if !self.grants.is_empty() {
            atomic(&path, &bytes)?;
            let _ = queue::prepare(dir);
            return Ok(());
        }
        // Revocation must not depend on allocating another block. If
        // replacing the map is impossible, absence also denies capture.
        queue::release(dir);
        match atomic(&path, &bytes) {
            Err(e) if queue::full(&e) => match path.symlink_metadata() {
                Ok(m) if m.is_file() && !is_link(&m) => fs::remove_file(path),
                Err(missing) if missing.kind() == io::ErrorKind::NotFound => Ok(()),
                _ => Err(e),
            },
            result => result,
        }
    }
    pub fn read(dir: &Path) -> io::Result<Self> {
        let v: Self = serde_json::from_slice(&read_file(&dir.join("capture-v1.json"), 65536)?)?;
        if v.grants.len() > 128
            || v.epoch != digest(serde_json::to_vec(&v.grants)?)
            || v.grants
                .iter()
                .any(|g| !opaque(&g.folder) || !opaque(&g.project))
        {
            return Err(invalid());
        }
        Ok(v)
    }
    pub fn grant(&self, cwd: &Path, tool: Provider) -> io::Result<&Grant> {
        let real = canonical(cwd)?;
        let tag = path_tag(&real)?;
        let mut candidates = self
            .grants
            .iter()
            .filter(|g| g.tool == tool && g.folder == tag);
        let first = candidates.next().ok_or_else(denied)?;
        if candidates.next().is_some() {
            return Err(denied());
        }
        Ok(first)
    }
    pub fn allows(&self, p: &Packet, now: i64) -> bool {
        p.epoch == self.epoch
            && p.signal.validate(now).is_ok()
            && self.grants.iter().any(|g| {
                g.project == p.signal.project
                    && g.tool == p.signal.source
                    && g.since <= p.signal.at
                    && (g.usage || p.signal.usage.is_none())
            })
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Packet {
    pub epoch: String,
    pub signal: Signal,
}
pub const MAX_PACKET: usize = 2048;
/// Maximum response from the read-only project broker.
pub const MAX_REPLY: usize = 32 * 1024;
/// A page on its way to the app, and the pictures of it on their way back.
/// These travel in a directory of their own, so that drawing never keeps the
/// small requests above waiting.
pub const WIDE_PACKET: usize = 1024 * 1024;
pub const WIDE_REPLY: usize = 16 * 1024 * 1024;
/// How long either side may take to hand its part over.
const WIDE_HAND: std::time::Duration = std::time::Duration::from_secs(4);
/// How long an answer is waited for. A coding tool gives up after a minute.
const WIDE_WAIT: std::time::Duration = std::time::Duration::from_secs(56);
/// How many are answered at the same time.
const WIDE_AT_ONCE: usize = 4;
pub fn decode(bytes: &[u8]) -> io::Result<Packet> {
    if bytes.len() > MAX_PACKET {
        return Err(invalid());
    }
    let e: Packet = serde_json::from_slice(bytes).map_err(|_| invalid())?;
    if !opaque(&e.epoch)
        || e.signal
            .validate(jiff::Timestamp::now().as_millisecond())
            .is_err()
    {
        return Err(invalid());
    }
    Ok(e)
}
