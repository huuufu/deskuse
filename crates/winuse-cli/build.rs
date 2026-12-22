//! Gives `deskuse.exe` its icon, its name and version, and a manifest. Without them Windows
//! shows a nameless program with an empty icon in Task Manager, in the list of startup apps
//! and wherever it asks the person about it.

use std::path::Path;

fn main() {
    let icon = "../../assets/brand/icon.ico";
    let manifest = "res/deskuse.exe.manifest";
    for file in ["build.rs", icon, manifest] {
        println!("cargo:rerun-if-changed={file}");
        assert!(Path::new(file).exists(), "{file} is missing");
    }
    if std::env::var_os("CARGO_CFG_WINDOWS").is_none() {
        return;
    }
    winresource::WindowsResource::new()
        .set_icon(icon)
        .set_manifest_file(manifest)
        .set("ProductName", "DeskUse")
        .set("FileDescription", "DeskUse")
        .set("InternalName", "deskuse")
        .set("OriginalFilename", "deskuse.exe")
        .set("LegalCopyright", "MIT License, the DeskUse contributors")
        .compile()
        .expect("the resource compiler (rc.exe) of the Windows SDK");
}
