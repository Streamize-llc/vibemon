use super::*;
use security_framework::passwords::{
    delete_generic_password, get_generic_password, set_generic_password,
};
const SERVICE: &str = "com.vibemon.crew.vault";
fn account(dir: &Path) -> &'static str {
    if dir.file_name() == Some(std::ffi::OsStr::new("profile-work")) {
        "work-v1"
    } else {
        "local-v1"
    }
}
pub fn master_key(dir: &Path, create: bool) -> io::Result<Zeroizing<[u8; 32]>> {
    fetch(SERVICE, dir, create)
}
fn fetch(service: &str, dir: &Path, create: bool) -> io::Result<Zeroizing<[u8; 32]>> {
    match get_generic_password(service, account(dir)) {
        Ok(raw) => {
            let bytes = Zeroizing::new(raw);
            Ok(Zeroizing::new(
                bytes.as_slice().try_into().map_err(|_| denied())?,
            ))
        }
        Err(e) if create && e.code() == -25300 => {
            let generated = new_key();
            set_generic_password(service, account(dir), &*generated).map_err(|_| denied())?;
            Ok(generated)
        }
        Err(_) => Err(denied()),
    }
}
pub fn forget_key(dir: &Path) -> io::Result<()> {
    clear(SERVICE, dir)
}
fn clear(service: &str, dir: &Path) -> io::Result<()> {
    match delete_generic_password(service, account(dir)) {
        Ok(()) => Ok(()),
        Err(e) if e.code() == -25300 => Ok(()),
        Err(_) => Err(denied()),
    }
}

// Isolated OS-level exercise. Deliberately excluded from ordinary test runs.
// The random service cannot point to a production profile. Only synthetic
// keys created by this test are read back and removed, also on early returns.
#[cfg(test)]
mod tests {
    use super::*;
    use security_framework::os::macos::keychain::SecKeychain;
    struct TempItem(String, PathBuf);
    impl Drop for TempItem {
        fn drop(&mut self) {
            let _ = clear(&self.0, &self.1);
        }
    }
    #[test]
    #[ignore = "Opt in to two transient, randomly named Keychain test entries"]
    fn temporary_generic_password_lifecycle() {
        let _no_prompt =
            SecKeychain::disable_user_interaction().expect("Cannot guarantee no prompts");
        let name = format!("com.vibemon.test.{}", uuid::Uuid::new_v4());
        let personal = PathBuf::from("profile-personal");
        let work = PathBuf::from("profile-work");
        assert_ne!(name, SERVICE);
        for p in [&personal, &work] {
            assert!(matches!(get_generic_password(&name,account(p)),Err(e) if e.code()==-25300));
        }
        let a = TempItem(name.clone(), personal);
        let b = TempItem(name.clone(), work);
        let first = fetch(&name, &a.1, true).expect("Personal test key");
        let second = fetch(&name, &b.1, true).expect("Work test key");
        assert!(*first != *second);
        assert!(*fetch(&name, &a.1, false).unwrap() == *first);
        assert!(*fetch(&name, &b.1, false).unwrap() == *second);
        clear(&name, &a.1).unwrap();
        assert!(fetch(&name, &a.1, false).is_err());
        assert!(*fetch(&name, &b.1, false).unwrap() == *second);
        clear(&name, &b.1).unwrap();
        for p in [&a.1, &b.1] {
            assert!(matches!(get_generic_password(&name,account(p)),Err(e) if e.code()==-25300));
        }
        println!("KEYCHAIN created=2 reopened=2 separated=1 remaining=0");
    }
}
