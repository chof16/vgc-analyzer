use super::types::*;
use std::collections::{BTreeMap, BTreeSet};
use vgc_core::{
    AppError, ErrorCode, EventData, Outcome, PROCESSOR_VERSION, ProcessedGame, Side, error,
};

const MAX_REPORT_EVENTS: usize = 1_000_000;

pub fn analyze(games: &[ProcessedGame], filter: &ReportFilter) -> Result<BattleReport, AppError> {
    filter.validate()?;
    if games.len() > MAX_REPORT_GAMES
        || games
            .iter()
            .map(|game| game.battle.events.len())
            .sum::<usize>()
            > MAX_REPORT_EVENTS
    {
        return Err(error(ErrorCode::LimitExceeded));
    }
    let mut report = BattleReport {
        metric_version: METRIC_VERSION.into(),
        processor_version: PROCESSOR_VERSION.into(),
        filter: filter.clone(),
        record: GameRecord::default(),
        coverage: ReportCoverage {
            input_games: games.len() as u32,
            ..ReportCoverage::default()
        },
        games: vec![],
        ratings: vec![],
        pokemon: vec![],
        lead_pairs: vec![],
        opponents: vec![],
        moves: vec![],
    };
    let mut unique: BTreeMap<&str, Vec<&ProcessedGame>> = BTreeMap::new();
    for game in games {
        unique.entry(&game.id).or_default().push(game);
    }
    let mut usage: BTreeMap<String, PokemonUsage> = BTreeMap::new();
    let mut pairs: BTreeMap<[String; 2], LeadPair> = BTreeMap::new();
    let mut opponents: BTreeMap<String, OpponentPresence> = BTreeMap::new();
    let mut moves: BTreeMap<(String, String), MoveCount> = BTreeMap::new();
    for copies in unique.values() {
        let game = copies[0];
        report.coverage.duplicate_inputs += copies.len() as u32 - 1;
        if copies
            .iter()
            .any(|copy| copy.battle != game.battle || copy.imported_at != game.imported_at)
        {
            report.coverage.conflicting_inputs += 1;
            continue;
        }
        let battle = &game.battle;
        if battle.processor_version != PROCESSOR_VERSION {
            report.coverage.incompatible_processor += 1;
            continue;
        }
        let sides: Vec<_> = battle
            .participants
            .iter()
            .filter(|p| player_id(&p.name) == player_id(&filter.player))
            .map(|p| p.side)
            .collect();
        if sides.len() != 1 {
            report.coverage.missing_perspective += 1;
            continue;
        }
        let side = sides[0];
        let opponent = side.opponent();
        let preview = |side| {
            if side == Side::P1 {
                &battle.preview.p1
            } else {
                &battle.preview.p2
            }
        };
        let result = match (&battle.outcome, side) {
            (Outcome::P1Win, Side::P1) | (Outcome::P2Win, Side::P2) => GameResult::Win,
            (Outcome::P1Win, Side::P2) | (Outcome::P2Win, Side::P1) => GameResult::Loss,
            (Outcome::Draw, _) => GameResult::Draw,
            (Outcome::Unknown, _) => GameResult::Unknown,
        };
        let date = game.imported_at.get(..10);
        // A positive observed back is useful even if the full selection is unknown.
        // Unknown leads/identity cannot establish either role; previews never establish picks.
        let role_matches = |side: Side, back: bool, wanted: &Option<String>| {
            wanted.as_ref().is_none_or(|species| {
                let coverage = &battle.coverage[side.index()];
                let members = if back {
                    &coverage.backs
                } else {
                    &coverage.leads
                };
                coverage.identity_complete
                    && coverage.leads_known
                    && members.iter().any(|member| {
                        battle.roster.iter().any(|p| {
                            p.side == side
                                && p.member == *member
                                && p.identity_reliable
                                && p.species == *species
                        })
                    })
            })
        };
        if !battle.doubles
            || battle.format != filter.format
            || battle.generation != Some(filter.generation)
            || filter.result.is_some_and(|wanted| wanted != result)
            || filter
                .saved_from
                .as_deref()
                .is_some_and(|from| date.is_none_or(|date| date < from))
            || filter
                .saved_through
                .as_deref()
                .is_some_and(|through| date.is_none_or(|date| date > through))
            || filter
                .opponent_species
                .as_ref()
                .is_some_and(|species| !preview(opponent).contains(species))
            || !role_matches(side, false, &filter.own_lead)
            || !role_matches(side, true, &filter.own_back)
            || !role_matches(opponent, false, &filter.opponent_lead)
            || !role_matches(opponent, true, &filter.opponent_back)
        {
            report.coverage.filtered_out += 1;
            continue;
        }
        report.coverage.eligible_games += 1;
        report.games.push(game.id.clone());
        let participant = battle.participants.iter().find(|p| p.side == side);
        report.ratings.push(RecordedRating {
            game_id: game.id.clone(),
            saved_at: game.imported_at.clone(),
            rating: participant.and_then(|p| p.rating),
            location: participant.and_then(|p| p.rating_location.clone()),
        });
        report.record.add(result);
        let own = &battle.coverage[side.index()];
        let foe = &battle.coverage[opponent.index()];
        let own_preview: BTreeSet<_> = preview(side).iter().cloned().collect();
        let foe_preview: BTreeSet<_> = preview(opponent).iter().cloned().collect();
        let selected = |side| {
            battle
                .roster
                .iter()
                .filter(move |p| p.side == side && p.identity_reliable)
                .map(|p| p.species.clone())
                .collect::<BTreeSet<_>>()
        };
        let own_selected = selected(side);
        let foe_selected = selected(opponent);
        let lead_species: Vec<_> = own
            .leads
            .iter()
            .filter_map(|id| {
                battle
                    .roster
                    .iter()
                    .find(|p| p.side == side && p.member == *id && p.identity_reliable)
                    .map(|p| p.species.clone())
            })
            .collect();
        let own_leads = own.leads_known && own.identity_complete && lead_species.len() == 2;
        let own_selection = own.selection_known && own.identity_complete;
        let foe_selection = foe.selection_known && foe.identity_complete;
        report.coverage.own_preview += u32::from(own.preview_known);
        report.coverage.opponent_preview += u32::from(foe.preview_known);
        report.coverage.own_selection += u32::from(own_selection);
        report.coverage.opponent_selection += u32::from(foe_selection);
        report.coverage.own_leads += u32::from(own_leads);
        for species in &own_preview {
            let row = usage
                .entry(species.clone())
                .or_insert_with(|| PokemonUsage {
                    species: species.clone(),
                    selection: Rate::default(),
                    lead: Rate::default(),
                    selected_record: GameRecord::default(),
                    led_record: GameRecord::default(),
                });
            if own_selection && own.preview_known {
                let present = own_selected.contains(species);
                row.selection = Rate::new(
                    row.selection.numerator + u32::from(present),
                    row.selection.denominator + 1,
                );
                if present {
                    row.selected_record.add(result);
                }
            }
            if own_leads && own.preview_known {
                let led = lead_species.contains(species);
                row.lead = Rate::new(
                    row.lead.numerator + u32::from(led),
                    row.lead.denominator + 1,
                );
                if led {
                    row.led_record.add(result);
                }
            }
        }
        if own_leads {
            let mut key = [lead_species[0].clone(), lead_species[1].clone()];
            key.sort();
            let row = pairs.entry(key.clone()).or_insert_with(|| LeadPair {
                species: key,
                games: 0,
                record: GameRecord::default(),
            });
            row.games += 1;
            row.record.add(result);
        }
        for species in foe_preview.union(&foe_selected) {
            let row = opponents
                .entry(species.clone())
                .or_insert_with(|| OpponentPresence {
                    species: species.clone(),
                    preview_presence: Rate::default(),
                    observed_participations: 0,
                    participation: Rate::default(),
                    present_record: GameRecord::default(),
                    observed_record: GameRecord::default(),
                    meets_minimum: false,
                });
            if foe.preview_known && foe_preview.contains(species) {
                row.preview_presence.numerator += 1;
                row.present_record.add(result);
                if foe_selection {
                    row.participation = Rate::new(
                        row.participation.numerator + u32::from(foe_selected.contains(species)),
                        row.participation.denominator + 1,
                    );
                }
            }
            if foe_selected.contains(species) {
                row.observed_participations += 1;
                row.observed_record.add(result);
            }
            row.meets_minimum = row.present_record.wins
                + row.present_record.losses
                + row.present_record.draws
                + row.present_record.unknowns
                >= filter.minimum_matchup_games;
        }
        let mut game_moves = BTreeSet::new();
        for event in &battle.events {
            if let EventData::Move { actor, name, .. } = &event.data {
                if actor.side != side {
                    continue;
                }
                let pokemon = actor.member.and_then(|member| {
                    battle
                        .roster
                        .iter()
                        .find(|p| p.side == side && p.member == member && p.identity_reliable)
                });
                let Some(pokemon) = pokemon else {
                    report.coverage.unresolved_move_events += 1;
                    continue;
                };
                let key = (pokemon.species.clone(), name.clone());
                let row = moves.entry(key.clone()).or_insert_with(|| MoveCount {
                    species: pokemon.species.clone(),
                    name: name.clone(),
                    occurrences: 0,
                    games: 0,
                });
                row.occurrences += 1;
                if game_moves.insert(key) {
                    row.games += 1;
                }
            }
        }
        report.coverage.move_games += u32::from(!game_moves.is_empty());
    }
    for row in opponents.values_mut() {
        row.preview_presence = Rate::new(
            row.preview_presence.numerator,
            report.coverage.opponent_preview,
        );
    }
    report.pokemon = usage.into_values().collect();
    report.lead_pairs = pairs.into_values().collect();
    report.opponents = opponents.into_values().collect();
    report.moves = moves.into_values().collect();
    report
        .ratings
        .sort_by(|a, b| a.saved_at.cmp(&b.saved_at).then(a.game_id.cmp(&b.game_id)));
    Ok(report)
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
