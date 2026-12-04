use super::*;
use vgc_core::{Outcome, Side};
fn game(id: &str, side: Side, outcome: Outcome) -> LinkedTeamGame {
    LinkedTeamGame {
        id: id.into(),
        side,
        outcome,
        ruleset: TeamRuleset::Champions,
        generation: Some(9),
        format: Some("Doubles".into()),
    }
}
fn automatic_population() -> vgc_core::TeamRecordPopulation {
    let species = [
        "Raichu-Alola",
        "Incineroar",
        "Amoonguss",
        "Urshifu-Rapid-Strike",
        "Rillaboom",
        "Dragonite",
    ];
    let roster = vgc_core::SavedTeamRoster {
        team_id: "team".into(),
        generation: Some(9),
        format: Some("Regulation M-A".into()),
        species: species.iter().map(|s| Some((*s).into())).collect(),
    };
    let summary = vgc_core::BattleSummary {
        id: "one".into(),
        format: Some("Regulation M-A".into()),
        p1: Some("Mica".into()),
        p2: Some("Aster".into()),
        outcome: Outcome::P2Win,
        source: "companion-auto".into(),
        imported_at: "saved".into(),
        parser_version: "fixture".into(),
        warnings: vec![],
        series: None,
        acquisitions: vec![],
        preview: vgc_core::BattlePreview {
            p1: vec![],
            p2: species.iter().map(|s| (*s).into()).collect(),
        },
    };
    vgc_core::TeamRecordPopulation {
        player: "ASTER".into(),
        rosters: vec![roster.clone(), roster],
        games: vec![vgc_core::ObservedTeamGame {
            summary,
            generation: Some(9),
            own_side: None,
        }],
        ..Default::default()
    }
}
#[test]
fn automatic_full_rosters_count_once_across_versions_and_refresh_outcomes() {
    let mut input = automatic_population();
    input.rosters[1].species.reverse();
    input.games.push(input.games[0].clone());
    let first = automatic_team_record("team", &input).unwrap();
    assert_eq!(first.roster_matched_games, 1);
    assert_eq!(first.record.win_rate.value, Some(1.0));
    assert_eq!(first.linked_games, 0);
    let mut second = input.games[0].clone();
    second.summary.id = "two".into();
    second.summary.outcome = Outcome::P1Win;
    input.games.push(second);
    let second = automatic_team_record("team", &input).unwrap();
    assert_eq!(second.roster_matched_games, 2);
    assert_eq!(second.record.win_rate.value, Some(0.5));
    input.games[2].summary.outcome = Outcome::Draw;
    let draw = automatic_team_record("team", &input).unwrap();
    assert_eq!(draw.record.win_rate.denominator, 1);
    assert_eq!(draw.record.draws, 1);
    input.games[2].summary.outcome = Outcome::Unknown;
    assert_eq!(
        automatic_team_record("team", &input)
            .unwrap()
            .record
            .unknowns,
        1
    );
    let mut other = input.rosters[0].clone();
    other.team_id = "another team".into();
    input.rosters.push(other);
    let ambiguous = automatic_team_record("team", &input).unwrap();
    assert_eq!(ambiguous.ambiguous_games, 2);
    assert_eq!(ambiguous.record.win_rate.value, None);
}
#[test]
fn automatic_matching_preserves_partial_identity_context_forms_and_explicit_overrides() {
    let input = automatic_population();
    let mut partial = input.clone();
    partial.games[0].summary.preview.p2.pop();
    assert_eq!(
        automatic_team_record("team", &partial)
            .unwrap()
            .roster_matched_games,
        0
    );
    let mut identity = input.clone();
    identity.player.clear();
    assert_eq!(
        automatic_team_record("team", &identity)
            .unwrap()
            .roster_matched_games,
        0
    );
    identity.games[0].own_side = Some(Side::P2);
    assert_eq!(
        automatic_team_record("team", &identity)
            .unwrap()
            .roster_matched_games,
        1
    );
    let mut forms = input.clone();
    forms.games[0].summary.preview.p2[0] = "Raichu".into();
    assert_eq!(
        automatic_team_record("team", &forms)
            .unwrap()
            .roster_matched_games,
        0
    );
    let mut context = input.clone();
    context.games[0].generation = Some(8);
    assert_eq!(
        automatic_team_record("team", &context)
            .unwrap()
            .roster_matched_games,
        0
    );
    context.games[0].generation = Some(9);
    context.games[0].summary.format = Some("Regulation M-B".into());
    assert_eq!(
        automatic_team_record("team", &context)
            .unwrap()
            .roster_matched_games,
        0
    );
    let mut explicit = input.clone();
    explicit.assertions.push(vgc_core::TeamSideAssertion {
        game_id: "one".into(),
        side: Side::P2,
        team_id: None,
    });
    assert_eq!(
        automatic_team_record("team", &explicit)
            .unwrap()
            .roster_matched_games,
        0,
        "unlink is never undone by automatic matching"
    );
    explicit
        .explicit
        .push(game("one", Side::P2, Outcome::P2Win));
    let report = automatic_team_record("team", &explicit).unwrap();
    assert_eq!(report.linked_games, 1);
    assert_eq!(report.roster_matched_games, 0);
    assert_eq!(report.record.wins, 1);
    let mut bounds = input;
    bounds.rosters.resize(1001, bounds.rosters[0].clone());
    assert!(automatic_team_record("team", &bounds).is_err());
}
#[test]
fn manual_results_reconcile_once_with_protocol_and_keep_missing_and_admin_evidence() {
    let mut input = automatic_population();
    let manual = vgc_core::ManualTeamGame {
        id: "manual".into(),
        team_id: Some("team".into()),
        replay_id: None,
        own_side: None,
        reported: ReportedResult::Win,
        set_bye: false,
        ruleset: Some(TeamRuleset::Standard),
        generation: Some(9),
        format: None,
    };
    input.games.clear();
    input.manual = vec![manual.clone(), manual.clone()];
    let report = automatic_team_record("team", &input).unwrap();
    assert_eq!((report.manual_games, report.record.wins), (1, 1));
    for (reported, expected) in [
        (ReportedResult::Unknown, (0, 0, 0, 1)),
        (ReportedResult::Draw, (0, 0, 1, 0)),
        (ReportedResult::Conceded, (0, 1, 0, 0)),
        (ReportedResult::OpponentDisqualified, (1, 0, 0, 0)),
    ] {
        input.manual = vec![vgc_core::ManualTeamGame {
            reported,
            ..manual.clone()
        }];
        let r = automatic_team_record("team", &input).unwrap().record;
        assert_eq!((r.wins, r.losses, r.draws, r.unknowns), expected);
    }
    input.manual = vec![vgc_core::ManualTeamGame {
        set_bye: true,
        ..manual.clone()
    }];
    let report = automatic_team_record("team", &input).unwrap();
    assert_eq!(report.record.win_rate.value, None);
    assert_eq!(report.conflicting_games, 1);
    input.manual[0].team_id = None;
    assert_eq!(
        automatic_team_record("team", &input).unwrap().manual_games,
        0,
        "unassigned manual games are not guessed"
    );
    input = automatic_population();
    input.manual = vec![vgc_core::ManualTeamGame {
        replay_id: Some("one".into()),
        own_side: Some(Side::P2),
        ..manual
    }];
    let report = automatic_team_record("team", &input).unwrap();
    assert_eq!(
        (
            report.record.wins,
            report.manual_games,
            report.reported_claims
        ),
        (1, 0, 1)
    );
    input.manual[0].reported = ReportedResult::Loss;
    let report = automatic_team_record("team", &input).unwrap();
    assert_eq!((report.record.unknowns, report.conflicting_games), (1, 1));
    assert_eq!(report.record.win_rate.value, None);
    input.games[0].summary.outcome = Outcome::Unknown;
    assert_eq!(
        automatic_team_record("team", &input).unwrap().record.losses,
        1,
        "reported evidence can fill an unknown protocol result"
    );
    input.assertions.push(vgc_core::TeamSideAssertion {
        game_id: "one".into(),
        side: Side::P2,
        team_id: None,
    });
    assert_eq!(
        automatic_team_record("team", &input).unwrap().record.losses,
        0,
        "manual evidence cannot undo an explicit replay unlink"
    );
}
#[test]
fn total_uses_current_canonical_side_and_decisive_denominator() {
    let win = game("1", Side::P2, Outcome::P2Win);
    let games = vec![
        win.clone(),
        win,
        game("2", Side::P2, Outcome::P1Win),
        game("3", Side::P1, Outcome::Draw),
        game("4", Side::P1, Outcome::Unknown),
        game("ambiguous", Side::P1, Outcome::P1Win),
        game("ambiguous", Side::P2, Outcome::P1Win),
    ];
    let report = linked_team_record(&games).unwrap();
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
    assert_eq!(report.record.win_rate.denominator, 2);
    assert_eq!(report.linked_games, 5);
    assert_eq!(report.ambiguous_games, 1);
    assert!(
        linked_team_record(&[])
            .unwrap()
            .record
            .win_rate
            .value
            .is_none()
    );
    let draw = linked_team_record(&[game("draw", Side::P1, Outcome::Draw)]).unwrap();
    assert!(draw.record.win_rate.value.is_none());
}
