// `cargo build` must work before the interface has been built for the first time.
fn main() {
    std::fs::create_dir_all("web/dist").expect("web/dist");
    println!("cargo:rerun-if-changed=web/dist");
    println!("cargo:rerun-if-changed=packaging/rustdot.ico");
    #[cfg(windows)]
    winresource::WindowsResource::new().set_icon("packaging/rustdot.ico").compile().expect("icon");
}
