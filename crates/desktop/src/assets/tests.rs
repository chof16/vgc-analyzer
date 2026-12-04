use super::*;
#[test]
fn imported_names_only_select_validated_embedded_artwork() {
    for (species, expected) in [
        ("Rillaboom", "rillaboom"),
        ("Flutter Mane", "fluttermane"),
        ("Urshifu-Rapid-Strike", "urshifu-rapidstrike"),
        ("Raichu-Alola", "raichu-alola"),
        ("Chi-Yu", "chiyu"),
        ("Chien-Pao", "chienpao"),
        ("Ting-Lu", "tinglu"),
        ("Wo-Chien", "wochien"),
    ] {
        assert_eq!(
            species_sprite(species),
            format!("showdown/sprites/gen5/{expected}.png")
        );
    }
    assert_eq!(
        species_sprite("../../private"),
        "showdown/sprites/gen5/0.png"
    );
    for path in [
        "sprites/gen5/../secret.png",
        "https://untrusted.invalid/image.png",
        "/private.png",
        "sprites/gen5/test.svg",
    ] {
        assert!(bundled_png(path).is_none());
    }
    assert!(bundled_png("sprites/itemicons-sheet.png").is_some());
}
