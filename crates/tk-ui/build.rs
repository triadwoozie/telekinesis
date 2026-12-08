fn main() {
    println!("cargo:rerun-if-changed=../../icons/appicon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../../icons/appicon.ico");
        res.compile()
            .expect("failed to compile Windows icon resource");
    }
}
