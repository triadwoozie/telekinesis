use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=../../icons/appicon.ico");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../../icons/appicon.ico");
        res.compile()
            .expect("failed to compile Windows installer icon resource");
    }

    println!("cargo:rerun-if-env-changed=TELEKINESIS_PAYLOAD_ZIP");
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR missing"));
    let dest_payload = out_dir.join("payload.zip");

    if let Ok(src) = env::var("TELEKINESIS_PAYLOAD_ZIP") {
        let src_path = PathBuf::from(src);
        if src_path.is_file() {
            println!("cargo:rerun-if-changed={}", src_path.display());
            fs::copy(&src_path, &dest_payload).expect("failed to copy payload.zip");
            return;
        }
    }

    // Fallback empty zip (22 bytes) so standalone builds and checks always succeed.
    const EMPTY_ZIP: [u8; 22] = [
        0x50, 0x4B, 0x05, 0x06, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    ];
    fs::write(&dest_payload, EMPTY_ZIP).expect("failed to write empty fallback payload.zip");
}
