use super::*;
use core::prelude::v1::test;

fn settings(auto_check: Option<bool>, install: InstallMode) -> UpdateSettings {
    UpdateSettings {
        current_version: "1.0.0",
        auto_check,
        check_due: false,
        skipped_version: None,
        install,
    }
}

fn update(version: &str, skipped: bool) -> AvailableUpdate {
    AvailableUpdate {
        version: version.into(),
        release_page: format!("https://github.com/chof16/vgc-analyzer/releases/tag/v{version}"),
        skipped,
    }
}

#[test]
fn consent_is_asked_once_and_only_while_unanswered() {
    let mut state = State::new("/data".into());
    assert!(!state.asks_for_consent());
    state.settings = Some(settings(None, InstallMode::InPlace));
    assert!(state.asks_for_consent());
    state.prompt_answered = true;
    assert!(!state.asks_for_consent());
    let mut answered = State::new("/data".into());
    for choice in [Some(true), Some(false)] {
        answered.settings = Some(settings(choice, InstallMode::InPlace));
        assert!(!answered.asks_for_consent());
    }
}

#[test]
fn the_banner_hides_skipped_and_postponed_versions() {
    let mut state = State::new("/data".into());
    state.available = Some(update("1.1.0", false));
    assert_eq!(state.offered().map(|u| u.version.as_str()), Some("1.1.0"));
    state.postponed = Some("1.1.0".into());
    assert!(state.offered().is_none());
    state.available = Some(update("1.2.0", false));
    assert!(state.offered().is_some());
    state.available = Some(update("1.2.0", true));
    assert!(state.offered().is_none());
}

#[test]
fn only_in_place_copies_install_and_installing_blocks_new_work() {
    let mut state = State::new("/data".into());
    assert!(!state.in_place());
    state.settings = Some(settings(
        Some(true),
        InstallMode::DownloadOnly(ManualReason::TestLibrary),
    ));
    assert!(!state.in_place());
    state.settings = Some(settings(Some(true), InstallMode::InPlace));
    assert!(state.in_place());
    assert!(!state.busy_installing());
    state.install = Install::Installed("1.1.0".into());
    assert!(state.busy_installing());
}
