//! Deterministic domain rules shared by both desktop shells.
//! This crate has no filesystem, network or shell access.
#![forbid(unsafe_code)]
pub mod desk;
pub mod editorial;
pub mod experiments;
mod handoff;
pub use handoff::SavedHandoff;
pub mod signals;
pub mod stories;
pub use desk::*;
pub use editorial::*;
use sha2::{Digest, Sha256};
pub use signals::*;
pub use stories::*;

pub fn digest(bytes: impl AsRef<[u8]>) -> String {
    hex::encode(Sha256::digest(bytes.as_ref()))
}
/// Domain separation and length prefixes keep ("ab", "c") distinct from ("a", "bc").
pub fn key(parts: &[&str]) -> String {
    let mut h = Sha256::new();
    for part in parts {
        h.update((part.len() as u64).to_be_bytes());
        h.update(part.as_bytes());
    }
    hex::encode(h.finalize())
}
pub fn opaque(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit())
}
pub type Result<T> = std::result::Result<T, String>;
pub fn require(ok: bool, msg: &str) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(msg.into())
    }
}

pub mod demo;
