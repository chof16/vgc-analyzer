use super::*;
use vgc_core::{SubmittedSpecies, TeamPreview, TeamRuleset, TeamSource};

fn member(name: &str) -> SubmittedMember {
    SubmittedMember {
        species: Some(SubmittedSpecies {
            submitted: name.into(),
            id: Some(vgc_core::showdown_player_id(name)),
            name: Some(name.into()),
        }),
        ..Default::default()
    }
}
fn version(id: &str, members: Vec<SubmittedMember>) -> TeamVersion {
    TeamVersion {
        id: id.into(),
        team_id: "one".into(),
        team_name: "Practice".into(),
        number: 1,
        created_at: "saved".into(),
        source: TeamSource::Manual,
        source_hash: "fixture".into(),
        preview: TeamPreview {
            text: String::new(),
            original_import: None,
            ruleset: TeamRuleset::Standard,
            generation: Some(9),
            format: None,
            members,
            diagnostics: vec![],
            parser_version: "test".into(),
            reference_version: "test".into(),
        },
    }
}

#[test]
fn member_and_move_reordering_is_not_a_change_and_line_numbers_are_not_identity() {
    let mut p = member("Pikachu");
    p.moves = vec!["Protect".into(), "Thunderbolt".into()];
    let a = version("a", vec![p, member("Eevee")]);
    let mut b = a.clone();
    b.id = "b".into();
    b.preview.members.reverse();
    for m in &mut b.preview.members {
        m.line = 100;
        m.moves.reverse();
    }
    assert!(
        compare_submissions(&a, &b)
            .unwrap()
            .iter()
            .all(|m| m.change == MemberChange::Unchanged)
    );
}

#[test]
fn all_submitted_fields_preserve_omission_and_explicit_zero_with_no_replay_inference() {
    let a = version("a", vec![member("Pikachu")]);
    let mut b = a.clone();
    b.id = "b".into();
    let m = &mut b.preview.members[0];
    m.nickname = Some("Sparky".into());
    m.gender = Some("F".into());
    m.item = Some("Light Ball".into());
    m.ability = Some("Static".into());
    m.nature = Some("Timid".into());
    m.level = Some(50);
    m.evs = Some([Some(0), None, None, None, None, Some(252)]);
    m.ivs = Some([None, Some(0), None, None, None, None]);
    m.stat_points = Some([Some(0), None, None, None, None, Some(32)]);
    m.moves = vec!["Protect".into()];
    m.extra.insert("Tera Type".into(), "Flying".into());
    let diff = compare_submissions(&a, &b).unwrap();
    assert_eq!(diff[0].change, MemberChange::Changed);
    for field in [
        "Nickname",
        "Gender",
        "Item",
        "Ability",
        "Nature",
        "Level",
        "EVs",
        "IVs",
        "Champions SP",
        "Moves",
        "Extra · Tera Type",
    ] {
        let row = diff[0].fields.iter().find(|f| f.field == field).unwrap();
        assert_eq!(row.left, None);
        assert!(row.right.is_some());
    }
    assert!(
        diff[0]
            .fields
            .iter()
            .find(|f| f.field == "EVs")
            .unwrap()
            .right
            .as_ref()
            .unwrap()
            .contains("HP 0 / Atk omitted")
    );
    let mut explicit_empty = a.clone();
    explicit_empty.id = "c".into();
    explicit_empty.preview.members[0].evs = Some([None; 6]);
    assert_eq!(
        compare_submissions(&a, &explicit_empty).unwrap()[0].fields[0].field,
        "EVs"
    );
}

#[test]
fn changed_species_forms_are_additions_removals_and_duplicate_members_are_not_guessed() {
    let a = version(
        "a",
        vec![member("Raichu"), member("Eevee"), member("Eevee")],
    );
    let b = version("b", vec![member("Raichu-Alola"), member("Eevee")]);
    let diff = compare_submissions(&a, &b).unwrap();
    assert_eq!(
        diff.iter().find(|m| m.species == "Raichu").unwrap().change,
        MemberChange::Removed
    );
    assert_eq!(
        diff.iter()
            .find(|m| m.species == "Raichu-Alola")
            .unwrap()
            .change,
        MemberChange::Added
    );
    let ambiguous = diff.iter().find(|m| m.species == "Eevee").unwrap();
    assert_eq!(ambiguous.change, MemberChange::Ambiguous);
    assert!(
        ambiguous.fields[0]
            .left
            .as_ref()
            .unwrap()
            .contains("Submission 2:")
    );
    assert!(compare_submissions(&a, &a).is_err());
    let mut other = b.clone();
    other.team_id = "other".into();
    assert!(compare_submissions(&a, &other).is_err());
    let mut oversized = b;
    oversized.preview.members = vec![member("Eevee"); 7];
    assert!(compare_submissions(&a, &oversized).is_err());
}

fn game(id: &str, side: Side, outcome: Outcome) -> VersionEvidence {
    VersionEvidence {
        id: id.into(),
        side,
        generation: Some(9),
        format: Some("Doubles".into()),
        outcome,
        available: true,
    }
}

#[test]
fn version_records_deduplicate_canonical_sides_and_separate_contexts_unknowns_and_exclusions() {
    let version = version("a", vec![member("Pikachu")]);
    let win = game("win", Side::P2, Outcome::P2Win);
    let mut rows = vec![
        win.clone(),
        win,
        game("loss", Side::P1, Outcome::P2Win),
        game("draw", Side::P1, Outcome::Draw),
        game("unknown", Side::P1, Outcome::Unknown),
    ];
    rows.extend([
        game("ambiguous", Side::P1, Outcome::P1Win),
        game("ambiguous", Side::P2, Outcome::P1Win),
    ]);
    let mut other = game("other", Side::P1, Outcome::Draw);
    other.format = Some("Other format".into());
    rows.push(other);
    let mut unavailable = game("unavailable", Side::P1, Outcome::P1Win);
    unavailable.available = false;
    rows.push(unavailable);
    let mut missing = game("missing", Side::P1, Outcome::P1Win);
    missing.generation = None;
    rows.push(missing);
    let mut incompatible = game("incompatible", Side::P1, Outcome::P1Win);
    incompatible.generation = Some(8);
    rows.push(incompatible);
    let report = version_record(&version, &rows).unwrap();
    assert_eq!(
        (report.linked, report.games.len(), report.duplicates),
        (9, 5, 1)
    );
    assert_eq!(
        (
            report.ambiguous,
            report.unavailable,
            report.incompatible,
            report.missing_context
        ),
        (1, 1, 1, 1)
    );
    assert_eq!(report.contexts.len(), 2);
    let record = &report.contexts[0].record;
    assert_eq!(
        (record.wins, record.losses, record.draws, record.unknowns),
        (1, 1, 1, 1)
    );
    assert_eq!(
        (
            record.win_rate.numerator,
            record.win_rate.denominator,
            record.win_rate.value
        ),
        (1, 2, Some(0.5))
    );
    assert_eq!(report.contexts[1].record.win_rate.value, None);
    assert_eq!(version_record(&version, &[]).unwrap().linked, 0);
    let many: Vec<_> = (0..=MAX_REPORT_GAMES)
        .map(|i| game(&format!("{i}"), Side::P1, Outcome::P1Win))
        .collect();
    assert!(version_record(&version, &many).is_err());
    let mut scoped = version.clone();
    scoped.preview.format = Some("Doubles".into());
    assert_eq!(version_record(&scoped, &rows).unwrap().incompatible, 2);
    let mut unknown_generation = version;
    unknown_generation.preview.generation = None;
    assert_eq!(
        version_record(&unknown_generation, &rows)
            .unwrap()
            .contexts
            .len(),
        3,
        "unknown submitted generation cannot merge recorded generations"
    );
}
