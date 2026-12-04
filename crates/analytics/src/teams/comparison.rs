use crate::{GameRecord, GameResult, MAX_REPORT_GAMES};
use std::collections::{BTreeMap, BTreeSet};
use vgc_core::{AppError, ErrorCode, Outcome, Side, SubmittedMember, TeamVersion, error};

pub const VERSION_COMPARISON_METRIC: &str = "explicit-version-record-1";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemberChange {
    Unchanged,
    Changed,
    Added,
    Removed,
    Ambiguous,
}

#[derive(Debug, Clone)]
pub struct FieldDifference {
    pub field: String,
    pub left: Option<String>,
    pub right: Option<String>,
}

#[derive(Debug, Clone)]
pub struct MemberDifference {
    pub species: String,
    pub change: MemberChange,
    pub fields: Vec<FieldDifference>,
}

#[derive(Debug, Clone)]
pub struct VersionEvidence {
    pub id: String,
    pub side: Side,
    pub generation: Option<u8>,
    pub format: Option<String>,
    /// Only retained protocol outcomes; never reported/display result fallbacks.
    pub outcome: Outcome,
    pub available: bool,
}

#[derive(Debug, Clone)]
pub struct VersionContextRecord {
    pub generation: u8,
    pub format: String,
    pub record: GameRecord,
}

#[derive(Debug, Clone)]
pub struct VersionCountedGame {
    pub id: String,
    pub side: Side,
    pub result: GameResult,
    pub generation: u8,
    pub format: String,
}

#[derive(Debug, Clone, Default)]
pub struct VersionRecord {
    pub metric_version: &'static str,
    pub linked: u32,
    pub ambiguous: u32,
    pub unavailable: u32,
    pub incompatible: u32,
    pub missing_context: u32,
    pub duplicates: u32,
    pub contexts: Vec<VersionContextRecord>,
    pub games: Vec<VersionCountedGame>,
}

fn spread(value: Option<[Option<u16>; 6]>) -> Option<String> {
    value.map(|v| {
        ["HP", "Atk", "Def", "SpA", "SpD", "Spe"]
            .into_iter()
            .zip(v)
            .map(|(name, value)| {
                format!(
                    "{name} {}",
                    value.map(|n| n.to_string()).unwrap_or("omitted".into())
                )
            })
            .collect::<Vec<_>>()
            .join(" / ")
    })
}

fn fields(member: &SubmittedMember) -> BTreeMap<String, Option<String>> {
    let mut moves = member.moves.clone();
    moves.sort(); // Slot order is not a submitted move change.
    let mut fields = BTreeMap::from([
        (
            "Species / form".into(),
            member
                .species
                .as_ref()
                .map(|s| s.name.as_ref().unwrap_or(&s.submitted).clone()),
        ),
        ("Nickname".into(), member.nickname.clone()),
        ("Gender".into(), member.gender.clone()),
        ("Item".into(), member.item.clone()),
        ("Ability".into(), member.ability.clone()),
        ("Nature".into(), member.nature.clone()),
        ("Level".into(), member.level.map(|n| n.to_string())),
        ("EVs".into(), spread(member.evs)),
        ("IVs".into(), spread(member.ivs)),
        ("Champions SP".into(), spread(member.stat_points)),
        (
            "Moves".into(),
            (!moves.is_empty()).then(|| moves.join(", ")),
        ),
    ]);
    fields.extend(
        member
            .extra
            .iter()
            .map(|(k, v)| (format!("Extra · {k}"), Some(v.clone()))),
    );
    fields
}

/// Match only unique species/form identities. No persistent member identity exists
/// between submissions: a species replacement is an addition/removal, not a guess.
pub fn compare_submissions(
    left: &TeamVersion,
    right: &TeamVersion,
) -> Result<Vec<MemberDifference>, AppError> {
    if left.id == right.id || left.team_id != right.team_id {
        return Err(error(ErrorCode::InvalidInput));
    }
    if left.preview.members.len() > 6 || right.preview.members.len() > 6 {
        return Err(error(ErrorCode::LimitExceeded));
    }
    let key = |m: &SubmittedMember| {
        m.species
            .as_ref()
            .map(|s| {
                s.id.clone()
                    .unwrap_or_else(|| vgc_core::showdown_player_id(&s.submitted))
            })
            .unwrap_or_default()
    };
    let mut groups = BTreeMap::<String, (Vec<&SubmittedMember>, Vec<&SubmittedMember>)>::new();
    for member in &left.preview.members {
        groups.entry(key(member)).or_default().0.push(member);
    }
    for member in &right.preview.members {
        groups.entry(key(member)).or_default().1.push(member);
    }
    let mut result = Vec::new();
    for (identity, (a, b)) in groups {
        let ambiguous = identity.is_empty() || a.len() > 1 || b.len() > 1;
        let maps_a: Vec<_> = a.iter().map(|m| fields(m)).collect();
        let maps_b: Vec<_> = b.iter().map(|m| fields(m)).collect();
        let names: BTreeSet<_> = maps_a
            .iter()
            .chain(&maps_b)
            .flat_map(|m| m.keys().cloned())
            .collect();
        let value = |maps: &Vec<BTreeMap<String, Option<String>>>, name: &str| {
            if ambiguous && !maps.is_empty() {
                Some(
                    maps.iter()
                        .enumerate()
                        .map(|(i, m)| {
                            format!(
                                "Submission {}: {}",
                                i + 1,
                                m.get(name).and_then(|v| v.as_deref()).unwrap_or("Omitted")
                            )
                        })
                        .collect::<Vec<_>>()
                        .join("\n"),
                )
            } else {
                maps.first().and_then(|m| m.get(name).cloned()).flatten()
            }
        };
        let differences: Vec<_> = names
            .into_iter()
            .filter_map(|field| {
                let left = value(&maps_a, &field);
                let right = value(&maps_b, &field);
                (ambiguous || a.is_empty() || b.is_empty() || left != right)
                    .then_some(FieldDifference { field, left, right })
            })
            .collect();
        let change = if ambiguous {
            MemberChange::Ambiguous
        } else if a.is_empty() {
            MemberChange::Added
        } else if b.is_empty() {
            MemberChange::Removed
        } else if differences.is_empty() {
            MemberChange::Unchanged
        } else {
            MemberChange::Changed
        };
        let species = a
            .first()
            .or(b.first())
            .and_then(|m| m.species.as_ref())
            .map(|s| s.name.as_ref().unwrap_or(&s.submitted).clone())
            .unwrap_or("Unknown species".into());
        result.push(MemberDifference {
            species,
            change,
            fields: differences,
        });
    }
    Ok(result)
}

pub fn version_record(
    version: &TeamVersion,
    evidence: &[VersionEvidence],
) -> Result<VersionRecord, AppError> {
    if evidence.len() > MAX_REPORT_GAMES * 2 {
        return Err(error(ErrorCode::LimitExceeded));
    }
    let mut grouped = BTreeMap::<&str, Vec<&VersionEvidence>>::new();
    for row in evidence {
        grouped.entry(&row.id).or_default().push(row);
    }
    if grouped.len() > MAX_REPORT_GAMES {
        return Err(error(ErrorCode::LimitExceeded));
    }
    let mut report = VersionRecord {
        metric_version: VERSION_COMPARISON_METRIC,
        linked: grouped.len() as u32,
        ..Default::default()
    };
    let mut contexts = BTreeMap::<(u8, String), GameRecord>::new();
    for rows in grouped.values() {
        let row = rows[0];
        if rows.iter().any(|other| {
            other.side != row.side
                || other.outcome != row.outcome
                || other.generation != row.generation
                || other.format != row.format
                || other.available != row.available
        }) {
            report.ambiguous += 1;
            continue;
        }
        report.duplicates += (rows.len() - 1) as u32;
        if !row.available {
            report.unavailable += 1;
            continue;
        }
        let (Some(generation), Some(format)) = (
            row.generation,
            row.format.as_ref().filter(|f| !f.is_empty()),
        ) else {
            report.missing_context += 1;
            continue;
        };
        if version.preview.generation.is_some_and(|g| g != generation)
            || version
                .preview
                .format
                .as_ref()
                .is_some_and(|f| !vgc_core::manual_formats_compatible(f, format))
        {
            report.incompatible += 1;
            continue;
        }
        let result = match vgc_core::perspective_result(&row.outcome, row.side) {
            vgc_core::ReportedResult::Win => GameResult::Win,
            vgc_core::ReportedResult::Loss => GameResult::Loss,
            vgc_core::ReportedResult::Draw => GameResult::Draw,
            _ => GameResult::Unknown,
        };
        contexts
            .entry((generation, format.clone()))
            .or_default()
            .add(result);
        report.games.push(VersionCountedGame {
            id: row.id.clone(),
            side: row.side,
            result,
            generation,
            format: format.clone(),
        });
    }
    report.contexts = contexts
        .into_iter()
        .map(|((generation, format), record)| VersionContextRecord {
            generation,
            format,
            record,
        })
        .collect();
    Ok(report)
}

#[cfg(test)]
#[path = "comparison_tests.rs"]
mod tests;
