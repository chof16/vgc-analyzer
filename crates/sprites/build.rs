use std::{collections::BTreeMap, fmt::Write, fs};

fn main() {
    let module = std::path::PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap());
    println!("cargo:rerun-if-changed=names.json");
    println!("cargo:rerun-if-changed=catalog.json");
    let names_bytes = fs::read(module.join("names.json")).expect("Missing sprite names");
    assert!(names_bytes.len() < 256 * 1024);
    let names: BTreeMap<String, String> =
        serde_json::from_slice(&names_bytes).expect("Invalid sprite names");
    let catalog = fs::read(module.join("catalog.json")).expect("Missing sprite catalog");
    assert!(catalog.len() < 2 * 1024 * 1024);
    let entries: Vec<(String, u16, u16, u16, String)> =
        serde_json::from_slice(&catalog).expect("Invalid sprite catalog");
    assert!(!entries.is_empty() && entries.len() <= 6500);
    let mut source = String::from("static SPRITES: &[Sprite] = &[\n");
    let mut dimensions = BTreeMap::new();
    let mut previous = String::new();
    for (key, width, height, frames, sha256) in entries {
        assert!(
            key > previous
                && key.len() <= 100
                && key.ends_with(".gif")
                && !key.starts_with('/')
                && !key.contains("..")
                && key
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"/.-".contains(&b))
        );
        assert!(
            width > 0
                && height > 0
                && width <= 1024
                && height <= 1024
                && frames > 0
                && frames <= 512
        );
        assert!(u64::from(width) * u64::from(height) * u64::from(frames) * 4 <= 64 * 1024 * 1024);
        assert!(
            sha256.len() == 64
                && sha256
                    .bytes()
                    .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        );
        writeln!(source, "Sprite {{ path: {key:?}, sha256: {sha256:?}, width: {width}, height: {height}, frames: {frames} }},").unwrap();
        dimensions.insert(key.clone(), [width, height]);
        previous = key;
    }
    source.push_str("];\nstatic NAMES: &[(&str, &str)] = &[\n");
    for (name, stem) in &names {
        assert!(
            !name.is_empty()
                && name.len() <= 100
                && name
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        );
        let key = format!("{stem}.gif");
        assert!(dimensions.contains_key(&key), "Missing species metadata");
        writeln!(source, "({name:?}, {key:?}),").unwrap();
    }
    source.push_str("];\n");
    let output = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    fs::write(output.join("catalog.rs"), source).unwrap();
    let catalog = serde_json::json!({ "names": names, "sprites": dimensions });
    fs::write(
        output.join("catalog.js"),
        format!("window.LocalSprites = {catalog};\n"),
    )
    .unwrap();
}
