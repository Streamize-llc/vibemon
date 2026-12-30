//! No user-provided paths or output. A hook failure cannot approve a task.
#![cfg_attr(windows, windows_subsystem = "windows")]
use crew_platform as plat;
use std::io;
fn run() -> io::Result<()> {
    let tool = std::env::args()
        .nth(1)
        .ok_or_else(plat::invalid)?
        .parse()
        .map_err(|_| plat::invalid())?;
    vibemon_relay::deliver(&plat::root()?, tool, io::stdin())
}
fn main() {
    std::panic::set_hook(Box::new(|_| {}));
    let _ = std::panic::catch_unwind(run);
}
