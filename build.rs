fn main() {
    println!("cargo:rerun-if-changed=assets/SkyGlide.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
        && std::path::Path::new("assets/SkyGlide.ico").is_file()
    {
        winresource::WindowsResource::new()
            .set_icon("assets/SkyGlide.ico")
            .set("ProductName", "SkyGlide")
            .set("FileDescription", "SkyGlide")
            .compile()
            .expect("Windows icon resource");
    }
}
