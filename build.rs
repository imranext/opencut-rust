fn main() {
    println!("cargo:rerun-if-changed=assets/opencut.ico");
    println!("cargo:rerun-if-changed=assets/opencut.png");

    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/opencut.ico");
        res.set("ProductName", "OpenCut Classic");
        res.set("FileDescription", "OpenCut Classic — Native Rust Video Editor");
        res.set("OriginalFilename", "opencut.exe");
        res.compile().expect("Failed to compile Windows icon resource");
    }
}
