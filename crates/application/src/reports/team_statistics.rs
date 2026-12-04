use super::{contracts::*, processing};
use crate::*;
use std::collections::BTreeMap;
use vgc_core::{MAX_PROCESSED_BYTES, ManualSetFilter};

pub(super) fn read(library: &mut Library, team_id: &str) -> Result<TeamStatistics, AppError> {
    validate_id(team_id)?;
    let latest = library
        .team_versions(team_id, 0)?
        .into_iter()
        .next()
        .ok_or_else(|| error(ErrorCode::InvalidInput))?;
    let team = library.team_version(&latest.id)?;
    let population = library.team_record_population(team_id)?;
    let record = vgc_analytics::automatic_team_record(team_id, &population)?;
    let filter = ManualSetFilter {
        team_id: Some(team_id.into()),
        ..Default::default()
    };
    let saved_sets =
        library.manual_set_population_with_team_games(&filter, &record.automatic_game_ids)?;
    let set_report = vgc_analytics::manual_set_report(&saved_sets)?;
    let mut memberships = BTreeMap::new();
    for set in &saved_sets {
        for game in &set.games {
            let key = game
                .replay
                .as_ref()
                .map_or(game.id.as_str(), |r| r.canonical_id.as_str());
            memberships.insert(
                key.to_string(),
                (set.id.clone(), game.details.number, set.updated_at.clone()),
            );
        }
    }
    let mut ratings = BTreeMap::<(String, String, u8), TeamRatingSeries>::new();
    let mut observed = BTreeMap::<(String, String, u8), Vec<vgc_core::ProcessedGame>>::new();
    let mut unavailable_observations = 0;
    let mut unavailable_ratings = 0;
    let mut games = Vec::new();
    let mut bytes = 0;
    for counted in &record.games {
        let mut membership = memberships.get(&counted.id).cloned();
        if membership.is_none() && counted.replay {
            if let Some(tabs) = library.manual_replay_tabs(&counted.id)? {
                if let Some(game) = tabs
                    .games
                    .iter()
                    .find(|g| g.replay_id.as_ref() == Some(&counted.id))
                {
                    membership = Some((tabs.set_id, game.number, String::new()));
                }
            }
        }
        let replay = if counted.replay {
            Some(library.manual_replay_summary(&counted.id)?)
        } else {
            None
        };
        let saved_at = replay
            .as_ref()
            .map(|r| r.imported_at.clone())
            .or_else(|| membership.as_ref().map(|(_, _, at)| at.clone()))
            .unwrap_or_default();
        games.push(TeamStatisticsGame {
            id: counted.id.clone(),
            result: counted.result,
            replay,
            set_id: membership.as_ref().map(|(id, _, _)| id.clone()),
            number: membership.as_ref().map(|(_, number, _)| *number),
            saved_at,
        });
        if !counted.replay {
            unavailable_observations += 1;
            continue;
        }
        let mut processed = match processing::observations(library, &counted.id) {
            Ok(game) => game,
            Err(failure)
                if matches!(
                    failure.code,
                    ErrorCode::InvalidInput | ErrorCode::Unsupported | ErrorCode::LimitExceeded
                ) =>
            {
                unavailable_ratings += 1;
                unavailable_observations += 1;
                continue;
            }
            Err(failure) => return Err(failure),
        };
        bytes += serde_json::to_vec(&processed.battle)
            .map_err(|_| error(ErrorCode::Persistence))?
            .len();
        if bytes > MAX_PROCESSED_BYTES {
            return Err(error(ErrorCode::LimitExceeded));
        }
        let participant = processed
            .battle
            .participants
            .iter()
            .find(|p| Some(p.side) == counted.side);
        let (Some(participant), Some(generation)) = (participant, processed.battle.generation)
        else {
            unavailable_ratings += 1;
            unavailable_observations += 1;
            continue;
        };
        let key = (
            vgc_core::showdown_player_id(&participant.name),
            processed.battle.format.clone(),
            generation,
        );
        let series = ratings
            .entry(key.clone())
            .or_insert_with(|| TeamRatingSeries {
                player: participant.name.clone(),
                format: processed.battle.format.clone(),
                generation,
                samples: vec![],
            });
        series.samples.push(vgc_analytics::RecordedRating {
            game_id: counted.id.clone(),
            saved_at: processed.imported_at.clone(),
            rating: participant.rating,
            location: participant.rating_location.clone(),
        });
        // Presentation projection only: keep reconciled conflicts unknown, without
        // rewriting the persisted interpretation or changing the analytics engine.
        processed.battle.outcome = match (counted.result, counted.side) {
            (vgc_analytics::GameResult::Win, Some(vgc_core::Side::P1))
            | (vgc_analytics::GameResult::Loss, Some(vgc_core::Side::P2)) => {
                vgc_core::Outcome::P1Win
            }
            (vgc_analytics::GameResult::Win, Some(vgc_core::Side::P2))
            | (vgc_analytics::GameResult::Loss, Some(vgc_core::Side::P1)) => {
                vgc_core::Outcome::P2Win
            }
            (vgc_analytics::GameResult::Draw, _) => vgc_core::Outcome::Draw,
            _ => vgc_core::Outcome::Unknown,
        };
        observed.entry(key).or_default().push(processed);
    }
    let mut ratings: Vec<_> = ratings.into_values().collect();
    for series in &mut ratings {
        series
            .samples
            .sort_by(|a, b| a.saved_at.cmp(&b.saved_at).then(a.game_id.cmp(&b.game_id)));
    }
    ratings.sort_by(|a, b| {
        b.samples
            .last()
            .map(|s| &s.saved_at)
            .cmp(&a.samples.last().map(|s| &s.saved_at))
            .then(a.player.cmp(&b.player))
            .then(a.format.cmp(&b.format))
            .then(a.generation.cmp(&b.generation))
    });
    games.sort_by(|a, b| b.saved_at.cmp(&a.saved_at).then(a.id.cmp(&b.id)));
    let mut sets: Vec<_> = saved_sets
        .into_iter()
        .map(crate::ManualSetView::from)
        .collect();
    sets.sort_by(|a, b| {
        b.saved
            .updated_at
            .cmp(&a.saved.updated_at)
            .then(a.saved.id.cmp(&b.saved.id))
    });
    let observations = observed
        .into_iter()
        .map(|((player, format, generation), games)| {
            vgc_analytics::analyze(
                &games,
                &vgc_analytics::ReportFilter {
                    player,
                    format,
                    generation,
                    saved_from: None,
                    saved_through: None,
                    result: None,
                    opponent_species: None,
                    own_lead: None,
                    own_back: None,
                    opponent_lead: None,
                    opponent_back: None,
                    minimum_matchup_games: 4,
                },
            )
        })
        .collect();
    Ok(TeamStatistics {
        team,
        record,
        ratings,
        unavailable_ratings,
        games,
        sets,
        set_report,
        observations,
        unavailable_observations,
    })
}

impl Application {
    pub async fn team_statistics(&self, team_id: String) -> Result<TeamStatistics, AppError> {
        validate_id(&team_id)?;
        self.with_manual_sets(move |library| read(library, &team_id))
            .await
    }
}

#[cfg(test)]
#[path = "team_statistics_tests.rs"]
mod tests;
