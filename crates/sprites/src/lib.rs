//! Pure Pokémon artwork lookup and bounded GIF validation.
//! Acquisition and persistent caching belong to the application service.

pub mod validation;

pub const ASSET_PREFIX: &str = "sprites/";
pub const CATALOG_PATH: &str = "sprites/catalog.js";
pub const ADAPTER_PATH: &str = "sprites/browser.js";

#[derive(Clone, Copy)]
pub struct Sprite {
    pub path: &'static str,
    pub sha256: &'static str,
    pub width: u16,
    pub height: u16,
    pub frames: u16,
}

include!(concat!(env!("OUT_DIR"), "/catalog.rs"));

/// Exact local keys only; untrusted names never become paths or URLs.
pub fn get(path: &str) -> Option<Sprite> {
    SPRITES
        .binary_search_by_key(&path, |sprite| sprite.path)
        .ok()
        .map(|index| SPRITES[index])
}

pub fn species(name: &str) -> Option<Sprite> {
    if name.len() > 256 {
        return None;
    }
    let key: String = name
        .bytes()
        .filter(u8::is_ascii_alphanumeric)
        .map(|byte| char::from(byte.to_ascii_lowercase()))
        .collect();
    NAMES
        .binary_search_by_key(&key.as_str(), |entry| entry.0)
        .ok()
        .and_then(|index| get(NAMES[index].1))
}

/// Data-only catalog generated from this module's local files.
pub fn browser_catalog() -> &'static [u8] {
    include_bytes!(concat!(env!("OUT_DIR"), "/catalog.js"))
}

pub fn browser_adapter() -> &'static [u8] {
    include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/browser.js"))
}

#[cfg(test)]
mod tests;
