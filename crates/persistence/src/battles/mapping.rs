use super::*;

pub(super) fn store_processed(
    db: &Connection,
    id: &str,
    processed: &ProcessedBattle,
) -> Result<(), AppError> {
    let payload = serde_json::to_string(processed).map_err(storage)?;
    if payload.len() > MAX_PROCESSED_BYTES {
        return Err(error(ErrorCode::LimitExceeded));
    }
    db.execute("INSERT INTO normalized_battles(battle_id,source_hash,processor_version,payload) VALUES(?1,?2,?3,?4)
        ON CONFLICT(battle_id) DO UPDATE SET source_hash=excluded.source_hash,processor_version=excluded.processor_version,payload=excluded.payload",
        params![id, processed.source_hash, processed.processor_version, payload]).map_err(storage)?;
    Ok(())
}

/// Link alternate acquisitions using an explicit series/game plus matching participants,
/// format and result. Keep every original row, identity, raw source and fingerprint intact.
pub(super) fn link_series_variants(db: &Connection) -> Result<(), AppError> {
    db.execute_batch("INSERT OR IGNORE INTO battle_aliases(alias_id,canonical_id)
        SELECT newer.id, (SELECT older.id FROM battles older WHERE older.rowid < newer.rowid
            AND json_extract(older.summary,'$.series.id')=json_extract(newer.summary,'$.series.id')
            AND json_extract(older.summary,'$.series.game')=json_extract(newer.summary,'$.series.game')
            AND json_extract(older.summary,'$.series.best_of')=json_extract(newer.summary,'$.series.best_of')
            AND json_extract(older.summary,'$.p1')=json_extract(newer.summary,'$.p1')
            AND json_extract(older.summary,'$.p2')=json_extract(newer.summary,'$.p2')
            AND json_extract(older.summary,'$.format')=json_extract(newer.summary,'$.format')
            AND json_extract(older.summary,'$.outcome')=json_extract(newer.summary,'$.outcome')
            ORDER BY older.rowid LIMIT 1)
        FROM battles newer WHERE NOT EXISTS(SELECT 1 FROM battle_aliases WHERE alias_id=newer.id)
        AND json_extract(newer.summary,'$.series.id') IS NOT NULL
        AND EXISTS(SELECT 1 FROM battles older WHERE older.rowid < newer.rowid
            AND json_extract(older.summary,'$.series.id')=json_extract(newer.summary,'$.series.id')
            AND json_extract(older.summary,'$.series.game')=json_extract(newer.summary,'$.series.game')
            AND json_extract(older.summary,'$.series.best_of')=json_extract(newer.summary,'$.series.best_of')
            AND json_extract(older.summary,'$.p1')=json_extract(newer.summary,'$.p1')
            AND json_extract(older.summary,'$.p2')=json_extract(newer.summary,'$.p2')
            AND json_extract(older.summary,'$.format')=json_extract(newer.summary,'$.format')
            AND json_extract(older.summary,'$.outcome')=json_extract(newer.summary,'$.outcome'));").map_err(storage)
}

pub(super) fn valid_date(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() != 10
        || bytes[4] != b'-'
        || bytes[7] != b'-'
        || bytes
            .iter()
            .enumerate()
            .any(|(i, b)| i != 4 && i != 7 && !b.is_ascii_digit())
    {
        return false;
    }
    let Ok(year) = value[..4].parse::<u32>() else {
        return false;
    };
    let Ok(month) = value[5..7].parse::<usize>() else {
        return false;
    };
    let Ok(day) = value[8..].parse::<u32>() else {
        return false;
    };
    let leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    let days = [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    year > 0 && (1..=12).contains(&month) && day > 0 && day <= days[month - 1]
}
