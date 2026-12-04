use crate::process_log;
use serde_json::Value;

use vgc_core::{
    AppError, BattlePreview, ErrorCode, MAX_BATCH, MAX_BYTES, MAX_EVENTS, MAX_STRING, Outcome,
    PreparedBattle, ReplaySeries, error, fingerprint,
};

/// Allocation-bounded UTF-8 and JSON lexical preflight, before serde decoding.
pub fn preflight(bytes: &[u8], json: bool) -> Result<&str, AppError> {
    if bytes.is_empty() || bytes.len() > MAX_BYTES {
        return Err(error(ErrorCode::LimitExceeded));
    }
    let text = std::str::from_utf8(bytes).map_err(|_| error(ErrorCode::InvalidInput))?;
    let mut stack = Vec::with_capacity(32);
    let (mut quoted, mut escaped, mut length, mut tokens) = (false, false, 0, 0);
    for byte in bytes {
        if quoted {
            length += 1;
            if length > MAX_STRING {
                return Err(error(ErrorCode::LimitExceeded));
            }
            if *byte < 32 {
                return Err(error(ErrorCode::InvalidInput));
            }
            if escaped {
                escaped = false;
            } else if *byte == b'\\' {
                escaped = true;
            } else if *byte == b'"' {
                quoted = false;
                tokens += 1;
            }
        } else if json {
            match byte {
                b'"' => {
                    quoted = true;
                    length = 0;
                }
                b'[' | b'{' => {
                    if stack.len() >= 32 {
                        return Err(error(ErrorCode::LimitExceeded));
                    }
                    stack.push(*byte);
                    tokens += 1;
                }
                b']' | b'}' => {
                    let expected = if *byte == b']' { b'[' } else { b'{' };
                    if stack.pop() != Some(expected) {
                        return Err(error(ErrorCode::InvalidInput));
                    }
                }
                b',' | b':' => tokens += 1,
                0..=8 | 11..=12 | 14..=31 | 127 => return Err(error(ErrorCode::InvalidInput)),
                _ => {}
            }
        } else if (*byte < 32 && !matches!(byte, b'\n' | b'\r' | b'\t')) || *byte == 127 {
            return Err(error(ErrorCode::InvalidInput));
        }
        if tokens > MAX_EVENTS {
            return Err(error(ErrorCode::LimitExceeded));
        }
    }
    if quoted || !stack.is_empty() {
        return Err(error(ErrorCode::InvalidInput));
    }
    if text.lines().take(MAX_EVENTS + 1).count() > MAX_EVENTS
        || text.lines().any(|x| x.len() > MAX_STRING)
    {
        return Err(error(ErrorCode::LimitExceeded));
    }
    Ok(text)
}

pub fn prepare(bytes: &[u8], acquisition: &str) -> Result<Vec<PreparedBattle>, AppError> {
    let mut records = prepare_capture(bytes, acquisition)?;
    for record in &mut records {
        match process_log(&record.log) {
            Ok(processed) => record.processed = Some(processed),
            Err(_) => record.warnings.push("Normalized processing is unavailable for this capture. The validated source is preserved.".into()),
        }
    }
    Ok(records)
}

fn prepare_capture(bytes: &[u8], acquisition: &str) -> Result<Vec<PreparedBattle>, AppError> {
    let first = bytes.iter().copied().find(|b| !b.is_ascii_whitespace());
    let json = matches!(first, Some(b'[' | b'{'));
    let text = preflight(bytes, json)?;
    if !json {
        return Ok(vec![parse_log(text, None, acquisition)?]);
    }
    let value: Value = serde_json::from_str(text).map_err(|_| error(ErrorCode::InvalidInput))?;
    let entries = match &value {
        Value::Array(entries) if !entries.is_empty() && entries.len() <= MAX_BATCH => {
            entries.as_slice()
        }
        Value::Object(_) => std::slice::from_ref(&value),
        Value::Array(_) => return Err(error(ErrorCode::LimitExceeded)),
        _ => return Err(error(ErrorCode::Unsupported)),
    };
    entries.iter().map(|entry| {
        let object = entry.as_object().ok_or_else(|| error(ErrorCode::InvalidInput))?;
        let log = object.get("log").and_then(Value::as_str).ok_or_else(|| error(ErrorCode::Unsupported))?;
        // JSON strings are bounded before decoding and checked again after unescaping.
        if log.len() > MAX_STRING { return Err(error(ErrorCode::LimitExceeded)); }
        let identity = match object.get("id") {
            Some(Value::String(id)) if !id.is_empty() && id.len() <= 256 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') => Some(id.as_str()),
            None => None,
            _ => return Err(error(ErrorCode::InvalidInput)),
        };
        let mut battle = parse_log(log, identity, acquisition)?;
        // Preserve evidence separately from protocol facts, excluding access locators.
        let metadata: serde_json::Map<String, Value> = object.iter().filter(|(key,_)| matches!(key.as_str(),
            "format" | "p1" | "p2" | "timestamp" | "savedAt" | "source" | "winner" | "p1Team" | "p2Team" | "teamKey" | "myPlayer" | "teamMovesets"
        )).map(|(key,value)|(key.clone(),value.clone())).collect();
        battle.metadata_json = Some(serde_json::to_string(&metadata).map_err(|_| error(ErrorCode::InvalidInput))?);
        battle.warnings.push("Extension/JSON metadata is unverified; format and outcome use the log. Team sheets, best-of and regulation interpretation are not inferred.".into());
        Ok(battle)
    }).collect()
}

pub(crate) fn parse_log(
    log: &str,
    identity: Option<&str>,
    acquisition: &str,
) -> Result<PreparedBattle, AppError> {
    preflight(log.as_bytes(), false)?;
    let mut battle = PreparedBattle {
        identity_hash: identity.map(|id| fingerprint(format!("showdown:{id}").as_bytes())),
        content_hash: fingerprint(log.as_bytes()), log: log.into(), format: None,
        p1: None, p2: None, outcome: Outcome::Unknown, source: acquisition.into(), warnings: vec![
            "Played time and user perspective remain unknown. Normalized observations have separate evidence and coverage.".into()
        ],
        metadata_json: None, series: None, preview: BattlePreview::default(), processed: None,
    };
    let (mut started, mut tier, mut terminal) = (false, false, None);
    for line in log.lines() {
        if line.is_empty() {
            continue;
        }
        if !line.starts_with('|') {
            return Err(error(ErrorCode::Unsupported));
        }
        if let Some(series) = series_banner(line) {
            if battle
                .series
                .as_ref()
                .is_some_and(|previous| previous != &series)
            {
                return Err(error(ErrorCode::InvalidInput));
            }
            battle.series = Some(series);
        }
        let mut parts = line.split('|').skip(1);
        match parts.next().unwrap_or_default() {
            "tier" => {
                if tier {
                    return Err(error(ErrorCode::InvalidInput));
                }
                tier = true;
                battle.format = field(parts.next())?;
            }
            "player" => {
                let side = parts.next();
                let value = parts.next();
                let name = if value == Some("") {
                    None
                } else {
                    field(value)?
                };
                match side {
                    Some("p1") => {
                        if name.is_some() {
                            battle.p1 = name;
                        }
                    }
                    Some("p2") => {
                        if name.is_some() {
                            battle.p2 = name;
                        }
                    }
                    _ => return Err(error(ErrorCode::InvalidInput)),
                }
            }
            "clearpoke" if !started => battle.preview = BattlePreview::default(),
            "poke" if !started => {
                let side = parts.next();
                let details = field(parts.next())?.ok_or_else(|| error(ErrorCode::InvalidInput))?;
                let species = details.split(',').next().unwrap_or_default().trim();
                if species.is_empty() {
                    return Err(error(ErrorCode::InvalidInput));
                }
                let roster = match side {
                    Some("p1") => &mut battle.preview.p1,
                    Some("p2") => &mut battle.preview.p2,
                    _ => return Err(error(ErrorCode::InvalidInput)),
                };
                if roster.len() >= 6 {
                    return Err(error(ErrorCode::LimitExceeded));
                }
                roster.push(species.to_owned());
            }
            "start" => {
                if started {
                    return Err(error(ErrorCode::InvalidInput));
                }
                started = true;
            }
            "win" => {
                if terminal.is_some() {
                    return Err(error(ErrorCode::InvalidInput));
                }
                terminal = Some(field(parts.next())?);
            }
            "tie" => {
                if terminal.is_some() {
                    return Err(error(ErrorCode::InvalidInput));
                }
                terminal = Some(None);
            }
            _ => {}
        }
    }
    if !started || !tier || battle.p1.is_none() || battle.p2.is_none() {
        return Err(error(ErrorCode::InvalidInput));
    }
    battle.outcome = match terminal {
        Some(None) => Outcome::Draw,
        Some(Some(name)) if battle.p1.as_ref() == Some(&name) => Outcome::P1Win,
        Some(Some(name)) if battle.p2.as_ref() == Some(&name) => Outcome::P2Win,
        Some(Some(_)) => return Err(error(ErrorCode::InvalidInput)),
        None => {
            battle
                .warnings
                .push("No terminal outcome was captured.".into());
            Outcome::Unknown
        }
    };
    Ok(battle)
}

/// Read only the fixed server banner as bounded text; never interpret arbitrary HTML.
fn series_banner(line: &str) -> Option<ReplaySeries> {
    let text = line
        .strip_prefix("|uhtml|bestof|")
        .or_else(|| line.strip_prefix("|uhtmlchange|bestof|"))?;
    let (game, rest) = text
        .strip_prefix("<h2><strong>Game ")?
        .split_once("</strong> of <a href=\"/")?;
    let (room, best_of) = rest.split_once("\">a best-of-")?;
    let best_of = best_of.strip_suffix("</a></h2>")?;
    let suffix = room.strip_prefix(&format!("game-bestof{best_of}-"))?;
    if game.is_empty()
        || game.len() > 2
        || game.starts_with('0')
        || !game.bytes().all(|b| b.is_ascii_digit())
        || best_of.len() != 1
        || !matches!(best_of, "3" | "5" | "7" | "9")
        || suffix.is_empty()
        || suffix.len() > 240
        || !suffix
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return None;
    }
    let game: u32 = game.parse().ok()?;
    if game == 0 {
        return None;
    }
    Some(ReplaySeries {
        id: fingerprint(format!("showdown-series:{room}").as_bytes()),
        game,
        best_of: best_of.parse().ok()?,
    })
}

fn field(value: Option<&str>) -> Result<Option<String>, AppError> {
    match value {
        Some(value)
            if !value.is_empty() && value.len() <= 256 && !value.chars().any(char::is_control) =>
        {
            Ok(Some(value.into()))
        }
        _ => Err(error(ErrorCode::InvalidInput)),
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
