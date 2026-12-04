use crate::*;

const NOW: &str = "strftime('%Y-%m-%dT%H:%M:%fZ','now')";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdatePreferences {
    pub auto_check: Option<bool>,
    pub seconds_since_check: Option<i64>,
    pub skipped_version: Option<String>,
}

impl Library {
    pub fn update_preferences(&self) -> Result<UpdatePreferences, AppError> {
        self.0
            .query_row(
                "SELECT auto_check,
                 CAST(strftime('%s','now') AS INTEGER)-CAST(strftime('%s',last_checked_at) AS INTEGER),
                 skipped_version
                 FROM update_settings WHERE singleton=1",
                [],
                |row| {
                    Ok(UpdatePreferences {
                        auto_check: row.get(0)?,
                        seconds_since_check: row.get(1)?,
                        skipped_version: row.get(2)?,
                    })
                },
            )
            .map_err(storage)
    }

    pub fn set_update_auto_check(&self, enabled: bool) -> Result<(), AppError> {
        self.0
            .execute(
                "UPDATE update_settings SET auto_check=?1 WHERE singleton=1",
                [enabled],
            )
            .map_err(storage)?;
        Ok(())
    }

    pub fn record_update_check(&self) -> Result<(), AppError> {
        self.0
            .execute(
                &format!("UPDATE update_settings SET last_checked_at={NOW} WHERE singleton=1"),
                [],
            )
            .map_err(storage)?;
        Ok(())
    }

    pub fn skip_update_version(&self, version: Option<&str>) -> Result<(), AppError> {
        self.0
            .execute(
                "UPDATE update_settings SET skipped_version=?1 WHERE singleton=1",
                [version],
            )
            .map_err(storage)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
