use std::path::{Path, PathBuf};

fn main() {
    println!("cargo:rustc-check-cfg=cfg(has_embedded_payload)");
    println!("cargo:rerun-if-changed=../../assets/leak-key.ico");
    println!("cargo:rerun-if-env-changed=LEAK_KEY_PAYLOAD_PATH");

    let payload_path = std::env::var("LEAK_KEY_PAYLOAD_PATH")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("../../target/release/leak-key.exe"));

    if let Ok(abs) = std::fs::canonicalize(&payload_path) {
        if abs.exists() {
            println!("cargo:rerun-if-changed={}", abs.display());
            println!("cargo:rustc-cfg=has_embedded_payload");
            println!("cargo:rustc-env=LEAK_KEY_EMBED_PATH={}", abs.display());
        }
    }

    let ico_path = Path::new("../../assets/leak-key.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") && ico_path.exists() {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../../assets/leak-key.ico")
            .set("ProductName", "leak-key Setup")
            .set(
                "FileDescription",
                "Trinh cai dat leak-key - Bo go tieng Viet 0ms",
            )
            .set("LegalCopyright", "MIT License");
        if let Err(e) = res.compile() {
            println!("cargo:warning=winresource skipped: {e}");
        }
    }
}
