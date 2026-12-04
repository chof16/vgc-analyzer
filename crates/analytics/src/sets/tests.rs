use super::*;
use vgc_core::{ManualGame, ManualGameDetails, ManualReplayLink, Outcome, SetDetails, Side};
fn sample(best_of: u32, results: &[R]) -> ManualSet {
    ManualSet {
        id: "set".into(),
        revision: 1,
        created_at: "saved".into(),
        updated_at: "saved".into(),
        capture: None,
        details: SetDetails {
            best_of,
            ..Default::default()
        },
        games: results
            .iter()
            .enumerate()
            .map(|(i, r)| ManualGame {
                id: format!("game-{i}"),
                details: ManualGameDetails {
                    number: i as u32 + 1,
                    reported: *r,
                    played_date: None,
                    notes: String::new(),
                    version_id: None,
                },
                replay: None,
            })
            .collect(),
    }
}

#[test]
fn total_set_rate_counts_sets_once_and_excludes_byes_draws_and_unknowns() {
    let cases = [
        ("win", R::Win),
        ("loss", R::Loss),
        ("draw", R::Draw),
        ("unknown", R::Unknown),
        ("bye", R::Bye),
    ];
    let sets: Vec<_> = cases
        .into_iter()
        .map(|(id, result)| {
            let mut set = sample(3, &[]);
            set.id = id.into();
            set.details.reported = result;
            set.details.event = Some(id.into());
            set
        })
        .collect();
    let report = manual_set_report(&sets).unwrap();
    assert_eq!(report.sets, 5);
    assert_eq!(
        (
            report.record.wins,
            report.record.losses,
            report.record.draws,
            report.record.unknowns
        ),
        (1, 1, 1, 1)
    );
    assert_eq!(
        (
            report.record.win_rate.numerator,
            report.record.win_rate.denominator,
            report.record.win_rate.value
        ),
        (1, 2, Some(0.5))
    );
}
#[test]
fn best_of_draws_gaps_unknown_and_post_clinch() {
    for (best_of, games, expected) in [
        (1, vec![R::Win], R::Win),
        (3, vec![R::Win, R::Loss, R::Win], R::Win),
        (5, vec![R::Loss, R::Loss, R::Loss], R::Loss),
        (2, vec![R::Win, R::Loss], R::Draw),
        (3, vec![R::Draw, R::Win, R::Win], R::Win),
        (1, vec![R::Draw], R::Draw),
        (3, vec![R::Win], R::Unknown),
        (3, vec![R::Unknown, R::Win, R::Win], R::Unknown),
    ] {
        assert_eq!(
            assess_manual_set(&sample(best_of, &games)).resolved,
            expected
        );
    }
    let mut gap = sample(3, &[R::Win, R::Win]);
    gap.games[1].details.number = 3;
    assert_eq!(assess_manual_set(&gap).missing_games, 1);
    assert_eq!(assess_manual_set(&gap).resolved, R::Unknown);
    assert_eq!(
        assess_manual_set(&sample(3, &[R::Win, R::Win, R::Loss])).basis,
        SetResultBasis::Conflict
    );
    let mut duplicate = sample(3, &[R::Win, R::Win]);
    duplicate.games[1].details.number = 1;
    assert_eq!(
        assess_manual_set(&duplicate).basis,
        SetResultBasis::Conflict
    );
    let mut partial = sample(3, &[R::Unknown, R::Loss, R::Loss]);
    partial.details.reported = R::Win;
    assert_eq!(assess_manual_set(&partial).basis, SetResultBasis::Conflict);
}
#[test]
fn retained_reported_observed_conflicts_and_side() {
    let mut set = sample(1, &[R::Loss]);
    set.games[0].replay = Some(ManualReplayLink {
        requested_id: "alias".into(),
        canonical_id: "canonical".into(),
        own_side: Side::P1,
        linked_at: "time".into(),
        source_hash: "hash".into(),
        p1: None,
        p2: None,
        observed: Outcome::P1Win,
    });
    let result = assess_manual_set(&set);
    assert!(result.games[0].conflict);
    assert_eq!(result.games[0].reported, R::Loss);
    assert_eq!(result.games[0].observed, R::Win);
    assert_eq!(result.basis, SetResultBasis::Conflict);
    set.games[0].replay.as_mut().unwrap().own_side = Side::P2;
    assert_eq!(assess_manual_set(&set).resolved, R::Loss);
    set.details.reported = R::Win;
    assert_eq!(assess_manual_set(&set).basis, SetResultBasis::Conflict);
}
#[test]
fn separate_denominators_byes_admin_empty_dedup_and_context() {
    let mut sets = vec![];
    for (i, r) in [
        R::Win,
        R::Loss,
        R::Draw,
        R::Unknown,
        R::Bye,
        R::OpponentConceded,
        R::Disqualified,
    ]
    .into_iter()
    .enumerate()
    {
        let mut set = sample(3, &[]);
        set.id = format!("set-{i}");
        set.details.reported = r;
        sets.push(set);
    }
    let report = manual_set_report(&sets).unwrap();
    let group = &report.groups[0];
    assert_eq!(
        (
            group.record.wins,
            group.record.losses,
            group.record.draws,
            group.record.unknowns
        ),
        (2, 2, 1, 1)
    );
    assert_eq!(group.record.win_rate.denominator, 4);
    assert_eq!(group.coverage.byes, 1);
    assert_eq!(group.coverage.games, 0);
    let mut bye = sample(1, &[R::Win]);
    bye.details.reported = R::Bye;
    assert_eq!(assess_manual_set(&bye).basis, SetResultBasis::Conflict);
    assert!(manual_set_report(&[]).unwrap().groups.is_empty());
    assert!(
        manual_set_report(&[sample(3, &[])]).unwrap().groups[0]
            .record
            .win_rate
            .value
            .is_none()
    );
    sets.push(sets[0].clone());
    assert_eq!(manual_set_report(&sets).unwrap().sets, 7);
    sets[7].details.best_of = 1;
    assert!(manual_set_report(&sets).is_err());
    sets.pop();
    sets[0].details.format = Some("other".into());
    assert_eq!(manual_set_report(&sets).unwrap().groups.len(), 2);
}
