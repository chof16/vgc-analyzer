use sha2::{Digest, Sha256};

fn main() {
    println!("cargo:rerun-if-changed=../../public/player");
    println!("cargo:rerun-if-changed=../../public/showdown");
    println!("cargo:rerun-if-changed=../../scripts/showdown-assets.lock.json");
    let lock: serde_json::Value = serde_json::from_slice(
        &std::fs::read("../../scripts/showdown-assets.lock.json")
            .expect("Missing player asset lock"),
    )
    .expect("Invalid player asset lock");
    let files = lock["files"].as_array().expect("Missing player file list");
    assert!(files.len() <= 8000);
    let mut total = 0;
    for file in files {
        let path = file["path"].as_str().expect("Invalid player path");
        assert!(
            !path.contains("..")
                && !path.starts_with('/')
                && path
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_./-".contains(&b))
        );
        let bytes = std::fs::read(format!("../../public/showdown/{path}"))
            .expect("Prepare the pinned player assets before Cargo: pnpm player:prepare");
        total += bytes.len();
        assert!(total <= 64 * 1024 * 1024);
        assert_eq!(
            format!("{:x}", Sha256::digest(&bytes)),
            file["sha256"].as_str().unwrap(),
            "Player asset changed: {path}"
        );
        assert_eq!(
            bytes.len() as u64,
            file["bytes"].as_u64().unwrap(),
            "Player asset size changed: {path}"
        );
    }
    let mut paths = files
        .iter()
        .map(|file| file["path"].as_str().unwrap())
        .collect::<Vec<_>>();
    paths.sort_unstable();
    let output =
        std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("Missing build output"));
    std::fs::write(output.join("showdown-paths.rs"), format!("&{paths:?}"))
        .expect("Unable to write reviewed asset index");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_windows_version_info();
    }
}

fn embed_windows_version_info() {
    winresource::WindowsResource::new()
        .set("ProductName", "VGC Analyzer")
        .set("FileDescription", "VGC Analyzer")
        .set("InternalName", "vgc-analyzer")
        .set("OriginalFilename", "vgc-analyzer.exe")
        .set("LegalCopyright", "Copyright (c) 2026 chof16")
        .compile()
        .expect("Unable to embed Windows version information");
}
