#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod shell;
fn main() {
    // A project integration is a bounded stdio tool, never a request to
    // open a window. Run it before single-instance and update handling.
    if let Some(code) = vibemon_desktop::tools::cli() {
        std::process::exit(code)
    }
    if let Some(code) = vibemon_desktop::workshop::cli() {
        std::process::exit(code)
    }
    let has = |flag: &str| std::env::args_os().skip(1).any(|v| v == flag);
    // --smoke shows invented projects and exits. --memory reads real history
    // for this run only and saves nothing.
    // --demo opens the same isolated sample interactively from sign-in.
    let (smoke, memory, demo) = (has("--smoke"), has("--memory"), has("--demo"));
    if !cfg!(debug_assertions) {
        std::panic::set_hook(Box::new(|_| eprintln!("Vibemon stopped unexpectedly.")));
    }
    vibemon_desktop::diagnostics::start(smoke || memory || demo);
    if let Err(error) = shell::launch(smoke, memory, demo && !smoke) {
        vibemon_desktop::diagnostics::startup_failed();
        if smoke {
            eprintln!("Smoke initialization failed: {error}")
        }
        eprintln!("Unable to open the desktop workspace.");
        std::process::exit(1)
    }
}
