use super::{contracts::*, processing};
use crate::*;
use std::collections::{BTreeMap, BTreeSet};
use vgc_core::{
    GameTeamLink, MAX_PROCESSED_BYTES, Outcome, ProcessedGame, TeamVersion, TeamVersionSummary,
};

struct Budget {
    source_bytes: usize,
    processed_bytes: usize,
    events: usize,
    games: BTreeMap<String, Option<ProcessedGame>>,
}

fn statistics(
    library: &mut Library,
    version: &TeamVersion,
    links: &[GameTeamLink],
    budget: &mut Budget,
) -> Result<VersionStatistics, AppError> {
    let ids: BTreeSet<_> = links.iter().map(|l| l.game_id.as_str()).collect();
    if ids.len() > vgc_analytics::MAX_REPORT_GAMES {
        return Err(error(ErrorCode::LimitExceeded));
    }
    let mut summaries = Vec::new();
    for id in ids {
        if !budget.games.contains_key(id) {
            let source = library.source(id)?;
            budget.source_bytes += source.log.len();
            if budget.source_bytes > MAX_PROCESSED_BYTES {
                return Err(error(ErrorCode::LimitExceeded));
            }
            let processed = match processing::observations(library, id) {
                Ok(game) => {
                    budget.events += game.battle.events.len();
                    budget.processed_bytes += serde_json::to_vec(&game.battle)
                        .map_err(|_| error(ErrorCode::Persistence))?
                        .len();
                    if budget.events > 1_000_000 || budget.processed_bytes > MAX_PROCESSED_BYTES {
                        return Err(error(ErrorCode::LimitExceeded));
                    }
                    Some(game)
                }
                Err(e)
                    if matches!(
                        e.code,
                        ErrorCode::InvalidInput | ErrorCode::Unsupported | ErrorCode::LimitExceeded
                    ) =>
                {
                    None
                }
                Err(e) => return Err(e),
            };
            budget.games.insert(id.into(), processed);
        }
        summaries.push(library.manual_replay_summary(id)?);
    }
    let evidence: Vec<_> = links
        .iter()
        .map(|link| {
            let game = budget.games.get(&link.game_id).and_then(Option::as_ref);
            vgc_analytics::VersionEvidence {
                id: link.game_id.clone(),
                side: link.side,
                generation: game.and_then(|g| g.battle.generation),
                format: game.map(|g| g.battle.format.clone()),
                outcome: game
                    .map(|g| g.battle.outcome.clone())
                    .unwrap_or(Outcome::Unknown),
                available: game.is_some(),
            }
        })
        .collect();
    let record = vgc_analytics::version_record(version, &evidence)?;
    summaries.sort_by(|a, b| b.imported_at.cmp(&a.imported_at).then(a.id.cmp(&b.id)));
    Ok(VersionStatistics { record, summaries })
}

pub(super) fn read(
    library: &mut Library,
    left: &str,
    right: &str,
) -> Result<TeamVersionComparison, AppError> {
    let snapshot = library.version_comparison_snapshot(left, right)?;
    let differences = vgc_analytics::compare_submissions(&snapshot.left, &snapshot.right)?;
    let mut budget = Budget {
        source_bytes: 0,
        processed_bytes: 0,
        events: 0,
        games: BTreeMap::new(),
    };
    let records = (|| {
        Ok([
            statistics(library, &snapshot.left, &snapshot.left_links, &mut budget)?,
            statistics(library, &snapshot.right, &snapshot.right_links, &mut budget)?,
        ])
    })();
    Ok(TeamVersionComparison {
        left: snapshot.left,
        right: snapshot.right,
        differences,
        records,
    })
}

impl Application {
    pub async fn team_comparison_options(
        &self,
        team: String,
    ) -> Result<Vec<TeamVersionSummary>, AppError> {
        validate_id(&team)?;
        self.with_manual_sets(move |library| {
            let mut result = Vec::new();
            for offset in (0..=1000).step_by(50) {
                let page = library.team_versions(&team, offset)?;
                let finished = page.len() < 50;
                result.extend(page);
                if result.len() > 1000 {
                    return Err(error(ErrorCode::LimitExceeded));
                }
                if finished {
                    break;
                }
            }
            if result.is_empty() {
                return Err(error(ErrorCode::InvalidInput));
            }
            Ok(result)
        })
        .await
    }

    pub async fn compare_team_versions(
        &self,
        left: String,
        right: String,
    ) -> Result<TeamVersionComparison, AppError> {
        validate_id(&left)?;
        validate_id(&right)?;
        self.with_manual_sets(move |library| read(library, &left, &right))
            .await
    }
}

#[cfg(test)]
#[path = "version_comparison_tests.rs"]
mod tests;
