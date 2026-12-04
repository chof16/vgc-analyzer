use super::contracts::{InstallMode, ManualReason};
use std::{
    ffi::OsStr,
    io::Read,
    path::{Component, Path},
};
use vgc_core::{AppError, ErrorCode};
use vgc_persistence::UpdatePreferences;

pub const OWNER: &str = "chof16";
pub const REPOSITORY: &str = "vgc-analyzer";
pub const BINARY: &str = "vgc-analyzer";
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const RELEASES_PAGE: &str = "https://github.com/chof16/vgc-analyzer/releases/latest";
pub const CHECKSUMS_ASSET: &str = "SHA256SUMS";
pub(super) const CHECK_INTERVAL_SECONDS: i64 = 24 * 60 * 60;
pub(super) const MAX_ARCHIVE_BYTES: u64 = 256 * 1024 * 1024;
pub(super) const MAX_BINARY_BYTES: u64 = 512 * 1024 * 1024;
const MAX_VERSION_LENGTH: usize = 64;
const HEADER_BYTES: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Platform {
    Linux,
    Windows,
}

impl Platform {
    pub(super) const CURRENT: Self = if cfg!(windows) {
        Self::Windows
    } else {
        Self::Linux
    };

    pub(super) fn archive_suffix(self) -> &'static str {
        match self {
            Self::Linux => ".tar.gz",
            Self::Windows => ".zip",
        }
    }
}

pub fn install_mode(isolated: bool, debug_build: bool, exe: Option<&Path>) -> InstallMode {
    if isolated {
        return InstallMode::DownloadOnly(ManualReason::TestLibrary);
    }
    if debug_build {
        return InstallMode::DownloadOnly(ManualReason::DevelopmentBuild);
    }
    match exe {
        None => InstallMode::DownloadOnly(ManualReason::UnknownLocation),
        Some(exe) if inside_cargo_target(exe) => {
            InstallMode::DownloadOnly(ManualReason::DevelopmentBuild)
        }
        Some(_) => InstallMode::InPlace,
    }
}

pub(super) fn current_install_mode(isolated: bool) -> InstallMode {
    let exe = std::env::current_exe().ok();
    install_mode(isolated, cfg!(debug_assertions), exe.as_deref())
}

fn inside_cargo_target(exe: &Path) -> bool {
    let folders: Vec<&OsStr> = exe
        .parent()
        .into_iter()
        .flat_map(Path::components)
        .filter_map(|component| match component {
            Component::Normal(name) => Some(name),
            _ => None,
        })
        .collect();
    let profile = |name: &OsStr| name == "debug" || name == "release";
    match folders.as_slice() {
        [.., target, last] if *target == "target" && profile(last) => true,
        [.., target, _triple, last] if *target == "target" && profile(last) => true,
        _ => false,
    }
}

pub fn check_due(preferences: &UpdatePreferences) -> bool {
    preferences.auto_check == Some(true)
        && preferences
            .seconds_since_check
            .is_none_or(|elapsed| !(0..CHECK_INTERVAL_SECONDS).contains(&elapsed))
}

pub fn valid_version(version: &str) -> bool {
    (5..=MAX_VERSION_LENGTH).contains(&version.len())
        && version
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'+' | b'-'))
        && self_update::version::bump_is_greater("0.0.0", version).is_ok()
}

pub fn is_newer(version: &str) -> bool {
    valid_version(version)
        && self_update::version::bump_is_greater(CURRENT_VERSION, version).unwrap_or(false)
}

pub fn release_page(version: &str) -> String {
    if valid_version(version) {
        format!("https://github.com/{OWNER}/{REPOSITORY}/releases/tag/v{version}")
    } else {
        RELEASES_PAGE.into()
    }
}

pub(super) fn requested_version(version: &str) -> Result<String, AppError> {
    if is_newer(version) {
        Ok(version.to_owned())
    } else {
        Err(AppError {
            code: ErrorCode::InvalidInput,
            message: "That version is not newer than this copy of VGC Analyzer.".into(),
        })
    }
}

pub(super) fn archive_signature_matches(header: &[u8], platform: Platform) -> bool {
    match platform {
        Platform::Windows => header.starts_with(b"PK\x03\x04"),
        Platform::Linux => header.starts_with(&[0x1f, 0x8b, 0x08]),
    }
}

pub(super) fn executable_matches(header: &[u8], platform: Platform) -> bool {
    match platform {
        Platform::Linux => {
            header.len() >= 20
                && header.starts_with(&[0x7f, b'E', b'L', b'F', 2, 1])
                && u16::from_le_bytes([header[18], header[19]]) == 62
        }
        Platform::Windows => {
            if header.len() < 64 || !header.starts_with(b"MZ") {
                return false;
            }
            let offset =
                u32::from_le_bytes([header[60], header[61], header[62], header[63]]) as usize;
            offset >= 64
                && offset + 26 <= header.len()
                && &header[offset..offset + 4] == b"PE\0\0"
                && u16::from_le_bytes([header[offset + 4], header[offset + 5]]) == 0x8664
                && u16::from_le_bytes([header[offset + 24], header[offset + 25]]) == 0x20b
        }
    }
}

fn bounded_header(path: &Path, maximum: u64) -> Result<Vec<u8>, &'static str> {
    let metadata = std::fs::symlink_metadata(path).map_err(|_| "the file is unreadable")?;
    if !metadata.is_file() || metadata.len() == 0 || metadata.len() > maximum {
        return Err("the file has an unexpected type or size");
    }
    let mut header = Vec::with_capacity(HEADER_BYTES);
    std::fs::File::open(path)
        .map_err(|_| "the file is unreadable")?
        .take(HEADER_BYTES as u64)
        .read_to_end(&mut header)
        .map_err(|_| "the file is unreadable")?;
    Ok(header)
}

pub(super) fn verify_archive(path: &Path, platform: Platform) -> Result<(), &'static str> {
    let header = bounded_header(path, MAX_ARCHIVE_BYTES)?;
    if archive_signature_matches(&header, platform) {
        Ok(())
    } else {
        Err("the download is not the expected archive format")
    }
}

pub(super) fn verify_executable(path: &Path, platform: Platform) -> Result<(), &'static str> {
    let header = bounded_header(path, MAX_BINARY_BYTES)?;
    if executable_matches(&header, platform) {
        Ok(())
    } else {
        Err("the extracted program is not an x86-64 executable for this system")
    }
}

#[cfg(test)]
#[path = "policy_tests.rs"]
mod tests;
