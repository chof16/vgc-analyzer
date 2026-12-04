use crate::*;

use vgc_core::{
    AutoSetSettings, AutoSetStatus, AutoSetSyncResult, CapturedSetOrigin, ManualGameDetails,
    ManualSet, ReportedResult, SetDetails, plan_captured_set, set_error, showdown_player_id,
};

fn settings(db: &Connection) -> Result<AutoSetSettings, AppError> {
    db.query_row(
        "SELECT player,enabled,revision FROM auto_set_settings WHERE singleton=1",
        [],
        |r| {
            Ok(AutoSetSettings {
                player: r.get(0)?,
                enabled: r.get(1)?,
                revision: r.get(2)?,
            })
        },
    )
    .map_err(storage)
}

pub(crate) fn origin(db: &Connection, set_id: &str) -> Result<Option<CapturedSetOrigin>, AppError> {
    db.query_row(
        "SELECT s.series_id,s.own_player,s.automatic,i.message FROM captured_set_sources s
        LEFT JOIN captured_set_issues i ON i.series_id=s.series_id WHERE s.set_id=?1",
        [set_id],
        |r| {
            Ok(CapturedSetOrigin {
                series_id: r.get(0)?,
                own_player: r.get(1)?,
                automatic: r.get(2)?,
                issue: r.get(3)?,
            })
        },
    )
    .optional()
    .map_err(storage)
}

pub(crate) fn pause(db: &Connection, set_id: &str) -> Result<(), AppError> {
    db.execute(
        "UPDATE captured_set_sources SET automatic=0 WHERE set_id=?1",
        [set_id],
    )
    .map_err(storage)?;
    Ok(())
}

fn issue(db: &Connection, series_id: &str, message: &str) -> Result<AutoSetSyncResult, AppError> {
    let previous: Option<String> = db
        .query_row(
            "SELECT message FROM captured_set_issues WHERE series_id=?1",
            [series_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(storage)?;
    db.execute("INSERT INTO captured_set_issues VALUES(?1,?2) ON CONFLICT(series_id) DO UPDATE SET message=excluded.message",
        params![series_id,message]).map_err(storage)?;
    if previous.as_deref() != Some(message) {
        let set_id: Option<String> = db
            .query_row(
                "SELECT set_id FROM captured_set_sources WHERE series_id=?1",
                [series_id],
                |r| r.get(0),
            )
            .optional()
            .map_err(storage)?;
        if let Some(set_id) = set_id {
            sets::record(db, &set_id, "capture_series_conflict", true)?;
        }
    }
    Ok(AutoSetSyncResult {
        needs_review: 1,
        ..Default::default()
    })
}

fn status(db: &Connection) -> Result<AutoSetStatus, AppError> {
    let issue_count = db
        .query_row("SELECT COUNT(*) FROM captured_set_issues", [], |r| r.get(0))
        .map_err(storage)?;
    let issues = db
        .prepare("SELECT message FROM captured_set_issues ORDER BY series_id LIMIT 10")
        .map_err(storage)?
        .query_map([], |r| r.get(0))
        .map_err(storage)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(storage)?;
    Ok(AutoSetStatus {
        settings: settings(db)?,
        issue_count,
        issues,
    })
}

pub(crate) fn sync_series(db: &Connection, series_id: &str) -> Result<AutoSetSyncResult, AppError> {
    let preferences = settings(db)?;
    let unchanged = || AutoSetSyncResult {
        unchanged: 1,
        ..Default::default()
    };
    if !preferences.enabled {
        return Ok(unchanged());
    }
    let existing: Option<(String, String, bool)> = db
        .query_row(
            "SELECT set_id,own_player,automatic FROM captured_set_sources WHERE series_id=?1",
            [series_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .map_err(storage)?;
    if existing
        .as_ref()
        .is_some_and(|(_, _, automatic)| !*automatic)
    {
        return Ok(unchanged());
    }
    let mut query = db.prepare("SELECT CASE WHEN length(CAST(summary AS BLOB))<=?2 THEN summary ELSE NULL END FROM battles b WHERE json_extract(summary,'$.series.id')=?1
        AND NOT EXISTS(SELECT 1 FROM battle_aliases WHERE alias_id=b.id)
        ORDER BY json_extract(summary,'$.series.game'),id LIMIT 100").map_err(storage)?;
    let payloads = query
        .query_map(params![series_id, vgc_core::MAX_BYTES as u32], |r| {
            r.get::<_, Option<String>>(0)
        })
        .map_err(storage)?;
    let mut games = Vec::new();
    let mut bytes = 0;
    for payload in payloads {
        let payload = payload
            .map_err(storage)?
            .ok_or_else(|| error(ErrorCode::LimitExceeded))?;
        bytes += payload.len();
        if bytes > MAX_PROCESSED_BYTES {
            return Err(error(ErrorCode::LimitExceeded));
        }
        games.push(serde_json::from_str::<BattleSummary>(&payload).map_err(storage)?);
    }
    let player = existing
        .as_ref()
        .map(|(_, p, _)| p.as_str())
        .unwrap_or(&preferences.player);
    let plan = match plan_captured_set(series_id, player, &games) {
        Ok(plan) => plan,
        Err(e) => return issue(db, series_id, &e.message),
    };
    let generations=games.iter().map(|game|db.query_row("SELECT json_extract(n.payload,'$.generation') FROM normalized_battles n
        JOIN battles b ON b.id=n.battle_id WHERE b.id=?1 AND n.source_hash=b.content_hash AND n.processor_version=?2",
        params![game.id,PROCESSOR_VERSION],|r|r.get::<_,Option<u8>>(0)).optional().map_err(storage).map(Option::flatten)).collect::<Result<Vec<_>,_>>()?;
    let generation = match vgc_core::captured_generation(&generations) {
        Ok(g) => g,
        Err(e) => return issue(db, series_id, &e.message),
    };
    let current = existing
        .as_ref()
        .map(|(id, _, _)| sets::read_set(db, id))
        .transpose()?;
    if current
        .as_ref()
        .is_some_and(|set| set.details.best_of != plan.best_of)
    {
        return issue(
            db,
            series_id,
            "The set best-of differs from the captured series. Automatic updates require review; no context was overwritten.",
        );
    }
    // Preflight every association before adding any slot. Existing manual sets
    // are never adopted merely because their context or opponent resembles it.
    for game in &games {
        let number = game
            .series
            .as_ref()
            .ok_or_else(|| error(ErrorCode::Persistence))?
            .game;
        let used: Option<(String, u32, String)> = db
            .query_row(
                "SELECT set_id,number,own_side FROM manual_games WHERE canonical_id=?1",
                [&game.id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .map_err(storage)?;
        if let Some((set_id, order, side)) = used {
            if !current.as_ref().is_some_and(|set| set.id == set_id)
                || order != number
                || side != teams::side_key(plan.own_side)
            {
                return issue(
                    db,
                    series_id,
                    "A captured game is already attached to a different manual set, order or player side. Review that association; no duplicate set was created.",
                );
            }
        }
        if let Some(set) = &current {
            if set.games.iter().any(|slot| {
                slot.details.number == number
                    && slot
                        .replay
                        .as_ref()
                        .is_none_or(|r| r.canonical_id != game.id)
            }) {
                return issue(
                    db,
                    series_id,
                    "A captured game number is occupied by a different manual entry. Review it before resuming automatic updates.",
                );
            }
            if let Err(e) = sets::check_replay_context(db, &set.details, &game.id) {
                if e.code == ErrorCode::Conflict {
                    return issue(db, series_id, &e.message);
                }
                return Err(e);
            }
        }
    }
    let set_id = current
        .as_ref()
        .map(|set| set.id.clone())
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let created = current.is_none();
    let now = teams::now(db)?;
    if created {
        let details = SetDetails {
            opponent: Some(plan.opponent),
            format: plan.format,
            generation,
            best_of: plan.best_of,
            ..Default::default()
        };
        details.validate()?;
        db.execute(
            "INSERT INTO manual_sets VALUES(?1,1,?2,?2,?3)",
            params![
                set_id,
                now,
                serde_json::to_string(&details).map_err(storage)?
            ],
        )
        .map_err(storage)?;
        db.execute(
            "INSERT INTO captured_set_sources VALUES(?1,?2,?3,?4,1)",
            params![series_id, set_id, games[0].id, showdown_player_id(player)],
        )
        .map_err(storage)?;
    }
    let mut added = 0;
    for game in &games {
        if current.as_ref().is_some_and(|set| {
            set.games
                .iter()
                .any(|g| g.replay.as_ref().is_some_and(|r| r.canonical_id == game.id))
        }) {
            continue;
        }
        let number = game
            .series
            .as_ref()
            .ok_or_else(|| error(ErrorCode::Persistence))?
            .game;
        let details = ManualGameDetails {
            number,
            reported: ReportedResult::Unknown,
            played_date: None,
            notes: String::new(),
            version_id: None,
        };
        db.execute("INSERT INTO manual_games(id,set_id,number,details,canonical_id,requested_id,own_side,linked_at)
            VALUES(?1,?2,?3,?4,?5,?5,?6,?7)",params![uuid::Uuid::new_v4().to_string(),set_id,number,
                serde_json::to_string(&details).map_err(storage)?,game.id,teams::side_key(plan.own_side),now]).map_err(storage)?;
        added += 1;
    }
    let cleared = db
        .execute(
            "DELETE FROM captured_set_issues WHERE series_id=?1",
            [series_id],
        )
        .map_err(storage)?;
    if created || added > 0 || cleared > 0 {
        sets::record(db, &set_id, "capture_series", !created)?;
        Ok(AutoSetSyncResult {
            created: u32::from(created),
            updated: u32::from(!created),
            ..Default::default()
        })
    } else {
        Ok(unchanged())
    }
}

impl Library {
    pub fn auto_set_status(&self) -> Result<AutoSetStatus, AppError> {
        let tx = self.0.unchecked_transaction().map_err(storage)?;
        let value = status(&tx)?;
        tx.commit().map_err(storage)?;
        Ok(value)
    }
    pub fn configure_auto_sets(
        &mut self,
        next: &AutoSetSettings,
    ) -> Result<AutoSetStatus, AppError> {
        next.validate()?;
        let tx = self
            .0
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(storage)?;
        if tx.execute("UPDATE auto_set_settings SET player=?1,enabled=?2,revision=revision+1 WHERE singleton=1 AND revision=?3",
            params![next.player,next.enabled,next.revision]).map_err(storage)?!=1 {
            return Err(set_error(ErrorCode::Conflict,"Automatic set settings changed. Reload before saving."));
        }
        let value = status(&tx)?;
        tx.commit().map_err(storage)?;
        Ok(value)
    }
    /// Bounded saved-series reconciliation, used by startup/settings catch-up
    /// and explicit retry. It never groups sources without a server series ID.
    pub fn sync_captured_sets(&mut self) -> Result<AutoSetSyncResult, AppError> {
        self.sync_captured_sets_cancelled(|| false)
    }
    pub fn sync_captured_sets_cancelled(
        &mut self,
        cancelled: impl Fn() -> bool,
    ) -> Result<AutoSetSyncResult, AppError> {
        if cancelled() {
            return Err(error(ErrorCode::Cancelled));
        }
        let tx = self
            .0
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(storage)?;
        let ids = tx.prepare("SELECT series_id FROM captured_series_seen UNION SELECT DISTINCT json_extract(summary,'$.series.id') FROM battles
            WHERE json_extract(summary,'$.series.id') IS NOT NULL
            ORDER BY 1 LIMIT 1001").map_err(storage)?.query_map([],|r|r.get::<_,String>(0)).map_err(storage)?
            .collect::<Result<Vec<_>,_>>().map_err(storage)?;
        if ids.len() > vgc_core::MAX_SET_POPULATION {
            return Err(set_error(
                ErrorCode::LimitExceeded,
                "Sync supports at most 1000 saved series per library. No partial sync was committed.",
            ));
        }
        let mut result = AutoSetSyncResult::default();
        for id in ids {
            if cancelled() {
                return Err(error(ErrorCode::Cancelled));
            }
            let item = sync_series(&tx, &id)?;
            result.created += item.created;
            result.updated += item.updated;
            result.unchanged += item.unchanged;
            result.needs_review += item.needs_review;
        }
        if cancelled() {
            return Err(error(ErrorCode::Cancelled));
        }
        tx.commit().map_err(storage)?;
        Ok(result)
    }
    pub fn set_capture_updates(
        &mut self,
        set_id: &str,
        expected: u32,
        enabled: bool,
    ) -> Result<ManualSet, AppError> {
        let tx = self
            .0
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(storage)?;
        sets::check_revision(&tx, set_id, expected)?;
        let source = origin(&tx, set_id)?.ok_or_else(|| {
            set_error(
                ErrorCode::InvalidInput,
                "This set was created manually; it has no captured series identity.",
            )
        })?;
        if source.automatic != enabled {
            tx.execute(
                "UPDATE captured_set_sources SET automatic=?2 WHERE set_id=?1",
                params![set_id, enabled],
            )
            .map_err(storage)?;
            sets::record(
                &tx,
                set_id,
                if enabled {
                    "resume_capture_updates"
                } else {
                    "pause_capture_updates"
                },
                true,
            )?;
        }
        if enabled {
            sync_series(&tx, &source.series_id)?;
        }
        let value = sets::read_set(&tx, set_id)?;
        tx.commit().map_err(storage)?;
        Ok(value)
    }
}

#[cfg(test)]
#[path = "automatic_tests.rs"]
mod tests;
