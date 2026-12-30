//! User-scoped SQLite. Only authenticated ciphertext is ever bound to SQL.
//! The master key never appears in the schema, logs, migrations, or fixtures.
use chacha20poly1305::{
    aead::{Aead, Payload},
    KeyInit, XChaCha20Poly1305, XNonce,
};
use crew_platform::{denied, invalid};
use fs2::FileExt;
use rand::RngCore;
use rusqlite::{params, Connection, OpenFlags, OptionalExtension};
use serde::{de::DeserializeOwned, Serialize};
use std::{
    fs, io,
    path::{Path, PathBuf},
};
use zeroize::Zeroizing;

const SCHEMA: i64 = 1;
const FILE: &str = "crew.sqlite3";
const MAX: usize = 48 * 1024 * 1024;
pub struct Vault {
    db: Connection,
    secret: Zeroizing<[u8; 32]>,
    // Drop after the database closes and the key is wiped.
    _lock: WorkspaceLock,
    dir: PathBuf,
}
// A concurrent fork may briefly keep a duplicate descriptor alive until exec.
// Release our own exclusive lock explicitly to permit an immediate reopen.
struct WorkspaceLock(fs::File);
impl Drop for WorkspaceLock {
    fn drop(&mut self) {
        let _ = FileExt::unlock(&self.0);
    }
}
fn sql<T>(r: rusqlite::Result<T>) -> io::Result<T> {
    r.map_err(|_| io::Error::other("Protected workspace is unavailable"))
}
impl Vault {
    /// Compiled only by the development test target. Always takes a fresh
    /// fixture directory. This instance cannot remove operating system keys.
    #[cfg(feature = "test-vault")]
    pub fn fixture(dir: &Path, secret: [u8; 32]) -> io::Result<Self> {
        if dir.file_name() != Some(std::ffi::OsStr::new("synthetic-vault"))
            || !dir.starts_with(std::env::temp_dir())
        {
            return Err(denied());
        }
        Self::with_provider(dir, |_| Ok(Zeroizing::new(secret)))
    }
    pub fn unlock(dir: &Path) -> io::Result<Self> {
        Self::with_provider(dir, |new| crew_platform::master_key(dir, new))
    }
    fn with_provider(
        dir: &Path,
        get: impl FnOnce(bool) -> io::Result<Zeroizing<[u8; 32]>>,
    ) -> io::Result<Self> {
        crew_platform::ensure_private(dir)?;
        if dir
            .join("workspace.lock")
            .symlink_metadata()
            .is_ok_and(|m| !m.is_file() || crew_platform::is_link(&m))
        {
            return Err(denied());
        }
        let lock = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(dir.join("workspace.lock"))?;
        lock.try_lock_exclusive()?;
        let lock = WorkspaceLock(lock);
        let path = crew_platform::canonical(dir)?.join(FILE);
        let create = match path.symlink_metadata() {
            Ok(m) if m.is_file() && !crew_platform::is_link(&m) => false,
            Ok(_) => return Err(denied()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => true,
            Err(_) => return Err(denied()),
        };
        for suffix in ["-wal", "-shm", "-journal"] {
            match dir.join(format!("{FILE}{suffix}")).symlink_metadata() {
                Ok(m) if !create && m.is_file() && !crew_platform::is_link(&m) => (),
                Err(err) if err.kind() == io::ErrorKind::NotFound => (),
                _ => return Err(denied()),
            }
        }
        let key = get(create)?;
        let db = sql(Connection::open_with_flags(
            &path,
            OpenFlags::SQLITE_OPEN_READ_WRITE
                | OpenFlags::SQLITE_OPEN_CREATE
                | OpenFlags::SQLITE_OPEN_NOFOLLOW,
        ))?;
        sql(db.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA temp_store=MEMORY; PRAGMA secure_delete=ON; PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL; PRAGMA wal_autocheckpoint=64;"))?;
        let current: i64 = sql(db.query_row("PRAGMA user_version", [], |r| r.get(0)))?;
        if (create && current != 0) || (!create && current != SCHEMA) {
            return Err(invalid());
        }
        let mut v = Self {
            db,
            dir: dir.to_path_buf(),
            secret: key,
            _lock: lock,
        };
        if create {
            let (nonce, cipher) = v.encode(0, &"crew-v1")?;
            v.migrate(0, SCHEMA, |tx|{
                sql(tx.execute_batch("CREATE TABLE records (id INTEGER PRIMARY KEY, nonce BLOB NOT NULL CHECK(length(nonce)=24), data BLOB NOT NULL);"))?;
                sql(tx.execute("INSERT INTO records(id,nonce,data) VALUES(0,?1,?2)",params![nonce,cipher]))?;
                Ok(())
            })?;
        } else if v.read::<String>(0)?.as_deref() != Some("crew-v1") {
            return Err(denied());
        }
        Ok(v)
    }
    fn migrate(
        &mut self,
        from: i64,
        to: i64,
        change: impl FnOnce(&rusqlite::Transaction<'_>) -> io::Result<()>,
    ) -> io::Result<()> {
        let tx = sql(self
            .db
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate))?;
        let actual: i64 = sql(tx.query_row("PRAGMA user_version", [], |r| r.get(0)))?;
        if from != actual || to <= from {
            return Err(invalid());
        }
        change(&tx)?;
        sql(tx.pragma_update(None, "user_version", to))?;
        sql(tx.commit())
    }
    fn cipher(&self) -> XChaCha20Poly1305 {
        XChaCha20Poly1305::new((&*self.secret).into())
    }
    fn aad(id: i64) -> String {
        format!("com.vibemon.crew:records:v1:{id}")
    }
    pub fn read<T: DeserializeOwned>(&self, id: i64) -> io::Result<Option<T>> {
        let result: Option<(Vec<u8>, Vec<u8>)> = sql(self
            .db
            .query_row(
                "SELECT nonce,data FROM records WHERE id=?1 AND length(data)<=?2",
                params![id, (MAX + 16) as i64],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional())?;
        let Some((nonce, cipher)) = result else {
            if sql(self.db.query_row(
                "SELECT EXISTS(SELECT 1 FROM records WHERE id=?1)",
                [id],
                |r| r.get::<_, bool>(0),
            ))? {
                return Err(invalid());
            }
            return Ok(None);
        };
        if nonce.len() != 24 {
            return Err(invalid());
        }
        let bytes = Zeroizing::new(
            self.cipher()
                .decrypt(
                    XNonce::from_slice(&nonce),
                    Payload {
                        msg: &cipher,
                        aad: Self::aad(id).as_bytes(),
                    },
                )
                .map_err(|_| denied())?,
        );
        serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|_| invalid())
    }
    fn encode<T: Serialize>(&self, id: i64, value: &T) -> io::Result<([u8; 24], Vec<u8>)> {
        let bytes = Zeroizing::new(serde_json::to_vec(value).map_err(|_| invalid())?);
        if bytes.len() > MAX {
            return Err(io::Error::other("Storage budget exceeded"));
        }
        let mut nonce = [0u8; 24];
        rand::rngs::OsRng.fill_bytes(&mut nonce);
        let encrypted = self
            .cipher()
            .encrypt(
                XNonce::from_slice(&nonce),
                Payload {
                    msg: &bytes,
                    aad: Self::aad(id).as_bytes(),
                },
            )
            .map_err(|_| denied())?;
        Ok((nonce, encrypted))
    }
    fn write<T: Serialize>(&mut self, id: i64, value: &T) -> io::Result<()> {
        let (nonce, encrypted) = self.encode(id, value)?;
        let tx = sql(self.db.transaction())?;
        sql(tx.execute("INSERT INTO records(id,nonce,data) VALUES(?1,?2,?3) ON CONFLICT(id) DO UPDATE SET nonce=excluded.nonce,data=excluded.data",params![id,&nonce,encrypted]))?;
        sql(tx.commit())
    }
    pub fn load<T: DeserializeOwned + Default>(&self) -> io::Result<T> {
        Ok(self.read(1)?.unwrap_or_default())
    }
    pub fn save<T: Serialize>(&mut self, state: &T) -> io::Result<()> {
        self.write(1, state)
    }
    /// The bounded local support journal is separate from the working state.
    /// Losing a diagnostic write must not roll back a user action.
    pub fn journal<T: DeserializeOwned + Default>(&self) -> io::Result<T> {
        Ok(self.read(2)?.unwrap_or_default())
    }
    pub fn save_journal<T: Serialize>(&mut self, state: &T) -> io::Result<()> {
        self.write(2, state)
    }
    /// Account secrets live in their own record, so exporting or showing the
    /// working state can never carry them.
    pub fn secrets<T: DeserializeOwned + Default>(&self) -> io::Result<T> {
        Ok(self.read(3)?.unwrap_or_default())
    }
    pub fn save_secrets<T: Serialize>(&mut self, state: &T) -> io::Result<()> {
        self.write(3, state)
    }
    pub fn checkpoint(&self) -> io::Result<()> {
        sql(self.db.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);"))
    }
    pub fn erase(self) -> io::Result<()> {
        let dir = self.dir.clone();
        self.db.close().map_err(|_| denied())?;
        for name in [
            "crew.sqlite3",
            "crew.sqlite3-wal",
            "crew.sqlite3-shm",
            "crew.sqlite3-journal",
            "capture-v1.json",
        ] {
            match fs::remove_file(dir.join(name)) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => (),
                v => v?,
            }
        }
        crew_platform::queue::clear(&dir)?;
        #[cfg(feature = "test-vault")]
        if dir.file_name() == Some(std::ffi::OsStr::new("synthetic-vault")) {
            return Ok(());
        }
        crew_platform::forget_key(&dir)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn fixture(dir: &Path, k: u8) -> io::Result<Vault> {
        Vault::with_provider(dir, |_| Ok(Zeroizing::new([k; 32])))
    }
    #[cfg(unix)]
    #[test]
    fn no_false_busy_after_close_with_an_inherited_descriptor() {
        let temp = tempfile::tempdir().unwrap();
        let first = fixture(temp.path(), 12).unwrap();
        let inherited = first._lock.0.try_clone().unwrap();
        assert!(fixture(temp.path(), 12).is_err());
        drop(first);
        let second = fixture(temp.path(), 12).unwrap();
        drop(inherited);
        assert!(fixture(temp.path(), 12).is_err());
        drop(second);
    }
    #[test]
    fn sqlite_recovery_private_data_and_lock() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        assert!(Vault::with_provider(root, |_| Err(denied())).is_err());
        assert!(!root.join(FILE).exists());
        let mut vault = fixture(root, 7).unwrap();
        let secret = "private-customer-canary-must-not-appear";
        let mut d = crew_core::demo::sample(1_800_000_000_000, 0);
        d.projects.values_mut().next().unwrap().alias = secret.into();
        vault.save(&d).unwrap();
        let a: Vec<u8> = vault
            .db
            .query_row("SELECT nonce FROM records WHERE id=1", [], |r| r.get(0))
            .unwrap();
        vault.save(&d).unwrap();
        let b: Vec<u8> = vault
            .db
            .query_row("SELECT nonce FROM records WHERE id=1", [], |r| r.get(0))
            .unwrap();
        assert_ne!(a, b);
        for path in fs::read_dir(root).unwrap() {
            let path = path.unwrap().path();
            // Windows refuses to read a file another handle has locked, and
            // the open vault holds workspace.lock (empty) exclusively.
            if cfg!(windows) && path.file_name() == Some("workspace.lock".as_ref()) {
                continue;
            }
            let bytes = fs::read(path).unwrap();
            for marker in [
                secret,
                "Framekit",
                "vibemon.crew",
                "/Users/",
                "permission",
                "project",
            ] {
                assert!(!bytes.windows(marker.len()).any(|w| w == marker.as_bytes()));
            }
        }
        assert!(fixture(root, 7).is_err());
        drop(vault);
        assert!(fixture(root, 6).is_err());
        let v = fixture(root, 7).unwrap();
        let loaded: crew_core::Desk = v.load().unwrap();
        assert_eq!(loaded.projects.values().next().unwrap().alias, secret);
        assert_eq!(loaded.pins, d.pins);
        assert_eq!(loaded.handoffs, d.handoffs);
        v.checkpoint().unwrap();
        v.db.execute("UPDATE records SET data=randomblob(64) WHERE id=1", [])
            .unwrap();
        assert!(v.load::<crew_core::Desk>().is_err());
    }
    #[test]
    fn account_secrets_are_a_separate_encrypted_record() {
        let t = tempfile::tempdir().unwrap();
        let mut vault = fixture(t.path(), 3).unwrap();
        vault.save(&String::from("working-state")).unwrap();
        vault
            .save_secrets(&String::from("session-canary-must-not-appear"))
            .unwrap();
        assert_eq!(vault.load::<String>().unwrap(), "working-state");
        assert_eq!(
            vault.secrets::<String>().unwrap(),
            "session-canary-must-not-appear"
        );
        let raw: Vec<u8> = vault
            .db
            .query_row("SELECT data FROM records WHERE id=3", [], |r| r.get(0))
            .unwrap();
        assert!(!String::from_utf8_lossy(&raw).contains("session-canary"));
    }
    #[test]
    fn interrupted_changes_leave_current_ciphertext_readable() {
        assert!(rusqlite::version_number() >= 3_054_000);
        let t = tempfile::tempdir().unwrap();
        let mut vault = fixture(t.path(), 2).unwrap();
        vault.save(&String::from("synthetic-v1")).unwrap();
        let result = vault.migrate(SCHEMA, SCHEMA + 1, |tx| {
            sql(tx.execute_batch(
                "DELETE FROM records; ALTER TABLE records RENAME TO intermediate;",
            ))?;
            Err(io::Error::other("simulated failure"))
        });
        assert!(result.is_err());
        drop(vault);
        let old = fixture(t.path(), 2).unwrap();
        assert_eq!(old.load::<String>().unwrap(), "synthetic-v1");
        println!(
            "STORAGE sqlite={} rollback=ok schema={SCHEMA}",
            rusqlite::version()
        );
    }
    #[cfg(unix)]
    #[test]
    fn sidecar_links_are_refused_before_opening_a_database() {
        let t = tempfile::tempdir().unwrap();
        drop(fixture(t.path(), 2).unwrap());
        let canary = t.path().join("unrelated");
        std::fs::write(&canary, "unchanged").unwrap();
        for suffix in ["-wal", "-shm", "-journal"] {
            let shadow = t.path().join(format!("{FILE}{suffix}"));
            std::os::unix::fs::symlink(&canary, &shadow).unwrap();
            assert!(fixture(t.path(), 2).is_err());
            std::fs::remove_file(&shadow).unwrap();
            assert_eq!(std::fs::read_to_string(&canary).unwrap(), "unchanged");
        }
    }
    #[test]
    fn foreign_schema_fails_closed() {
        let t = tempfile::tempdir().unwrap();
        let v = fixture(t.path(), 0).unwrap();
        v.db.pragma_update(None, "user_version", 999).unwrap();
        drop(v);
        assert!(fixture(t.path(), 0).is_err());
    }
}
