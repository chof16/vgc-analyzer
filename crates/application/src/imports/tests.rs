use super::*;
#[tokio::test]
async fn unavailable_capture_listener_never_blocks_the_local_library() {
    let dir = tempfile::tempdir().unwrap();
    let blocker = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let _first = Application::open(dir.path().to_owned()).await.unwrap();
    let second = Application::open(dir.path().to_owned()).await.unwrap();
    second
        .capture
        .start(&[blocker.local_addr().unwrap().port()])
        .await;
    let overview = second.capture_overview().await.unwrap();
    assert_eq!(overview.listener, crate::ListenerState::Unavailable);
    assert!(second.capture_begin_pairing().is_err());
    assert!(
        second
            .library_list(0, LibraryFilter::default())
            .await
            .unwrap()
            .is_empty()
    );
}

async fn terminal_or_review(app: &Application, id: &str) -> ImportStatus {
    tokio::time::timeout(std::time::Duration::from_secs(10), async {
        loop {
            let status = app.import_status(id).unwrap();
            if matches!(
                status.phase,
                Phase::Review | Phase::Complete | Phase::Cancelled | Phase::Failed
            ) {
                return status;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("import worker did not settle")
}

fn synthetic_download(
    _: &str,
    _: Arc<std::sync::atomic::AtomicBool>,
    mut progress: Box<dyn FnMut(usize) + Send>,
) -> Result<Vec<u8>, AppError> {
    let bytes = serde_json::to_vec(&serde_json::json!({"id":"gen9-synthetic-1","log":include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/fixtures/playback-doubles.log"))})).unwrap();
    progress(bytes.len());
    Ok(bytes)
}

#[tokio::test]
async fn manual_url_and_file_series_imports_update_sets_team_totals_and_reopen() {
    use vgc_core::{AutoSetSettings, ReportedResult as R};
    let root = tempfile::tempdir().unwrap();
    let app = Application::open(root.path().to_owned()).await.unwrap();
    let members = [
        "Gholdengo",
        "Incineroar",
        "Amoonguss",
        "Urshifu-Rapid-Strike",
        "Rillaboom",
        "Dragonite",
    ];
    let draft = app
        .preview_team(members.join("\n\n"), Some(9), None, Default::default())
        .await
        .unwrap();
    let version = app
        .save_team(None, "Imported series team".into(), draft)
        .await
        .unwrap();
    let settings = app.auto_set_status().await.unwrap().settings;
    app.configure_auto_sets(AutoSetSettings {
        player: "Aster".into(),
        enabled: true,
        revision: settings.revision,
    })
    .await
    .unwrap();
    let payload = |number: u32, winner: &str, id: &str, prefix: &str| {
        let mut log = format!(
            "{prefix}|uhtml|bestof|<h2><strong>Game {number}</strong> of <a href=\"/game-bestof3-gen9import-series\">a best-of-3</a></h2>\n|gen|9\n|gametype|doubles\n|player|p1|Mica\n|player|p2|Aster\n|tier|[Gen 9] Doubles Custom Game\n|teamsize|p2|6\n"
        );
        for species in members {
            log.push_str(&format!("|poke|p2|{species}, L50|\n"));
        }
        log.push_str(&format!("|teampreview|4\n|start\n|win|{winner}"));
        serde_json::to_vec(&serde_json::json!({"id":id,"log":log})).unwrap()
    };
    let first = payload(1, "Aster", "gen9-manualseries-1", "");
    let job = app
        .import_url_using(
            "https://replay.pokemonshowdown.com/gen9-manualseries-1".into(),
            move |_, _, _| Ok(first),
        )
        .unwrap();
    assert_eq!(terminal_or_review(&app, &job).await.phase, Phase::Review);
    assert!(app.manual_sets(0).await.unwrap().sets.is_empty());
    assert_eq!(
        app.linked_team_record(version.team_id.clone())
            .await
            .unwrap()
            .record
            .win_rate
            .value,
        None
    );
    app.import_commit(&job).unwrap();
    assert_eq!(terminal_or_review(&app, &job).await.phase, Phase::Complete);
    let set = app.manual_sets(0).await.unwrap().sets.remove(0);
    let set_id = set.saved.id;
    assert_eq!(set.saved.games.len(), 1);
    assert_eq!(set.assessment.resolved, R::Unknown);
    assert_eq!(
        app.linked_team_record(version.team_id.clone())
            .await
            .unwrap()
            .record
            .win_rate
            .value,
        Some(1.0)
    );
    let file = root.path().join("second.json");
    let input = payload(2, "Mica", "gen9-manualseries-2", "");
    std::fs::write(&file, &input).unwrap();
    let job = app.import_file(file.clone()).unwrap();
    let review = terminal_or_review(&app, &job).await;
    assert_eq!(review.phase, Phase::Review);
    assert_eq!(review.bytes as usize, input.len());
    app.import_commit(&job).unwrap();
    let complete = terminal_or_review(&app, &job).await;
    assert_eq!(complete.phase, Phase::Complete);
    assert_eq!(complete.bytes, review.bytes);
    assert_eq!(
        app.manual_set(set_id.clone())
            .await
            .unwrap()
            .saved
            .games
            .len(),
        2
    );
    let report = app
        .linked_team_record(version.team_id.clone())
        .await
        .unwrap();
    assert_eq!(report.record.win_rate.value, Some(0.5));
    assert_eq!(report.roster_matched_games, 2);
    let alias = payload(2, "Mica", "gen9-manualseries-alias-2", "|t:|1234\n");
    let job = app
        .import_url_using(
            "https://replay.pokemonshowdown.com/gen9-manualseries-alias-2".into(),
            move |_, _, _| Ok(alias),
        )
        .unwrap();
    assert_eq!(terminal_or_review(&app, &job).await.phase, Phase::Review);
    app.import_commit(&job).unwrap();
    let duplicate = terminal_or_review(&app, &job).await;
    assert_eq!(duplicate.phase, Phase::Complete);
    assert_eq!(duplicate.result.unwrap().duplicates, 1);
    assert_eq!(
        app.manual_set(set_id.clone())
            .await
            .unwrap()
            .saved
            .games
            .len(),
        2
    );
    assert_eq!(
        app.linked_team_record(version.team_id.clone())
            .await
            .unwrap()
            .record
            .win_rate
            .denominator,
        2
    );
    std::fs::write(&file, payload(3, "Aster", "gen9-manualseries-3", "")).unwrap();
    let cancelled = app.import_file(file.clone()).unwrap();
    assert_eq!(
        terminal_or_review(&app, &cancelled).await.phase,
        Phase::Review
    );
    app.import_cancel(&cancelled).unwrap();
    assert_eq!(
        app.manual_set(set_id.clone())
            .await
            .unwrap()
            .saved
            .games
            .len(),
        2
    );
    let job = app.import_file(file).unwrap();
    assert_eq!(terminal_or_review(&app, &job).await.phase, Phase::Review);
    app.import_commit(&job).unwrap();
    assert_eq!(terminal_or_review(&app, &job).await.phase, Phase::Complete);
    let complete = app.manual_set(set_id.clone()).await.unwrap();
    assert_eq!(complete.assessment.resolved, R::Win);
    assert_eq!(complete.saved.games.len(), 3);
    let report = app
        .linked_team_record(version.team_id.clone())
        .await
        .unwrap();
    assert_eq!((report.record.wins, report.record.losses), (2, 1));
    assert_eq!(
        app.library_list(0, Default::default()).await.unwrap().len(),
        3
    );
    drop(app);
    let reopened = Application::open(root.path().to_owned()).await.unwrap();
    assert_eq!(
        reopened.manual_set(set_id).await.unwrap().saved,
        complete.saved
    );
    assert_eq!(
        reopened
            .linked_team_record(version.team_id)
            .await
            .unwrap()
            .record
            .win_rate
            .value,
        Some(2.0 / 3.0)
    );
}

#[tokio::test]
async fn url_review_save_duplicate_report_replay_and_offline_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let app = Application::open(dir.path().to_owned()).await.unwrap();
    let url = "https://replay.pokemonshowdown.com/gen9-synthetic-1".to_string();
    let id = app
        .import_url_using(url.clone(), synthetic_download)
        .unwrap();
    let review = terminal_or_review(&app, &id).await;
    assert_eq!(review.phase, Phase::Review);
    assert_eq!(review.preview.len(), 1);
    assert!(
        app.library_list(0, Default::default())
            .await
            .unwrap()
            .is_empty(),
        "download must not save without review"
    );
    app.import_commit(&id).unwrap();
    let saved = terminal_or_review(&app, &id).await;
    assert_eq!(saved.phase, Phase::Complete);
    assert_eq!(saved.result.unwrap().saved, 1);
    let id = app.import_url_using(url, synthetic_download).unwrap();
    assert_eq!(terminal_or_review(&app, &id).await.phase, Phase::Review);
    app.import_commit(&id).unwrap();
    let duplicate = terminal_or_review(&app, &id).await.result.unwrap();
    assert_eq!((duplicate.saved, duplicate.duplicates), (0, 1));
    let battle = app
        .library_list(0, Default::default())
        .await
        .unwrap()
        .remove(0);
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
    let report = app.battle_report(filter.clone()).await.unwrap();
    assert_eq!(
        (
            report.report.record.wins,
            report.report.coverage.eligible_games
        ),
        (1, 1)
    );
    let original = app.library_source(battle.id.clone()).await.unwrap();
    assert_eq!(
        original.log,
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/fixtures/playback-doubles.log"
        ))
    );
    drop(app);
    // No provider or browser is involved after restart.
    let reopened = Application::open(dir.path().to_owned()).await.unwrap();
    assert_eq!(
        reopened
            .library_list(0, Default::default())
            .await
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        reopened
            .library_source(battle.id)
            .await
            .unwrap()
            .content_hash,
        original.content_hash
    );
    assert_eq!(
        reopened
            .battle_report(filter)
            .await
            .unwrap()
            .report
            .record
            .wins,
        1
    );
}

#[tokio::test]
async fn import_rejects_untrusted_locations_and_payloads_and_cancels_before_save() {
    let dir = tempfile::tempdir().unwrap();
    let app = Application::open(dir.path().to_owned()).await.unwrap();
    for url in [
        "file:///private",
        "https://127.0.0.1/gen9-1",
        "https://replay.pokemonshowdown.com.evil.invalid/gen9-1",
    ] {
        assert!(
            app.import_url_using(url.into(), |_, _, _| panic!(
                "rejected URL reached provider"
            ))
            .is_err()
        );
    }
    let url = "https://replay.pokemonshowdown.com/gen9-synthetic-1".to_string();
    let bad = app
        .import_url_using(url.clone(), |_, _, _| {
            Ok(b"<!doctype html><script>untrusted()</script>".to_vec())
        })
        .unwrap();
    assert_eq!(terminal_or_review(&app, &bad).await.phase, Phase::Failed);
    let oversized = app
        .import_url_using(url.clone(), |_, _, _| {
            Ok(vec![b'x'; vgc_core::MAX_BYTES + 1])
        })
        .unwrap();
    assert_eq!(
        terminal_or_review(&app, &oversized)
            .await
            .error
            .unwrap()
            .code,
        ErrorCode::LimitExceeded
    );
    let id = app.import_url_using(url, synthetic_download).unwrap();
    assert_eq!(terminal_or_review(&app, &id).await.phase, Phase::Review);
    app.import_cancel(&id).unwrap();
    assert_eq!(app.import_status(&id).unwrap().phase, Phase::Cancelled);
    assert!(app.import_commit(&id).is_err());
    assert!(
        app.library_list(0, Default::default())
            .await
            .unwrap()
            .is_empty()
    );
}
