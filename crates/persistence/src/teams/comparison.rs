use super::valid_uuid;
use crate::*;
use vgc_core::{GameTeamLink, Side, TeamVersion};

pub struct VersionComparisonSnapshot {
    pub left: TeamVersion,
    pub right: TeamVersion,
    pub left_links: Vec<GameTeamLink>,
    pub right_links: Vec<GameTeamLink>,
}

impl Library {
    /// Both immutable submissions and current explicit links come from one
    /// SQLite read transaction. Tombstones/replaced links cannot reappear.
    pub fn version_comparison_snapshot(
        &self,
        left: &str,
        right: &str,
    ) -> Result<VersionComparisonSnapshot, AppError> {
        valid_uuid(left)?;
        valid_uuid(right)?;
        if left == right {
            return Err(error(ErrorCode::InvalidInput));
        }
        let tx = self.0.unchecked_transaction().map_err(storage)?;
        let a = self.team_version(left)?;
        let b = self.team_version(right)?;
        if a.team_id != b.team_id {
            return Err(error(ErrorCode::InvalidInput));
        }
        let links = |id: &str| -> Result<Vec<GameTeamLink>, AppError> {
            let mut query = self.0.prepare("SELECT e.game_id,e.side,e.linked_at FROM game_team_link_events e JOIN battles b ON b.id=e.game_id
                WHERE e.version_id=?1 AND e.sequence=(SELECT MAX(sequence) FROM game_team_link_events WHERE game_id=e.game_id AND side=e.side)
                AND NOT EXISTS(SELECT 1 FROM battle_aliases WHERE alias_id=b.id) ORDER BY e.game_id,e.side LIMIT 2001").map_err(storage)?;
            let rows = query
                .query_map([id], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                    ))
                })
                .map_err(storage)?;
            let mut result = Vec::new();
            for row in rows {
                if result.len() == 2000 {
                    return Err(error(ErrorCode::LimitExceeded));
                }
                let (game_id, side, linked_at) = row.map_err(storage)?;
                result.push(GameTeamLink {
                    game_id,
                    side: match side.as_str() {
                        "p1" => Side::P1,
                        "p2" => Side::P2,
                        _ => return Err(error(ErrorCode::Persistence)),
                    },
                    version_id: id.into(),
                    linked_at,
                });
            }
            Ok(result)
        };
        let snapshot = VersionComparisonSnapshot {
            left_links: links(left)?,
            right_links: links(right)?,
            left: a,
            right: b,
        };
        tx.commit().map_err(storage)?;
        Ok(snapshot)
    }
}
