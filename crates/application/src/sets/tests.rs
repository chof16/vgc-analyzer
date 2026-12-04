use super::*;
use vgc_core::{ReportedResult as R, TeamSource};

#[test]
fn player_two_previews_follow_explicit_sides_and_missing_previews_use_only_linked_submissions() {
    let root = tempfile::tempdir().unwrap();
    let mut library = Library::open(&root.path().join("preview.db")).unwrap();
    let own = library
        .save_team_version(
            None,
            "Own",
            &vgc_pokemon_data::parse(b"Eevee", Some(9), None).unwrap(),
            TeamSource::Pokepaste,
        )
        .unwrap();
    let opponent = library
        .save_team_version(
            None,
            "Opponent",
            &vgc_pokemon_data::parse(b"Pikachu", Some(9), None).unwrap(),
            TeamSource::Pokepaste,
        )
        .unwrap();
    for missing in [false, true] {
        let original = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/fixtures/playback-doubles.log"
        ));
        let raw = if missing {
            original
                .lines()
                .filter(|line| !line.starts_with("|poke|"))
                .collect::<Vec<_>>()
                .join("\n")
        } else {
            original.into()
        };
        library
            .save(
                &vgc_replay_parser::prepare(raw.as_bytes(), "synthetic").unwrap(),
                || false,
            )
            .unwrap();
        let replay = library
            .list(0)
            .unwrap()
            .into_iter()
            .find(|b| b.preview.p1.is_empty() == missing)
            .unwrap()
            .id;
        let id = uuid::Uuid::new_v4().to_string();
        let game = uuid::Uuid::new_v4().to_string();
        let set = library
            .create_manual_set(&id, &SetDetails::default())
            .unwrap();
        let set = library
            .save_manual_game(
                &id,
                set.revision,
                &game,
                &ManualGameDetails {
                    number: 1,
                    reported: R::Unknown,
                    played_date: None,
                    notes: String::new(),
                    version_id: Some(own.id.clone()),
                },
            )
            .unwrap();
        library
            .link_team_version(&replay, Side::P1, Some(&opponent.id), None)
            .unwrap();
        let set = library
            .reconcile_manual_game(&id, set.revision, &game, Some(&replay), Side::P2)
            .unwrap();
        let response = view(&library, set).unwrap();
        let preview = &response.games[0];
        assert!(preview.own_label.starts_with("Mica"));
        assert!(preview.opponent_label.starts_with("Aster"));
        if missing {
            assert_eq!(preview.own_preview, vec!["Eevee"]);
            assert_eq!(preview.opponent_preview, vec!["Pikachu"]);
            assert!(preview.own_label.contains("submitted"));
            assert!(
                library
                    .source(&replay)
                    .unwrap()
                    .summary
                    .preview
                    .p1
                    .is_empty()
            );
        } else {
            assert_eq!(
                preview.own_preview,
                vec!["Flutter Mane", "Rillaboom", "Urshifu-Rapid-Strike"]
            );
            assert_eq!(
                preview.opponent_preview,
                vec!["Gholdengo", "Incineroar", "Amoonguss"]
            );
        }
    }
}

#[tokio::test]
async fn create_edit_reconcile_report_and_reopen_preserves_observed_records() {
    let root = tempfile::tempdir().unwrap();
    let app = Application::open(root.path().into()).await.unwrap();
    let set_id = uuid::Uuid::new_v4().to_string();
    let game_id = uuid::Uuid::new_v4().to_string();
    let details = SetDetails {
        best_of: 1,
        event: Some("Local practice".into()),
        played_date: Some("2026-11-06".into()),
        ..Default::default()
    };
    let mut set = app
        .create_manual_set(set_id.clone(), details.clone())
        .await
        .unwrap();
    assert_eq!(
        app.create_manual_set(set_id.clone(), details)
            .await
            .unwrap()
            .saved
            .id,
        set_id
    );
    let (replay_id, version) = {
        let mut db = Library::open(&root.path().join("library.db")).unwrap();
        db.save(
            &vgc_replay_parser::prepare(
                include_bytes!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../tests/fixtures/playback-doubles.log"
                )),
                "synthetic",
            )
            .unwrap(),
            || false,
        )
        .unwrap();
        let preview = vgc_pokemon_data::parse(b"Pikachu\n- Protect", Some(9), None).unwrap();
        (
            db.list(0).unwrap()[0].id.clone(),
            db.save_team_version(None, "Practice", &preview, TeamSource::Pokepaste)
                .unwrap(),
        )
    };
    set = app
        .save_manual_game(
            set_id.clone(),
            set.saved.revision,
            game_id.clone(),
            ManualGameDetails {
                number: 1,
                reported: R::Loss,
                played_date: None,
                notes: "reported at venue".into(),
                version_id: Some(version.id.clone()),
            },
        )
        .await
        .unwrap();
    let manual_total = app
        .linked_team_record(version.team_id.clone())
        .await
        .unwrap();
    assert_eq!(
        (manual_total.record.losses, manual_total.manual_games),
        (1, 1)
    );
    assert_eq!(manual_total.record.win_rate.value, Some(0.0));
    let reader = Application::open(root.path().into()).await.unwrap();
    let options = reader.manual_set_options().await.unwrap();
    assert_eq!(options.teams[0].id, version.team_id);
    assert_eq!(options.tournaments, vec!["Local practice"]);
    let options_revision = reader.team_record_revision().await.unwrap();
    let mut renamed = set.saved.details.clone();
    renamed.event = Some("New tournament".into());
    let renamed = app
        .update_manual_set(set_id.clone(), set.saved.revision, renamed)
        .await
        .unwrap();
    assert_ne!(
        reader.team_record_revision().await.unwrap(),
        options_revision
    );
    assert_eq!(
        reader.manual_set_options().await.unwrap().tournaments,
        vec!["New tournament"]
    );
    set = app
        .update_manual_set(
            set_id.clone(),
            renamed.saved.revision,
            set.saved.details.clone(),
        )
        .await
        .unwrap();
    set = app
        .reconcile_manual_game(
            set_id.clone(),
            set.saved.revision,
            game_id.clone(),
            Some(replay_id.clone()),
            Side::P1,
        )
        .await
        .unwrap();
    assert!(set.assessment.games[0].conflict);
    let total = app
        .linked_team_record(version.team_id.clone())
        .await
        .unwrap();
    assert_eq!(
        (
            total.record.wins,
            total.record.unknowns,
            total.conflicting_games
        ),
        (0, 1, 1)
    );
    assert_eq!(total.record.win_rate.denominator, 0);
    assert_eq!(
        total.manual_games, 0,
        "a linked manual game is not counted twice"
    );
    assert_eq!(set.games[0].own_preview.len(), 3);
    assert_eq!(
        app.game_team_links(replay_id.clone()).await.unwrap()[0].version_id,
        version.id
    );
    let report = app.manual_set_report().await.unwrap();
    assert_eq!(report.groups[0].coverage.conflicts, 1);
    assert_eq!(report.groups[0].record.win_rate.denominator, 0);
    let mut edited = set.saved.games[0].details.clone();
    edited.reported = R::Win;
    set = app
        .save_manual_game(set_id.clone(), set.saved.revision, game_id.clone(), edited)
        .await
        .unwrap();
    assert_eq!(set.assessment.resolved, R::Win);
    let total = app
        .linked_team_record(version.team_id.clone())
        .await
        .unwrap();
    assert_eq!(
        (
            total.record.wins,
            total.record.win_rate.denominator,
            total.conflicting_games
        ),
        (1, 1, 0)
    );
    let mut details = set.saved.details.clone();
    details.notes = "Reviewed against replay".into();
    app.update_manual_set(set_id.clone(), set.saved.revision, details)
        .await
        .unwrap();
    assert!(
        app.update_manual_set(set_id.clone(), set.saved.revision, SetDetails::default())
            .await
            .is_err()
    );
    app.write_record_note(
        NoteTarget::Game(replay_id.clone()),
        uuid::Uuid::new_v4().to_string(),
        0,
        "Review turn 2\nPreserve the lead.".into(),
        false,
    )
    .await
    .unwrap();
    drop(app);
    let app = Application::open(root.path().into()).await.unwrap();
    let set = app.manual_set(set_id.clone()).await.unwrap();
    assert_eq!(set.saved.details.played_date.as_deref(), Some("2026-11-06"));
    assert_eq!(set.saved.games.len(), 1);
    assert_eq!(
        app.linked_team_record(version.team_id.clone())
            .await
            .unwrap()
            .record
            .win_rate
            .value,
        Some(1.0)
    );
    assert_eq!(set.assessment.resolved, R::Win);
    assert_eq!(app.manual_sets(0).await.unwrap().sets.len(), 1);
    assert_eq!(
        app.record_notes(NoteTarget::Game(replay_id.clone()), 0)
            .await
            .unwrap()
            .notes[0]
            .text,
        "Review turn 2\nPreserve the lead."
    );
    assert!(
        app.manual_sets_filtered(
            0,
            10,
            ManualSetFilter {
                tournament: Some("Different cup".into()),
                ..Default::default()
            }
        )
        .await
        .unwrap()
        .sets
        .is_empty()
    );
    assert_eq!(
        app.library_list(0, LibraryFilter::default())
            .await
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        app.manual_set_report().await.unwrap().groups[0]
            .record
            .win_rate
            .denominator,
        1
    );
    let filter = vgc_analytics::ReportFilter {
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
    };
    assert_eq!(
        app.battle_report(filter).await.unwrap().report.record.wins,
        1
    );
    app.reconcile_manual_game(set_id, set.saved.revision, game_id, None, Side::P1)
        .await
        .unwrap();
    assert_eq!(
        app.game_team_links(replay_id).await.unwrap()[0].version_id,
        version.id,
        "detach preserves independent team assertions"
    );
}
