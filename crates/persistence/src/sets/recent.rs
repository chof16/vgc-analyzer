use crate::*;

/// A set owns its explicitly attached games in the recent feed. Unattached
/// canonical replays remain individual games, including unmaterialized series.
#[derive(Debug)]
pub enum RecentActivity {
    Game(Box<BattleSummary>),
    Set(Box<vgc_core::ManualSet>),
}

#[cfg(test)]
#[path = "recent_tests.rs"]
mod tests;

impl Library {
    /// Ten newest saved/edited activities, selected before reading their bounded
    /// payloads. Dates are audit chronology, never asserted played dates.
    pub fn recent_activity(&self) -> Result<Vec<RecentActivity>, AppError> {
        let tx = self.0.unchecked_transaction().map_err(storage)?;
        let keys = {
            let mut query = tx
                .prepare(
                    "SELECT kind,id FROM (
                        SELECT 0 AS kind,b.id,json_extract(b.summary,'$.imported_at') AS at
                        FROM battles b
                        WHERE NOT EXISTS(SELECT 1 FROM battle_aliases WHERE alias_id=b.id)
                        AND NOT EXISTS(SELECT 1 FROM manual_games WHERE canonical_id=b.id)
                        UNION ALL
                        SELECT 1 AS kind,s.id,MAX(s.updated_at,COALESCE((
                            SELECT MAX(json_extract(b.summary,'$.imported_at'))
                            FROM manual_games g JOIN battles b ON b.id=g.canonical_id
                            WHERE g.set_id=s.id),s.updated_at)) AS at
                        FROM manual_sets s
                    ) ORDER BY at DESC,id ASC,kind ASC LIMIT 10",
                )
                .map_err(storage)?;
            query
                .query_map([], |r| Ok((r.get::<_, bool>(0)?, r.get::<_, String>(1)?)))
                .map_err(storage)?
                .collect::<Result<Vec<_>, _>>()
                .map_err(storage)?
        };
        let mut items = Vec::new();
        let mut bytes = 0;
        for (is_set, id) in keys {
            let item = if is_set {
                let set = super::read_set(&tx, &id)?;
                bytes += serde_json::to_vec(&set).map_err(storage)?.len();
                RecentActivity::Set(Box::new(set))
            } else {
                let summary = self.manual_replay_summary(&id)?;
                bytes += serde_json::to_vec(&summary).map_err(storage)?.len();
                RecentActivity::Game(Box::new(summary))
            };
            if bytes > MAX_PROCESSED_BYTES {
                return Err(error(ErrorCode::LimitExceeded));
            }
            items.push(item);
        }
        tx.commit().map_err(storage)?;
        Ok(items)
    }
}
