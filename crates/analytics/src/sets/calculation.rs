use super::types::*;
use crate::{GameRecord, GameResult};

use std::collections::{BTreeMap, BTreeSet};

use vgc_core::{
    AppError, ErrorCode, MAX_SET_POPULATION, ManualSet, ReportedResult as R, perspective_result,
    set_error,
};
pub fn assess_manual_set(set: &ManualSet) -> ManualSetAssessment {
    let mut result = ManualSetAssessment {
        id: set.id.clone(),
        reported: set.details.reported,
        derived: R::Unknown,
        resolved: R::Unknown,
        basis: SetResultBasis::Unavailable,
        issues: vec![],
        games: vec![],
        missing_games: 0,
        unknown_games: 0,
        linked_games: 0,
        wins: 0,
        losses: 0,
        draws: 0,
    };
    let mut games: Vec<_> = set.games.iter().collect();
    if let Some(issue) = set
        .capture
        .as_ref()
        .and_then(|capture| capture.issue.as_ref())
    {
        result.issues.push(issue.clone());
    }
    games.sort_by_key(|g| (g.details.number, &g.id));
    let threshold = set.details.best_of / 2 + 1;
    let mut previous = 0;
    let mut clinched = None;
    let mut all_known = true;
    for game in games {
        let number = game.details.number;
        if number <= previous {
            result
                .issues
                .push(format!("Duplicate or invalid game order at game {number}."));
        }
        result.missing_games += number.saturating_sub(previous.saturating_add(1));
        if number > set.details.best_of {
            result.issues.push(format!(
                "Game {number} exceeds the configured best-of. Review the setting or game order."
            ));
        }
        if clinched.is_some() {
            result
                .issues
                .push(format!("Game {number} is recorded after a clinching game."));
        }
        previous = number;
        let observed = game
            .replay
            .as_ref()
            .map_or(R::Unknown, |r| perspective_result(&r.observed, r.own_side));
        result.linked_games += u32::from(game.replay.is_some());
        let reported = game.details.reported;
        let (resolved, conflict) = reconcile_game_result(reported, observed);
        if conflict {
            result.issues.push(format!(
                "Game {number}: reported {} conflicts with observed {}.",
                reported.label(),
                observed.label()
            ));
        }
        match resolved {
            R::Win => result.wins += 1,
            R::Loss => result.losses += 1,
            R::Draw => result.draws += 1,
            _ => {
                result.unknown_games += 1;
                all_known = false;
            }
        }
        result.games.push(ManualGameAssessment {
            id: game.id.clone(),
            number,
            reported,
            observed,
            resolved,
            conflict,
        });
        // An unknown/gap before a threshold means the actual clinching order is unproven.
        if all_known && result.missing_games == 0 && clinched.is_none() {
            if result.wins >= threshold {
                clinched = Some(R::Win);
            } else if result.losses >= threshold {
                clinched = Some(R::Loss);
            }
        }
    }
    if result.missing_games > 0 {
        all_known = false;
    }
    if all_known && result.issues.is_empty() {
        result.derived = clinched.unwrap_or({
            if previous == set.details.best_of && result.wins == result.losses {
                R::Draw
            } else {
                R::Unknown
            }
        });
    }
    if result.reported == R::Bye {
        if set.games.is_empty() && result.issues.is_empty() {
            result.resolved = R::Bye;
            result.basis = SetResultBasis::Bye;
            return result;
        }
        result.issues.push("A bye has game entries. Review the bye or remove the entries; it is not a played-game win.".into());
    }
    let reported = result.reported.competitive();
    if reported != R::Unknown
        && ((result.wins >= threshold && reported != R::Win)
            || (result.losses >= threshold && reported != R::Loss))
    {
        result.issues.push("The reported set result contradicts a known game-win threshold, even though other games may be missing or unknown.".into());
    }
    if reported != R::Unknown && result.derived != R::Unknown && reported != result.derived {
        result.issues.push(format!(
            "Reported set {} conflicts with ordered-game {}.",
            result.reported.label(),
            result.derived.label()
        ));
    }
    if !result.issues.is_empty() {
        result.basis = SetResultBasis::Conflict;
        return result;
    }
    match (reported, result.derived) {
        (R::Unknown, R::Unknown) => {}
        (R::Unknown, derived) => {
            result.resolved = derived;
            result.basis = SetResultBasis::OrderedGames;
        }
        (reported, R::Unknown) => {
            result.resolved = reported;
            result.basis = SetResultBasis::Reported;
        }
        (_, derived) => {
            result.resolved = derived;
            result.basis = SetResultBasis::Agreement;
        }
    }
    result
}

pub(crate) fn reconcile_game_result(reported: R, observed: R) -> (R, bool) {
    let conflict =
        reported != R::Unknown && observed != R::Unknown && reported.competitive() != observed;
    (
        if conflict {
            R::Unknown
        } else if observed != R::Unknown {
            observed
        } else {
            reported.competitive()
        },
        conflict,
    )
}

pub fn manual_set_report(sets: &[ManualSet]) -> Result<ManualSetReport, AppError> {
    if sets.len() > MAX_SET_POPULATION {
        return Err(set_error(
            ErrorCode::LimitExceeded,
            "Set report population exceeds 1000 explicit sets.",
        ));
    }
    let mut identities = BTreeMap::<&str, &ManualSet>::new();
    let mut replays = BTreeSet::new();
    for set in sets {
        set.details.validate()?;
        if set.games.len() > 99 {
            return Err(set_error(
                ErrorCode::LimitExceeded,
                "A set has more than 99 game entries.",
            ));
        }
        if let Some(previous) = identities.insert(&set.id, set) {
            if previous != set {
                return Err(set_error(
                    ErrorCode::Conflict,
                    "Conflicting copies of a manual set prevent reporting.",
                ));
            }
        }
    }
    let mut groups = BTreeMap::new();
    for set in identities.values() {
        let mut game_ids = BTreeSet::new();
        for game in &set.games {
            game.details.validate()?;
            if !game_ids.insert(&game.id)
                || game
                    .replay
                    .as_ref()
                    .is_some_and(|r| !replays.insert(&r.canonical_id))
            {
                return Err(set_error(
                    ErrorCode::Conflict,
                    "Duplicate manual game or canonical replay associations prevent reporting.",
                ));
            }
        }
        let context = SetReportContext {
            event: set.details.event.clone(),
            format: set.details.format.clone(),
            generation: set.details.generation,
            best_of: set.details.best_of,
        };
        let group = groups
            .entry(context.clone())
            .or_insert_with(|| SetReportGroup {
                context,
                record: GameRecord::default(),
                coverage: SetCoverage::default(),
                set_ids: vec![],
            });
        let assessment = assess_manual_set(set);
        group.set_ids.push(set.id.clone());
        let c = &mut group.coverage;
        c.sets += 1;
        c.games += set.games.len() as u32;
        c.linked_games += assessment.linked_games;
        c.unknown_games += assessment.unknown_games;
        c.missing_games += assessment.missing_games;
        match assessment.basis {
            SetResultBasis::Bye => c.byes += 1,
            SetResultBasis::Conflict => c.conflicts += 1,
            SetResultBasis::Unavailable => c.incomplete += 1,
            SetResultBasis::Reported => c.reported_completions += 1,
            _ => c.derived_completions += 1,
        }
        if assessment.resolved != R::Bye {
            group.record.add(match assessment.resolved {
                R::Win => GameResult::Win,
                R::Loss => GameResult::Loss,
                R::Draw => GameResult::Draw,
                _ => GameResult::Unknown,
            });
        }
    }
    let mut record = GameRecord::default();
    for group in groups.values() {
        record.wins += group.record.wins;
        record.losses += group.record.losses;
        record.draws += group.record.draws;
        record.unknowns += group.record.unknowns;
    }
    record.win_rate = crate::Rate::new(record.wins, record.wins + record.losses);
    Ok(ManualSetReport {
        metric_version: SET_METRIC_VERSION.into(),
        sets: identities.len() as u32,
        groups: groups.into_values().collect(),
        record,
    })
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
