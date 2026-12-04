use super::*;
use vgc_core::{ManualGameDetails, ReportedResult, SetDetails, TeamSource};

#[test]
fn recent_team_previews_keep_creation_order_latest_version_and_existing_total_policy() {
    let root = tempfile::tempdir().unwrap();
    let mut library = Library::open(&root.path().join("home.db")).unwrap();
    assert!(teams(&library).unwrap().is_empty());
    let preview = vgc_pokemon_data::parse(b"Pikachu\n- Protect", Some(9), None).unwrap();
    let mut versions = vec![];
    for name in ["Oldest", "Second", "Third", "Newest"] {
        versions.push(
            library
                .save_team_version(None, name, &preview, TeamSource::Manual)
                .unwrap(),
        );
    }
    let updated = vgc_pokemon_data::parse(b"Eevee\n- Protect", Some(9), None).unwrap();
    library
        .save_team_version(
            Some(&versions[0].team_id),
            "Oldest",
            &updated,
            TeamSource::Manual,
        )
        .unwrap();
    let result = teams(&library).unwrap();
    assert_eq!(
        result
            .iter()
            .map(|t| t.version.team_name.as_str())
            .collect::<Vec<_>>(),
        ["Newest", "Third", "Second"]
    );
    assert!(
        result[0]
            .record
            .as_ref()
            .unwrap()
            .record
            .win_rate
            .value
            .is_none()
    );
    let set_id = uuid::Uuid::new_v4().to_string();
    let saved = library
        .create_manual_set(&set_id, &SetDetails::default())
        .unwrap();
    library
        .save_manual_game(
            &set_id,
            saved.revision,
            &uuid::Uuid::new_v4().to_string(),
            &ManualGameDetails {
                number: 1,
                reported: ReportedResult::Win,
                played_date: None,
                notes: String::new(),
                version_id: Some(versions[3].id.clone()),
            },
        )
        .unwrap();
    let result = teams(&library).unwrap();
    let total = result[0].record.as_ref().unwrap();
    assert_eq!(total.metric_version, "logical-team-record-3");
    assert_eq!(
        (
            total.record.wins,
            total.record.win_rate.denominator,
            total.manual_games
        ),
        (1, 1, 1)
    );
    library.archive_team(&versions[3].team_id).unwrap();
    let result = teams(&library).unwrap();
    assert_eq!(result[2].version.team_name, "Oldest");
    assert_eq!(result[2].version.number, 2);
    drop(library);
    assert_eq!(
        teams(&Library::open(&root.path().join("home.db")).unwrap()).unwrap()[2]
            .version
            .preview,
        updated
    );
}

#[tokio::test]
async fn empty_home_service_has_independent_sections_and_no_observed_population() {
    let root = tempfile::tempdir().unwrap();
    let app = Application::open(root.path().to_path_buf()).await.unwrap();
    let response = app.home_overview().await.unwrap();
    assert!(response.teams.unwrap().is_empty());
    assert!(response.activity.unwrap().is_empty());
    let options = response.rating_options.unwrap();
    assert!(options.player.is_empty());
    assert!(options.contexts.is_empty());
}

#[test]
fn automatic_rating_options_use_saved_identity_and_explicit_generation_contexts() {
    let root = tempfile::tempdir().unwrap();
    let mut db = Library::open(&root.path().join("rating-options.db")).unwrap();
    db.set_team_player("Legacy name").unwrap();
    assert_eq!(rating_options(&db).unwrap().player, "Legacy name");
    db.configure_auto_sets(&vgc_core::AutoSetSettings {
        player: "Aster".into(),
        enabled: false,
        revision: db.auto_set_status().unwrap().settings.revision,
    })
    .unwrap();
    let log = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/fixtures/playback-doubles.log"
    ));
    for raw in [
        log.to_string(),
        log.replace("|gen|9", ""),
        log.replace("|gen|9", "|gen|8"),
    ] {
        db.save(
            &vgc_replay_parser::prepare(raw.as_bytes(), "synthetic").unwrap(),
            || false,
        )
        .unwrap();
    }
    let options = rating_options(&db).unwrap();
    assert_eq!(options.player, "Aster");
    assert_eq!(
        options.contexts.len(),
        2,
        "unknown generation is not inferred from the Gen 9 format name"
    );
    assert!(
        options
            .contexts
            .iter()
            .all(|c| c.format == "[Gen 9] Doubles Custom Game")
    );
    let mut generations: Vec<_> = options.contexts.iter().map(|c| c.generation).collect();
    generations.sort();
    assert_eq!(generations, [8, 9]);
}
