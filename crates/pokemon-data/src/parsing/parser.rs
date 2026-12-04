#[cfg(test)]
use crate::reference::SPECIES;
use crate::reference::{REFERENCE_VERSION, resolve, showdown_id};
use std::collections::BTreeSet;
use vgc_core::*;

fn diagnostic(preview: &mut TeamPreview, line: usize, blocking: bool, message: &str) {
    // At most 256 source lines, and at most two diagnostics per line.
    preview.diagnostics.push(TeamDiagnostic {
        line,
        blocking,
        message: message.into(),
    });
}

pub fn label(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && !value
            .chars()
            .any(|c| c.is_control() || "<>|{}=\\".contains(c))
        && value.chars().any(char::is_alphanumeric)
}

/// Lexical preflight happens before member/field parsing or any decoding.
pub fn preflight(bytes: &[u8]) -> Result<&str, AppError> {
    if bytes.is_empty() {
        return Err(error(ErrorCode::InvalidInput));
    }
    if bytes.len() > MAX_TEAM_BYTES {
        return Err(error(ErrorCode::LimitExceeded));
    }
    let text = std::str::from_utf8(bytes).map_err(|_| error(ErrorCode::InvalidInput))?;
    if text
        .chars()
        .any(|c| (c.is_control() && !"\n\r\t".contains(c)) || "<>|{}".contains(c))
    {
        return Err(error(ErrorCode::InvalidInput));
    }
    if text.lines().count() > 256 || text.lines().any(|l| l.len() > MAX_TEAM_LINE) {
        return Err(error(ErrorCode::LimitExceeded));
    }
    Ok(text)
}

pub fn parse(
    bytes: &[u8],
    generation: Option<u8>,
    format: Option<String>,
) -> Result<TeamPreview, AppError> {
    parse_with_ruleset(bytes, generation, format, TeamRuleset::Standard)
}

pub fn parse_with_ruleset(
    bytes: &[u8],
    generation: Option<u8>,
    format: Option<String>,
    ruleset: TeamRuleset,
) -> Result<TeamPreview, AppError> {
    let text = preflight(bytes)?;
    if generation.is_some_and(|g| g != 9) || format.as_ref().is_some_and(|s| !label(s)) {
        return Err(error(ErrorCode::InvalidInput));
    }
    let mut preview = TeamPreview {
        text: text.into(),
        original_import: None,
        ruleset,
        generation,
        format,
        members: vec![],
        diagnostics: vec![],
        parser_version: TEAM_PARSER_VERSION.into(),
        reference_version: REFERENCE_VERSION.into(),
    };
    let mut member: Option<SubmittedMember> = None;
    let mut fields = BTreeSet::new();
    for (index, raw) in text.lines().enumerate() {
        let line_number = index + 1;
        let line = raw.trim();
        if line.is_empty() {
            if let Some(member) = member.take() {
                preview.members.push(member);
            }
            fields.clear();
            continue;
        }
        if member.is_none() {
            if preview.members.len() >= 6 {
                return Err(error(ErrorCode::LimitExceeded));
            }
            if line.starts_with("===") {
                diagnostic(
                    &mut preview,
                    line_number,
                    true,
                    "Team collections/headers are unsupported. Import one team and select its context separately.",
                );
                continue;
            }
            match header(line, line_number) {
                Some(parsed) => {
                    if parsed.species.as_ref().is_some_and(|s| s.id.is_none()) {
                        diagnostic(
                            &mut preview,
                            line_number,
                            false,
                            "Species is unresolved in the bundled reference. Original spelling is preserved; legality is unchecked.",
                        );
                    }
                    member = Some(parsed);
                }
                None => diagnostic(
                    &mut preview,
                    line_number,
                    true,
                    "Expected a species or Nickname (Species), optionally with gender and @ Item.",
                ),
            }
            continue;
        }
        let current = member
            .as_mut()
            .ok_or_else(|| error(ErrorCode::InvalidInput))?;
        let (key, value) = if let Some(value) = line.strip_prefix("- ") {
            ("Move", value.trim())
        } else if let Some(nature) = line.strip_suffix(" Nature") {
            ("Nature", nature.trim())
        } else if let Some((key, value)) = line.split_once(':') {
            (key.trim(), value.trim())
        } else {
            diagnostic(
                &mut preview,
                line_number,
                true,
                "Unrecognized team line. Separate Pokémon with a blank line.",
            );
            continue;
        };
        let field_key = if matches!(key, "EVs" | "SPs" | "Stat Points") {
            "Stat spread"
        } else {
            key
        };
        if key != "Move" && !fields.insert(field_key.to_string()) {
            diagnostic(
                &mut preview,
                line_number,
                true,
                "Duplicate attribute; remove the ambiguity before saving.",
            );
            continue;
        }
        let valid = match key {
            "Move" => {
                if label(value) && current.moves.len() < 4 && !current.moves.iter().any(|m| showdown_id(m) == showdown_id(value)) {
                    current.moves.push(value.into()); true
                } else { false }
            }
            "Ability" => set_label(&mut current.ability, value),
            "Nature" => {
                const NATURES: &str = "Hardy Lonely Brave Adamant Naughty Bold Docile Relaxed Impish Lax Timid Hasty Serious Jolly Naive Modest Mild Quiet Bashful Rash Calm Gentle Sassy Careful Quirky";
                if NATURES.split_whitespace().any(|n| n == value) { current.nature = Some(value.into()); true } else { false }
            }
            "Level" => match number(value, 1, 100).filter(|n| ruleset != TeamRuleset::Champions || *n == 50) { Some(n) => {current.level = Some(n); true}, None => false },
            "EVs" | "SPs" | "Stat Points" if ruleset == TeamRuleset::Champions => match spread_values(value,32,Some(66),false) { Some(s) => {current.stat_points = Some(s); true}, None => false },
            "EVs" => match spread(value, generation, true) { Some(s) => {current.evs = Some(s); true}, None => false },
            "IVs" => match spread(value, generation, false).filter(|s| ruleset != TeamRuleset::Champions || s.iter().flatten().all(|n| *n == 31)) { Some(s) => {current.ivs = Some(s); true}, None => false },
            "Shiny" | "Gigantamax" => {
                if matches!(value, "Yes" | "No") { current.extra.insert(key.into(), value.into()); true } else { false }
            }
            "Happiness" | "Dynamax Level" => {
                if number(value, 0, if key == "Happiness" {255} else {10}).is_some() {
                    current.extra.insert(key.into(), value.into()); true
                } else { false }
            }
            "Tera Type" | "Hidden Power" => {
                if "Normal Fire Water Electric Grass Ice Fighting Poison Ground Flying Psychic Bug Rock Ghost Dragon Dark Steel Fairy Stellar".split_whitespace().any(|s| s == value) {
                    current.extra.insert(key.into(), value.into()); true
                } else { false }
            }
            "Pokeball" => {
                if label(value) { current.extra.insert(key.into(), value.into()); true } else { false }
            }
            _ => {
                diagnostic(&mut preview, line_number, true, "Unsupported attribute. Original text is retained; resolve it before saving.");
                continue;
            }
        };
        if !valid {
            let message = if ruleset == TeamRuleset::Champions {
                match key {
                    "EVs" | "SPs" | "Stat Points" => {
                        "Champions requires at most 32 SP per stat and 66 total, with no repeated stats."
                    }
                    "Level" => "Champions competitive level must be 50 when explicitly supplied.",
                    "IVs" => "Champions IVs must be 31 when explicitly supplied.",
                    _ => "Invalid attribute or duplicate/excess move.",
                }
            } else {
                "Invalid attribute, numeric range/stat total, duplicate move, or more than four moves."
            };
            diagnostic(&mut preview, line_number, true, message);
        }
        if (key == "Tera Type" && generation.is_some_and(|g| g != 9))
            || (matches!(key, "Dynamax Level" | "Gigantamax") && generation.is_some_and(|g| g != 8))
        {
            diagnostic(
                &mut preview,
                line_number,
                false,
                "This mechanic does not match the declared generation. Competitive legality is unchecked.",
            );
        }
    }
    if let Some(member) = member {
        preview.members.push(member);
    }
    let unresolved = preview
        .members
        .iter()
        .filter(|m| {
            m.species.as_ref().is_some_and(|s| s.id.is_none())
                && m.item.is_none()
                && m.ability.is_none()
                && m.nature.is_none()
                && m.level.is_none()
                && m.evs.is_none()
                && m.ivs.is_none()
                && m.stat_points.is_none()
                && m.moves.is_empty()
                && m.extra.is_empty()
        })
        .map(|m| m.line)
        .collect::<Vec<_>>();
    for line in unresolved {
        diagnostic(
            &mut preview,
            line,
            true,
            "Unresolved species without recognized team fields cannot establish team text. Correct the source paste before importing.",
        );
    }
    if preview.members.is_empty() {
        diagnostic(&mut preview, 1, true, "Enter at least one Pokémon.");
    }
    if ruleset == TeamRuleset::Champions {
        diagnostic(
            &mut preview,
            0,
            false,
            "Pokémon Champions: 32 SP per stat, 66 SP total; competitive Level 50 and 31 IVs. Showdown's EVs label carries SP in this ruleset. Omitted submitted fields remain unspecified.",
        );
        if generation.is_some_and(|g| g != 9) {
            diagnostic(
                &mut preview,
                0,
                true,
                "Champions requires generation 9 or unspecified generation. Select the intended ruleset explicitly.",
            );
        }
    }
    diagnostic(
        &mut preview,
        0,
        false,
        "Competitive legality is unchecked. Omitted fields remain unspecified; no calculation defaults are saved.",
    );
    Ok(preview)
}

fn set_label(target: &mut Option<String>, value: &str) -> bool {
    if label(value) {
        *target = Some(value.into());
        true
    } else {
        false
    }
}

fn header(line: &str, number: usize) -> Option<SubmittedMember> {
    let (name, item) = match line.split_once(" @ ") {
        Some((name, item)) if label(item) => (name.trim(), Some(item.to_string())),
        Some(_) => return None,
        None => (line, None),
    };
    let (name, gender) = if let Some(name) = name.strip_suffix(" (M)") {
        (name, Some("M".into()))
    } else if let Some(name) = name.strip_suffix(" (F)") {
        (name, Some("F".into()))
    } else {
        (name, None)
    };
    let (species, nickname) = if name.ends_with(')') {
        let (nick, species) = name.strip_suffix(')')?.rsplit_once(" (")?;
        if !label(nick) {
            return None;
        }
        (species, Some(nick.into()))
    } else {
        (name, None)
    };
    if !label(species) || species.contains([':', '@', '(', ')']) || species.starts_with('-') {
        return None;
    }
    Some(SubmittedMember {
        line: number,
        species: Some(resolve(species)),
        nickname,
        gender,
        item,
        ..Default::default()
    })
}

fn number(value: &str, min: u16, max: u16) -> Option<u16> {
    if value.is_empty() || !value.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    value.parse().ok().filter(|n| (min..=max).contains(n))
}

fn spread(value: &str, generation: Option<u8>, ev: bool) -> Option<[Option<u16>; 6]> {
    let _ = generation;
    spread_values(
        value,
        if ev { 252 } else { 31 },
        if ev { Some(510) } else { None },
        false,
    )
}

fn spread_values(
    value: &str,
    max: u16,
    total: Option<u32>,
    even: bool,
) -> Option<[Option<u16>; 6]> {
    let mut stats = [None; 6];
    for field in value.split('/') {
        let (value, stat) = field.trim().split_once(' ')?;
        let index = ["HP", "Atk", "Def", "SpA", "SpD", "Spe"]
            .iter()
            .position(|s| *s == stat.trim())?;
        if stats[index].is_some() {
            return None;
        }
        let value = number(value, 0, max)?;
        if even && value % 2 != 0 {
            return None;
        }
        stats[index] = Some(value);
    }
    if total.is_some_and(|total| stats.iter().flatten().map(|n| *n as u32).sum::<u32>() > total) {
        return None;
    }
    Some(stats)
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
