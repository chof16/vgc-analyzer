use super::*;
use std::path::PathBuf;

fn preferences(auto_check: Option<bool>, seconds_since_check: Option<i64>) -> UpdatePreferences {
    UpdatePreferences {
        auto_check,
        seconds_since_check,
        skipped_version: None,
    }
}

fn elf() -> Vec<u8> {
    let mut data = vec![0; 64];
    data[..6].copy_from_slice(&[0x7f, b'E', b'L', b'F', 2, 1]);
    data[18..20].copy_from_slice(&62u16.to_le_bytes());
    data
}

fn pe() -> Vec<u8> {
    let mut data = vec![0; 256];
    data[..2].copy_from_slice(b"MZ");
    data[60..64].copy_from_slice(&128u32.to_le_bytes());
    data[128..132].copy_from_slice(b"PE\0\0");
    data[132..134].copy_from_slice(&0x8664u16.to_le_bytes());
    data[152..154].copy_from_slice(&0x20bu16.to_le_bytes());
    data
}

#[test]
fn test_libraries_and_development_builds_never_replace_themselves() {
    let portable = PathBuf::from("/opt/apps/vgc-analyzer/vgc-analyzer");
    assert_eq!(
        install_mode(false, false, Some(&portable)),
        InstallMode::InPlace
    );
    assert_eq!(
        install_mode(true, false, Some(&portable)),
        InstallMode::DownloadOnly(ManualReason::TestLibrary)
    );
    assert_eq!(
        install_mode(false, true, Some(&portable)),
        InstallMode::DownloadOnly(ManualReason::DevelopmentBuild)
    );
    assert_eq!(
        install_mode(false, false, None),
        InstallMode::DownloadOnly(ManualReason::UnknownLocation)
    );
    for exe in [
        "/work/vgc-analyzer/target/release/vgc-analyzer",
        "/work/vgc-analyzer/target/debug/vgc-analyzer",
        "/work/vgc-analyzer/target/x86_64-pc-windows-msvc/release/vgc-analyzer.exe",
        r"C:\work\vgc\target\release\vgc-analyzer.exe",
    ] {
        let exe = PathBuf::from(exe.replace('\\', std::path::MAIN_SEPARATOR_STR));
        assert_eq!(
            install_mode(false, false, Some(&exe)),
            InstallMode::DownloadOnly(ManualReason::DevelopmentBuild),
            "{}",
            exe.display()
        );
    }
    for exe in [
        "/opt/target/vgc-analyzer",
        "/srv/apps/release/vgc-analyzer",
        "/srv/apps/target-practice/release/vgc-analyzer",
    ] {
        assert_eq!(
            install_mode(false, false, Some(&PathBuf::from(exe))),
            InstallMode::InPlace,
            "{exe}"
        );
    }
}

#[test]
fn automatic_checks_need_consent_and_run_at_most_daily() {
    assert!(!check_due(&preferences(None, None)));
    assert!(!check_due(&preferences(Some(false), None)));
    assert!(!check_due(&preferences(Some(false), Some(10 * 86_400))));
    assert!(check_due(&preferences(Some(true), None)));
    assert!(!check_due(&preferences(Some(true), Some(0))));
    assert!(!check_due(&preferences(
        Some(true),
        Some(CHECK_INTERVAL_SECONDS - 1)
    )));
    assert!(check_due(&preferences(
        Some(true),
        Some(CHECK_INTERVAL_SECONDS)
    )));
    assert!(check_due(&preferences(Some(true), Some(-60))));
}

#[test]
fn versions_are_bounded_semver_and_must_be_newer() {
    for version in ["1.0.0", "12.3.4", "2.0.0-rc.1", "1.0.0+build.5"] {
        assert!(valid_version(version), "{version}");
    }
    for version in [
        "",
        "1.0",
        "v1.0.0",
        "1.0.0 ",
        "1.0.0/../x",
        "nightly",
        "1.0.0;rm",
        &"1".repeat(65),
    ] {
        assert!(!valid_version(version), "{version}");
    }
    assert!(is_newer("999.0.0"));
    assert!(!is_newer(CURRENT_VERSION));
    assert!(!is_newer("0.0.1"));
    assert!(requested_version("0.0.1").is_err());
    assert!(requested_version("../999.0.0").is_err());
    assert_eq!(requested_version("999.0.0").unwrap(), "999.0.0");
}

#[test]
fn release_pages_are_built_from_validated_versions_only() {
    assert_eq!(
        release_page("1.2.3"),
        "https://github.com/chof16/vgc-analyzer/releases/tag/v1.2.3"
    );
    assert_eq!(release_page("1.2.3?x=1"), RELEASES_PAGE);
    assert_eq!(release_page("javascript:alert(1)"), RELEASES_PAGE);
}

#[test]
fn archives_must_match_the_platform_format() {
    assert!(archive_signature_matches(
        b"PK\x03\x04rest",
        Platform::Windows
    ));
    assert!(!archive_signature_matches(b"PK\x05\x06", Platform::Windows));
    assert!(archive_signature_matches(
        &[0x1f, 0x8b, 0x08, 0],
        Platform::Linux
    ));
    assert!(!archive_signature_matches(b"PK\x03\x04", Platform::Linux));
    assert!(!archive_signature_matches(b"<html>", Platform::Linux));
    assert!(!archive_signature_matches(b"", Platform::Windows));
}

#[test]
fn executables_must_be_x86_64_for_the_platform() {
    assert!(executable_matches(&elf(), Platform::Linux));
    assert!(!executable_matches(&elf(), Platform::Windows));
    assert!(executable_matches(&pe(), Platform::Windows));
    assert!(!executable_matches(&pe(), Platform::Linux));

    let mut arm = elf();
    arm[18..20].copy_from_slice(&183u16.to_le_bytes());
    assert!(!executable_matches(&arm, Platform::Linux));
    let mut thirty_two = elf();
    thirty_two[4] = 1;
    assert!(!executable_matches(&thirty_two, Platform::Linux));

    let mut outside = pe();
    outside[60..64].copy_from_slice(&4000u32.to_le_bytes());
    assert!(!executable_matches(&outside, Platform::Windows));
    let mut inside_dos_header = pe();
    inside_dos_header[60..64].copy_from_slice(&8u32.to_le_bytes());
    assert!(!executable_matches(&inside_dos_header, Platform::Windows));
    let mut x86 = pe();
    x86[132..134].copy_from_slice(&0x14cu16.to_le_bytes());
    assert!(!executable_matches(&x86, Platform::Windows));
    let mut pe32 = pe();
    pe32[152..154].copy_from_slice(&0x10bu16.to_le_bytes());
    assert!(!executable_matches(&pe32, Platform::Windows));
    assert!(!executable_matches(&elf()[..12], Platform::Linux));
    assert!(!executable_matches(b"MZ", Platform::Windows));
}

#[test]
fn file_checks_reject_empty_oversized_and_non_regular_inputs() {
    let dir = tempfile::tempdir().unwrap();
    let binary = dir.path().join("vgc-analyzer");
    std::fs::write(&binary, elf()).unwrap();
    assert!(verify_executable(&binary, Platform::Linux).is_ok());
    assert!(verify_executable(&binary, Platform::Windows).is_err());

    let archive = dir.path().join("update.tar.gz");
    std::fs::write(&archive, [0x1f, 0x8b, 0x08, 0, 0, 0]).unwrap();
    assert!(verify_archive(&archive, Platform::Linux).is_ok());

    let empty = dir.path().join("empty");
    std::fs::write(&empty, []).unwrap();
    assert!(verify_archive(&empty, Platform::Linux).is_err());
    assert!(verify_archive(dir.path(), Platform::Linux).is_err());
    assert!(verify_archive(&dir.path().join("missing"), Platform::Linux).is_err());

    let oversized = dir.path().join("oversized.tar.gz");
    let file = std::fs::File::create(&oversized).unwrap();
    file.set_len(MAX_ARCHIVE_BYTES + 1).unwrap();
    std::fs::OpenOptions::new()
        .write(true)
        .open(&oversized)
        .and_then(|mut file| std::io::Write::write_all(&mut file, &[0x1f, 0x8b, 0x08]))
        .unwrap();
    assert!(verify_archive(&oversized, Platform::Linux).is_err());

    #[cfg(unix)]
    {
        let link = dir.path().join("link.tar.gz");
        std::os::unix::fs::symlink(&archive, &link).unwrap();
        assert!(verify_archive(&link, Platform::Linux).is_err());
    }
}
