use std::path::Path;

fn main() {
    let ico_path = Path::new("../../assets/leak-key.ico");
    println!("cargo:rerun-if-changed=../../assets/leak-key.ico");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") && ico_path.exists() {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../../assets/leak-key.ico")
            .set("ProductName", "leak-key")
            .set(
                "FileDescription",
                "leak-key - Bo go tieng Viet song ngu 0ms",
            )
            .set("LegalCopyright", "MIT License");
        if let Err(e) = res.compile() {
            println!("cargo:warning=winresource skipped: {e}");
        }
    }
}
