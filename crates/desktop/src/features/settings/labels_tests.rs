use super::*;
use core::prelude::v1::test;

#[test]
fn progress_is_bounded_and_unknown_without_a_size() {
    assert_eq!(percent(0, Some(200)), Some(0.));
    assert_eq!(percent(50, Some(200)), Some(25.));
    assert_eq!(percent(500, Some(200)), Some(100.));
    assert_eq!(percent(50, None), None);
    assert_eq!(percent(50, Some(0)), None);
}

#[test]
fn download_status_describes_what_is_known() {
    assert_eq!(
        download_status("1.1.0", 5_000_000, Some(20_000_000)),
        "Downloading VGC Analyzer 1.1.0… 25% of 20.0 MB"
    );
    assert_eq!(
        download_status("1.1.0", 1_500_000, None),
        "Downloading VGC Analyzer 1.1.0… 1.5 MB"
    );
    assert_eq!(
        download_status("1.1.0", 0, None),
        "Downloading VGC Analyzer 1.1.0…"
    );
}

#[test]
fn every_manual_reason_points_to_the_release_page() {
    for reason in [
        ManualReason::TestLibrary,
        ManualReason::DevelopmentBuild,
        ManualReason::UnknownLocation,
    ] {
        assert!(manual_reason(reason).contains("release page"));
    }
}
