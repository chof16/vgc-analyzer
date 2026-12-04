use super::types::*;
use crate::{GameRecord, GameResult, MAX_REPORT_GAMES};

use std::collections::{BTreeMap, BTreeSet};

use vgc_core::{
    AppError, ErrorCode, LinkedTeamGame, ReportedResult, TeamRuleset, perspective_result, set_error,
};
/// Intentionally totals the logical team's current links across all versions.
/// It never uses reported manual results or captured display fallbacks.
pub fn linked_team_record(games: &[LinkedTeamGame]) -> Result<LinkedTeamRecord, AppError> {
    if games.len() > MAX_REPORT_GAMES * 2 {
        return Err(set_error(
            ErrorCode::LimitExceeded,
            "This team has too many linked games for a complete record.",
        ));
    }
    let mut canonical: BTreeMap<&str, Vec<&LinkedTeamGame>> = BTreeMap::new();
    for game in games {
        let rows = canonical.entry(&game.id).or_default();
        if !rows.contains(&game) {
            rows.push(game);
        }
    }
    if canonical.len() > MAX_REPORT_GAMES {
        return Err(set_error(
            ErrorCode::LimitExceeded,
            "Team records support at most 1000 canonical linked games.",
        ));
    }
    let mut report = LinkedTeamRecord {
        metric_version: "logical-team-record-1".into(),
        record: GameRecord::default(),
        linked_games: canonical.len() as u32,
        ambiguous_games: 0,
        contexts: 0,
        roster_matched_games: 0,
        matching_player: None,
        manual_games: 0,
        reported_claims: 0,
        conflicting_games: 0,
        automatic_game_ids: vec![],
        games: vec![],
    };
    let mut contexts = BTreeSet::new();
    for rows in canonical.values() {
        if rows.len() != 1 {
            report.ambiguous_games += 1;
            continue;
        }
        let game = rows[0];
        let result = match perspective_result(&game.outcome, game.side) {
            ReportedResult::Win => GameResult::Win,
            ReportedResult::Loss => GameResult::Loss,
            ReportedResult::Draw => GameResult::Draw,
            _ => GameResult::Unknown,
        };
        report.games.push(AttributedTeamGame {
            id: game.id.clone(),
            replay: true,
            side: Some(game.side),
            result,
        });
        contexts.insert((
            game.generation,
            match game.ruleset {
                TeamRuleset::Standard => 0,
                TeamRuleset::Champions => 1,
            },
            game.format.as_deref(),
        ));
        report
            .record
            .add(match perspective_result(&game.outcome, game.side) {
                ReportedResult::Win => GameResult::Win,
                ReportedResult::Loss => GameResult::Loss,
                ReportedResult::Draw => GameResult::Draw,
                _ => GameResult::Unknown,
            });
    }
    report.contexts = contexts.len() as u32;
    Ok(report)
}

fn roster_key<'a>(species: impl Iterator<Item = Option<&'a str>>) -> Option<Vec<String>> {
    let mut key = Vec::new();
    for name in species {
        let name = name?;
        if name.len() > 256 {
            return None;
        }
        let id = vgc_core::showdown_player_id(name);
        if id.is_empty() {
            return None;
        }
        key.push(id);
    }
    if key.len() != 6 {
        return None;
    }
    key.sort();
    Some(key)
}

/// Read-time attribution only. A unique complete preview identifies a logical
/// roster candidate, while submitted versions and their attributes stay unknown.
pub fn automatic_team_record(
    team_id: &str,
    population: &vgc_core::TeamRecordPopulation,
) -> Result<LinkedTeamRecord, AppError> {
    if population.games.len() > MAX_REPORT_GAMES * 10
        || population.rosters.len() > 1000
        || population.assertions.len() > MAX_REPORT_GAMES * 20
        || population.manual.len() > MAX_REPORT_GAMES * 10
    {
        return Err(set_error(
            ErrorCode::LimitExceeded,
            "Automatic team records support 10000 saved games and 1000 submitted versions; no partial total was calculated.",
        ));
    }
    let mut report = linked_team_record(&population.explicit)?;
    let explicit_ambiguities = report.ambiguous_games;
    report.metric_version = "logical-team-record-3".into();
    let mut results = BTreeMap::<String, (ReportedResult, Option<vgc_core::Side>)>::new();
    let player = vgc_core::showdown_player_id(&population.player);
    report.matching_player = (!player.is_empty()).then(|| population.player.clone());
    let explicit_ids = population
        .explicit
        .iter()
        .map(|g| g.id.as_str())
        .collect::<BTreeSet<_>>();
    let assertions = population
        .assertions
        .iter()
        .map(|a| (a.game_id.as_str(), a.side.index()))
        .collect::<BTreeSet<_>>();
    let mut rosters = BTreeMap::<Vec<String>, Vec<&vgc_core::SavedTeamRoster>>::new();
    for roster in &population.rosters {
        if let Some(key) = roster_key(roster.species.iter().map(|s| s.as_deref())) {
            rosters.entry(key).or_default().push(roster);
        }
    }
    let mut seen = BTreeSet::new();
    let mut contexts = BTreeSet::new();
    let mut explicit_rows = BTreeMap::<&str, Vec<&LinkedTeamGame>>::new();
    for game in &population.explicit {
        let rows = explicit_rows.entry(&game.id).or_default();
        if !rows.contains(&game) {
            rows.push(game);
        }
    }
    for rows in explicit_rows.values().filter(|r| r.len() == 1) {
        let game = rows[0];
        results.insert(
            format!("replay:{}", game.id),
            (
                perspective_result(&game.outcome, game.side),
                Some(game.side),
            ),
        );
        contexts.insert((
            Some(match game.ruleset {
                TeamRuleset::Standard => 0,
                TeamRuleset::Champions => 1,
            }),
            game.generation,
            game.format.clone(),
        ));
    }
    for game in &population.games {
        let battle = &game.summary;
        if !seen.insert(battle.id.as_str()) || explicit_ids.contains(battle.id.as_str()) {
            continue;
        }
        let side = game.own_side.or_else(|| {
            if player.is_empty() {
                return None;
            }
            match (
                battle
                    .p1
                    .as_deref()
                    .is_some_and(|p| vgc_core::showdown_player_id(p) == player),
                battle
                    .p2
                    .as_deref()
                    .is_some_and(|p| vgc_core::showdown_player_id(p) == player),
            ) {
                (true, false) => Some(vgc_core::Side::P1),
                (false, true) => Some(vgc_core::Side::P2),
                _ => None,
            }
        });
        let Some(side) = side else { continue };
        if assertions.contains(&(battle.id.as_str(), side.index())) {
            continue;
        }
        let preview = if side == vgc_core::Side::P1 {
            &battle.preview.p1
        } else {
            &battle.preview.p2
        };
        let Some(key) = roster_key(preview.iter().map(|s| Some(s.as_str()))) else {
            continue;
        };
        let candidates=rosters.get(&key).into_iter().flatten().filter(|context|{
            !matches!((context.generation,game.generation),(Some(a),Some(b))if a!=b)
                && !matches!((&context.format,&battle.format),(Some(a),Some(b))if !vgc_core::manual_formats_compatible(a,b))
        }).map(|context|context.team_id.as_str()).collect::<BTreeSet<_>>();
        if !candidates.contains(team_id) {
            continue;
        }
        if candidates.len() != 1 {
            report.ambiguous_games += 1;
            continue;
        }
        report.roster_matched_games += 1;
        report.automatic_game_ids.push(battle.id.clone());
        results.insert(
            format!("replay:{}", battle.id),
            (perspective_result(&battle.outcome, side), Some(side)),
        );
        contexts.insert((None, game.generation, battle.format.clone()));
    }
    let mut manual_seen = BTreeSet::new();
    for game in &population.manual {
        if !manual_seen.insert(game.id.as_str()) {
            continue;
        }
        let key = game.replay_id.as_ref().map_or_else(
            || format!("manual:{}", game.id),
            |id| format!("replay:{id}"),
        );
        if game.replay_id.is_some() {
            let Some((observed, side)) = results.get_mut(&key) else {
                continue;
            };
            if game.own_side != *side {
                continue;
            }
            let (resolved, conflict) = crate::sets::reconcile_game_result(game.reported, *observed);
            *observed = if game.set_bye {
                ReportedResult::Unknown
            } else {
                resolved
            };
            report.reported_claims += u32::from(game.reported != ReportedResult::Unknown);
            report.conflicting_games += u32::from(conflict || game.set_bye);
        } else if game.team_id.as_deref() == Some(team_id) {
            results.insert(
                key,
                (
                    if game.set_bye {
                        ReportedResult::Unknown
                    } else {
                        game.reported.competitive()
                    },
                    None,
                ),
            );
            report.manual_games += 1;
            report.reported_claims += u32::from(game.reported != ReportedResult::Unknown);
            report.conflicting_games += u32::from(game.set_bye);
            contexts.insert((
                game.ruleset.map(|r| match r {
                    TeamRuleset::Standard => 0,
                    TeamRuleset::Champions => 1,
                }),
                game.generation,
                game.format.clone(),
            ));
        }
    }
    if report.linked_games
        + report.roster_matched_games
        + report.manual_games
        + report.ambiguous_games
        - explicit_ambiguities
        > MAX_REPORT_GAMES as u32
    {
        return Err(set_error(
            ErrorCode::LimitExceeded,
            "This team has more than 1000 linked/matched/manual/ambiguous games. No partial total was calculated.",
        ));
    }
    report.contexts = contexts.len() as u32;
    report.record = GameRecord::default();
    report.games.clear();
    for (key, (result, side)) in &results {
        let result = match result {
            ReportedResult::Win => GameResult::Win,
            ReportedResult::Loss => GameResult::Loss,
            ReportedResult::Draw => GameResult::Draw,
            _ => GameResult::Unknown,
        };
        report.record.add(result);
        let (replay, id) = if let Some(id) = key.strip_prefix("replay:") {
            (true, id)
        } else {
            (false, key.strip_prefix("manual:").unwrap_or(key))
        };
        report.games.push(AttributedTeamGame {
            id: id.into(),
            replay,
            side: *side,
            result,
        });
    }
    Ok(report)
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
