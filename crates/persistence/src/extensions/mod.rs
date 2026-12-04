use crate::*;

use rusqlite::{Transaction, TransactionBehavior};

const MAX_PAIRED_EXTENSIONS: usize = 16;

const NOW: &str = "strftime('%Y-%m-%dT%H:%M:%fZ','now')";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairedExtension {
    pub id: i64,
    pub name: String,
    pub origin: String,
    pub last_seen_seconds_ago: i64,
}

#[derive(Clone, PartialEq, Eq)]
pub struct ExtensionKey {
    pub id: i64,
    pub key_hex: String,
}

impl std::fmt::Debug for ExtensionKey {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ExtensionKey")
            .field("id", &self.id)
            .field("key_hex", &"<redacted>")
            .finish()
    }
}

impl Library {
    pub fn capture_paused(&self) -> Result<bool, AppError> {
        self.0
            .query_row(
                "SELECT paused FROM capture_settings WHERE singleton=1",
                [],
                |row| row.get(0),
            )
            .map_err(storage)
    }

    pub fn set_capture_paused(&self, paused: bool) -> Result<(), AppError> {
        self.0
            .execute(
                "UPDATE capture_settings SET paused=?1 WHERE singleton=1",
                [paused],
            )
            .map_err(storage)?;
        Ok(())
    }

    pub fn paired_extensions(&self) -> Result<Vec<PairedExtension>, AppError> {
        let mut query = self
            .0
            .prepare(
                "SELECT id,name,origin,
                 MAX(0,CAST(strftime('%s','now') AS INTEGER)-CAST(strftime('%s',last_seen_at) AS INTEGER))
                 FROM paired_extensions ORDER BY created_at,id LIMIT 16",
            )
            .map_err(storage)?;
        query
            .query_map([], |row| {
                Ok(PairedExtension {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    origin: row.get(2)?,
                    last_seen_seconds_ago: row.get(3)?,
                })
            })
            .map_err(storage)?
            .collect::<Result<_, _>>()
            .map_err(storage)
    }

    pub fn pair_extension(
        &self,
        token_hash: &str,
        origin: &str,
        name: &str,
    ) -> Result<i64, AppError> {
        let tx =
            Transaction::new_unchecked(&self.0, TransactionBehavior::Immediate).map_err(storage)?;
        tx.execute("DELETE FROM paired_extensions WHERE origin=?1", [origin])
            .map_err(storage)?;
        let count: i64 = tx
            .query_row("SELECT count(*) FROM paired_extensions", [], |row| {
                row.get(0)
            })
            .map_err(storage)?;
        if count >= MAX_PAIRED_EXTENSIONS as i64 {
            return Err(error(ErrorCode::Conflict));
        }
        tx.execute(
            &format!(
                "INSERT INTO paired_extensions(token_hash,origin,name,created_at,last_seen_at) VALUES(?1,?2,?3,{NOW},{NOW})"
            ),
            params![token_hash, origin, name],
        )
        .map_err(storage)?;
        let id = tx.last_insert_rowid();
        tx.commit().map_err(storage)?;
        Ok(id)
    }

    pub fn extension_key_by_origin(&self, origin: &str) -> Result<Option<ExtensionKey>, AppError> {
        self.0
            .query_row(
                "SELECT id,token_hash FROM paired_extensions WHERE origin=?1",
                [origin],
                |row| {
                    Ok(ExtensionKey {
                        id: row.get(0)?,
                        key_hex: row.get(1)?,
                    })
                },
            )
            .optional()
            .map_err(storage)
    }

    pub fn touch_extension(&self, id: i64) -> Result<bool, AppError> {
        Ok(self
            .0
            .execute(
                &format!("UPDATE paired_extensions SET last_seen_at={NOW} WHERE id=?1"),
                [id],
            )
            .map_err(storage)?
            > 0)
    }

    pub fn revoke_extension(&self, id: i64) -> Result<bool, AppError> {
        Ok(self
            .0
            .execute("DELETE FROM paired_extensions WHERE id=?1", [id])
            .map_err(storage)?
            > 0)
    }
}

#[cfg(test)]
pub(crate) fn downgrade_capture_schema(db: &Library) {
    let paused = db.capture_paused().unwrap();
    db.0.execute_batch(
        "DROP TABLE update_settings; DROP TABLE paired_extensions; DROP TABLE capture_settings;
        CREATE TABLE companion_preferences(
         singleton INTEGER PRIMARY KEY CHECK(singleton=1),
         enabled INTEGER NOT NULL CHECK(enabled IN(0,1)), granted INTEGER NOT NULL CHECK(granted IN(0,1)),
         install_pending INTEGER NOT NULL DEFAULT 0 CHECK(install_pending IN(0,1)), CHECK(enabled<=granted)
        );",
    )
    .unwrap();
    db.0.execute(
        "INSERT INTO companion_preferences VALUES(1,?1,1,0)",
        [!paused],
    )
    .unwrap();
}

#[cfg(test)]
mod tests;
