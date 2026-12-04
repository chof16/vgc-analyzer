use super::*;
#[test]
fn strict_provider_locations_and_team_streaming_limits() {
    assert_eq!(
        replay_provider::bounded_read_limit(
            &vec![b'x'; MAX_TEAM_BYTES + 1][..],
            &AtomicBool::new(false),
            |_| {},
            MAX_TEAM_BYTES
        )
        .unwrap_err()
        .code,
        ErrorCode::LimitExceeded
    );
}

#[tokio::test]
async fn pasted_export_requires_preview_then_immutable_confirmation_and_reopens_offline() {
    let root = tempfile::tempdir().unwrap();
    let app = Application::open(root.path().into()).await.unwrap();
    let text = "Pikachu @ Light Ball\nAbility: Static\nIVs: 0 Atk\n- Protect\n\nIncineroar @ Sitrus Berry\nAbility: Intimidate\n- Fake Out";
    let draft = app
        .preview_team_in_ruleset(
            text.into(),
            Some(9),
            None,
            TeamRuleset::Standard,
            TeamCancellation::default(),
        )
        .await
        .unwrap();
    assert!(app.teams(0).await.unwrap().is_empty());
    assert_eq!(draft.preview().text, text);
    assert!(draft.preview().saveable());
    assert_eq!(draft.preview().members.len(), 2);
    assert_eq!(draft.preview().members[0].ivs.unwrap()[1], Some(0));
    assert!(draft.preview().members[0].evs.is_none());
    let first = app
        .save_team(None, "Pasted export".into(), draft.clone())
        .await
        .unwrap();
    assert_eq!(first.source, TeamSource::Manual);
    assert_eq!(
        app.save_team(Some(first.team_id.clone()), "Pasted export".into(), draft)
            .await
            .unwrap()
            .id,
        first.id
    );
    let revised = app
        .preview_team(
            text.replace("0 Atk", "31 Atk"),
            Some(9),
            None,
            TeamCancellation::default(),
        )
        .await
        .unwrap();
    let second = app
        .save_team(Some(first.team_id.clone()), "Pasted export".into(), revised)
        .await
        .unwrap();
    assert_eq!(second.number, 2);
    for invalid in [
        "<html>not a team</html>".into(),
        "Pikachu\0".into(),
        "x".repeat(MAX_TEAM_BYTES + 1),
    ] {
        assert!(
            app.preview_team(invalid, Some(9), None, TeamCancellation::default())
                .await
                .is_err()
        );
    }
    let cancel = TeamCancellation::default();
    cancel.cancel();
    assert!(
        app.preview_team(text.into(), Some(9), None, cancel)
            .await
            .is_err()
    );
    drop(app);
    let app = Application::open(root.path().into()).await.unwrap();
    let saved = app.team_version(first.id).await.unwrap();
    assert_eq!(saved.preview.text, text);
    assert_eq!(saved.source, TeamSource::Manual);
    assert_eq!(saved.preview.members[0].ivs.unwrap()[1], Some(0));
    assert_eq!(app.team_versions(second.team_id, 0).await.unwrap().len(), 2);
}
#[tokio::test]
async fn explicit_import_preview_save_link_and_offline_reopen() {
    let root = tempfile::tempdir().unwrap();
    let app = Application::open(root.path().into()).await.unwrap();
    let input = "https://pokepast.es/0123456789abcdef".to_string();
    let draft = app
        .preview_team_using(
            TeamInput::Link(input),
            Some(9),
            None,
            TeamRuleset::Standard,
            TeamCancellation::default(),
            |url, _| {
                assert_eq!(url.url.path(), "/0123456789abcdef/raw");
                Ok(b"Pikachu\nIVs: 0 Atk\n- Protect".to_vec())
            },
        )
        .await
        .unwrap();
    assert!(app.teams(0).await.unwrap().is_empty());
    let first = app
        .save_team(None, "Practice".into(), draft.clone())
        .await
        .unwrap();
    assert_eq!(first.source, TeamSource::Pokepaste);
    assert_eq!(
        app.save_team(Some(first.team_id.clone()), "Practice".into(), draft)
            .await
            .unwrap()
            .id,
        first.id
    );
    let edited = app
        .preview_team(
            "Pikachu\nIVs: 31 Atk".into(),
            Some(9),
            None,
            TeamCancellation::default(),
        )
        .await
        .unwrap();
    let next = app
        .save_team(Some(first.team_id.clone()), "Practice".into(), edited)
        .await
        .unwrap();
    assert_eq!(next.number, 2);
    let game = vgc_replay_parser::prepare(
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/fixtures/playback-doubles.log"
        )),
        "local-file",
    )
    .unwrap();
    let game_id = {
        let mut db = Library::open(&root.path().join("library.db")).unwrap();
        db.save(&game, || false).unwrap();
        db.list(0).unwrap()[0].id.clone()
    };
    app.link_team(game_id.clone(), Side::P1, Some(first.id.clone()), None)
        .await
        .unwrap();
    drop(app);
    let reopened = Application::open(root.path().into()).await.unwrap();
    assert_eq!(
        reopened.game_team_links(game_id.clone()).await.unwrap()[0].version_id,
        first.id
    );
    assert_eq!(
        reopened
            .team_version(first.id.clone())
            .await
            .unwrap()
            .preview
            .members[0]
            .ivs
            .unwrap()[1],
        Some(0)
    );
    assert_eq!(
        reopened.team_versions(next.team_id, 0).await.unwrap().len(),
        2
    );
    assert_eq!(
        reopened
            .battle_observations(game_id.clone())
            .await
            .unwrap()
            .battle
            .source_hash,
        vgc_core::fingerprint(include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/fixtures/playback-doubles.log"
        )))
    );
    reopened.archive_team(first.team_id.clone()).await.unwrap();
    assert!(reopened.teams(0).await.unwrap().is_empty());
    assert!(reopened.archive_team("invalid".into()).await.is_err());
    drop(reopened);
    let app = Application::open(root.path().into()).await.unwrap();
    assert!(app.teams(0).await.unwrap().is_empty());
    assert_eq!(
        app.game_team_links(game_id).await.unwrap()[0].version_id,
        first.id
    );
    assert_eq!(
        app.team_version(first.id).await.unwrap().preview.members[0]
            .ivs
            .unwrap()[1],
        Some(0)
    );
}

#[tokio::test]
async fn selected_ruleset_drives_acquisition_preview_and_saved_validation() {
    let root = tempfile::tempdir().unwrap();
    let app = Application::open(root.path().into()).await.unwrap();
    for (ruleset, saveable) in [
        (TeamRuleset::Champions, false),
        (TeamRuleset::Standard, true),
    ] {
        let draft = app
            .preview_team_using(
                TeamInput::Link("https://pokepast.es/0123456789abcdef".into()),
                Some(9),
                None,
                ruleset,
                TeamCancellation::default(),
                |_, _| Ok(b"Pikachu\nEVs: 252 Spe\n- Protect".to_vec()),
            )
            .await
            .unwrap();
        assert_eq!(draft.preview().ruleset, ruleset);
        assert_eq!(draft.preview().saveable(), saveable);
        let result = app.save_team(None, "Ruleset".into(), draft).await;
        assert_eq!(result.is_ok(), saveable);
        if let Ok(version) = result {
            assert_eq!(version.preview.ruleset, TeamRuleset::Standard);
            assert_eq!(version.preview.members[0].evs.unwrap()[5], Some(252));
            assert!(version.preview.members[0].stat_points.is_none());
        }
    }
}

#[tokio::test]
async fn failed_or_cancelled_preview_never_saves() {
    let root = tempfile::tempdir().unwrap();
    let app = Application::open(root.path().into()).await.unwrap();
    let cancel = TeamCancellation::default();
    cancel.cancel();
    assert!(
        app.preview_team("Pikachu".into(), None, None, cancel)
            .await
            .is_err()
    );
    let bad = app
        .preview_team(
            "Pikachu\nIVs: 99 Spe".into(),
            None,
            None,
            TeamCancellation::default(),
        )
        .await
        .unwrap();
    assert!(app.save_team(None, "Invalid".into(), bad).await.is_err());
    for payload in [
        b"<html>error</html>".to_vec(),
        vec![b'x'; MAX_TEAM_BYTES + 1],
    ] {
        assert!(
            app.preview_team_using(
                TeamInput::Link("https://pokepast.es/0123456789abcdef".into()),
                None,
                None,
                TeamRuleset::Standard,
                TeamCancellation::default(),
                |_, _| Ok(payload)
            )
            .await
            .is_err()
        );
    }
    assert!(app.teams(0).await.unwrap().is_empty());
}

#[tokio::test]
async fn every_paste_provider_preserves_provenance_through_save_and_offline_reopen() {
    let root = tempfile::tempdir().unwrap();
    let app = Application::open(root.path().into()).await.unwrap();
    let cases=[
        ("https://pokepast.es/0123456789abcdef",b"Pikachu @ Light Ball\n- Protect".to_vec(),TeamSource::Pokepaste,"Imported team"),
        ("https://www.vrpastes.com/Ab12Cd34",br#"{"title":"Practice team","teams":[{"species":"Pikachu","moves":["Protect"]}],"is_public":true,"hasPassword":false}"#.to_vec(),TeamSource::VrPastes,"Practice team"),
        ("https://psim.us/t/1234567-abcdefghijklmnopqrst",br#"]{"title":"Showdown team","team":"Pikachu||lightball|static|protect","format":"gen9vgc2026"}"#.to_vec(),TeamSource::ShowdownTeam,"Showdown team"),
    ];
    let mut ids = Vec::new();
    for (url, bytes, source, expected_name) in cases {
        let draft = app
            .preview_team_using(
                TeamInput::Link(url.into()),
                Some(9),
                None,
                TeamRuleset::Champions,
                TeamCancellation::default(),
                |_, _| Ok(bytes),
            )
            .await
            .unwrap();
        assert!(draft.preview().saveable());
        let saved = app.save_team(None, String::new(), draft).await.unwrap();
        assert_eq!(saved.source, source);
        assert_eq!(
            saved.team_name, expected_name,
            "a blank optional name must not prevent saving"
        );
        assert_eq!(saved.preview.members[0].ivs, None);
        assert_eq!(saved.preview.members[0].level, None);
        if source == TeamSource::VrPastes {
            assert!(
                saved
                    .preview
                    .diagnostics
                    .iter()
                    .any(|d| d.message.contains("provider-reported"))
            );
        }
        ids.push((saved.id, source));
    }
    drop(app);
    let app = Application::open(root.path().into()).await.unwrap();
    for (id, source) in ids {
        assert_eq!(app.team_version(id).await.unwrap().source, source);
    }
    let old_generation=app.preview_team_using(
        TeamInput::Link("https://www.vrpastes.com/Ab12Cd34".into()),Some(9),None,
        TeamRuleset::Standard,TeamCancellation::default(),|_,_|Ok(br#"{"format":"gen8vgc2022","teams":[{"species":"Pikachu","moves":["Protect"]}]}"#.to_vec())
    ).await;
    assert!(old_generation.is_err_and(|e| e.code == ErrorCode::Unsupported));
}
