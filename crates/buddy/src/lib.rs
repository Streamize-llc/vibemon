//! Local coding sessions become masked digests, project summaries and post
//! drafts. Nothing in this crate opens a network connection. Raw session text
//! is read once, masked and clipped, and never returned to a caller.
#![forbid(unsafe_code)]
pub mod alerts;
pub mod asks;
pub mod board;
pub mod carry;
pub mod cmd;
pub mod content;
pub mod days;
pub mod history;
pub mod i18n;
pub mod limits;
pub mod lines;
pub mod mask;
pub mod merge;
pub mod money;
pub mod now;
pub mod pace;
pub mod persona;
pub mod picks;
pub mod promo;
pub mod readings;
pub mod rules;
pub mod snapshot;
pub mod state;
pub mod story;
pub mod weeks;
pub use state::{Action, Live, Report, Store};

use sha2::{Digest, Sha256};

/// Length prefixes keep ("ab", "c") distinct from ("a", "bc").
pub fn key(parts: &[&str]) -> String {
    let mut h = Sha256::new();
    for part in parts {
        h.update((part.len() as u64).to_be_bytes());
        h.update(part.as_bytes());
    }
    hex::encode(&h.finalize()[..12])
}
