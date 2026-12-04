use crate::*;

use vgc_core::{
    MAX_SET_POPULATION, ManualGame, ManualGameDetails, ManualReplayLink, ManualSet,
    ManualSetFilter, ManualSetOptions, ManualSetPage, SetDetails, Side, set_error,
};

fn conflict(message: &str) -> AppError {
    set_error(ErrorCode::Conflict, message)
}

fn missing() -> AppError {
    set_error(
        ErrorCode::InvalidInput,
        "The selected manual set, game or replay no longer exists. Reload and select it again.",
    )
}

fn id(value: &str) -> Result<(), AppError> {
    teams::valid_uuid(value)
}

fn encoded<T: serde::Serialize>(value: &T) -> Result<String, AppError> {
    serde_json::to_string(value).map_err(storage)
}

fn decoded<T: serde::de::DeserializeOwned>(value: &str, cap: usize) -> Result<T, AppError> {
    if value.len() > cap {
        return Err(error(ErrorCode::LimitExceeded));
    }
    serde_json::from_str(value).map_err(storage)
}

pub(crate) fn read_set(db: &Connection, set_id: &str) -> Result<ManualSet, AppError> {
    id(set_id)?;
    let row: (u32, String, String, String) = db
        .query_row(
            "SELECT revision,created_at,updated_at,details FROM manual_sets WHERE id=?1",
            [set_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()
        .map_err(storage)?
        .ok_or_else(missing)?;
    let details: SetDetails = decoded(&row.3, 16384)?;
    details.validate()?;
    let mut query = db.prepare("SELECT id,details,canonical_id,requested_id,own_side,linked_at FROM manual_games WHERE set_id=?1 ORDER BY number LIMIT 100").map_err(storage)?;
    let rows = query
        .query_map([set_id], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, Option<String>>(2)?,
                r.get::<_, Option<String>>(3)?,
                r.get::<_, Option<String>>(4)?,
                r.get::<_, Option<String>>(5)?,
            ))
        })
        .map_err(storage)?;
    let mut games = Vec::new();
    for item in rows {
        let (game_id, payload, canonical, requested, side, linked_at) = item.map_err(storage)?;
        let game_details: ManualGameDetails = decoded(&payload, 16384)?;
        game_details.validate()?;
        let replay = if let Some(canonical_id) = canonical {
            let (summary, source_hash): (String, String) = db
                .query_row(
                    "SELECT summary,content_hash FROM battles WHERE id=?1",
                    [&canonical_id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .map_err(storage)?;
            let summary: BattleSummary = decoded(&summary, vgc_core::MAX_BYTES)?;
            Some(ManualReplayLink {
                canonical_id,
                requested_id: requested.ok_or_else(missing)?,
                own_side: match side.as_deref() {
                    Some("p1") => Side::P1,
                    Some("p2") => Side::P2,
                    _ => return Err(error(ErrorCode::Persistence)),
                },
                linked_at: linked_at.ok_or_else(missing)?,
                source_hash,
                p1: summary.p1,
                p2: summary.p2,
                observed: summary.outcome,
            })
        } else {
            None
        };
        games.push(ManualGame {
            id: game_id,
            details: game_details,
            replay,
        });
    }
    if games.len() > 99 {
        return Err(error(ErrorCode::LimitExceeded));
    }
    Ok(ManualSet {
        id: set_id.into(),
        revision: row.0,
        created_at: row.1,
        updated_at: row.2,
        details,
        games,
        capture: sets::automatic::origin(db, set_id)?,
    })
}

pub(crate) fn check_revision(db: &Connection, set_id: &str, expected: u32) -> Result<(), AppError> {
    id(set_id)?;
    let revision: u32 = db
        .query_row(
            "SELECT revision FROM manual_sets WHERE id=?1",
            [set_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(storage)?
        .ok_or_else(missing)?;
    if revision != expected {
        return Err(conflict(
            "This set changed. Reload it before saving your edits.",
        ));
    }
    Ok(())
}

pub(crate) fn record(
    db: &Connection,
    set_id: &str,
    action: &str,
    advance: bool,
) -> Result<ManualSet, AppError> {
    if advance {
        db.execute(
            "UPDATE manual_sets SET revision=revision+1,updated_at=?2 WHERE id=?1",
            params![set_id, teams::now(db)?],
        )
        .map_err(storage)?;
    }
    let saved = read_set(db, set_id)?;
    db.execute(
        "INSERT INTO manual_set_history(set_id,revision,at,action,snapshot) VALUES(?1,?2,?3,?4,?5)",
        params![
            set_id,
            saved.revision,
            saved.updated_at,
            action,
            encoded(&saved)?
        ],
    )
    .map_err(storage)?;
    Ok(saved)
}

fn check_version(
    db: &Connection,
    next: Option<&str>,
    previous: Option<&str>,
) -> Result<(), AppError> {
    if next == previous {
        return Ok(());
    }
    if let Some(version) = next {
        id(version)?;
        let active: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM team_versions v JOIN teams t ON t.id=v.team_id WHERE v.id=?1 AND t.archived_at IS NULL)", [version], |r| r.get(0)).map_err(storage)?;
        if !active {
            return Err(conflict(
                "Select an active saved team version. Existing archived assignments may be retained.",
            ));
        }
    }
    Ok(())
}

pub(crate) fn check_replay_context(
    db: &Connection,
    details: &SetDetails,
    canonical: &str,
) -> Result<(), AppError> {
    let summary: String = db
        .query_row(
            "SELECT summary FROM battles WHERE id=?1",
            [canonical],
            |r| r.get(0),
        )
        .map_err(storage)?;
    let summary: BattleSummary = decoded(&summary, vgc_core::MAX_BYTES)?;
    if matches!((&details.format,&summary.format),(Some(a),Some(b)) if !vgc_core::manual_formats_compatible(a,b))
    {
        return Err(conflict(
            "This replay's recorded format differs from the set. Review the explicit set context before attaching.",
        ));
    }
    let generation: Option<u8> = db.query_row("SELECT json_extract(payload,'$.generation') FROM normalized_battles n JOIN battles b ON b.id=n.battle_id WHERE b.id=?1 AND n.source_hash=b.content_hash AND n.processor_version=?2",params![canonical,vgc_core::PROCESSOR_VERSION],|r|r.get(0)).optional().map_err(storage)?.flatten();
    if matches!((details.generation,generation),(Some(a),Some(b)) if a != b) {
        return Err(conflict(
            "This replay's observed generation differs from the set. Review its context before attaching.",
        ));
    }
    Ok(())
}

fn filter_games(games: &[String]) -> Result<String, AppError> {
    if games.len() > 1000 || games.iter().any(|id| uuid::Uuid::parse_str(id).is_err()) {
        return Err(error(ErrorCode::LimitExceeded));
    }
    encoded(&games)
}

const FILTER:&str="
 (?1 IS NULL OR EXISTS(
    SELECT 1 FROM manual_games g JOIN team_versions v ON v.id=g.version_id
    WHERE g.set_id=s.id AND g.canonical_id IS NULL AND v.team_id=?1
    UNION ALL
    SELECT 1 FROM manual_games g JOIN game_team_link_events e ON e.game_id=g.canonical_id AND e.side=g.own_side
    JOIN team_versions v ON v.id=e.version_id
    WHERE g.set_id=s.id AND v.team_id=?1 AND e.sequence=(SELECT MAX(sequence) FROM game_team_link_events WHERE game_id=e.game_id AND side=e.side)
 ) OR EXISTS(SELECT 1 FROM manual_games g WHERE g.set_id=s.id AND g.canonical_id IN(SELECT value FROM json_each(?6))))
 AND (?2 IS NULL OR json_extract(s.details,'$.event')=?2)
 AND (?3 IS NULL OR json_extract(s.details,'$.played_date')>=?3)
 AND (?4 IS NULL OR json_extract(s.details,'$.played_date')<=?4)
 AND (?5 IS NULL OR json_extract(s.details,'$.format')=?5 OR EXISTS(
    SELECT 1 FROM manual_games g JOIN battles b ON b.id=g.canonical_id WHERE g.set_id=s.id AND json_extract(b.summary,'$.format')=?5))
";

impl Library {
    pub fn manual_replay_tabs(
        &self,
        replay_id: &str,
    ) -> Result<Option<vgc_core::ManualReplayTabs>, AppError> {
        id(replay_id)?;
        let tx = self.0.unchecked_transaction().map_err(storage)?;
        let set_id:Option<String>=tx.query_row("SELECT set_id FROM manual_games WHERE canonical_id=COALESCE((SELECT canonical_id FROM battle_aliases WHERE alias_id=?1),?1)",[replay_id],|r|r.get(0)).optional().map_err(storage)?;
        let Some(set_id) = set_id else {
            return Ok(None);
        };
        let set = read_set(&tx, &set_id)?;
        let tabs = vgc_core::ManualReplayTabs {
            set_id,
            best_of: set.details.best_of,
            games: set
                .games
                .into_iter()
                .map(|g| vgc_core::ManualReplayGame {
                    number: g.details.number,
                    replay_id: g.replay.map(|r| r.canonical_id),
                })
                .collect(),
        };
        tx.commit().map_err(storage)?;
        Ok(Some(tabs))
    }
    /// Summary-only lookup; browsing previews never loads a raw replay log.
    pub fn manual_replay_summary(&self, id: &str) -> Result<BattleSummary, AppError> {
        teams::valid_uuid(id)?;
        let payload:String=self.0.query_row("SELECT summary FROM battles WHERE id=COALESCE((SELECT canonical_id FROM battle_aliases WHERE alias_id=?1),?1)",[id],|r|r.get(0)).optional().map_err(storage)?.ok_or_else(missing)?;
        decoded(&payload, vgc_core::MAX_BYTES)
    }
    pub fn manual_set_options(&self) -> Result<ManualSetOptions, AppError> {
        let tournaments=self.0.prepare("SELECT DISTINCT json_extract(details,'$.event') FROM manual_sets WHERE json_extract(details,'$.event') IS NOT NULL ORDER BY 1 LIMIT 1001").map_err(storage)?
            .query_map([],|r|r.get::<_,String>(0)).map_err(storage)?.collect::<Result<Vec<_>,_>>().map_err(storage)?;
        let teams = self.team_filter_options()?;
        let formats=self.0.prepare("SELECT json_extract(details,'$.format') AS format FROM manual_sets WHERE format IS NOT NULL
            UNION SELECT json_extract(b.summary,'$.format') AS format FROM manual_games g JOIN battles b ON b.id=g.canonical_id WHERE format IS NOT NULL ORDER BY 1 LIMIT 1001").map_err(storage)?
            .query_map([],|r|r.get::<_,String>(0)).map_err(storage)?.collect::<Result<Vec<_>,_>>().map_err(storage)?;
        if tournaments.len() > 1000 || formats.len() > 1000 {
            return Err(error(ErrorCode::LimitExceeded));
        }
        Ok(ManualSetOptions {
            teams,
            tournaments,
            formats,
        })
    }
    pub fn manual_set(&self, set_id: &str) -> Result<ManualSet, AppError> {
        let tx = self.0.unchecked_transaction().map_err(storage)?;
        let value = read_set(&tx, set_id)?;
        tx.commit().map_err(storage)?;
        Ok(value)
    }

    pub fn manual_set_page(&mut self, offset: u32) -> Result<ManualSetPage, AppError> {
        self.manual_set_page_filtered(offset, 10, &ManualSetFilter::default())
    }
    pub fn manual_set_page_filtered(
        &mut self,
        offset: u32,
        page_size: u32,
        filter: &ManualSetFilter,
    ) -> Result<ManualSetPage, AppError> {
        self.manual_set_page_with_team_games(offset, page_size, filter, &[])
    }
    pub fn manual_set_page_with_team_games(
        &mut self,
        offset: u32,
        page_size: u32,
        filter: &ManualSetFilter,
        automatic_games: &[String],
    ) -> Result<ManualSetPage, AppError> {
        let automatic_games = filter_games(automatic_games)?;
        filter.validate()?;
        if ![10, 25, 50].contains(&page_size) {
            return Err(error(ErrorCode::InvalidInput));
        }
        if offset > 1_000_000 {
            return Err(error(ErrorCode::LimitExceeded));
        }
        let tx = self.0.transaction().map_err(storage)?;
        let mut ids = tx.prepare(&format!("SELECT s.id FROM manual_sets s WHERE {FILTER} ORDER BY s.created_at DESC,s.id LIMIT ?7 OFFSET ?8")).map_err(storage)?
            .query_map(params![filter.team_id,filter.tournament,filter.played_from,filter.played_through,filter.format,automatic_games,page_size+1,offset], |r| r.get::<_,String>(0)).map_err(storage)?.collect::<Result<Vec<_>,_>>().map_err(storage)?;
        let has_more = ids.len() > page_size as usize;
        ids.truncate(page_size as usize);
        let sets = ids
            .iter()
            .map(|id| read_set(&tx, id))
            .collect::<Result<_, _>>()?;
        tx.commit().map_err(storage)?;
        Ok(ManualSetPage { sets, has_more })
    }

    /// Full bounded population; never substitutes the visible page for a report.
    pub fn manual_set_population(&mut self) -> Result<Vec<ManualSet>, AppError> {
        self.manual_set_population_filtered(&ManualSetFilter::default())
    }
    pub fn manual_set_population_filtered(
        &mut self,
        filter: &ManualSetFilter,
    ) -> Result<Vec<ManualSet>, AppError> {
        self.manual_set_population_with_team_games(filter, &[])
    }
    pub fn manual_set_population_with_team_games(
        &mut self,
        filter: &ManualSetFilter,
        automatic_games: &[String],
    ) -> Result<Vec<ManualSet>, AppError> {
        let automatic_games = filter_games(automatic_games)?;
        filter.validate()?;
        let tx = self.0.transaction().map_err(storage)?;
        let ids = tx
            .prepare(&format!(
                "SELECT s.id FROM manual_sets s WHERE {FILTER} ORDER BY s.id LIMIT 1001"
            ))
            .map_err(storage)?
            .query_map(
                params![
                    filter.team_id,
                    filter.tournament,
                    filter.played_from,
                    filter.played_through,
                    filter.format,
                    automatic_games
                ],
                |r| r.get::<_, String>(0),
            )
            .map_err(storage)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(storage)?;
        if ids.len() > MAX_SET_POPULATION {
            return Err(set_error(
                ErrorCode::LimitExceeded,
                "Set reports support at most 1000 explicit sets. No partial total was calculated.",
            ));
        }
        let mut sets = Vec::new();
        let mut bytes = 0;
        for set_id in ids {
            let value = read_set(&tx, &set_id)?;
            bytes += encoded(&value)?.len();
            if bytes > vgc_core::MAX_PROCESSED_BYTES {
                return Err(error(ErrorCode::LimitExceeded));
            }
            sets.push(value);
        }
        tx.commit().map_err(storage)?;
        Ok(sets)
    }

    pub fn create_manual_set(
        &mut self,
        set_id: &str,
        details: &SetDetails,
    ) -> Result<ManualSet, AppError> {
        id(set_id)?;
        details.validate()?;
        let tx = self
            .0
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(storage)?;
        let exists: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM manual_sets WHERE id=?1)",
                [set_id],
                |r| r.get(0),
            )
            .map_err(storage)?;
        if exists {
            let existing = read_set(&tx, set_id)?;
            if existing.details != *details {
                return Err(conflict(
                    "That set identity was already saved with different details. Reload it.",
                ));
            }
            return Ok(existing);
        }
        let now = teams::now(&tx)?;
        tx.execute(
            "INSERT INTO manual_sets VALUES(?1,1,?2,?2,?3)",
            params![set_id, now, encoded(details)?],
        )
        .map_err(storage)?;
        notes::initial_set_note(&tx, set_id, &details.notes)?;
        let saved = record(&tx, set_id, "create_set", false)?;
        tx.commit().map_err(storage)?;
        Ok(saved)
    }

    pub fn update_manual_set(
        &mut self,
        set_id: &str,
        expected: u32,
        details: &SetDetails,
    ) -> Result<ManualSet, AppError> {
        details.validate()?;
        let tx = self
            .0
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(storage)?;
        check_revision(&tx, set_id, expected)?;
        if read_set(&tx, set_id)?.details.best_of != details.best_of {
            sets::automatic::pause(&tx, set_id)?;
        }
        for game in read_set(&tx, set_id)?.games {
            if let Some(link) = game.replay {
                check_replay_context(&tx, details, &link.canonical_id)?;
            }
        }
        tx.execute(
            "UPDATE manual_sets SET details=?2 WHERE id=?1",
            params![set_id, encoded(details)?],
        )
        .map_err(storage)?;
        let saved = record(&tx, set_id, "edit_set", true)?;
        tx.commit().map_err(storage)?;
        Ok(saved)
    }

    pub fn save_manual_game(
        &mut self,
        set_id: &str,
        expected: u32,
        game_id: &str,
        details: &ManualGameDetails,
    ) -> Result<ManualSet, AppError> {
        id(game_id)?;
        details.validate()?;
        let tx = self
            .0
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(storage)?;
        check_revision(&tx, set_id, expected)?;
        let current = read_set(&tx, set_id)?;
        let old = current.games.iter().find(|g| g.id == game_id);
        if old.is_none_or(|g| g.details.number != details.number) {
            sets::automatic::pause(&tx, set_id)?;
        }
        let elsewhere: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM manual_games WHERE id=?1 AND set_id<>?2)",
                params![game_id, set_id],
                |r| r.get(0),
            )
            .map_err(storage)?;
        if elsewhere {
            return Err(conflict("That manual game belongs to another set."));
        }
        if current
            .games
            .iter()
            .any(|g| g.id != game_id && g.details.number == details.number)
        {
            return Err(conflict(
                "That game number is already in this set. Edit its row or choose an unused number.",
            ));
        }
        check_version(
            &tx,
            details.version_id.as_deref(),
            old.and_then(|g| g.details.version_id.as_deref()),
        )?;
        // A linked game's version is maintained through the existing replay team-link workflow.
        if old.is_some_and(|g| g.replay.is_some() && g.details.version_id != details.version_id) {
            return Err(conflict(
                "Edit team assignments from the linked replay. Detach it before changing this manual assignment.",
            ));
        }
        tx.execute("INSERT INTO manual_games(id,set_id,number,details,version_id) VALUES(?1,?2,?3,?4,?5) ON CONFLICT(id) DO UPDATE SET number=excluded.number,details=excluded.details,version_id=excluded.version_id",
            params![game_id,set_id,details.number,encoded(details)?,details.version_id]).map_err(storage)?;
        let saved = record(&tx, set_id, "save_game", true)?;
        tx.commit().map_err(storage)?;
        Ok(saved)
    }

    /// One canonical replay may represent only one manual game, regardless of acquisition alias.
    /// Compare-and-set plus an immediate transaction make attachment and version assertion atomic.
    pub fn reconcile_manual_game(
        &mut self,
        set_id: &str,
        expected: u32,
        game_id: &str,
        replay_id: Option<&str>,
        own_side: Side,
    ) -> Result<ManualSet, AppError> {
        id(game_id)?;
        if let Some(replay) = replay_id {
            id(replay)?;
        }
        let tx = self
            .0
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(storage)?;
        let current = read_set(&tx, set_id)?;
        let game = current
            .games
            .iter()
            .find(|g| g.id == game_id)
            .ok_or_else(missing)?;
        let canonical = replay_id.map(|replay| tx.query_row("SELECT id FROM battles WHERE id=COALESCE((SELECT canonical_id FROM battle_aliases WHERE alias_id=?1),?1)", [replay], |r| r.get::<_,String>(0)).optional().map_err(storage)?.ok_or_else(missing)).transpose()?;
        // Exact repeats (including aliases) remain idempotent even after a revision bump.
        if game.replay.as_ref().map(|r| (&r.canonical_id, r.own_side))
            == canonical.as_ref().map(|id| (id, own_side))
        {
            return Ok(current);
        }
        check_revision(&tx, set_id, expected)?;
        if game.replay.is_some() && canonical.is_some() {
            return Err(conflict(
                "This manual game already has a replay. Detach it explicitly before attaching another.",
            ));
        }
        sets::automatic::pause(&tx, set_id)?;
        if let Some(canonical) = &canonical {
            check_replay_context(&tx, &current.details, canonical)?;
            let used: bool = tx
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM manual_games WHERE canonical_id=?1 AND id<>?2)",
                    params![canonical, game_id],
                    |r| r.get(0),
                )
                .map_err(storage)?;
            if used {
                return Err(conflict(
                    "This replay is already attached to another manual game. Open that set or detach it there first.",
                ));
            }
            if let Some(version) = &game.details.version_id {
                let selected: Option<String> = tx.query_row("SELECT version_id FROM game_team_link_events WHERE game_id=?1 AND side=?2 ORDER BY sequence DESC LIMIT 1",params![canonical,teams::side_key(own_side)],|r|r.get(0)).optional().map_err(storage)?.flatten();
                if selected.as_ref().is_some_and(|id| id != version) {
                    return Err(conflict(
                        "The replay already has a different submitted team version on this side. Review its team links before attaching.",
                    ));
                }
                if selected.is_none() {
                    check_version(&tx, Some(version), None)?;
                    tx.execute("INSERT INTO game_team_link_events(requested_game_id,game_id,side,version_id,linked_at,provenance) VALUES(?1,?2,?3,?4,?5,'explicit_user_selection')",params![replay_id,canonical,teams::side_key(own_side),version,teams::now(&tx)?]).map_err(storage)?;
                }
            }
        }
        let linked_at = canonical.as_ref().map(|_| teams::now(&tx)).transpose()?;
        tx.execute("UPDATE manual_games SET canonical_id=?2,requested_id=?3,own_side=?4,linked_at=?5 WHERE id=?1",params![game_id,canonical,replay_id,canonical.as_ref().map(|_|teams::side_key(own_side)),linked_at]).map_err(storage)?;
        let saved = record(
            &tx,
            set_id,
            if replay_id.is_some() {
                "attach_replay"
            } else {
                "detach_replay"
            },
            true,
        )?;
        tx.commit().map_err(storage)?;
        Ok(saved)
    }

    pub fn remove_manual_game(
        &mut self,
        set_id: &str,
        expected: u32,
        game_id: &str,
    ) -> Result<ManualSet, AppError> {
        id(game_id)?;
        let tx = self
            .0
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(storage)?;
        check_revision(&tx, set_id, expected)?;
        let current = read_set(&tx, set_id)?;
        let game = current
            .games
            .iter()
            .find(|g| g.id == game_id)
            .ok_or_else(missing)?;
        if game.replay.is_some() {
            return Err(conflict(
                "Detach the replay before removing this manual entry. The saved replay is preserved.",
            ));
        }
        tx.execute(
            "DELETE FROM manual_games WHERE id=?1 AND set_id=?2",
            params![game_id, set_id],
        )
        .map_err(storage)?;
        sets::automatic::pause(&tx, set_id)?;
        let saved = record(&tx, set_id, "remove_game", true)?;
        tx.commit().map_err(storage)?;
        Ok(saved)
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
