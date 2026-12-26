fn main() {
    println!("cargo:rerun-if-changed=../desk-buddy");
    println!("cargo:rerun-if-changed=assets/desk-buddy.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon("assets/desk-buddy.ico").set("ProductName", "Desk Buddy");
        resource.compile().expect("the icon could not be embedded");
    }
}
