//! Explicit sign-in, scoped local readers and opt-in integrations. No raw
//! provider records are serialized into the workspace.
pub mod account;
pub mod api;
pub mod cli;
pub mod git;
pub mod history;
pub mod hooks;
pub mod models;

pub mod reviews;
pub mod usage;
