//! Native faults can occur outside Rust (Mach exceptions / Windows SEH).
//! Keep the callback independent of the allocator, the reporter and the UI.
use super::{now, os, save, Fault, Pending, Uuid, VERSION};
use crash_handler::CrashHandler;
use std::{fs, io::Write, path::Path, time::UNIX_EPOCH};

pub(super) fn attach(dir: &Path) -> Option<CrashHandler> {
    // Each process gets its own file, including a second instance that exits
    // immediately. create_new never follows a link to an existing file.
    let path = dir.join(format!("{}.{VERSION}.fault", Uuid::new_v4()));
    let file = fs::File::options()
        .create_new(true)
        .write(true)
        .open(path)
        .ok()?;
    // A second instance may briefly start while the first one is still open.
    file.try_lock().ok()?;
    let written = std::sync::atomic::AtomicBool::new(false);
    // SAFETY: The handler owns the pre-opened file. No formatting, logging,
    // lock, heap allocation or unwinding in the faulting context. The OS
    // handler still runs. Addresses, registers and memory are never copied.
    let callback = unsafe {
        crash_handler::make_crash_event(move |context| {
            #[cfg(target_os = "macos")]
            let code = context.exception.map_or(0, |info| info.kind);
            #[cfg(windows)]
            let code = context.exception_code as u32;
            if !written.swap(true, std::sync::atomic::Ordering::Relaxed) {
                let _ = (&file).write(&code.to_le_bytes());
            }
            false.into()
        })
    };
    CrashHandler::attach(callback).ok()
}

pub(super) fn recover(dir: &Path) {
    let Ok(files) = fs::read_dir(dir) else { return };
    let time = now();
    for file in files.flatten() {
        let path = file.path();
        if path.extension().is_none_or(|ext| ext != "fault") {
            continue;
        }
        let Some((id, version)) = path
            .file_stem()
            .and_then(|s| s.to_str())
            .and_then(|s| s.split_once('.'))
        else {
            continue;
        };
        let Ok(id) = Uuid::parse_str(id) else {
            continue;
        };
        let Ok(data) = os::read_file(&path, 4) else {
            continue;
        };
        let Ok(modified) = file.metadata().and_then(|m| m.modified()) else {
            continue;
        };
        let date = modified
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        if let Ok(bytes) = <[u8; 4]>::try_from(data) {
            let record = Pending {
                id,
                date,
                version: version.into(),
                fault: Fault::Native(u32::from_le_bytes(bytes)),
            };
            if record.valid(time) && !save(dir, &record) {
                continue;
            }
        } else {
            // Never remove the marker of a live process.
            let Ok(file) = fs::File::open(&path) else {
                continue;
            };
            if file.try_lock().is_err() {
                continue;
            }
        }
        let _ = fs::remove_file(path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_handler_leaves_only_a_code_for_next_start() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let handler = attach(dir).unwrap();
        recover(dir);
        assert!(super::super::load(dir).is_empty());
        let _ = handler.simulate_exception(None);
        drop(handler);
        let marker = fs::read_dir(dir).unwrap().next().unwrap().unwrap().path();
        assert_eq!(fs::metadata(marker).unwrap().len(), 4);
        recover(dir);
        recover(dir);
        let events = super::super::load(dir);
        assert_eq!(events.len(), 1);
        assert!(matches!(events[0].fault, Fault::Native(_)));
        assert_eq!(events[0].version, VERSION);
    }
}
