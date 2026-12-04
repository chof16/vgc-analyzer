use super::*;
#[::core::prelude::v1::test]
fn replay_review_uses_wide_windows_and_keeps_controls_visible() {
    for width in [640., 768., 960., 1179.] {
        let layout = replay_layout(width, 900.);
        assert!(!layout.side_by_side);
        assert!(layout.player_width <= width - 48.);
        assert!(layout.scene_height > 100.);
    }
    for width in [1180., 1360., 1440., 1920., 2560.] {
        let layout = replay_layout(width, 1080.);
        assert!(layout.side_by_side);
        assert!((320. ..=380.).contains(&layout.notes_width));
        assert_eq!(layout.player_width + layout.notes_width + 24., width - 48.);
        assert!(layout.scene_height <= 800.);
    }
    let full_hd = replay_layout(1920., 1080.);
    assert!(full_hd.player_width > 1400. && full_hd.scene_height > 600.);
    assert!(replay_layout(2560., 720.).scene_height <= 440.);
}
#[::core::prelude::v1::test]
fn bridge_accepts_only_bounded_presentation_messages() {
    assert!(decode(r#"{"type":"ready"}"#).is_some());
    assert!(decode(r#"{"type":"state","session":"00000000-0000-4000-8000-000000000001","index":0,"total":2,"totalTurns":1,"turn":0,"playing":false,"ended":false,"omitted":0,"missingArtwork":0,"p1":"Aster","p2":"Birch","format":"Doubles"}"#).is_some());
    for value in [
        r#"{"type":"open_file","path":"/private"}"#,
        r#"{"type":"ready","command":"capture"}"#,
        r#"{"type":"error","reason":"<script>"}"#,
        r#"{"type":"import_url","url":"https://untrusted.invalid"}"#,
        r#"{"type":"capture_enable"}"#,
        r#"{"type":"library_source","id":"private"}"#,
        r#"{"type":"state","index":0,"total":1,"totalTurns":0,"turn":0,"playing":false,"ended":false,"omitted":0,"missingArtwork":0,"p1":"Aster","p2":"Mica","format":"Doubles","command":"capture_enable"}"#,
    ] {
        assert!(decode(value).is_none());
    }
    assert!(decode(&" ".repeat(65_537)).is_none());
    assert!(resource("/player/../secret").is_none());
    assert!(resource("/player/%2e%2e/secret").is_none());
    assert!(resource("/player/index.html").is_some());
    for path in [
        "sprites/gen5-shiny/salamence.png",
        "sprites/gen5-back-shiny/charizard.png",
        "sprites/trainers/lucas.png",
        "sprites/trainers/dawn.png",
        "sprites/trainers/unknown-flipped.png",
    ] {
        assert!(resource(&format!("/showdown/{path}")).is_some());
    }
    assert!(
        !reviewed_showdown_asset("sprites/gen5-shiny/pokestarblackbelt.png"),
        "rejected animated artwork is not served even if left in a build cache"
    );
    assert!(resource("/player/host.html").is_none());
}
