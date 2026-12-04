use serde_json::Value;

use vgc_core::{AppError, BattleSummary, Outcome, RecordedResultEvidence, SeriesScore};

fn player_id(name: &str) -> String {
    name.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

fn escaped(name: &str) -> String {
    name.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn circles(mut text: &str, expected: u32) -> Option<u32> {
    let mut filled = 0;
    for _ in 0..expected {
        if let Some(rest) = text.strip_prefix("<i class=\"fa fa-circle\"></i> ") {
            filled += 1;
            text = rest;
        } else {
            text = text.strip_prefix("<i class=\"fa fa-circle-o\"></i> ")?;
        }
    }
    text.is_empty().then_some(filled)
}

/// Only the fixed, already capture-allowlisted server scoreboard. No DOM/HTML execution.
fn scoreboard(line: &str, summary: &BattleSummary) -> Option<SeriesScore> {
    let series = summary.series.as_ref()?;
    let target = series.best_of / 2 + 1;
    if ![3, 5, 7, 9].contains(&series.best_of) {
        return None;
    }
    let line = line.strip_prefix("|html|<table width=\"100%\"><tr><td align=\"left\">")?;
    let (p1, line) = line.split_once("</td><td align=\"right\">")?;
    let (p2, line) = line.split_once("</tr><tr><td align=\"left\">")?;
    let p2 = p2.strip_suffix("</td>").unwrap_or(p2);
    if p1 != escaped(summary.p1.as_deref()?) || p2 != escaped(summary.p2.as_deref()?) {
        return None;
    }
    let (left, right) = line.split_once("</td><td align=\"right\">")?;
    let right = right.strip_suffix("</tr></table>")?;
    let right = right.strip_suffix("</td>").unwrap_or(right);
    let score = SeriesScore {
        p1: circles(left, target)?,
        p2: circles(right, target)?,
    };
    (score.p1 < target && score.p2 < target && score.p1 + score.p2 < series.game).then_some(score)
}

pub fn recorded_result_evidence(
    log: &str,
    metadata: Option<&str>,
    summary: &BattleSummary,
) -> Result<RecordedResultEvidence, AppError> {
    crate::preflight(log.as_bytes(), false)?;
    let mut result = RecordedResultEvidence::default();
    for line in log.lines() {
        if let Some(score) = scoreboard(line, summary) {
            if result
                .score_before
                .as_ref()
                .is_some_and(|previous| previous != &score)
            {
                result.conflict = true;
            }
            result.score_before = Some(score);
        }
    }
    if let Some(metadata) = metadata {
        crate::preflight(metadata.as_bytes(), true)?;
        let value: Value = serde_json::from_str(metadata)
            .map_err(|_| vgc_core::error(vgc_core::ErrorCode::InvalidInput))?;
        if let (Some(winner), Some(p1), Some(p2)) = (
            value.get("winner").and_then(Value::as_str),
            summary.p1.as_deref(),
            summary.p2.as_deref(),
        ) {
            if winner.len() > 256 || winner.chars().any(char::is_control) {
                return Ok(result);
            }
            let winner = player_id(winner);
            let left = !winner.is_empty() && winner == player_id(p1);
            let right = !winner.is_empty() && winner == player_id(p2);
            let matching_players = [("p1", p1), ("p2", p2)].into_iter().all(|(key, expected)| {
                value.get(key).is_none_or(|name| {
                    name.as_str()
                        .is_some_and(|name| player_id(name) == player_id(expected))
                })
            });
            if left != right && matching_players {
                let outcome = if left { Outcome::P1Win } else { Outcome::P2Win };
                result.conflict |=
                    summary.outcome != Outcome::Unknown && summary.outcome != outcome;
                result.winner = Some(outcome);
            }
        }
    }
    Ok(result)
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
