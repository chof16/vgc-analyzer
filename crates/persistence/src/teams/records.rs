use crate::*;
use vgc_core::{
    ObservedTeamGame, SavedTeamRoster, Side, TeamPreview, TeamRecordPopulation, TeamSideAssertion,
};

impl Library {
    /// Cheap change token for native readers, including captures saved by another
    /// app instance. Counts/sequences observe immutable rows and explicit revisions.
    pub fn team_record_revision(&self) -> Result<[i64; 7], AppError> {
        self.0.query_row("SELECT (SELECT COUNT(*) FROM battles),(SELECT COUNT(*) FROM battle_aliases),
            (SELECT COUNT(*) FROM team_versions),(SELECT COALESCE(MAX(sequence),0) FROM game_team_link_events),
            (SELECT COALESCE(MAX(sequence),0) FROM manual_set_history),
            (SELECT COUNT(*) FROM normalized_battles WHERE processor_version=?1),
            (SELECT revision FROM auto_set_settings WHERE singleton=1)",[PROCESSOR_VERSION],|r|
            Ok([r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?,r.get(6)?])).map_err(storage)
    }
    /// Read one consistent, bounded snapshot. Attribution policy lives in
    /// analytics; no inferred version assertions are written to the database.
    pub fn team_record_population(&self, team_id: &str) -> Result<TeamRecordPopulation, AppError> {
        let tx = self.0.unchecked_transaction().map_err(storage)?;
        let mut population = TeamRecordPopulation {
            player: tx
                .query_row(
                    "SELECT player FROM auto_set_settings WHERE singleton=1",
                    [],
                    |r| r.get(0),
                )
                .map_err(storage)?,
            explicit: self.linked_team_games(team_id)?,
            ..Default::default()
        };
        let mut bytes = 0usize;
        {
            let mut query=tx.prepare("SELECT team_id,CASE WHEN length(CAST(payload AS BLOB))<=?1 THEN payload ELSE NULL END FROM team_versions ORDER BY id LIMIT 1001").map_err(storage)?;
            let rows = query
                .query_map([vgc_core::MAX_TEAM_BYTES as u32 * 4], |r| {
                    Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?))
                })
                .map_err(storage)?;
            for row in rows {
                let (team_id, payload) = row.map_err(storage)?;
                let payload = payload.ok_or_else(|| error(ErrorCode::LimitExceeded))?;
                bytes += payload.len();
                if population.rosters.len() == 1000 || bytes > MAX_PROCESSED_BYTES {
                    return Err(error(ErrorCode::LimitExceeded));
                }
                let preview: TeamPreview = serde_json::from_str(&payload).map_err(storage)?;
                population.rosters.push(SavedTeamRoster {
                    team_id,
                    generation: preview.generation,
                    format: preview.format,
                    species: preview
                        .members
                        .into_iter()
                        .map(|m| m.species.and_then(|s| s.id))
                        .collect(),
                });
            }
        }
        {
            let mut query=tx.prepare("SELECT CASE WHEN length(CAST(b.summary AS BLOB))<=?1 THEN b.summary ELSE NULL END,
                json_extract(n.payload,'$.generation'),g.own_side FROM battles b
                LEFT JOIN normalized_battles n ON n.battle_id=b.id AND n.source_hash=b.content_hash AND n.processor_version=?2
                LEFT JOIN manual_games g ON g.canonical_id=b.id
                WHERE NOT EXISTS(SELECT 1 FROM battle_aliases WHERE alias_id=b.id) ORDER BY b.id LIMIT 10001").map_err(storage)?;
            let rows = query
                .query_map(
                    params![vgc_core::MAX_BYTES as u32, PROCESSOR_VERSION],
                    |r| {
                        Ok((
                            r.get::<_, Option<String>>(0)?,
                            r.get::<_, Option<u8>>(1)?,
                            r.get::<_, Option<String>>(2)?,
                        ))
                    },
                )
                .map_err(storage)?;
            for row in rows {
                let (payload, generation, side) = row.map_err(storage)?;
                let payload = payload.ok_or_else(|| error(ErrorCode::LimitExceeded))?;
                bytes += payload.len();
                if population.games.len() == 10000 || bytes > MAX_PROCESSED_BYTES {
                    return Err(error(ErrorCode::LimitExceeded));
                }
                let own_side = side
                    .as_deref()
                    .map(|s| match s {
                        "p1" => Ok(Side::P1),
                        "p2" => Ok(Side::P2),
                        _ => Err(error(ErrorCode::Persistence)),
                    })
                    .transpose()?;
                population.games.push(ObservedTeamGame {
                    summary: serde_json::from_str(&payload).map_err(storage)?,
                    generation,
                    own_side,
                });
            }
        }
        {
            let mut query=tx.prepare("SELECT g.id,v.team_id,g.canonical_id,g.own_side,g.details,s.details,
                json_extract(v.payload,'$.ruleset'),json_extract(v.payload,'$.generation'),json_extract(v.payload,'$.format')
                FROM manual_games g JOIN manual_sets s ON s.id=g.set_id
                LEFT JOIN team_versions v ON v.id=g.version_id
                WHERE g.canonical_id IS NOT NULL OR v.team_id=?1 ORDER BY g.id LIMIT 10001").map_err(storage)?;
            let rows = query
                .query_map([team_id], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, Option<String>>(1)?,
                        r.get::<_, Option<String>>(2)?,
                        r.get::<_, Option<String>>(3)?,
                        r.get::<_, String>(4)?,
                        r.get::<_, String>(5)?,
                        r.get::<_, Option<String>>(6)?,
                        r.get::<_, Option<u8>>(7)?,
                        r.get::<_, Option<String>>(8)?,
                    ))
                })
                .map_err(storage)?;
            for row in rows {
                let (id, team_id, replay_id, side, game, set, ruleset, generation, format) =
                    row.map_err(storage)?;
                bytes += game.len() + set.len();
                if population.manual.len() == 10000
                    || bytes > MAX_PROCESSED_BYTES
                    || game.len() > 16384
                    || set.len() > 16384
                {
                    return Err(error(ErrorCode::LimitExceeded));
                }
                let game: vgc_core::ManualGameDetails =
                    serde_json::from_str(&game).map_err(storage)?;
                let set: vgc_core::SetDetails = serde_json::from_str(&set).map_err(storage)?;
                population.manual.push(vgc_core::ManualTeamGame {
                    id,
                    team_id,
                    replay_id,
                    own_side: match side.as_deref() {
                        Some("p1") => Some(Side::P1),
                        Some("p2") => Some(Side::P2),
                        None => None,
                        _ => return Err(error(ErrorCode::Persistence)),
                    },
                    reported: game.reported,
                    set_bye: set.reported == vgc_core::ReportedResult::Bye,
                    ruleset: match ruleset.as_deref() {
                        Some("standard") => Some(vgc_core::TeamRuleset::Standard),
                        Some("champions") => Some(vgc_core::TeamRuleset::Champions),
                        None => None,
                        _ => return Err(error(ErrorCode::Persistence)),
                    },
                    generation,
                    format,
                });
            }
        }
        {
            let mut query=tx.prepare("SELECT e.game_id,e.side,v.team_id FROM game_team_link_events e
                LEFT JOIN team_versions v ON v.id=e.version_id
                WHERE e.sequence=(SELECT MAX(sequence) FROM game_team_link_events WHERE game_id=e.game_id AND side=e.side)
                AND NOT EXISTS(SELECT 1 FROM battle_aliases WHERE alias_id=e.game_id) ORDER BY e.game_id,e.side LIMIT 20001").map_err(storage)?;
            let rows = query
                .query_map([], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, Option<String>>(2)?,
                    ))
                })
                .map_err(storage)?;
            for row in rows {
                let (game_id, side, team_id) = row.map_err(storage)?;
                if population.assertions.len() == 20000 {
                    return Err(error(ErrorCode::LimitExceeded));
                }
                population.assertions.push(TeamSideAssertion {
                    game_id,
                    side: match side.as_str() {
                        "p1" => Side::P1,
                        "p2" => Side::P2,
                        _ => return Err(error(ErrorCode::Persistence)),
                    },
                    team_id,
                });
            }
        }
        tx.commit().map_err(storage)?;
        Ok(population)
    }
}
