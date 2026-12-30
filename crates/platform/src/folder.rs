//! Pin a suggestion to an actual directory rather than just its spelling.
use super::{canonical, denied, network_path};
use std::{io, path::Path};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct FolderId(u64, u64);
impl FolderId {
    /// Stable identity for a previously authorized directory, including its
    /// underlying volume. Replacing the directory at the same path revokes it.
    pub fn tag(self) -> String {
        crew_core::key(&["folder-id-v1", &self.0.to_string(), &self.1.to_string()])
    }
    pub fn check(path: &Path) -> io::Result<Self> {
        if !path.is_absolute() || network_path(path.to_str().ok_or_else(denied)?) {
            return Err(denied());
        }
        #[cfg(windows)]
        local_drive(path)?;
        if canonical(path)? != path {
            return Err(denied());
        }
        identity(path)
    }
}

#[cfg(unix)]
fn identity(path: &Path) -> io::Result<FolderId> {
    use std::os::unix::fs::MetadataExt;
    let m = path.symlink_metadata()?;
    if !m.is_dir() || super::is_link(&m) {
        return Err(denied());
    }
    Ok(FolderId(m.dev(), m.ino()))
}

#[cfg(windows)]
fn local_drive(path: &Path) -> io::Result<()> {
    use std::path::{Component, Prefix};
    use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;
    let Some(Component::Prefix(prefix)) = path.components().next() else {
        return Err(denied());
    };
    let Prefix::Disk(letter) = prefix.kind() else {
        return Err(denied());
    };
    let root = [letter as u16, 58, 92, 0];
    // SAFETY: root is a live, nul-terminated drive root. Accept local drives only.
    if !matches!(unsafe { GetDriveTypeW(root.as_ptr()) }, 2 | 3 | 6) {
        return Err(denied());
    }
    Ok(())
}

#[cfg(windows)]
fn identity(path: &Path) -> io::Result<FolderId> {
    use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
    use windows_sys::Win32::Storage::FileSystem::{
        GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_DIRECTORY,
        FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
    };
    let file = std::fs::OpenOptions::new()
        .access_mode(0)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: file keeps its handle open and info is writable for this call.
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0
        || info.dwFileAttributes & (FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT)
            != FILE_ATTRIBUTE_DIRECTORY
    {
        return Err(denied());
    }
    let index = (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow);
    if index == 0 {
        return Err(denied());
    }
    Ok(FolderId(info.dwVolumeSerialNumber.into(), index))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn directory_replacement_and_network_targets_are_not_the_same_suggestion() {
        let temp = tempfile::tempdir().unwrap();
        let base = canonical(temp.path()).unwrap();
        let p = base.join("same place");
        std::fs::create_dir(&p).unwrap();
        let first = FolderId::check(&p).unwrap();
        assert!(FolderId::check(&p).unwrap() == first);
        std::fs::rename(&p, base.join("old")).unwrap();
        std::fs::create_dir(&p).unwrap();
        assert!(FolderId::check(&p).unwrap() != first);
        for path in [
            r"\\server\share\repo",
            r"\\wsl.localhost\Linux\src",
            "relative/project",
            "/mnt/d/work",
        ] {
            assert!(FolderId::check(Path::new(path)).is_err())
        }
    }
}
