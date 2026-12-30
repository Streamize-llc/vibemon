//! A bounded fallback contains opaque IDs, counters and signal kinds only.
use super::*;
use fs2::FileExt;
use std::time::{Duration, Instant};

// Independent hook processes often finish together. Bound contention time
// without holding the CLI open indefinitely or waiting on a file link. Each
// one ahead syncs its event to disk, over a hundred milliseconds on a slow
// Windows disk, and a hook may take two seconds in all.
const CONTENTION: Duration = Duration::from_millis(1000);
fn writer(queue: &Path) -> io::Result<fs::File> {
    let path = queue.join("lock");
    if path
        .symlink_metadata()
        .is_ok_and(|m| !m.is_file() || is_link(&m))
    {
        return Err(denied());
    }
    let mut opts = fs::OpenOptions::new();
    opts.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        opts.custom_flags(0x0020_0000);
    }
    let lock = opts.open(path)?;
    let meta = lock.metadata()?;
    if !meta.is_file() || is_link(&meta) {
        return Err(denied());
    }
    let started = Instant::now();
    loop {
        match lock.try_lock_exclusive() {
            Ok(()) => return Ok(lock),
            Err(e)
                if e.raw_os_error() == fs2::lock_contended_error().raw_os_error()
                    && started.elapsed() < CONTENTION =>
            {
                std::thread::sleep(Duration::from_millis(1));
            }
            Err(e) => return Err(e),
        }
    }
}
pub const LIMIT: usize = 128;

// Keep one small, disposable allocation next to the permission map. This
// avoids relying on the CLI to replay an event when our filesystem fills up.
// No content, identifiers or secrets are stored in the allocation.
const RESERVE: &str = "relay-headroom-v1";
const PADDING: &[u8; 32 * 1024] = &[0x96; 32 * 1024];
pub(crate) fn prepare(dir: &Path) -> io::Result<()> {
    let file = dir.join(RESERVE);
    if file.symlink_metadata().is_ok() {
        return Ok(());
    }
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    tmp.write_all(PADDING)?;
    tmp.as_file().sync_all()?;
    tmp.persist_noclobber(file).map_err(|e| e.error)?;
    Ok(())
}
pub(crate) fn release(dir: &Path) -> bool {
    let file = dir.join(RESERVE);
    read_file(&file, PADDING.len()).is_ok_and(|v| v == PADDING) && fs::remove_file(file).is_ok()
}
pub(crate) fn full(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded
    )
}
fn pending(queue: &Path) -> io::Result<Vec<PathBuf>> {
    let mut paths: Vec<_> = fs::read_dir(queue)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|ext| ext == "event"))
        .take(LIMIT + 1)
        .collect();
    paths.sort();
    Ok(paths)
}
/// The relay directory is shared by local profiles. Counts without a
/// matching grant epoch, including pre-migration counts, have no owner.
pub fn discarded(dir: &Path, epoch: &str) -> u64 {
    read_file(&dir.join("pending/discard-count"), 96)
        .ok()
        .and_then(|v| {
            let (owner, count) = std::str::from_utf8(&v).ok()?.split_once(':')?;
            (owner == epoch).then_some(count.parse::<u64>().ok()?)
        })
        .unwrap_or_default()
}
pub fn push(dir: &Path, p: &Packet) -> io::Result<()> {
    match try_push(dir, p) {
        // Retry through both permission checks. Losing a concurrent revoke
        // must not allow an event to recreate the queue.
        Err(e) if full(&e) && release(dir) => try_push(dir, p),
        result => result,
    }
}
fn try_push(dir: &Path, p: &Packet) -> io::Result<()> {
    let bytes = serde_json::to_vec(p)?;
    let _ = decode(&bytes)?;
    if !Map::read(dir)?.allows(p, jiff::Timestamp::now().as_millisecond()) {
        return Err(denied());
    }
    let queue = dir.join("pending");
    ensure_private(&queue)?;
    let _lock = writer(&queue)?;
    // The grant may have been withdrawn while this process waited.
    if !Map::read(dir)?.allows(p, jiff::Timestamp::now().as_millisecond()) {
        return Err(denied());
    }
    let file = queue.join(format!("{:014}-{}.event", p.signal.at, p.signal.id));
    if file.try_exists()? {
        return if read_file(&file, MAX_PACKET)? == bytes {
            Ok(())
        } else {
            Err(invalid())
        };
    }
    let existing = pending(&queue)?;
    if existing.len() >= LIMIT {
        let file = queue.join("discard-count");
        let count = discarded(dir, &p.epoch).saturating_add(1);
        atomic(&file, format!("{}:{count}", p.epoch).as_bytes())?;
        return Err(io::Error::other("Queue capacity reached"));
    }
    atomic(&file, &bytes)
}
pub fn drain(dir: &Path, mut receive: impl FnMut(Packet) -> bool) -> io::Result<usize> {
    let q = dir.join("pending");
    if !q.exists() {
        return Ok(0);
    }
    ensure_private(&q)?;
    let mut count = 0;
    for path in pending(&q)? {
        if let Ok(p) = read_file(&path, MAX_PACKET).and_then(|v| decode(&v)) {
            if !receive(p) {
                continue;
            }
            count += 1;
        }
        let _ = fs::remove_file(path);
    }
    // Only the consumer restores the allocation, after making real space.
    if count > 0 && Map::read(dir).is_ok_and(|m| !m.grants.is_empty()) {
        let _ = prepare(dir);
    }
    Ok(count)
}
pub fn clear(dir: &Path) -> io::Result<()> {
    let q = dir.join("pending");
    if !q.exists() {
        return Ok(());
    }
    ensure_private(&q)?;
    let _lock = writer(&q)?;
    for p in pending(&q)? {
        fs::remove_file(p)?
    }
    match fs::remove_file(q.join("discard-count")) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recovery_space_is_bounded_and_never_replaces_an_unrelated_file() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let path = root.join(RESERVE);
        prepare(root).unwrap();
        prepare(root).unwrap();
        assert_eq!(fs::metadata(&path).unwrap().len(), 32768);
        assert!(release(root));
        assert!(!release(root));
        fs::write(&path, b"unrelated").unwrap();
        prepare(root).unwrap();
        assert!(!release(root));
        assert_eq!(fs::read(&path).unwrap(), b"unrelated");
        #[cfg(unix)]
        {
            fs::remove_file(&path).unwrap();
            let other = root.join("outside");
            fs::write(&other, PADDING).unwrap();
            std::os::unix::fs::symlink(&other, &path).unwrap();
            prepare(root).unwrap();
            assert!(!release(root));
            assert!(path.is_symlink());
            assert_eq!(fs::read(&other).unwrap(), PADDING);
        }
    }
}
