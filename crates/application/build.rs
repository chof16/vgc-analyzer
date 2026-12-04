#[path = "src/capture/store_config.rs"]
mod store_config;

fn main() {
    let dotenv = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.env");
    println!("cargo:rerun-if-changed={}", dotenv.display());
    println!("cargo:rerun-if-env-changed=VGC_COMPANION_STORE_URL");
    let mut install_url = std::env::var("VGC_COMPANION_STORE_URL").ok();
    if install_url.is_none() && dotenv.exists() {
        let metadata = std::fs::metadata(&dotenv).expect("Cannot inspect .env");
        assert!(
            metadata.is_file() && metadata.len() <= 64 * 1024,
            "Invalid or oversized .env"
        );
        use std::io::Read;
        let mut bytes = Vec::new();
        std::fs::File::open(&dotenv)
            .expect("Cannot open .env")
            .take(64 * 1024 + 1)
            .read_to_end(&mut bytes)
            .expect("Cannot read .env");
        assert!(
            bytes.len() <= 64 * 1024 && std::str::from_utf8(&bytes).is_ok(),
            "Invalid .env encoding or size"
        );
        for entry in dotenvy::from_read_iter(bytes.as_slice()) {
            let (key, value) = match entry {
                Ok(value) => value,
                Err(_) => panic!("Invalid .env syntax"),
            };
            if key == "VGC_COMPANION_STORE_URL" {
                install_url = Some(value);
            }
        }
    }
    let install_url = install_url.unwrap_or_default();
    assert!(
        install_url.len() <= 2048 && !install_url.chars().any(char::is_control),
        "Invalid extension store URL configuration"
    );
    assert!(
        store_config::install_url(&install_url).is_ok(),
        "Extension store URL must be an HTTPS listing on a supported extension store"
    );
    println!("cargo:rustc-env=VGC_COMPANION_STORE_URL={install_url}");
}
