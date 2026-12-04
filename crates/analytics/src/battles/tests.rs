use super::*;
const LOG: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../tests/fixtures/playback-doubles.log"
));

fn filter() -> ReportFilter {
    ReportFilter {
        player: "Aster".into(),
        format: "[Gen 9] Doubles Custom Game".into(),
        generation: 9,
        saved_from: None,
        saved_through: None,
        result: None,
        opponent_species: None,
        own_lead: None,
        own_back: None,
        opponent_lead: None,
        opponent_back: None,
        minimum_matchup_games: 4,
    }
}

fn game(id: &str, terminal: &str) -> ProcessedGame {
    ProcessedGame {
        id: id.into(),
        imported_at: "2026-11-04T10:00:00.000Z".into(),
        battle: vgc_replay_parser::process_log(&LOG.replace("|win|Aster", terminal)).unwrap(),
    }
}

#[test]
fn rating_history_uses_only_eligible_canonical_sides_and_keeps_saved_order_gaps() {
    let rated = |id: &str, saved: &str, p1, p2| {
        let mut g = game(id, "|win|Aster");
        g.imported_at = saved.into();
        for p in &mut g.battle.participants {
            p.rating = if p.side == Side::P1 { p1 } else { p2 };
            p.rating_location = p
                .rating
                .map(|_| vgc_core::SourceLocation { line: 5, byte: 42 });
        }
        g
    };
    let a = rated("a", "2026-11-01T00:00:00Z", Some(1400), Some(1600));
    let b = rated("b", "2026-11-02T00:00:00Z", None, Some(1610));
    let c = rated("c", "2026-11-02T00:00:00Z", Some(1420), None);
    let mut other_format = a.clone();
    other_format.id = "other-format".into();
    other_format.battle.format = "Another format".into();
    let mut other_generation = a.clone();
    other_generation.id = "other-generation".into();
    other_generation.battle.generation = Some(8);
    let mut ambiguous = a.clone();
    ambiguous.id = "ambiguous".into();
    ambiguous.battle.participants[1].name = "Aster".into();
    let games = [
        c.clone(),
        b,
        a.clone(),
        a,
        other_format,
        other_generation,
        ambiguous,
    ];
    let report = analyze(&games, &filter()).unwrap();
    assert_eq!(
        report
            .ratings
            .iter()
            .map(|r| r.game_id.as_str())
            .collect::<Vec<_>>(),
        ["a", "b", "c"]
    );
    assert_eq!(
        report.ratings.iter().map(|r| r.rating).collect::<Vec<_>>(),
        [Some(1400), None, Some(1420)]
    );
    assert_eq!(report.ratings.len(), report.games.len());
    assert_eq!(report.ratings[0].location.as_ref().unwrap().line, 5);
    assert!(report.ratings[1].location.is_none());
    let mut p2 = filter();
    p2.player = "m-I-c-a".into();
    let report = analyze(&games, &p2).unwrap();
    assert_eq!(
        report.ratings.iter().map(|r| r.rating).collect::<Vec<_>>(),
        [Some(1600), Some(1610), None]
    );
    assert_eq!(report.record.losses, 3);
    p2.result = Some(GameResult::Win);
    assert!(analyze(&games, &p2).unwrap().ratings.is_empty());
    let mut conflicting = c.clone();
    conflicting.battle.participants[0].rating = Some(9999);
    assert!(
        analyze(&[c, conflicting], &filter())
            .unwrap()
            .ratings
            .is_empty()
    );
    assert!(
        analyze(&[], &filter())
            .unwrap()
            .record
            .win_rate
            .value
            .is_none()
    );
}

#[test]
fn records_selection_pairs_presence_and_moves_have_explicit_denominators() {
    let games = [
        game("a", "|win|Aster"),
        game("b", "|win|Mica"),
        game("c", "|tie|"),
        game("d", ""),
    ];
    let report = analyze(&games, &filter()).unwrap();
    assert_eq!(
        (
            report.record.wins,
            report.record.losses,
            report.record.draws,
            report.record.unknowns
        ),
        (1, 1, 1, 1)
    );
    assert_eq!(report.record.win_rate.value, Some(0.5));
    let back = report
        .pokemon
        .iter()
        .find(|p| p.species == "Amoonguss")
        .unwrap();
    assert_eq!(
        (
            back.selection.numerator,
            back.selection.denominator,
            back.lead.value
        ),
        (4, 4, Some(0.0))
    );
    assert_eq!(report.lead_pairs.len(), 1);
    assert_eq!(report.lead_pairs[0].species, ["Gholdengo", "Incineroar"]);
    assert_eq!(report.lead_pairs[0].games, 4);
    assert!(
        report
            .opponents
            .iter()
            .all(|p| p.preview_presence.value == Some(1.0)
                && p.participation.value == Some(1.0)
                && p.meets_minimum)
    );
    let rain = report
        .moves
        .iter()
        .find(|p| p.name == "Make It Rain")
        .unwrap();
    assert_eq!((rain.occurrences, rain.games), (8, 4));
    assert_eq!(report.coverage.own_selection, 4);
    assert_eq!(report.coverage.move_games, 4);
}

#[test]
fn partial_observations_never_become_non_selections_or_zero_rates() {
    let mut partial = game("a", "");
    partial.battle = vgc_replay_parser::process_log(LOG.split("|turn|2").next().unwrap()).unwrap();
    let report = analyze(&[partial.clone()], &filter()).unwrap();
    let back = report
        .pokemon
        .iter()
        .find(|p| p.species == "Amoonguss")
        .unwrap();
    assert_eq!(back.selection.value, None);
    assert_eq!(back.lead.value, Some(0.0));
    assert!(report.record.win_rate.value.is_none());
    assert!(
        report
            .opponents
            .iter()
            .all(|p| p.participation.value.is_none())
    );
    assert_eq!(
        report
            .opponents
            .iter()
            .map(|p| p.observed_participations)
            .sum::<u32>(),
        2
    );
    let complete = game("b", "|win|Aster");
    let report = analyze(&[partial, complete], &filter()).unwrap();
    assert_eq!(report.coverage.own_selection, 1);
    assert!(report.pokemon.iter().all(|p| p.selection.denominator == 1));
    assert_eq!(report.pokemon[0].lead.denominator, 2);
    let absent_preview = LOG.replace("|teampreview", "");
    let mut missing = game("c", "");
    missing.battle = vgc_replay_parser::process_log(&absent_preview).unwrap();
    let report = analyze(&[missing], &filter()).unwrap();
    assert_eq!(report.coverage.opponent_preview, 0);
    assert!(
        report
            .opponents
            .iter()
            .all(|p| p.preview_presence.value.is_none())
    );
}

#[test]
fn perspective_filters_and_duplicate_order_are_reproducible() {
    let a = game("a", "|win|Aster");
    let b = game("b", "|win|Mica");
    let first = analyze(&[a.clone(), b.clone(), a.clone()], &filter()).unwrap();
    let second = analyze(&[a.clone(), a.clone(), b.clone()], &filter()).unwrap();
    assert_eq!(
        serde_json::to_string(&first).unwrap(),
        serde_json::to_string(&second).unwrap()
    );
    assert_eq!(first.coverage.duplicate_inputs, 1);
    assert_eq!(first.coverage.eligible_games, 2);
    let mut opponent = filter();
    opponent.player = "mIcA".into();
    assert_eq!(
        analyze(std::slice::from_ref(&a), &opponent)
            .unwrap()
            .record
            .losses,
        1
    );
    opponent.player = "spectator".into();
    assert_eq!(
        analyze(std::slice::from_ref(&a), &opponent)
            .unwrap()
            .coverage
            .missing_perspective,
        1
    );
    for changed in [
        ReportFilter {
            generation: 8,
            ..filter()
        },
        ReportFilter {
            format: "Different format".into(),
            ..filter()
        },
        ReportFilter {
            saved_from: Some("2026-11-05".into()),
            ..filter()
        },
        ReportFilter {
            saved_through: Some("2026-11-03".into()),
            ..filter()
        },
        ReportFilter {
            opponent_species: Some("Pikachu".into()),
            ..filter()
        },
    ] {
        assert_eq!(
            analyze(std::slice::from_ref(&a), &changed)
                .unwrap()
                .coverage
                .eligible_games,
            0
        );
    }
    let win = ReportFilter {
        result: Some(GameResult::Win),
        ..filter()
    };
    assert_eq!(analyze(&[a.clone(), b], &win).unwrap().record.wins, 1);
    let mut conflicting = a.clone();
    conflicting.battle.outcome = Outcome::Draw;
    let report = analyze(&[a, conflicting], &filter()).unwrap();
    assert_eq!(
        (
            report.coverage.conflicting_inputs,
            report.coverage.eligible_games
        ),
        (1, 0)
    );
}

#[test]
fn role_filters_require_positive_reliable_evidence_and_share_the_population() {
    let complete = game("complete", "|win|Aster");
    for (own_lead, own_back, opponent_lead, opponent_back, expected) in [
        (Some("Gholdengo"), None, None, None, 1),
        (None, Some("Amoonguss"), None, None, 1),
        (Some("Amoonguss"), None, None, None, 0),
        (None, None, Some("Flutter Mane"), None, 1),
        (None, None, None, Some("Urshifu-Rapid-Strike"), 1),
    ] {
        let filter = ReportFilter {
            own_lead: own_lead.map(str::to_owned),
            own_back: own_back.map(str::to_owned),
            opponent_lead: opponent_lead.map(str::to_owned),
            opponent_back: opponent_back.map(str::to_owned),
            ..filter()
        };
        let report = analyze(std::slice::from_ref(&complete), &filter).unwrap();
        assert_eq!(report.coverage.eligible_games, expected);
        assert_eq!(report.record.wins, expected);
        assert_eq!(report.games.len(), expected as usize);
        let mut uncertain = complete.clone();
        uncertain.battle.coverage[0].identity_complete = false;
        uncertain.battle.coverage[1].leads_known = false;
        assert_eq!(
            analyze(&[uncertain], &filter)
                .unwrap()
                .coverage
                .eligible_games,
            0
        );
    }
    let invalid = ReportFilter {
        own_back: Some("x".repeat(257)),
        ..filter()
    };
    assert!(analyze(&[], &invalid).is_err());
}

#[test]
fn empty_invalid_and_oversized_populations_are_explicit() {
    assert!(
        analyze(&[], &filter())
            .unwrap()
            .record
            .win_rate
            .value
            .is_none()
    );
    for date in ["2026-02-30", "0000-01-01", "2026-11-04'", "é-11-04"] {
        assert!(
            analyze(
                &[],
                &ReportFilter {
                    saved_from: Some(date.into()),
                    ..filter()
                }
            )
            .is_err()
        );
    }
    assert!(
        analyze(
            &[],
            &ReportFilter {
                player: "💥".into(),
                ..filter()
            }
        )
        .is_err()
    );
    assert!(
        analyze(
            &[],
            &ReportFilter {
                minimum_matchup_games: 0,
                ..filter()
            }
        )
        .is_err()
    );
    assert!(analyze(&vec![game("a", ""); MAX_REPORT_GAMES + 1], &filter()).is_err());
    assert!(valid_date("2024-02-29") && !valid_date("2026-02-29"));
}
