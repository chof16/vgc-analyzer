use super::types::*;

use vgc_core::{Outcome, SeriesScore};
fn advance(score: &SeriesScore, outcome: &Outcome) -> Option<SeriesScore> {
    if *outcome == Outcome::Unknown {
        return None;
    }
    Some(SeriesScore {
        p1: score
            .p1
            .checked_add(u32::from(*outcome == Outcome::P1Win))?,
        p2: score
            .p2
            .checked_add(u32::from(*outcome == Outcome::P2Win))?,
    })
}

/// Captured series only: no opponent/date matching, manual records or set-rate denominator.
pub fn captured_series_result(input: &[SeriesGameEvidence]) -> CapturedSeriesResult {
    let mut sorted: Vec<_> = input.iter().collect();
    sorted.sort_by_key(|game| game.summary.series.as_ref().map(|series| series.game));
    let mut result = CapturedSeriesResult {
        outcome: Outcome::Unknown,
        score: None,
        games: sorted
            .iter()
            .map(|game| {
                let conflict = game.evidence.conflict;
                let (outcome, basis) = if conflict {
                    (Outcome::Unknown, ResultBasis::Conflict)
                } else if game.summary.outcome != Outcome::Unknown {
                    (game.summary.outcome.clone(), ResultBasis::Protocol)
                } else if let Some(outcome) = &game.evidence.winner {
                    (outcome.clone(), ResultBasis::RecordedWinner)
                } else {
                    (Outcome::Unknown, ResultBasis::Unknown)
                };
                ResolvedGameResult {
                    id: game.summary.id.clone(),
                    outcome,
                    basis,
                }
            })
            .collect(),
        conflict: input.iter().any(|game| game.evidence.conflict),
    };
    let Some(first) = sorted.first() else {
        return result;
    };
    let Some(context) = &first.summary.series else {
        return result;
    };
    let target = context.best_of / 2 + 1;
    if ![3, 5, 7, 9].contains(&context.best_of)
        || sorted.len() > 99
        || first.summary.p1.is_none()
        || first.summary.p2.is_none()
        || first.summary.p1 == first.summary.p2
    {
        result.conflict = true;
        return result;
    }
    if sorted.iter().enumerate().any(|(index, game)| {
        !game.summary.series.as_ref().is_some_and(|series| {
            series.id == context.id
                && series.best_of == context.best_of
                && series.game == index as u32 + 1
        }) || game.summary.p1 != first.summary.p1
            || game.summary.p2 != first.summary.p2
            || game.summary.format != first.summary.format
            || game.evidence.score_before.as_ref().is_some_and(|score| {
                score.p1 >= target
                    || score.p2 >= target
                    || score.p1.saturating_add(score.p2) > index as u32
            })
    }) {
        result.conflict = true;
        return result;
    }
    let mut score = Some(SeriesScore { p1: 0, p2: 0 });
    for (index, game) in sorted.iter().enumerate() {
        if score
            .as_ref()
            .is_some_and(|score| score.p1 >= target || score.p2 >= target)
        {
            result.conflict = true;
            break;
        }
        if let Some(recorded) = &game.evidence.score_before {
            if score.as_ref().is_some_and(|score| score != recorded) {
                result.conflict = true;
            }
        }
        let before = score.as_ref().or(game.evidence.score_before.as_ref());
        let after = sorted
            .get(index + 1)
            .and_then(|next| next.evidence.score_before.as_ref());
        let resolved = &mut result.games[index];
        if let (Some(before), Some(after)) = (before, after) {
            if resolved.outcome == Outcome::Unknown && resolved.basis != ResultBasis::Conflict {
                resolved.outcome = if after.p1 == before.p1 + 1 && after.p2 == before.p2 {
                    Outcome::P1Win
                } else if after.p2 == before.p2 + 1 && after.p1 == before.p1 {
                    Outcome::P2Win
                } else {
                    Outcome::Unknown
                };
                if resolved.outcome != Outcome::Unknown {
                    resolved.basis = ResultBasis::SeriesScore;
                }
            }
            if advance(before, &resolved.outcome)
                .as_ref()
                .is_some_and(|expected| expected != after)
            {
                result.conflict = true;
                resolved.outcome = Outcome::Unknown;
                resolved.basis = ResultBasis::Conflict;
            }
        }
        // A captured pre-game score cannot erase an unresolved earlier game in the final score.
        score = score
            .as_ref()
            .and_then(|score| advance(score, &resolved.outcome));
    }
    if !result.conflict {
        if let Some(score) = score {
            result.outcome = if score.p1 == target {
                Outcome::P1Win
            } else if score.p2 == target {
                Outcome::P2Win
            } else {
                Outcome::Unknown
            };
            result.score = Some(score);
        }
    }
    result
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
