use super::*;

fn stored_match(
    tx: &rusqlite::Transaction,
    record: &PreparedBattle,
) -> Result<Option<(String, Option<String>)>, AppError> {
    let (query, key) = match &record.identity_hash {
        Some(identity) => (
            "SELECT content_hash,json_extract(summary,'$.source') FROM battles WHERE identity_hash=?1",
            identity,
        ),
        None => (
            "SELECT content_hash,json_extract(summary,'$.source') FROM battles WHERE content_hash=?1 LIMIT 1",
            &record.content_hash,
        ),
    };
    tx.query_row(query, [key], |row| Ok((row.get(0)?, row.get(1)?)))
        .optional()
        .map_err(storage)
}

impl Library {
    pub fn save(
        &mut self,
        records: &[PreparedBattle],
        cancelled: impl Fn() -> bool,
    ) -> Result<ImportResult, AppError> {
        let tx = self.0.transaction().map_err(storage)?;
        let mut result = ImportResult {
            saved: 0,
            duplicates: 0,
            sets_created: 0,
            sets_updated: 0,
        };
        let mut inserted = Vec::new();
        for record in records {
            if cancelled() {
                return Err(error(ErrorCode::Cancelled));
            }
            if let Some((hash, stored_source)) = stored_match(&tx, record)? {
                let captured_copy = record.source == vgc_core::CAPTURED_BATTLE_SOURCE
                    || stored_source.as_deref() == Some(vgc_core::CAPTURED_BATTLE_SOURCE);
                if hash != record.content_hash && !captured_copy {
                    return Err(error(ErrorCode::Conflict));
                }
                result.duplicates += 1;
                continue;
            }
            if record.identity_hash.is_some() {
                let promoted = tx.execute("UPDATE battles SET identity_hash=?1,metadata_json=COALESCE(?2,metadata_json) WHERE identity_hash IS NULL AND content_hash=?3",
                    params![record.identity_hash,record.metadata_json,record.content_hash]).map_err(storage)?;
                if promoted > 0 {
                    result.duplicates += 1;
                    continue;
                }
            }
            let id = uuid::Uuid::new_v4().to_string();
            let imported_at: String = tx
                .query_row("SELECT strftime('%Y-%m-%dT%H:%M:%fZ','now')", [], |r| {
                    r.get(0)
                })
                .map_err(storage)?;
            let summary = BattleSummary {
                id: id.clone(),
                format: record.format.clone(),
                p1: record.p1.clone(),
                p2: record.p2.clone(),
                outcome: record.outcome.clone(),
                source: record.source.clone(),
                imported_at,
                parser_version: PARSER_VERSION.into(),
                warnings: record.warnings.clone(),
                series: record.series.clone(),
                acquisitions: vec![record.source.clone()],
                preview: record.preview.clone(),
            };
            tx.execute(
                "INSERT INTO battles VALUES(?1,?2,?3,?4,?5,?6)",
                params![
                    id,
                    record.identity_hash,
                    record.content_hash,
                    record.log,
                    serde_json::to_string(&summary).map_err(storage)?,
                    record.metadata_json
                ],
            )
            .map_err(storage)?;
            if let Some(processed) = &record.processed {
                store_processed(&tx, &id, processed)?;
            }
            result.saved += 1;
            inserted.push(id);
        }
        if cancelled() {
            return Err(error(ErrorCode::Cancelled));
        }
        link_series_variants(&tx)?;
        for id in inserted {
            let linked: bool = tx
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM battle_aliases WHERE alias_id=?1)",
                    [id],
                    |row| row.get(0),
                )
                .map_err(storage)?;
            if linked {
                result.saved -= 1;
                result.duplicates += 1;
            }
        }
        let series: std::collections::BTreeSet<_> = records
            .iter()
            .filter_map(|r| r.series.as_ref().map(|s| s.id.as_str()))
            .collect();
        for record in records
            .iter()
            .filter(|r| r.source == vgc_core::CAPTURED_BATTLE_SOURCE && r.series.is_some())
        {
            let canonical:String=tx.query_row("SELECT COALESCE((SELECT canonical_id FROM battle_aliases WHERE alias_id=b.id),b.id)
                FROM battles b WHERE (?1 IS NOT NULL AND identity_hash=?1) OR (?1 IS NULL AND content_hash=?2) ORDER BY rowid LIMIT 1",
                params![record.identity_hash,record.content_hash],|r|r.get(0)).map_err(storage)?;
            if let Some(series) = &record.series {
                tx.execute(
                    "INSERT OR IGNORE INTO captured_series_seen VALUES(?1,?2)",
                    params![series.id, canonical],
                )
                .map_err(storage)?;
            }
        }
        for id in series {
            if cancelled() {
                return Err(error(ErrorCode::Cancelled));
            }
            let synced = sets::automatic::sync_series(&tx, id)?;
            result.sets_created += synced.created;
            result.sets_updated += synced.updated;
        }
        if cancelled() {
            return Err(error(ErrorCode::Cancelled));
        }
        tx.commit().map_err(storage)?;
        Ok(result)
    }

    pub fn list(&self, offset: u32) -> Result<Vec<BattleSummary>, AppError> {
        self.list_filtered(offset, &LibraryFilter::default())
    }

    pub fn list_filtered(
        &self,
        offset: u32,
        filter: &LibraryFilter,
    ) -> Result<Vec<BattleSummary>, AppError> {
        Ok(self.list_page(offset, 50, filter)?.battles)
    }

    pub fn list_page(
        &self,
        offset: u32,
        page_size: u32,
        filter: &LibraryFilter,
    ) -> Result<LibraryPage, AppError> {
        self.list_page_with_team_games(offset, page_size, filter, &[])
    }

    pub fn list_page_with_team_games(
        &self,
        offset: u32,
        page_size: u32,
        filter: &LibraryFilter,
        automatic_games: &[String],
    ) -> Result<LibraryPage, AppError> {
        let page = self.battle_page(offset, page_size, filter, automatic_games, false)?;
        Ok(LibraryPage {
            battles: page.groups.into_iter().flatten().collect(),
            has_more: page.has_more,
        })
    }

    pub fn grouped_battle_page(
        &self,
        offset: u32,
        page_size: u32,
        filter: &LibraryFilter,
        automatic_games: &[String],
    ) -> Result<vgc_core::GroupedLibraryPage, AppError> {
        self.battle_page(offset, page_size, filter, automatic_games, true)
    }

    fn battle_page(
        &self,
        offset: u32,
        page_size: u32,
        filter: &LibraryFilter,
        automatic_games: &[String],
        grouped: bool,
    ) -> Result<vgc_core::GroupedLibraryPage, AppError> {
        if filter
            .team_id
            .as_ref()
            .is_some_and(|id| uuid::Uuid::parse_str(id).is_err())
        {
            return Err(error(ErrorCode::InvalidInput));
        }
        if automatic_games.len() > 1000
            || automatic_games
                .iter()
                .any(|id| uuid::Uuid::parse_str(id).is_err())
        {
            return Err(error(ErrorCode::LimitExceeded));
        }
        let automatic_games = serde_json::to_string(automatic_games).map_err(storage)?;
        if offset > 1_000_000 || !(1..=50).contains(&page_size) {
            return Err(error(ErrorCode::InvalidInput));
        }
        if filter
            .saved_from
            .as_deref()
            .is_some_and(|date| !valid_date(date))
            || filter
                .saved_through
                .as_deref()
                .is_some_and(|date| !valid_date(date))
            || matches!((&filter.saved_from, &filter.saved_through), (Some(from), Some(through)) if from > through)
        {
            return Err(error(ErrorCode::InvalidInput));
        }
        for (value, cap) in [(&filter.search, 128), (&filter.format, 256)] {
            if value
                .as_ref()
                .is_some_and(|value| value.len() > cap || value.chars().any(char::is_control))
            {
                return Err(error(ErrorCode::InvalidInput));
            }
        }
        let eligible = "SELECT rowid AS position, summary FROM canonical AS battles WHERE
                (?2 IS NULL OR date(json_extract(summary,'$.imported_at'),'localtime') >= ?2) AND
                (?3 IS NULL OR date(json_extract(summary,'$.imported_at'),'localtime') <= ?3) AND
                (?4 = 0 OR json_extract(summary,'$.series.id') IS NOT NULL) AND
                (?5 IS NULL OR instr(lower(coalesce(json_extract(summary,'$.p1'),'') || ' ' || coalesce(json_extract(summary,'$.p2'),'') || ' ' || coalesce(json_extract(summary,'$.format'),'')),lower(?5)) > 0) AND
                (?6 IS NULL OR json_extract(summary,'$.format') = ?6) AND
                (?8 IS NULL OR id IN(SELECT value FROM json_each(?9)) OR EXISTS(
                    SELECT 1 FROM game_team_link_events e JOIN team_versions v ON v.id=e.version_id
                    WHERE e.game_id=battles.id AND v.team_id=?8 AND e.sequence=(SELECT MAX(sequence) FROM game_team_link_events WHERE game_id=e.game_id AND side=e.side)))
                ";
        let canonical = "SELECT rowid, id, summary FROM battles
            WHERE NOT EXISTS(SELECT 1 FROM battle_aliases WHERE alias_id=battles.id)";
        let query = if grouped {
            format!(
                "WITH canonical AS ({canonical}), eligible AS ({eligible}),
                series AS (
                    SELECT rowid AS position, summary,
                        json_extract(summary,'$.series.game') AS game,
                        CASE WHEN json_extract(summary,'$.series.id') IS NOT NULL THEN
                            json_array(json_extract(summary,'$.series.id'), json_extract(summary,'$.series.best_of'),
                                json_extract(summary,'$.p1'), json_extract(summary,'$.p2'), json_extract(summary,'$.format'))
                        END AS series_key
                    FROM canonical
                ), ambiguous AS (
                    SELECT series_key FROM series WHERE series_key IS NOT NULL
                    GROUP BY series_key
                    HAVING count(*) <> count(DISTINCT game) OR count(*) > 100
                ), members AS (
                    SELECT position, summary, game, CASE
                        WHEN series_key IS NULL OR series_key IN (SELECT series_key FROM ambiguous)
                            THEN CAST(position AS TEXT)
                        ELSE series_key END AS card
                    FROM series
                ), page AS (
                    SELECT card, max(members.position) AS newest FROM members
                    JOIN eligible USING (position)
                    GROUP BY card ORDER BY newest DESC LIMIT ?7 OFFSET ?1
                )
                SELECT members.summary, page.newest FROM page JOIN members USING (card)
                ORDER BY page.newest DESC, members.game, members.position"
            )
        } else {
            format!(
                "WITH canonical AS ({canonical}) SELECT summary, position
                 FROM ({eligible}) ORDER BY position DESC LIMIT ?7 OFFSET ?1"
            )
        };
        let mut statement = self.0.prepare(&query).map_err(storage)?;
        let rows = statement
            .query_map(
                params![
                    offset,
                    filter.saved_from,
                    filter.saved_through,
                    filter.series_only,
                    filter.search,
                    filter.format,
                    page_size + 1,
                    filter.team_id,
                    automatic_games
                ],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)),
            )
            .map_err(storage)?;
        let mut groups: Vec<Vec<BattleSummary>> = Vec::new();
        let mut last = None;
        for row in rows {
            let (summary, position) = row.map_err(storage)?;
            if last != Some(position) {
                if groups.len() == page_size as usize {
                    return Ok(vgc_core::GroupedLibraryPage {
                        groups,
                        has_more: true,
                    });
                }
                groups.push(Vec::new());
                last = Some(position);
            }
            let mut summary: BattleSummary = serde_json::from_str(&summary).map_err(storage)?;
            summary.acquisitions = self.acquisitions(&summary.id)?;
            if let Some(group) = groups.last_mut() {
                group.push(summary);
            }
        }
        Ok(vgc_core::GroupedLibraryPage {
            groups,
            has_more: false,
        })
    }

    pub fn options(&self) -> Result<LibraryOptions, AppError> {
        let mut query = self
            .0
            .prepare(
                "SELECT DISTINCT json_extract(summary,'$.format') FROM battles
            WHERE NOT EXISTS(SELECT 1 FROM battle_aliases WHERE alias_id=battles.id)
            AND json_extract(summary,'$.format') IS NOT NULL ORDER BY 1 LIMIT 256",
            )
            .map_err(storage)?;
        let formats = query
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(storage)?
            .map(|row| row.map_err(storage))
            .collect::<Result<Vec<_>, _>>()?;
        let (saved_from, saved_through) = self
            .0
            .query_row(
                "SELECT
            min(date(json_extract(summary,'$.imported_at'),'localtime')),
            max(date(json_extract(summary,'$.imported_at'),'localtime')) FROM battles
            WHERE NOT EXISTS(SELECT 1 FROM battle_aliases WHERE alias_id=battles.id)",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .map_err(storage)?;
        Ok(LibraryOptions {
            teams: self.team_filter_options()?,
            formats,
            saved_from,
            saved_through,
        })
    }

    pub fn source(&self, id: &str) -> Result<SavedSource, AppError> {
        if uuid::Uuid::parse_str(id).is_err() {
            return Err(error(ErrorCode::InvalidInput));
        }
        let mut source = self.0.query_row("SELECT id,raw_log,metadata_json,identity_hash,content_hash,summary FROM battles WHERE id=COALESCE((SELECT canonical_id FROM battle_aliases WHERE alias_id=?1),?1)",[id],|row| Ok(SavedSource {
            id:row.get(0)?,log:row.get(1)?,metadata_json:row.get(2)?,identity_hash:row.get(3)?,content_hash:row.get(4)?,
            summary: serde_json::from_str(&row.get::<_, String>(5)?).map_err(|error| rusqlite::Error::FromSqlConversionFailure(5, rusqlite::types::Type::Text, Box::new(error)))?,
            series_score_before: None,
        })).map_err(storage)?;
        source.summary.acquisitions = self.acquisitions(&source.id)?;
        if let Some(series) = &source.summary.series {
            source.series_score_before = self.score_before(series, &source.summary)?;
        }
        Ok(source)
    }

    /// Read only the current interpretation of this canonical game's retained source.
    pub fn processed(&self, id: &str) -> Result<Option<ProcessedGame>, AppError> {
        let source = self.source(id)?;
        if vgc_core::fingerprint(source.log.as_bytes()) != source.content_hash {
            return Err(error(ErrorCode::Conflict));
        }
        let row: Option<(String, String, String)> = self.0.query_row(
            "SELECT source_hash,processor_version,CASE WHEN length(CAST(payload AS BLOB))<=?2 THEN payload ELSE NULL END FROM normalized_battles WHERE battle_id=?1",
            params![source.id, MAX_PROCESSED_BYTES as u32],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        ).optional().map_err(storage)?;
        let Some((hash, version, payload)) = row else {
            return Ok(None);
        };
        if hash != source.content_hash || version != PROCESSOR_VERSION {
            return Ok(None);
        }
        // The cache is application-produced JSON; source files never populate it directly.
        let battle: ProcessedBattle = serde_json::from_str(&payload).map_err(storage)?;
        if battle.source_hash != hash || battle.processor_version != version {
            return Err(error(ErrorCode::Persistence));
        }
        Ok(Some(ProcessedGame {
            id: source.id,
            imported_at: source.summary.imported_at,
            battle,
        }))
    }

    /// Compare source hashes inside the transaction; failed processing never replaces a cache.
    pub fn replace_processed(
        &mut self,
        id: &str,
        processed: &ProcessedBattle,
    ) -> Result<ProcessedGame, AppError> {
        let source = self.source(id)?;
        if source.content_hash != processed.source_hash
            || processed.processor_version != PROCESSOR_VERSION
        {
            return Err(error(ErrorCode::Conflict));
        }
        let tx = self.0.transaction().map_err(storage)?;
        let hash: String = tx
            .query_row(
                "SELECT content_hash FROM battles WHERE id=?1",
                [&source.id],
                |row| row.get(0),
            )
            .map_err(storage)?;
        if hash != processed.source_hash {
            return Err(error(ErrorCode::Conflict));
        }
        store_processed(&tx, &source.id, processed)?;
        tx.commit().map_err(storage)?;
        Ok(ProcessedGame {
            id: source.id,
            imported_at: source.summary.imported_at,
            battle: processed.clone(),
        })
    }

    /// Bound the whole report population, never silently compute from one library page.
    /// Dates here are UTC saved dates; UI/library local calendar filters are separate.
    pub fn report_ids(
        &self,
        format: &str,
        from: Option<&str>,
        through: Option<&str>,
    ) -> Result<Vec<String>, AppError> {
        if format.is_empty()
            || format.len() > 256
            || format.chars().any(char::is_control)
            || from.is_some_and(|date| !valid_date(date))
            || through.is_some_and(|date| !valid_date(date))
            || matches!((from, through), (Some(a), Some(b)) if a > b)
        {
            return Err(error(ErrorCode::InvalidInput));
        }
        let mut query = self.0.prepare("SELECT id,length(CAST(raw_log AS BLOB)) FROM battles WHERE NOT EXISTS(SELECT 1 FROM battle_aliases WHERE alias_id=battles.id)
            AND json_extract(summary,'$.format')=?1
            AND (?2 IS NULL OR substr(json_extract(summary,'$.imported_at'),1,10)>=?2)
            AND (?3 IS NULL OR substr(json_extract(summary,'$.imported_at'),1,10)<=?3)
            ORDER BY id LIMIT 1001").map_err(storage)?;
        let rows = query
            .query_map(params![format, from, through], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
            })
            .map_err(storage)?
            .map(|row| row.map_err(storage))
            .collect::<Result<Vec<_>, _>>()?;
        if rows.len() > 1000
            || rows.iter().map(|(_, bytes)| *bytes).sum::<i64>() > MAX_PROCESSED_BYTES as i64
        {
            return Err(error(ErrorCode::LimitExceeded));
        }
        Ok(rows.into_iter().map(|(id, _)| id).collect())
    }

    /// All canonical sources sharing an explicit series identity, independent of UI filters/pages.
    pub fn result_sources(&self, id: &str) -> Result<Vec<SavedSource>, AppError> {
        let anchor = self.source(id)?;
        let Some(series) = &anchor.summary.series else {
            return Ok(vec![anchor]);
        };
        let mut query = self.0.prepare("SELECT id,length(CAST(raw_log AS BLOB))+COALESCE(length(CAST(metadata_json AS BLOB)),0) FROM battles
            WHERE NOT EXISTS(SELECT 1 FROM battle_aliases WHERE alias_id=battles.id)
            AND json_extract(summary,'$.series.id')=?1 ORDER BY json_extract(summary,'$.series.game'),id LIMIT 101").map_err(storage)?;
        let rows = query
            .query_map([&series.id], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
            })
            .map_err(storage)?
            .map(|row| row.map_err(storage))
            .collect::<Result<Vec<_>, _>>()?;
        if rows.len() > 99
            || rows.iter().map(|(_, bytes)| *bytes).sum::<i64>() > MAX_PROCESSED_BYTES as i64
        {
            return Err(error(ErrorCode::LimitExceeded));
        }
        rows.into_iter().map(|(id, _)| self.source(&id)).collect()
    }

    pub(super) fn score_before(
        &self,
        series: &ReplaySeries,
        current: &BattleSummary,
    ) -> Result<Option<SeriesScore>, AppError> {
        if !(1..=99).contains(&series.game) {
            return Ok(None);
        }
        let mut statement = self.0.prepare("SELECT summary FROM battles
            WHERE NOT EXISTS(SELECT 1 FROM battle_aliases WHERE alias_id=battles.id)
            AND json_extract(summary,'$.series.id')=?1 AND json_extract(summary,'$.series.game') < ?2
            ORDER BY json_extract(summary,'$.series.game') LIMIT 100").map_err(storage)?;
        let rows = statement
            .query_map(params![series.id, series.game], |row| {
                row.get::<_, String>(0)
            })
            .map_err(storage)?;
        let mut score = SeriesScore { p1: 0, p2: 0 };
        let mut expected = 1;
        for row in rows {
            let game: BattleSummary =
                serde_json::from_str(&row.map_err(storage)?).map_err(storage)?;
            if !game.series.as_ref().is_some_and(|context| {
                context.game == expected && context.best_of == series.best_of
            }) || game.p1 != current.p1
                || game.p2 != current.p2
            {
                return Ok(None);
            }
            match game.outcome {
                Outcome::P1Win => score.p1 += 1,
                Outcome::P2Win => score.p2 += 1,
                Outcome::Draw => {}
                Outcome::Unknown => return Ok(None),
            }
            expected += 1;
        }
        // Missing/duplicate game numbers and unknown outcomes cannot become a confident score.
        Ok((expected == series.game).then_some(score))
    }

    pub(super) fn acquisitions(&self, id: &str) -> Result<Vec<String>, AppError> {
        let mut query = self.0.prepare("SELECT DISTINCT json_extract(summary,'$.source') FROM battles
            WHERE id=?1 OR id IN(SELECT alias_id FROM battle_aliases WHERE canonical_id=?1) LIMIT 16").map_err(storage)?;
        query
            .query_map([id], |row| row.get::<_, String>(0))
            .map_err(storage)?
            .map(|row| row.map_err(storage))
            .collect()
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
