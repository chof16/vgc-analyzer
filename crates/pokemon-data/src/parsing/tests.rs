use super::*;
fn team(text: &str) -> TeamPreview {
    parse(text.as_bytes(), Some(9), None).unwrap()
}
#[test]
fn explicit_fields_omissions_unicode_and_forms() {
    let p = team(
        "洗濯 (Rotom-Wash) @ Sitrus Berry\r\nAbility: Levitate\r\nIVs: 0 Atk / 31 Spe\r\nEVs: 252 HP / 4 Def / 252 Spe\r\nTimid Nature\r\nTera Type: Electric\r\n- Protect\r\n\r\nNidoran♀\nShiny: No",
    );
    assert!(p.saveable());
    assert_eq!(
        p.members[0].species.as_ref().unwrap().id.as_deref(),
        Some("rotomwash")
    );
    assert_eq!(
        p.members[1].species.as_ref().unwrap().id.as_deref(),
        Some("nidoranf")
    );
    assert_eq!(
        p.members[0].ivs,
        Some([None, Some(0), None, None, None, Some(31)])
    );
    assert_eq!(p.members[1].level, None);
    assert_eq!(p.members[1].evs, None);
    assert_eq!(
        p.members[1].extra.get("Shiny").map(String::as_str),
        Some("No")
    );
    assert_eq!(
        team("rotomw").members[0]
            .species
            .as_ref()
            .unwrap()
            .id
            .as_deref(),
        Some("rotomwash")
    );
}
#[test]
fn structural_errors_are_located_and_never_hidden_by_defaults() {
    for line in [
        "Level: 101",
        "EVs: 252 HP / 252 Atk / 252 Spe",
        "IVs: 32 Spe",
        "EVs: 4 HP / 4 HP",
        "Mystery: 5",
        "Ability: ",
        "Adamnt Nature",
        "- Protect\n- Protect",
        "- A\n- B\n- C\n- D\n- E",
        "Ability: One\nAbility: Two",
    ] {
        let p = team(&format!("Pikachu\n{line}"));
        assert!(!p.saveable(), "{line}");
        assert!(p.diagnostics.iter().any(|d| d.blocking && d.line >= 2));
    }
    assert!(team("Futuremon\n- Protect").saveable());
    assert!(
        team("Futuremon").members[0]
            .species
            .as_ref()
            .unwrap()
            .id
            .is_none()
    );
    assert!(!team("=== [gen9] Team ===\nPikachu").saveable());
}
#[test]
fn generation_sensitive_stat_rules() {
    for generation in 1..9 {
        assert!(parse(b"Pikachu", Some(generation), None).is_err());
    }
    assert!(!team("Pikachu\nEVs: 255 HP").saveable());
    assert!(
        team("Pikachu\nGigantamax: Yes")
            .diagnostics
            .iter()
            .any(|d| d.line == 2 && !d.blocking)
    );
}
#[test]
fn champions_sp_rules_are_explicit_and_do_not_change_standard_evs() {
    let champions = |text: &str| {
        parse_with_ruleset(text.as_bytes(), Some(9), None, TeamRuleset::Champions).unwrap()
    };
    let p = champions("Pikachu\nEVs: 32 SpA / 2 SpD / 32 Spe");
    assert!(p.saveable());
    assert_eq!(p.members[0].evs, None);
    assert_eq!(
        p.members[0].stat_points,
        Some([None, None, None, Some(32), Some(2), Some(32)])
    );
    assert_eq!(p.members[0].level, None);
    assert_eq!(p.members[0].ivs, None);
    assert!(champions("Pikachu\nSPs: 32 HP / 32 Atk / 2 Spe\nLevel: 50\nIVs: 31 Atk").saveable());
    for line in [
        "EVs: 33 HP",
        "EVs: 32 HP / 32 Atk / 3 Spe",
        "Level: 100",
        "IVs: 0 Atk",
        "EVs: 32 HP\nSPs: 2 HP",
    ] {
        assert!(!champions(&format!("Pikachu\n{line}")).saveable(), "{line}");
    }
    assert!(team("Pikachu\nEVs: 252 SpA / 4 SpD / 252 Spe\nLevel: 100\nIVs: 0 Atk").saveable());
    assert!(!team("Pikachu\nSPs: 32 HP").saveable());
}
#[test]
fn hostile_preflight_and_roster_bounds() {
    for bytes in [
        b"<html>error</html>".as_slice(),
        b"{\"team\":[]}",
        b"Pikachu\0",
        &[0xff],
    ] {
        assert!(parse(bytes, None, None).is_err());
    }
    assert_eq!(
        parse(&vec![b'a'; MAX_TEAM_BYTES + 1], None, None)
            .unwrap_err()
            .code,
        ErrorCode::LimitExceeded
    );
    assert!(parse("Pikachu\n\n".repeat(7).as_bytes(), None, None).is_err());
    assert!(parse("x\n".repeat(257).as_bytes(), None, None).is_err());
    assert!(parse("x".repeat(MAX_TEAM_LINE + 1).as_bytes(), None, None).is_err());
    assert_eq!(SPECIES.lines().count(), 1481);
    assert_ne!(resolve("Urshifu").id, resolve("Urshifu-Rapid-Strike").id);
}
