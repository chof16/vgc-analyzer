use super::*;
const LOG: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../tests/fixtures/playback-doubles.log"
));

#[test]
fn partial_backs_remain_visible_without_asserting_the_unrevealed_selection() {
    let partial = LOG.replace("|teamsize|p1|3", "|teamsize|p1|4");
    let battle = vgc_replay_parser::process_log(&partial).unwrap();
    let roles = observed_roles(&battle, Side::P1);
    assert_eq!(
        roles.leads,
        Some(vec!["Gholdengo".into(), "Incineroar".into()])
    );
    assert_eq!(roles.backs, Some(vec!["Amoonguss".into()]));
    assert!(!roles.backs_complete);
    assert!(!battle.coverage[0].selection_known);
    assert!(observed_roles(&battle, Side::P2).backs_complete);
    let opening = LOG.split("|turn|2").next().unwrap();
    let battle = vgc_replay_parser::process_log(opening).unwrap();
    assert_eq!(observed_roles(&battle, Side::P1).backs, None);
    let two = opening.replace("|teamsize|p1|3", "|teamsize|p1|2");
    let battle = vgc_replay_parser::process_log(&two).unwrap();
    assert_eq!(observed_roles(&battle, Side::P1).backs, Some(vec![]));
    assert!(observed_roles(&battle, Side::P1).backs_complete);
}

#[test]
fn missing_or_unreliable_opening_identity_never_gets_filled_from_preview() {
    let mut battle = vgc_replay_parser::process_log(LOG).unwrap();
    battle.coverage[0].leads_known = false;
    assert_eq!(observed_roles(&battle, Side::P1).leads, None);
    assert_eq!(observed_roles(&battle, Side::P1).backs, None);
    battle.coverage[0].leads_known = true;
    battle
        .roster
        .iter_mut()
        .find(|p| p.side == Side::P1)
        .unwrap()
        .identity_reliable = false;
    assert_eq!(observed_roles(&battle, Side::P1).backs, None);
}
