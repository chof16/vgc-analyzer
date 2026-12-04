use super::types::*;
use crate::{AppError, ErrorCode, Outcome, Side};

/// These are user-selected context labels, not a legality/rules catalogue.
pub fn manual_regulation_label(value: &str) -> Option<&'static str> {
    let id: String = value
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect();
    for (suffix, label) in [
        ("ma", MANUAL_SET_FORMATS[0]),
        ("mb", MANUAL_SET_FORMATS[1]),
        ("mc", MANUAL_SET_FORMATS[2]),
    ] {
        if id == suffix
            || id.ends_with(&format!("regulation{suffix}"))
            || id.ends_with(&format!("reg{suffix}"))
        {
            return Some(label);
        }
    }
    None
}

pub fn manual_formats_compatible(asserted: &str, recorded: &str) -> bool {
    if asserted == recorded {
        return true;
    }
    match manual_regulation_label(asserted) {
        Some(a) => manual_regulation_label(recorded).is_none_or(|b| a == b),
        None => false,
    }
}

pub fn set_error(code: ErrorCode, message: &str) -> AppError {
    AppError {
        code,
        message: message.into(),
    }
}

pub fn perspective_result(outcome: &Outcome, own_side: Side) -> ReportedResult {
    match outcome {
        Outcome::Unknown => ReportedResult::Unknown,
        Outcome::Draw => ReportedResult::Draw,
        Outcome::P1Win if own_side == Side::P1 => ReportedResult::Win,
        Outcome::P2Win if own_side == Side::P2 => ReportedResult::Win,
        _ => ReportedResult::Loss,
    }
}

pub fn showdown_player_id(player: &str) -> String {
    player
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

pub fn captured_generation(generations: &[Option<u8>]) -> Result<Option<u8>, AppError> {
    let mut known = None;
    for generation in generations.iter().flatten() {
        if !(1..=9).contains(generation) || known.is_some_and(|g| g != *generation) {
            return Err(set_error(
                ErrorCode::Conflict,
                "Known captured generations disagree. Review the saved replays; no set context was overwritten.",
            ));
        }
        known = Some(*generation);
    }
    Ok(known)
}

pub fn plan_captured_set(
    series_id: &str,
    player: &str,
    games: &[crate::BattleSummary],
) -> Result<CapturedSetPlan, AppError> {
    let fail = |message| set_error(ErrorCode::Conflict, message);
    if series_id.len() != 64
        || !series_id.bytes().all(|b| b.is_ascii_hexdigit())
        || games.is_empty()
        || games.len() > MAX_SET_GAMES as usize
    {
        return Err(fail(
            "The captured series has invalid or excessive game evidence. Open its replays for review.",
        ));
    }
    let first = &games[0];
    let context = first
        .series
        .as_ref()
        .ok_or_else(|| fail("An explicit Showdown series identity is required."))?;
    let (Some(p1), Some(p2)) = (&first.p1, &first.p2) else {
        return Err(fail(
            "Both captured participant names are required. The replays remain saved.",
        ));
    };
    let player = showdown_player_id(player);
    let (is_p1, is_p2) = (
        showdown_player_id(p1) == player,
        showdown_player_id(p2) == player,
    );
    let own_side = match (player.is_empty(), is_p1, is_p2) {
        (false, true, false) => Side::P1,
        (false, false, true) => Side::P2,
        _ => {
            return Err(fail(
                "Set your unique participating Showdown name in Connect. The replays remain saved; no player side was guessed.",
            ));
        }
    };
    let mut order = std::collections::HashSet::new();
    for game in games {
        let Some(series) = &game.series else {
            return Err(fail("A captured game has no explicit series identity."));
        };
        if series.id != series_id
            || series.best_of != context.best_of
            || !(1..=MAX_SET_GAMES).contains(&series.game)
            || !(1..=MAX_SET_GAMES).contains(&series.best_of)
            || game.p1 != first.p1
            || game.p2 != first.p2
            || game.format != first.format
        {
            return Err(fail(
                "Captured series participants, format, order or best-of disagree. Review the saved replays; nothing was overwritten.",
            ));
        }
        if !order.insert(series.game) {
            return Err(fail(
                "Two different saved games claim the same series game number. Review the replays; no duplicate slot was chosen.",
            ));
        }
    }
    Ok(CapturedSetPlan {
        own_side,
        opponent: if own_side == Side::P1 {
            p2.clone()
        } else {
            p1.clone()
        },
        best_of: context.best_of,
        format: first.format.clone(),
    })
}

pub fn validate_notes(text: &str) -> Result<(), AppError> {
    if text.len() > 4096
        || text
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
    {
        return Err(set_error(
            ErrorCode::InvalidInput,
            "Notes support up to 4096 UTF-8 bytes of plain text.",
        ));
    }
    Ok(())
}

pub fn validate_set_text(text: &str, max: usize, empty: bool) -> Result<(), AppError> {
    if text.len() > max || (!empty && text.trim().is_empty()) || text.chars().any(char::is_control)
    {
        return Err(set_error(
            ErrorCode::InvalidInput,
            "Use bounded plain text: context up to 256 bytes, notes up to 4096, without control characters.",
        ));
    }
    Ok(())
}

pub fn validate_played_date(value: Option<&str>) -> Result<(), AppError> {
    if value.is_some_and(|date| !valid_played_date(date)) {
        return Err(set_error(
            ErrorCode::InvalidInput,
            "Use a real calendar date (YYYY-MM-DD), or leave the played date unknown.",
        ));
    }
    Ok(())
}

pub fn valid_played_date(date: &str) -> bool {
    let b = date.as_bytes();
    if b.len() != 10
        || b[4] != b'-'
        || b[7] != b'-'
        || b.iter()
            .enumerate()
            .any(|(i, v)| i != 4 && i != 7 && !v.is_ascii_digit())
    {
        return false;
    }
    let (Ok(y), Ok(m), Ok(d)) = (
        date[..4].parse::<u32>(),
        date[5..7].parse::<usize>(),
        date[8..].parse::<u32>(),
    ) else {
        return false;
    };
    let leap = y.is_multiple_of(4) && (!y.is_multiple_of(100) || y.is_multiple_of(400));
    let days = [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    y > 0 && (1..=12).contains(&m) && d > 0 && d <= days[m - 1]
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
