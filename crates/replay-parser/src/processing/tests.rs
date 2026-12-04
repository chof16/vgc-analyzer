use super::*;
const LOG: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../tests/fixtures/playback-doubles.log"
));

#[test]
fn failed_moves_without_targets_preserve_roles_and_record_no_target_actor() {
    let baseline = process_log(LOG).unwrap();
    for target in ["p2: Synthetic", "p2a: Synthetic", "", "null"] {
        let action = format!("|move|p1a: Gholdengo|Last Respects|{target}|[notarget]\n");
        let source = LOG.replace("|win|", &format!("{action}|win|"));
        let battle = process_log(&source).unwrap();
        assert_eq!(battle.coverage, baseline.coverage);
        assert_eq!(battle.roster, baseline.roster);
        assert!(battle.events.iter().any(|event| matches!(
            &event.data,
            EventData::Move { name, target: None, spread, .. }
                if name == "Last Respects" && spread.is_empty()
        )));
    }
    for action in [
        "|move|p1a: Gholdengo|Last Respects|p2: Synthetic",
        "|move|p3a: Unknown|Last Respects|p2: Synthetic|[notarget]",
        "|move|p1a: Gholdengo|Last Respects|p2: Synthetic|[notarget]|[spread] p2a",
    ] {
        assert!(process_log(&LOG.replace("|win|", &format!("{action}\n|win|"))).is_err());
    }
}

#[test]
fn ordered_evidence_selection_spread_and_reprocessing_are_deterministic() {
    let battle = process_log(LOG).unwrap();
    assert_eq!(battle, process_log(LOG).unwrap());
    assert_eq!(battle.generation, Some(9));
    assert_eq!(battle.roster.len(), 6);
    assert_eq!(battle.coverage[0].backs, [2]);
    assert_eq!(battle.preview_locations[0].len(), 3);
    assert_eq!(battle.preview_locations[1].len(), 3);
    for coverage in &battle.coverage {
        assert!(coverage.leads_known && coverage.selection_known && coverage.identity_complete);
        assert_eq!(coverage.selected_size, Some(3));
        assert_eq!(coverage.leads.len(), 2);
    }
    for (index, event) in battle.events.iter().enumerate() {
        assert_eq!(event.order, index as u32);
        assert_eq!(
            LOG.lines().nth(event.location.line as usize - 1).unwrap(),
            LOG[event.location.byte as usize..].lines().next().unwrap()
        );
    }
    let rain: Vec<_> = battle
        .events
        .iter()
        .filter_map(|event| match &event.data {
            EventData::Move {
                name,
                target,
                spread,
                ..
            } if name == "Make It Rain" => Some((target, spread)),
            _ => None,
        })
        .collect();
    assert_eq!(rain.len(), 2);
    assert!(
        rain.iter()
            .all(|(target, spread)| target.is_none() && spread.len() == 2)
    );
    assert!(battle.events.iter().any(
        |e| matches!(&e.data, EventData::Observation { token, .. } if token == "-terastallize")
    ));
    let all_missed = process_log(&LOG.replace("|[spread] p2a,p2b", "|[spread] ")).unwrap();
    assert!(
        all_missed
            .events
            .iter()
            .filter_map(|event| match &event.data {
                EventData::Move {
                    name,
                    target,
                    spread,
                    ..
                } if name == "Make It Rain" => Some((target, spread)),
                _ => None,
            })
            .all(|(target, spread)| target.is_none() && spread.is_empty())
    );
    let crlf = LOG.replace('\n', "\r\n");
    for event in process_log(&crlf).unwrap().events {
        assert_eq!(
            crlf.lines().nth(event.location.line as usize - 1).unwrap(),
            crlf[event.location.byte as usize..].lines().next().unwrap()
        );
    }
}

#[test]
fn six_member_previews_keep_four_observed_picks_distinct_from_unused_members() {
    let additions = "|poke|p1|Dragonite, L50|\n|poke|p1|Porygon2, L50|\n|poke|p1|Tyranitar, L50|\n|poke|p2|Torkoal, L50|\n|poke|p2|Ditto, L50|\n|poke|p2|Charizard, L50|\n";
    let log = LOG.replace("|teamsize|p1|3", "|teamsize|p1|4").replace("|teamsize|p2|3", "|teamsize|p2|4")
        .replace("|teampreview", &format!("{additions}|teampreview"))
        .replace("|win|Aster", "|turn|4\n|switch|p1b: Dragon|Dragonite, L50|100/100\n|switch|p2a: Turtle|Torkoal, L50|100/100\n|win|Aster");
    let battle = process_log(&log).unwrap();
    assert_eq!(
        (
            battle.preview.p1.len(),
            battle.preview.p2.len(),
            battle.roster.len()
        ),
        (6, 6, 8)
    );
    assert!(
        battle
            .coverage
            .iter()
            .all(|c| c.selection_known && c.leads_known && c.backs.len() == 2)
    );
    assert!(battle.roster.iter().all(|p| p.preview_index.is_some()));
    assert!(
        !battle
            .roster
            .iter()
            .any(|p| p.species == "Tyranitar" || p.species == "Ditto")
    );
}

#[test]
fn animation_only_messages_preserve_roles_and_do_not_invent_move_events() {
    let plain = process_log(LOG).unwrap();
    let log = LOG.replace(
        "|turn|2",
        "|-anim|p1a: Gholdengo|Make It Rain|p2a: Flutter Mane\n|turn|2",
    );
    let animated = process_log(&log).unwrap();
    assert_eq!(animated.coverage, plain.coverage);
    assert_eq!(
        animated
            .roster
            .iter()
            .map(|p| (&p.species, p.identity_reliable))
            .collect::<Vec<_>>(),
        plain
            .roster
            .iter()
            .map(|p| (&p.species, p.identity_reliable))
            .collect::<Vec<_>>()
    );
    assert_eq!(
        animated
            .events
            .iter()
            .filter(|e| matches!(e.data, EventData::Move { .. }))
            .count(),
        plain
            .events
            .iter()
            .filter(|e| matches!(e.data, EventData::Move { .. }))
            .count()
    );
    assert!(
        !animated
            .diagnostics
            .iter()
            .any(|d| d.code == "unsupported_semantics")
    );
    let unsupported =
        process_log(&LOG.replace("|turn|2", "|unrecognized-role-change|p1a\n|turn|2")).unwrap();
    assert!(
        !unsupported.coverage[0].identity_complete,
        "unsupported semantics still fail closed"
    );
}
#[test]
fn incomplete_selections_are_unknown_even_after_a_win_or_forfeit() {
    let truncated = LOG.split("|turn|2").next().unwrap();
    for suffix in ["", "|win|Aster\n", "|tie|\n"] {
        let battle = process_log(&format!("{truncated}{suffix}")).unwrap();
        assert!(
            battle
                .coverage
                .iter()
                .all(|c| c.leads_known && !c.selection_known)
        );
    }
    let missing_size = LOG
        .lines()
        .filter(|line| !line.starts_with("|teamsize|"))
        .collect::<Vec<_>>()
        .join("\n");
    let battle = process_log(&missing_size).unwrap();
    assert!(
        battle
            .coverage
            .iter()
            .all(|c| c.selected_size.is_none() && !c.selection_known)
    );
    let missing_lead = LOG.replace("|switch|p1b: Incineroar|Incineroar, L50, M|100/100\n", "");
    assert!(!process_log(&missing_lead).unwrap().coverage[0].leads_known);
}

#[test]
fn switches_forms_transform_and_illusion_do_not_become_new_confident_picks() {
    let extra = "|detailschange|p1a: Gholdengo|Gholdengo-Alternate\n|-transform|p1a: Gholdengo|p2a: Urshifu\n|switch|p1b: Incineroar|Incineroar, L50, M|82/100\n";
    let battle = process_log(&LOG.replace("|win|Aster", &format!("{extra}|win|Aster"))).unwrap();
    let mon = battle
        .roster
        .iter()
        .find(|p| p.nickname == "Gholdengo")
        .unwrap();
    assert_eq!(mon.species, "Gholdengo");
    assert_eq!(mon.current_species, "Gholdengo-Alternate");
    assert_eq!(
        battle.roster.iter().filter(|p| p.side == Side::P1).count(),
        3
    );
    assert!(battle.coverage[0].selection_known);
    let illusion = process_log(&LOG.replace(
        "|turn|1",
        "|replace|p1a: Mask|Zoroark, L50|100/100\n|turn|1",
    ))
    .unwrap();
    assert!(!illusion.coverage[0].identity_complete);
    assert!(
        illusion
            .roster
            .iter()
            .filter(|p| p.side == Side::P1)
            .all(|p| !p.identity_reliable)
    );
    let duplicate =
        process_log(&LOG.replace("|poke|p1|Incineroar, L50, M|", "|poke|p1|Gholdengo, L50|"))
            .unwrap();
    assert!(!duplicate.coverage[0].selection_known);
    let nickname = process_log(&LOG.replace("p1b: Incineroar", "p1b: Gholdengo")).unwrap();
    assert!(!nickname.coverage[0].identity_complete);
}

#[test]
fn context_ratings_unicode_locations_and_unknown_diagnostics_are_bounded() {
    let log = LOG
        .replace("Aster", "Áster")
        .replace("|player|p1|Áster|1", "|player|p1|Áster|1|1500");
    let log = log.replace("|win|Áster", "|player|p1|Áster|1\n|win|Áster");
    let battle = process_log(&log).unwrap();
    assert_eq!(battle.participants[0].rating, Some(1500));
    for event in &battle.events {
        assert_eq!(
            log.lines().nth(event.location.line as usize - 1).unwrap(),
            log[event.location.byte as usize..].lines().next().unwrap()
        );
    }
    let unknown = process_log(&LOG.replace(
        "|turn|1",
        &format!(
            "{}|turn|1",
            "|future|<script>not retained</script>\n".repeat(300)
        ),
    ))
    .unwrap();
    assert_eq!(unknown.diagnostics.len(), MAX_DIAGNOSTICS);
    assert!(unknown.diagnostics_truncated);
    assert!(!unknown.coverage[0].identity_complete);
    assert!(
        unknown
            .events
            .iter()
            .filter_map(|e| match &e.data {
                EventData::Unknown { token } => Some(token),
                _ => None,
            })
            .all(|token| token == "future")
    );
    let unsupported = process_log(&LOG.replace("|gametype|doubles\n", "")).unwrap();
    assert!(!unsupported.doubles && !unsupported.coverage[0].selection_known);
}

#[test]
fn malformed_and_adversarial_inputs_do_not_panic_or_reject_valid_capture_fallback() {
    for token in [
        "|turn|0",
        "|move|p3a: x|Move|p2a: x",
        "|switch|p1z: x|Pikachu|100/100",
        "|teamsize|p1|7",
    ] {
        let malformed = LOG.replace("|turn|1", token);
        assert!(process_log(&malformed).is_err(), "{token}");
        let capture = crate::prepare(malformed.as_bytes(), "local").unwrap();
        assert!(capture[0].processed.is_none());
        assert!(
            capture[0]
                .warnings
                .iter()
                .any(|s| s.contains("unavailable"))
        );
    }
    for value in [
        "",
        "a",
        "é",
        "aé",
        "éa",
        "p1",
        "p1a",
        "p1a: ",
        "p1a: é",
        "p2b: x",
        "p1c: x",
        "[spread] p1a",
        "<script>",
    ] {
        for token in [
            "move",
            "switch",
            "faint",
            "detailschange",
            "-damage",
            "future",
        ] {
            let log = LOG.replace(
                "|turn|1",
                &format!("|{token}|{value}|Pikachu|100/100\n|turn|1"),
            );
            let _ = process_log(&log);
        }
    }
    assert!(process_log(&"|".repeat(vgc_core::MAX_BYTES + 1)).is_err());
    assert!(
        process_log(&LOG.replace(
            "|turn|1",
            &format!("|future|{}", "x".repeat(vgc_core::MAX_STRING + 1))
        ))
        .is_err()
    );
    assert!(
        process_log(&LOG.replace("|turn|1", &"|future|x\n".repeat(vgc_core::MAX_EVENTS))).is_err()
    );
}
