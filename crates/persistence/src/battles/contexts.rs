use super::*;

impl Library {
    /// Exact saved formats paired with explicitly recorded generations. The
    /// source hash must still match; names/dates/format text never guess a gen.
    pub fn recorded_report_contexts(&self) -> Result<Vec<(String, u8)>, AppError> {
        let mut query = self.0.prepare(
            "SELECT json_extract(b.summary,'$.format') AS format,
                json_extract(n.payload,'$.generation') AS generation
            FROM battles b JOIN normalized_battles n ON n.battle_id=b.id AND n.source_hash=b.content_hash
            WHERE NOT EXISTS(SELECT 1 FROM battle_aliases WHERE alias_id=b.id)
                AND format IS NOT NULL AND generation BETWEEN 1 AND 9
            GROUP BY format,generation
            ORDER BY MAX(json_extract(b.summary,'$.imported_at')) DESC,format,generation
            LIMIT 1001"
        ).map_err(storage)?;
        let rows = query
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, u8>(1)?)))
            .map_err(storage)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(storage)?;
        if rows.len() > 1000
            || rows.iter().any(|(format, _)| {
                format.is_empty() || format.len() > 256 || format.chars().any(char::is_control)
            })
        {
            return Err(error(ErrorCode::LimitExceeded));
        }
        Ok(rows)
    }
}
