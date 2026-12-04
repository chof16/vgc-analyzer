use super::*;
use crate::{parse, parse_with_ruleset};
#[test]
fn packed_omissions_are_not_unpacker_defaults() {
    let text =
        packed_to_text("Pikachu||lightball|static|thunderbolt,protect|Timid|,,,32,,32||,0||||");
    assert!(text.is_err(), "extra fields fail closed");
    let text =
        packed_to_text("Pikachu||lightball|static|thunderbolt,protect|Timid|,,,32,,32||,0|||")
            .unwrap();
    let preview =
        parse_with_ruleset(text.as_bytes(), Some(9), None, TeamRuleset::Standard).unwrap();
    assert!(preview.saveable());
    assert_eq!(preview.members[0].level, None);
    assert_eq!(preview.members[0].ivs.unwrap()[1], Some(0));
    assert_eq!(preview.members[0].ivs.unwrap()[0], None);
    assert_eq!(preview.members[0].evs.unwrap()[0], None);
    assert!(
        !parse_with_ruleset(text.as_bytes(), Some(9), None, TeamRuleset::Champions)
            .unwrap()
            .saveable(),
        "explicit 0 IVs conflict with Champions"
    );
}
#[test]
fn structured_fields_are_bounded_and_no_images_are_decoded() {
    let text=structured_to_text(&serde_json::json!([{"species":"Pikachu","moves":["Protect"],"evs":{"hp":0},"image":"https://untrusted.invalid/image"}])).unwrap();
    let preview = parse(text.as_bytes(), Some(9), None).unwrap();
    assert_eq!(preview.members[0].level, None);
    assert_eq!(preview.members[0].evs.unwrap()[0], Some(0));
    assert_eq!(preview.members[0].ivs, None);
    assert!(structured_to_text(&serde_json::json!([{"species":"<script>"}])).is_err());
    assert!(
        structured_to_text(&serde_json::json!([{"species":"Pikachu","evs":{"hp":-1}}])).is_err()
    );
}
