//! What the program says about itself: name, author, licence and version (the "Details" tab of its
//! properties, and what an antivirus reads), and the manifest that tells Windows it wants no more rights.

const REPOSITORY: &str = "https://github.com/ItsDevMacB/Desktop-Mascot-Companion";
const MANIFEST: &str = "assets/desk-buddy.manifest";

fn main() {
    println!("cargo:rerun-if-changed=../desk-buddy");
    println!("cargo:rerun-if-changed=assets/desk-buddy.ico");
    println!("cargo:rerun-if-changed={MANIFEST}");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let manifest = std::fs::read_to_string(MANIFEST)
        .expect("the manifest is not there")
        .replace("{version}", env!("CARGO_PKG_VERSION"));
    let mut resource = winresource::WindowsResource::new();
    resource
        .set_icon("assets/desk-buddy.ico")
        .set_manifest(&manifest)
        .set_language(0x0409)
        .set("ProductName", "Desk Buddy")
        // The name in the Task Manager, in "Startup apps" and in the warning of the firewall.
        .set("FileDescription", "Desk Buddy")
        .set("CompanyName", "ItsDevMacB")
        .set(
            "LegalCopyright",
            "Copyright (c) 2026 ItsDevMacB. MIT License. Unofficial fan project.",
        )
        .set("InternalName", "desk-buddy")
        .set("OriginalFilename", "desk-buddy.exe")
        .set("Comments", REPOSITORY);
    resource.compile().expect("the resources could not be embedded");
}
