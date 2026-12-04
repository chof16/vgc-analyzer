use crate::reference::resolve;
use crate::{label, preflight, showdown_id};
use vgc_core::*;

use serde_json::{Map, Value};

fn invalid() -> AppError {
    error(ErrorCode::InvalidInput)
}

fn scalar(value: &str) -> Result<&str, AppError> {
    if value.is_empty() || !label(value) {
        Err(invalid())
    } else {
        Ok(value)
    }
}

fn display(kind: &str, value: &str) -> Result<String, AppError> {
    scalar(value)?;
    let id = showdown_id(value);
    if kind == "species" {
        return Ok(resolve(value).name.unwrap_or_else(|| value.into()));
    }
    Ok(include_str!("../catalog.tsv")
        .lines()
        .find_map(|line| {
            let mut fields = line.split('\t');
            (fields.next() == Some(kind) && fields.next() == Some(id.as_str()))
                .then(|| fields.next().map(String::from))
                .flatten()
        })
        .unwrap_or_else(|| value.into()))
}

fn header(name: &str, species: &str, gender: &str, item: &str) -> Result<String, AppError> {
    let species = display("species", if species.is_empty() { name } else { species })?;
    let mut out = if !name.is_empty() && showdown_id(name) != showdown_id(&species) {
        format!("{} ({species})", scalar(name)?)
    } else {
        species
    };
    if !gender.is_empty() {
        if !matches!(gender, "M" | "F") {
            return Err(invalid());
        }
        out.push_str(&format!(" ({gender})"));
    }
    if !item.is_empty() {
        out.push_str(&format!(" @ {}", display("items", item)?));
    }
    Ok(out)
}

/// Showdown's compact representation encodes empty slots. Keep those omitted,
/// rather than materializing zero EVs, 31 IVs, a default level or ability.
pub fn packed_to_text(packed: &str) -> Result<String, AppError> {
    if packed.is_empty()
        || packed.len() > MAX_TEAM_LINE
        || packed.chars().any(|c| c.is_control() || "<>{}".contains(c))
    {
        return Err(invalid());
    }
    let members = packed.split(']').collect::<Vec<_>>();
    if members.len() > 6 {
        return Err(error(ErrorCode::LimitExceeded));
    }
    let mut roster = Vec::new();
    for member in members {
        let fields = member.split('|').collect::<Vec<_>>();
        if !(5..=12).contains(&fields.len()) || fields.iter().any(|s| s.len() > 1024) {
            return Err(invalid());
        }
        let get = |i: usize| fields.get(i).copied().unwrap_or("");
        let mut lines = vec![header(get(0), get(1), get(7), get(2))?];
        if !get(3).is_empty() {
            lines.push(format!("Ability: {}", display("abilities", get(3))?));
        }
        let moves = get(4)
            .split(',')
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>();
        if moves.len() > 4 {
            return Err(error(ErrorCode::LimitExceeded));
        }
        if !get(5).is_empty() {
            lines.push(format!("{} Nature", scalar(get(5))?));
        }
        for (i, key) in [(6, "EVs"), (8, "IVs")] {
            if get(i).is_empty() {
                continue;
            }
            let stats = get(i).split(',').collect::<Vec<_>>();
            if stats.len() > 6 {
                return Err(invalid());
            }
            let mut values = Vec::new();
            for (value, stat) in stats
                .into_iter()
                .zip(["HP", "Atk", "Def", "SpA", "SpD", "Spe"])
            {
                if value.is_empty() {
                    continue;
                }
                if !value.bytes().all(|b| b.is_ascii_digit()) {
                    return Err(invalid());
                }
                values.push(format!("{value} {stat}"));
            }
            if !values.is_empty() {
                lines.push(format!("{key}: {}", values.join(" / ")));
            }
        }
        match get(9) {
            "S" => lines.push("Shiny: Yes".into()),
            "" => {}
            _ => return Err(invalid()),
        }
        if !get(10).is_empty() {
            lines.push(format!("Level: {}", scalar(get(10))?));
        }
        let misc = get(11).split(',').collect::<Vec<_>>();
        if misc.len() > 6 {
            return Err(invalid());
        }
        for (index, key) in [
            "Happiness",
            "Hidden Power",
            "Pokeball",
            "Gigantamax",
            "Dynamax Level",
            "Tera Type",
        ]
        .into_iter()
        .enumerate()
        {
            if let Some(value) = misc.get(index).filter(|v| !v.is_empty()) {
                let value = if key == "Gigantamax" {
                    if *value != "G" {
                        return Err(invalid());
                    }
                    "Yes"
                } else {
                    scalar(value)?
                };
                lines.push(format!("{key}: {value}"));
            }
        }
        for move_name in moves {
            lines.push(format!("- {}", display("moves", move_name)?));
        }
        roster.push(lines.join("\n"));
    }
    let text = roster.join("\n\n");
    preflight(text.as_bytes())?;
    Ok(text)
}

fn string<'a>(object: &'a Map<String, Value>, key: &str) -> Result<&'a str, AppError> {
    match object.get(key) {
        None | Some(Value::Null) => Ok(""),
        Some(Value::String(s)) if s.is_empty() => Ok(""),
        Some(Value::String(s)) => scalar(s),
        _ => Err(invalid()),
    }
}

/// Provider-reported values are explicit in its response, but may have been
/// normalized upstream. The application discloses that omission provenance is
/// unavailable; this converter never fills absent attributes itself.
pub fn structured_to_text(teams: &Value) -> Result<String, AppError> {
    let teams = teams
        .as_array()
        .filter(|v| !v.is_empty() && v.len() <= 6)
        .ok_or_else(invalid)?;
    let mut roster = Vec::new();
    for member in teams {
        let object = member
            .as_object()
            .filter(|v| v.len() <= 64)
            .ok_or_else(invalid)?;
        let mut lines = vec![header(
            string(object, "name")?,
            string(object, "species")?,
            string(object, "gender")?,
            string(object, "item")?,
        )?];
        for (key, output) in [
            ("ability", "Ability"),
            ("teraType", "Tera Type"),
            ("hpType", "Hidden Power"),
            ("pokeball", "Pokeball"),
        ] {
            let value = string(object, key)?;
            if !value.is_empty() {
                lines.push(format!("{output}: {value}"));
            }
        }
        let nature = string(object, "nature")?;
        if !nature.is_empty() {
            lines.push(format!("{nature} Nature"));
        }
        for (key, output) in [
            ("level", "Level"),
            ("happiness", "Happiness"),
            ("dynamaxLevel", "Dynamax Level"),
        ] {
            if let Some(value) = object.get(key).filter(|v| !v.is_null()) {
                let n = value
                    .as_u64()
                    .filter(|n| *n <= u16::MAX as u64)
                    .ok_or_else(invalid)?;
                lines.push(format!("{output}: {n}"));
            }
        }
        for (key, output) in [("shiny", "Shiny"), ("gigantamax", "Gigantamax")] {
            if let Some(value) = object.get(key).filter(|v| !v.is_null()) {
                lines.push(format!(
                    "{output}: {}",
                    if value.as_bool().ok_or_else(invalid)? {
                        "Yes"
                    } else {
                        "No"
                    }
                ));
            }
        }
        for (key, output) in [("evs", "EVs"), ("ivs", "IVs")] {
            if let Some(value) = object.get(key).filter(|v| !v.is_null()) {
                let object = value
                    .as_object()
                    .filter(|o| o.len() <= 6)
                    .ok_or_else(invalid)?;
                let mut stats = Vec::new();
                for (key, label) in [
                    ("hp", "HP"),
                    ("atk", "Atk"),
                    ("def", "Def"),
                    ("spa", "SpA"),
                    ("spd", "SpD"),
                    ("spe", "Spe"),
                ] {
                    if let Some(value) = object.get(key) {
                        let n = value
                            .as_u64()
                            .filter(|n| *n <= u16::MAX as u64)
                            .ok_or_else(invalid)?;
                        stats.push(format!("{n} {label}"));
                    }
                }
                if stats.len() != object.len() {
                    return Err(invalid());
                }
                if !stats.is_empty() {
                    lines.push(format!("{output}: {}", stats.join(" / ")));
                }
            }
        }
        if let Some(moves) = object.get("moves") {
            for move_name in moves
                .as_array()
                .filter(|v| v.len() <= 4)
                .ok_or_else(invalid)?
            {
                lines.push(format!(
                    "- {}",
                    scalar(move_name.as_str().ok_or_else(invalid)?)?
                ));
            }
        }
        roster.push(lines.join("\n"));
    }
    let text = roster.join("\n\n");
    preflight(text.as_bytes())?;
    Ok(text)
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
