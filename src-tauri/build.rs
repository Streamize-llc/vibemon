use sha2::{Digest, Sha256};
fn pin(path: &str, name: &str) {
    println!("cargo:rerun-if-changed={path}");
    let contents = std::fs::read(path)
        .expect("Missing desktop resource. Run npm run relay for the target first.");
    println!(
        "cargo:rustc-env={name}={}",
        hex::encode(Sha256::digest(contents))
    );
}
fn main() {
    let target = std::env::var("TARGET").unwrap();
    let ext = if target.contains("windows") {
        ".exe"
    } else {
        ""
    };
    pin(
        &format!("sidecars/vibemon-relay-{target}{ext}"),
        "CREW_HELPER_DIGEST",
    );
    pin(
        &format!("sidecars/vibemon-terminal-{target}{ext}"),
        "CREW_TERMINAL_DIGEST",
    );
    pin("../readers/claude/reader.mjs", "CREW_READER_DIGEST");
    for name in [
        "CREW_SUPABASE_ORIGIN",
        "CREW_SUPABASE_PUBLISHABLE_KEY",
        "CREW_TELLSCENE_ORIGIN",
        "CREW_UPDATER_PUBKEY",
        "CREW_UPDATER_ENDPOINT",
        "VIBEMON_ERRORS_DSN",
    ] {
        println!("cargo:rerun-if-env-changed={name}");
    }
    // On Windows the app needs the Common Controls 6 manifest. Tauri embeds
    // it in the app binary only, so `cargo test` binaries (which link the
    // same tauri code) failed to start with STATUS_ENTRYPOINT_NOT_FOUND. Hand
    // the same manifest to the linker for every target of this package.
    let mut windows = tauri_build::WindowsAttributes::new();
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        windows = tauri_build::WindowsAttributes::new_without_app_manifest();
        let manifest =
            std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("app.manifest");
        std::fs::write(&manifest, WINDOWS_MANIFEST).unwrap();
        println!("cargo:rustc-link-arg=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg=/MANIFESTINPUT:{}", manifest.display());
    }
    tauri_build::try_build(tauri_build::Attributes::new().windows_attributes(windows))
        .expect("tauri build")
}

/// The manifest tauri-build embeds by default (Common Controls 6).
const WINDOWS_MANIFEST: &str = r#"<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <dependency>
    <dependentAssembly>
      <assemblyIdentity
        type="win32"
        name="Microsoft.Windows.Common-Controls"
        version="6.0.0.0"
        processorArchitecture="*"
        publicKeyToken="6595b64144ccf1df"
        language="*"
      />
    </dependentAssembly>
  </dependency>
</assembly>
"#;
