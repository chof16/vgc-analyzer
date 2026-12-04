use super::*;
#[test]
fn captured_plans_require_explicit_consistent_identity_order_and_unique_player() {
    let first = crate::BattleSummary {
        id: "first".into(),
        format: Some("Saved format".into()),
        p1: Some("Aster".into()),
        p2: Some("Mica".into()),
        outcome: Outcome::Unknown,
        source: "companion-auto".into(),
        imported_at: "Saved instant".into(),
        parser_version: "fixture".into(),
        warnings: vec![],
        acquisitions: vec![],
        preview: Default::default(),
        series: Some(crate::ReplaySeries {
            id: crate::fingerprint(b"explicit server identity"),
            game: 2,
            best_of: 5,
        }),
    };
    let series = first.series.as_ref().unwrap().id.clone();
    let plan = plan_captured_set(&series, " MICA ", std::slice::from_ref(&first)).unwrap();
    assert_eq!(plan.own_side, Side::P2);
    assert_eq!(plan.best_of, 5);
    assert!(plan_captured_set(&series, "", std::slice::from_ref(&first)).is_err());
    assert!(plan_captured_set(&series, "spectator", std::slice::from_ref(&first)).is_err());
    assert!(plan_captured_set(&series, "Aster", &[first.clone(), first.clone()]).is_err());
    let mut second = first.clone();
    second.id = "second".into();
    second.series.as_mut().unwrap().game = 1;
    assert!(plan_captured_set(&series, "Aster", &[first.clone(), second.clone()]).is_ok());
    for invalid in [0, 100] {
        second.series.as_mut().unwrap().game = invalid;
        assert!(plan_captured_set(&series, "Aster", std::slice::from_ref(&second)).is_err());
    }
    second.series.as_mut().unwrap().game = 1;
    second.series.as_mut().unwrap().best_of = 3;
    assert!(plan_captured_set(&series, "Aster", &[first.clone(), second.clone()]).is_err());
    second = first.clone();
    second.p2 = Some("A s t e r".into());
    assert!(plan_captured_set(&series, "Aster", std::slice::from_ref(&second)).is_err());
    second = first.clone();
    second.format = None;
    assert!(plan_captured_set(&series, "Mica", &[first, second]).is_err());
    assert_eq!(captured_generation(&[None, None]).unwrap(), None);
    assert_eq!(
        captured_generation(&[Some(9), None, Some(9)]).unwrap(),
        Some(9)
    );
    assert!(captured_generation(&[Some(8), Some(9)]).is_err());
    assert!(captured_generation(&[Some(0)]).is_err());
    assert!(
        AutoSetSettings {
            player: "\0".into(),
            enabled: true,
            revision: 1
        }
        .validate()
        .is_err()
    );
    assert!(
        AutoSetSettings {
            player: "x".repeat(129),
            enabled: true,
            revision: 1
        }
        .validate()
        .is_err()
    );
}
#[test]
fn finite_fields_dates_and_explicit_nulls() {
    assert!(manual_formats_compatible(
        "Regulation M-A",
        "[Gen 9] Regulation M-A"
    ));
    assert!(!manual_formats_compatible(
        "Regulation M-A",
        "[Gen 9] Regulation M-B"
    ));
    assert!(
        manual_formats_compatible("Regulation M-C", "[Gen 9] Doubles Custom Game"),
        "an unnormalized replay label does not prove a conflicting regulation"
    );
    assert!(!manual_formats_compatible(
        "Historical exact format",
        "Different exact format"
    ));
    for best_of in [1, 2, 3, 5, 99] {
        assert!(
            SetDetails {
                best_of,
                ..Default::default()
            }
            .validate()
            .is_ok()
        );
    }
    for best_of in [0, 100, u32::MAX] {
        assert!(
            SetDetails {
                best_of,
                ..Default::default()
            }
            .validate()
            .is_err()
        );
    }
    for date in ["2024-02-29", "2026-11-06"] {
        assert!(valid_played_date(date));
    }
    for date in [
        "2026-02-29",
        "0000-01-01",
        "2026-13-01",
        "éé-01-01",
        "2026-11-06T00:00Z",
    ] {
        assert!(!valid_played_date(date));
    }
    let details = SetDetails::default();
    let json = serde_json::to_string(&details).unwrap();
    assert!(json.contains("\"played_date\":null"));
    assert_eq!(serde_json::from_str::<SetDetails>(&json).unwrap(), details);
    assert!(validate_set_text("bad\0text", 256, false).is_err());
    assert!(validate_set_text(&"x".repeat(257), 256, false).is_err());
}
