use crate::*;

use vgc_core::{
    GameTeamLink, MAX_TEAM_BYTES, Side, TeamPage, TeamPreview, TeamRuleset, TeamSource,
    TeamSummary, TeamVersion, TeamVersionSummary, fingerprint,
};

pub(crate) fn valid_uuid(id: &str) -> Result<(), AppError> {
    uuid::Uuid::parse_str(id)
        .map(|_| ())
        .map_err(|_| error(ErrorCode::InvalidInput))
}

pub(crate) fn side_key(side: Side) -> &'static str {
    match side {
        Side::P1 => "p1",
        Side::P2 => "p2",
    }
}

fn page(offset: u32) -> Result<(), AppError> {
    if offset > 1_000_000 {
        Err(error(ErrorCode::LimitExceeded))
    } else {
        Ok(())
    }
}

pub(crate) fn now(db: &Connection) -> Result<String, AppError> {
    db.query_row("SELECT strftime('%Y-%m-%dT%H:%M:%fZ','now')", [], |r| {
        r.get(0)
    })
    .map_err(storage)
}

impl Library {
    /// Filter choices include retained teams even before an explicit game link.
    /// Archived teams remain useful for browsing historical evidence.
    pub fn team_filter_options(&self) -> Result<Vec<TeamSummary>, AppError> {
        let mut query=self.0.prepare("SELECT t.id,t.name,COUNT(v.id) FROM teams t JOIN team_versions v ON v.team_id=t.id GROUP BY t.id ORDER BY t.name,t.id LIMIT 1001").map_err(storage)?;
        let rows = query
            .query_map([], |r| {
                Ok(TeamSummary {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    versions: r.get(2)?,
                })
            })
            .map_err(storage)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(storage)?;
        if rows.len() > 1000 {
            return Err(error(ErrorCode::LimitExceeded));
        }
        Ok(rows)
    }
    pub fn linked_team_games(
        &self,
        team_id: &str,
    ) -> Result<Vec<vgc_core::LinkedTeamGame>, AppError> {
        valid_uuid(team_id)?;
        let exists: bool = self
            .0
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM teams WHERE id=?1)",
                [team_id],
                |r| r.get(0),
            )
            .map_err(storage)?;
        if !exists {
            return Err(error(ErrorCode::InvalidInput));
        }
        let mut query=self.0.prepare("SELECT e.game_id,e.side,json_extract(b.summary,'$.outcome'),json_extract(b.summary,'$.format'),COALESCE(json_extract(v.payload,'$.ruleset'),'standard'),json_extract(v.payload,'$.generation')
            FROM game_team_link_events e JOIN team_versions v ON v.id=e.version_id JOIN battles b ON b.id=e.game_id
            WHERE v.team_id=?1 AND e.sequence=(SELECT MAX(sequence) FROM game_team_link_events WHERE game_id=e.game_id AND side=e.side)
            AND NOT EXISTS(SELECT 1 FROM battle_aliases WHERE alias_id=b.id)
            ORDER BY e.game_id,e.side LIMIT 2001").map_err(storage)?;
        let rows = query
            .query_map([team_id], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, Option<String>>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, Option<u8>>(5)?,
                ))
            })
            .map_err(storage)?;
        let mut games = Vec::new();
        let mut bytes = 0usize;
        for row in rows {
            let (id, side, outcome, format, ruleset, generation) = row.map_err(storage)?;
            bytes += id.len()
                + side.len()
                + outcome.len()
                + format.as_ref().map_or(0, String::len)
                + ruleset.len();
            if bytes > MAX_PROCESSED_BYTES {
                return Err(error(ErrorCode::LimitExceeded));
            }
            if games.len() == 2000 {
                return Err(error(ErrorCode::LimitExceeded));
            }
            games.push(vgc_core::LinkedTeamGame {
                id,
                side: match side.as_str() {
                    "p1" => Side::P1,
                    "p2" => Side::P2,
                    _ => return Err(error(ErrorCode::Persistence)),
                },
                outcome: serde_json::from_value(serde_json::Value::String(outcome))
                    .map_err(storage)?,
                format,
                generation,
                ruleset: serde_json::from_value(serde_json::Value::String(ruleset))
                    .map_err(storage)?,
            });
        }
        Ok(games)
    }
    /// New logical identities are created only by an explicit save operation.
    /// Appending an unchanged submission reuses its prior immutable version.
    pub fn save_team_version(
        &mut self,
        team_id: Option<&str>,
        name: &str,
        preview: &TeamPreview,
        source: TeamSource,
    ) -> Result<TeamVersion, AppError> {
        if preview.text.len() > MAX_TEAM_BYTES
            || preview.members.len() > 6
            || !preview.saveable()
            || name.is_empty()
            || name.len() > 128
            || name.chars().any(char::is_control)
        {
            return Err(error(ErrorCode::InvalidInput));
        }
        if let Some(id) = team_id {
            valid_uuid(id)?;
        }
        let payload = serde_json::to_string(preview).map_err(storage)?;
        if payload.len() > MAX_TEAM_BYTES * 3 {
            return Err(error(ErrorCode::LimitExceeded));
        }
        // Context and explicit source bytes are part of version identity. Parser
        // upgrades cannot overwrite history. Acquisition type is provenance only.
        let key = if preview.ruleset == TeamRuleset::Standard {
            serde_json::to_string(&(&preview.text, &preview.generation, &preview.format))
        } else {
            serde_json::to_string(&(
                &preview.text,
                &preview.generation,
                &preview.format,
                &preview.ruleset,
            ))
        }
        .map_err(storage)?;
        let content_key = fingerprint(key.as_bytes());
        let source_hash = fingerprint(preview.text.as_bytes());
        let tx = self
            .0
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(storage)?;
        let team = match team_id {
            Some(id) => {
                if !tx
                    .query_row(
                        "SELECT EXISTS(SELECT 1 FROM teams WHERE id=?1 AND archived_at IS NULL)",
                        [id],
                        |r| r.get::<_, bool>(0),
                    )
                    .map_err(storage)?
                {
                    return Err(error(ErrorCode::InvalidInput));
                }
                id.to_string()
            }
            None => {
                let id = uuid::Uuid::new_v4().to_string();
                tx.execute(
                    "INSERT INTO teams(id,name) VALUES(?1,?2)",
                    params![id, name],
                )
                .map_err(storage)?;
                id
            }
        };
        let existing: Option<String> = tx
            .query_row(
                "SELECT id FROM team_versions WHERE team_id=?1 AND content_key=?2",
                params![team, content_key],
                |r| r.get(0),
            )
            .optional()
            .map_err(storage)?;
        let id = if let Some(id) = existing {
            id
        } else {
            let id = uuid::Uuid::new_v4().to_string();
            let number: u32 = tx
                .query_row(
                    "SELECT COALESCE(MAX(number),0)+1 FROM team_versions WHERE team_id=?1",
                    [&team],
                    |r| r.get(0),
                )
                .map_err(storage)?;
            let created_at = now(&tx)?;
            tx.execute("INSERT INTO team_versions(id,team_id,number,created_at,source,source_hash,content_key,payload) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
                params![id,team,number,created_at,match source {TeamSource::Manual=>"manual",TeamSource::Pokepaste=>"pokepaste",TeamSource::VrPastes=>"vr_pastes",TeamSource::ShowdownTeam=>"showdown_team"},source_hash,content_key,payload]).map_err(storage)?;
            id
        };
        tx.commit().map_err(storage)?;
        self.team_version(&id)
    }

    pub fn teams(&self, offset: u32) -> Result<Vec<TeamSummary>, AppError> {
        Ok(self.team_page(offset, 50)?.teams)
    }

    pub fn team_page(&self, offset: u32, page_size: u32) -> Result<TeamPage, AppError> {
        page(offset)?;
        if ![10, 25, 50].contains(&page_size) {
            return Err(error(ErrorCode::InvalidInput));
        }
        let mut q = self.0.prepare("SELECT id,name,(SELECT COUNT(*) FROM team_versions WHERE team_id=teams.id) FROM teams WHERE archived_at IS NULL ORDER BY rowid DESC LIMIT ?2 OFFSET ?1").map_err(storage)?;
        let mut teams = q
            .query_map(params![offset, page_size + 1], |r| {
                Ok(TeamSummary {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    versions: r.get(2)?,
                })
            })
            .map_err(storage)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(storage)?;
        let has_more = teams.len() > page_size as usize;
        teams.truncate(page_size as usize);
        Ok(TeamPage { teams, has_more })
    }

    /// Hide a logical team only. Immutable versions, sources and assertion
    /// history remain addressable through existing game links after restart.
    pub fn archive_team(&mut self, team_id: &str) -> Result<(), AppError> {
        valid_uuid(team_id)?;
        let tx = self
            .0
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(storage)?;
        let changed = tx
            .execute(
                "UPDATE teams SET archived_at=?2 WHERE id=?1 AND archived_at IS NULL",
                params![team_id, now(&tx)?],
            )
            .map_err(storage)?;
        if changed != 1 {
            return Err(error(ErrorCode::Conflict));
        }
        tx.commit().map_err(storage)
    }

    pub fn team_versions(
        &self,
        team_id: &str,
        offset: u32,
    ) -> Result<Vec<TeamVersionSummary>, AppError> {
        valid_uuid(team_id)?;
        page(offset)?;
        let mut q = self.0.prepare("SELECT id,team_id,number,created_at FROM team_versions WHERE team_id=?1 ORDER BY number DESC LIMIT 50 OFFSET ?2").map_err(storage)?;
        q.query_map(params![team_id, offset], |r| {
            Ok(TeamVersionSummary {
                id: r.get(0)?,
                team_id: r.get(1)?,
                number: r.get(2)?,
                created_at: r.get(3)?,
            })
        })
        .map_err(storage)?
        .map(|r| r.map_err(storage))
        .collect()
    }

    pub fn team_version(&self, id: &str) -> Result<TeamVersion, AppError> {
        valid_uuid(id)?;
        self.0.query_row("SELECT id,team_id,number,created_at,source,source_hash,payload FROM team_versions WHERE id=?1", [id], |r| {
            let payload: String = r.get(6)?;
            if payload.len() > MAX_TEAM_BYTES * 3 { return Err(rusqlite::Error::InvalidQuery); }
            let preview: TeamPreview = serde_json::from_str(&payload).map_err(|_| rusqlite::Error::InvalidQuery)?;
            let source_hash: String = r.get(5)?;
            if fingerprint(preview.text.as_bytes()) != source_hash { return Err(rusqlite::Error::InvalidQuery); }
            let source=match r.get::<_,String>(4)?.as_str() {"manual"=>TeamSource::Manual,"pokepaste"=>TeamSource::Pokepaste,"vr_pastes"=>TeamSource::VrPastes,"showdown_team"=>TeamSource::ShowdownTeam,_=>return Err(rusqlite::Error::InvalidQuery)};
            Ok(TeamVersion {id:r.get(0)?,team_id:r.get(1)?,team_name:String::new(),number:r.get(2)?,created_at:r.get(3)?,source,source_hash,preview})
        }).map_err(storage).and_then(|mut version| {
            version.team_name = self.0.query_row("SELECT name FROM teams WHERE id=?1", [&version.team_id], |r| r.get(0)).map_err(storage)?;
            Ok(version)
        })
    }

    pub fn team_player(&self) -> Result<String, AppError> {
        self.0
            .query_row(
                "SELECT player FROM team_player_preference WHERE singleton=1",
                [],
                |r| r.get(0),
            )
            .map_err(storage)
    }
    pub fn set_team_player(&self, player: &str) -> Result<(), AppError> {
        if player.len() > 128
            || player.chars().any(char::is_control)
            || (!player.is_empty() && !player.chars().any(|c| c.is_ascii_alphanumeric()))
        {
            return Err(error(ErrorCode::InvalidInput));
        }
        self.0
            .execute(
                "UPDATE team_player_preference SET player=?1 WHERE singleton=1",
                [player],
            )
            .map_err(storage)?;
        Ok(())
    }

    pub fn game_team_links(&self, game_id: &str) -> Result<Vec<GameTeamLink>, AppError> {
        valid_uuid(game_id)?;
        let canonical = self.source(game_id)?.id;
        let mut q = self.0.prepare("SELECT game_id,side,version_id,linked_at FROM game_team_link_events e WHERE game_id=?1 AND version_id IS NOT NULL AND sequence=(SELECT MAX(sequence) FROM game_team_link_events WHERE game_id=e.game_id AND side=e.side) ORDER BY side").map_err(storage)?;
        q.query_map([canonical], |r| {
            Ok(GameTeamLink {
                game_id: r.get(0)?,
                side: if r.get::<_, String>(1)? == "p1" {
                    Side::P1
                } else {
                    Side::P2
                },
                version_id: r.get(2)?,
                linked_at: r.get(3)?,
            })
        })
        .map_err(storage)?
        .map(|r| r.map_err(storage))
        .collect()
    }

    /// Compare-and-set prevents a stale form from replacing a newer assertion.
    /// Relinking/unlinking records another assertion; history is append-only.
    pub fn link_team_version(
        &mut self,
        game_id: &str,
        side: Side,
        version_id: Option<&str>,
        expected: Option<&str>,
    ) -> Result<Vec<GameTeamLink>, AppError> {
        valid_uuid(game_id)?;
        if let Some(id) = version_id {
            valid_uuid(id)?;
        }
        if let Some(id) = expected {
            valid_uuid(id)?;
        }
        let tx = self
            .0
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(storage)?;
        let canonical: String = tx.query_row("SELECT id FROM battles WHERE id=COALESCE((SELECT canonical_id FROM battle_aliases WHERE alias_id=?1),?1)", [game_id], |r| r.get(0)).map_err(storage)?;
        let current: Option<String> = tx.query_row("SELECT version_id FROM game_team_link_events WHERE game_id=?1 AND side=?2 ORDER BY sequence DESC LIMIT 1", params![canonical,side_key(side)], |r| r.get(0)).optional().map_err(storage)?.flatten();
        if current.as_deref() != expected {
            return Err(error(ErrorCode::Conflict));
        }
        if current.as_deref() != version_id {
            if let Some(id) = version_id {
                let active: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM team_versions v JOIN teams t ON t.id=v.team_id WHERE v.id=?1 AND t.archived_at IS NULL)", [id], |r| r.get(0)).map_err(storage)?;
                if !active {
                    return Err(error(ErrorCode::Conflict));
                }
            }
            tx.execute("INSERT INTO game_team_link_events(requested_game_id,game_id,side,version_id,linked_at,provenance) VALUES(?1,?2,?3,?4,?5,'explicit_user_selection')", params![game_id,canonical,side_key(side),version_id,now(&tx)?]).map_err(storage)?;
        }
        tx.commit().map_err(storage)?;
        self.game_team_links(&canonical)
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
