use crate::*;

pub(crate) const SCHEMA_VERSION: i64 = 13;

pub(crate) const SCHEMA: &str = "
CREATE TABLE schema_version(version INTEGER PRIMARY KEY CHECK(version=2));
INSERT INTO schema_version VALUES(2);
CREATE TABLE battles(
 id TEXT PRIMARY KEY, identity_hash TEXT UNIQUE, content_hash TEXT NOT NULL,
 raw_log TEXT NOT NULL, summary TEXT NOT NULL CHECK(json_valid(summary)), metadata_json TEXT CHECK(metadata_json IS NULL OR json_valid(metadata_json))
);
CREATE INDEX battles_content ON battles(content_hash);
CREATE UNIQUE INDEX anonymous_content ON battles(content_hash) WHERE identity_hash IS NULL;
CREATE INDEX battles_series_game ON battles(json_extract(summary,'$.series.id'),json_extract(summary,'$.series.game'));
CREATE TABLE companion_preferences(
 singleton INTEGER PRIMARY KEY CHECK(singleton=1),
 enabled INTEGER NOT NULL CHECK(enabled IN(0,1)), granted INTEGER NOT NULL CHECK(granted IN(0,1)),
 install_pending INTEGER NOT NULL DEFAULT 0 CHECK(install_pending IN(0,1)), CHECK(enabled<=granted)
);
INSERT INTO companion_preferences VALUES(1,0,0,0);
CREATE TABLE battle_aliases(
 alias_id TEXT PRIMARY KEY REFERENCES battles(id), canonical_id TEXT NOT NULL REFERENCES battles(id),
 CHECK(alias_id <> canonical_id)
);
CREATE INDEX battle_aliases_canonical ON battle_aliases(canonical_id);
CREATE TABLE normalized_battles(
 battle_id TEXT PRIMARY KEY REFERENCES battles(id), source_hash TEXT NOT NULL,
 processor_version TEXT NOT NULL, payload TEXT NOT NULL CHECK(json_valid(payload))
);
";

pub(crate) const MIGRATION_2: &str = "
CREATE TABLE normalized_battles(
 battle_id TEXT PRIMARY KEY REFERENCES battles(id), source_hash TEXT NOT NULL,
 processor_version TEXT NOT NULL, payload TEXT NOT NULL CHECK(json_valid(payload))
);
DROP TABLE schema_version;
CREATE TABLE schema_version(version INTEGER PRIMARY KEY CHECK(version=2));
INSERT INTO schema_version VALUES(2);
";
impl Library {
    pub fn open(path: &Path) -> Result<Self, AppError> {
        let mut db = Connection::open(path).map_err(storage)?;
        db.busy_timeout(Duration::from_secs(3)).map_err(storage)?;
        db.pragma_update(None, "foreign_keys", "ON")
            .map_err(storage)?;
        // DELETE journal keeps the initial backup/recovery surface small; backups are not exposed yet.
        db.pragma_update(None, "journal_mode", "DELETE")
            .map_err(storage)?;
        let empty: bool = db
            .query_row(
                "SELECT NOT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%')",
                [],
                |r| r.get(0),
            )
            .map_err(storage)?;
        if empty {
            let tx = db.transaction().map_err(storage)?;
            tx.execute_batch(SCHEMA).map_err(storage)?;
            tx.commit().map_err(storage)?;
        }
        let version: i64 = db
            .query_row("SELECT version FROM schema_version", [], |r| r.get(0))
            .map_err(storage)?;
        if (1..=12).contains(&version) {
            let tx = db
                .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
                .map_err(storage)?;
            let current: i64 = tx
                .query_row("SELECT version FROM schema_version", [], |row| row.get(0))
                .map_err(storage)?;
            if current == 1 {
                tx.execute_batch(MIGRATION_2).map_err(storage)?;
            } else if !(2..=12).contains(&current) {
                return Err(error(ErrorCode::Persistence));
            }
            if current == 1 || current == 2 {
                tx.execute_batch(MIGRATION_3).map_err(storage)?;
            }
            if (1..=3).contains(&current) {
                tx.execute_batch(MIGRATION_4).map_err(storage)?;
            }
            if (1..=4).contains(&current) {
                tx.execute_batch(MIGRATION_5).map_err(storage)?;
            }
            if (1..=5).contains(&current) {
                tx.execute_batch(MIGRATION_6).map_err(storage)?;
            }
            if (1..=6).contains(&current) {
                tx.execute_batch(MIGRATION_7).map_err(storage)?;
            }
            if (1..=7).contains(&current) {
                tx.execute_batch(MIGRATION_8).map_err(storage)?;
            }
            if (1..=8).contains(&current) {
                tx.execute_batch(MIGRATION_9).map_err(storage)?;
            }
            if (1..=9).contains(&current) {
                tx.execute_batch(MIGRATION_10).map_err(storage)?;
            }
            if current == 11 {
                tx.execute_batch(RESTORE_PAIRED_EXTENSIONS)
                    .map_err(storage)?;
            }
            if current <= 11 {
                tx.execute_batch(MIGRATION_12).map_err(storage)?;
            }
            tx.execute_batch(MIGRATION_13).map_err(storage)?;
            tx.commit().map_err(storage)?;
        } else if version != SCHEMA_VERSION {
            return Err(error(ErrorCode::Persistence));
        }
        Ok(Self(db))
    }
}
pub(crate) const MIGRATION_3: &str = "
CREATE TABLE teams(id TEXT PRIMARY KEY, name TEXT NOT NULL CHECK(length(name) BETWEEN 1 AND 128));
CREATE TABLE team_player_preference(singleton INTEGER PRIMARY KEY CHECK(singleton=1), player TEXT NOT NULL CHECK(length(player)<=128));
INSERT INTO team_player_preference VALUES(1,'');
CREATE TABLE team_versions(
 id TEXT PRIMARY KEY, team_id TEXT NOT NULL REFERENCES teams(id),
 number INTEGER NOT NULL CHECK(number>0), created_at TEXT NOT NULL,
 source TEXT NOT NULL CHECK(source IN('manual','pokepaste')),
 source_hash TEXT NOT NULL, content_key TEXT NOT NULL,
 payload TEXT NOT NULL CHECK(json_valid(payload)),
 UNIQUE(team_id,number), UNIQUE(team_id,content_key)
);
CREATE TABLE game_team_link_events(
 sequence INTEGER PRIMARY KEY, requested_game_id TEXT NOT NULL REFERENCES battles(id),
 game_id TEXT NOT NULL REFERENCES battles(id), side TEXT NOT NULL CHECK(side IN('p1','p2')),
 version_id TEXT REFERENCES team_versions(id), linked_at TEXT NOT NULL,
 provenance TEXT NOT NULL CHECK(provenance='explicit_user_selection')
);
CREATE INDEX game_team_current ON game_team_link_events(game_id,side,sequence DESC);
CREATE TRIGGER immutable_team_version_update BEFORE UPDATE ON team_versions BEGIN SELECT RAISE(ABORT,'immutable version'); END;
CREATE TRIGGER immutable_team_version_delete BEFORE DELETE ON team_versions BEGIN SELECT RAISE(ABORT,'immutable version'); END;
CREATE TRIGGER immutable_team_link_update BEFORE UPDATE ON game_team_link_events BEGIN SELECT RAISE(ABORT,'immutable assertion'); END;
CREATE TRIGGER immutable_team_link_delete BEFORE DELETE ON game_team_link_events BEGIN SELECT RAISE(ABORT,'immutable assertion'); END;
DROP TABLE schema_version;
CREATE TABLE schema_version(version INTEGER PRIMARY KEY CHECK(version=3));
INSERT INTO schema_version VALUES(3);
";

pub(crate) const MIGRATION_4: &str = "
DROP TRIGGER immutable_team_version_update;
DROP TRIGGER immutable_team_version_delete;
DROP TRIGGER immutable_team_link_update;
DROP TRIGGER immutable_team_link_delete;
DROP INDEX game_team_current;
ALTER TABLE team_versions RENAME TO team_versions_v3;
ALTER TABLE game_team_link_events RENAME TO game_team_link_events_v3;
CREATE TABLE team_versions(
 id TEXT PRIMARY KEY, team_id TEXT NOT NULL REFERENCES teams(id),
 number INTEGER NOT NULL CHECK(number>0), created_at TEXT NOT NULL,
 source TEXT NOT NULL CHECK(source IN('manual','pokepaste','vr_pastes','showdown_team')),
 source_hash TEXT NOT NULL, content_key TEXT NOT NULL,
 payload TEXT NOT NULL CHECK(json_valid(payload)),
 UNIQUE(team_id,number), UNIQUE(team_id,content_key)
);
INSERT INTO team_versions SELECT * FROM team_versions_v3;
CREATE TABLE game_team_link_events(
 sequence INTEGER PRIMARY KEY, requested_game_id TEXT NOT NULL REFERENCES battles(id),
 game_id TEXT NOT NULL REFERENCES battles(id), side TEXT NOT NULL CHECK(side IN('p1','p2')),
 version_id TEXT REFERENCES team_versions(id), linked_at TEXT NOT NULL,
 provenance TEXT NOT NULL CHECK(provenance='explicit_user_selection')
);
INSERT INTO game_team_link_events SELECT * FROM game_team_link_events_v3;
DROP TABLE game_team_link_events_v3;
DROP TABLE team_versions_v3;
CREATE INDEX game_team_current ON game_team_link_events(game_id,side,sequence DESC);
CREATE TRIGGER immutable_team_version_update BEFORE UPDATE ON team_versions BEGIN SELECT RAISE(ABORT,'immutable version'); END;
CREATE TRIGGER immutable_team_version_delete BEFORE DELETE ON team_versions BEGIN SELECT RAISE(ABORT,'immutable version'); END;
CREATE TRIGGER immutable_team_link_update BEFORE UPDATE ON game_team_link_events BEGIN SELECT RAISE(ABORT,'immutable assertion'); END;
CREATE TRIGGER immutable_team_link_delete BEFORE DELETE ON game_team_link_events BEGIN SELECT RAISE(ABORT,'immutable assertion'); END;
DROP TABLE schema_version;
CREATE TABLE schema_version(version INTEGER PRIMARY KEY CHECK(version=4));
INSERT INTO schema_version VALUES(4);
";

pub(crate) const MIGRATION_5: &str = "
ALTER TABLE teams ADD COLUMN archived_at TEXT;
CREATE INDEX active_teams ON teams(archived_at);
DROP TABLE schema_version;
CREATE TABLE schema_version(version INTEGER PRIMARY KEY CHECK(version=5));
INSERT INTO schema_version VALUES(5);
";
pub(crate) const MIGRATION_6: &str = "
CREATE TABLE manual_sets(
 id TEXT PRIMARY KEY, revision INTEGER NOT NULL CHECK(revision BETWEEN 1 AND 1000000000),
 created_at TEXT NOT NULL, updated_at TEXT NOT NULL,
 details TEXT NOT NULL CHECK(json_valid(details) AND length(CAST(details AS BLOB))<=16384)
);
CREATE TABLE manual_games(
 id TEXT PRIMARY KEY, set_id TEXT NOT NULL REFERENCES manual_sets(id),
 number INTEGER NOT NULL CHECK(number BETWEEN 1 AND 99),
 details TEXT NOT NULL CHECK(json_valid(details) AND length(CAST(details AS BLOB))<=16384),
 version_id TEXT REFERENCES team_versions(id),
 canonical_id TEXT UNIQUE REFERENCES battles(id), requested_id TEXT REFERENCES battles(id),
 own_side TEXT CHECK(own_side IN('p1','p2')), linked_at TEXT,
 UNIQUE(set_id,number),
 CHECK((canonical_id IS NULL AND requested_id IS NULL AND own_side IS NULL AND linked_at IS NULL)
    OR (canonical_id IS NOT NULL AND requested_id IS NOT NULL AND own_side IS NOT NULL AND linked_at IS NOT NULL))
);
CREATE INDEX manual_sets_order ON manual_sets(created_at DESC,id);
CREATE TABLE manual_set_history(
 sequence INTEGER PRIMARY KEY, set_id TEXT NOT NULL REFERENCES manual_sets(id),
 revision INTEGER NOT NULL, at TEXT NOT NULL, action TEXT NOT NULL,
 snapshot TEXT NOT NULL CHECK(json_valid(snapshot) AND length(CAST(snapshot AS BLOB))<=2097152),
 UNIQUE(set_id,revision)
);
CREATE TRIGGER immutable_set_history_update BEFORE UPDATE ON manual_set_history BEGIN SELECT RAISE(ABORT,'immutable assertion'); END;
CREATE TRIGGER immutable_set_history_delete BEFORE DELETE ON manual_set_history BEGIN SELECT RAISE(ABORT,'immutable assertion'); END;
DROP TABLE schema_version;
CREATE TABLE schema_version(version INTEGER PRIMARY KEY CHECK(version=6));
INSERT INTO schema_version VALUES(6);
";
pub(crate) const MIGRATION_7:&str="
CREATE TABLE game_note_events(
 game_id TEXT NOT NULL REFERENCES battles(id), revision INTEGER NOT NULL CHECK(revision BETWEEN 1 AND 1000000000),
 text TEXT NOT NULL CHECK(length(CAST(text AS BLOB))<=4096), updated_at TEXT NOT NULL,
 PRIMARY KEY(game_id,revision)
);
CREATE TRIGGER immutable_game_note_update BEFORE UPDATE ON game_note_events BEGIN SELECT RAISE(ABORT,'immutable note'); END;
CREATE TRIGGER immutable_game_note_delete BEFORE DELETE ON game_note_events BEGIN SELECT RAISE(ABORT,'immutable note'); END;
CREATE INDEX manual_set_played_date ON manual_sets(json_extract(details,'$.played_date'));
CREATE INDEX manual_set_tournament ON manual_sets(json_extract(details,'$.event'));
CREATE INDEX manual_game_version ON manual_games(version_id,set_id);
DROP TABLE schema_version;
CREATE TABLE schema_version(version INTEGER PRIMARY KEY CHECK(version=7));
INSERT INTO schema_version VALUES(7);
";

pub(crate) const MIGRATION_8:&str="
CREATE TABLE record_notes(
 id TEXT PRIMARY KEY, game_id TEXT REFERENCES battles(id), set_id TEXT REFERENCES manual_sets(id), created_at TEXT NOT NULL,
 CHECK((game_id IS NULL)<>(set_id IS NULL))
);
CREATE INDEX record_notes_game ON record_notes(game_id,created_at DESC,id);
CREATE INDEX record_notes_set ON record_notes(set_id,created_at DESC,id);
CREATE TABLE record_note_events(
 note_id TEXT NOT NULL REFERENCES record_notes(id), revision INTEGER NOT NULL CHECK(revision BETWEEN 1 AND 1000000000),
 text TEXT NOT NULL CHECK(length(CAST(text AS BLOB))<=4096), deleted INTEGER NOT NULL CHECK(deleted IN(0,1)), updated_at TEXT NOT NULL,
 PRIMARY KEY(note_id,revision)
);
INSERT INTO record_notes
 SELECT lower(hex(randomblob(16))),game_id,NULL,updated_at FROM game_note_events e
 WHERE revision=(SELECT MAX(revision) FROM game_note_events WHERE game_id=e.game_id) AND trim(text)<>'';
INSERT INTO record_note_events SELECT n.id,1,e.text,0,e.updated_at FROM record_notes n JOIN game_note_events e ON e.game_id=n.game_id
 WHERE e.revision=(SELECT MAX(revision) FROM game_note_events WHERE game_id=e.game_id);
INSERT INTO record_notes SELECT lower(hex(randomblob(16))),NULL,id,created_at FROM manual_sets WHERE trim(json_extract(details,'$.notes'))<>'';
INSERT INTO record_note_events SELECT n.id,1,json_extract(s.details,'$.notes'),0,s.updated_at FROM record_notes n JOIN manual_sets s ON s.id=n.set_id;
CREATE TRIGGER immutable_record_note_update BEFORE UPDATE ON record_notes BEGIN SELECT RAISE(ABORT,'immutable note target'); END;
CREATE TRIGGER immutable_record_note_delete BEFORE DELETE ON record_notes BEGIN SELECT RAISE(ABORT,'immutable note target'); END;
CREATE TRIGGER immutable_record_note_event_update BEFORE UPDATE ON record_note_events BEGIN SELECT RAISE(ABORT,'immutable note assertion'); END;
CREATE TRIGGER immutable_record_note_event_delete BEFORE DELETE ON record_note_events BEGIN SELECT RAISE(ABORT,'immutable note assertion'); END;
DROP TABLE schema_version;
CREATE TABLE schema_version(version INTEGER PRIMARY KEY CHECK(version=8));
INSERT INTO schema_version VALUES(8);
";
pub(crate) const MIGRATION_9: &str = "
CREATE TABLE auto_set_settings(
 singleton INTEGER PRIMARY KEY CHECK(singleton=1),
 player TEXT NOT NULL CHECK(length(CAST(player AS BLOB))<=128),
 enabled INTEGER NOT NULL CHECK(enabled IN(0,1)),
 revision INTEGER NOT NULL CHECK(revision BETWEEN 1 AND 1000000000)
);
INSERT INTO auto_set_settings VALUES(1,'',1,1);
CREATE TABLE captured_series_seen(
 series_id TEXT PRIMARY KEY CHECK(length(series_id)=64),
 anchor_game_id TEXT NOT NULL REFERENCES battles(id)
);
CREATE TABLE captured_set_sources(
 series_id TEXT PRIMARY KEY CHECK(length(series_id)=64),
 set_id TEXT NOT NULL UNIQUE REFERENCES manual_sets(id),
 anchor_game_id TEXT NOT NULL REFERENCES battles(id),
 own_player TEXT NOT NULL CHECK(length(own_player) BETWEEN 1 AND 128),
 automatic INTEGER NOT NULL CHECK(automatic IN(0,1))
);
CREATE TABLE captured_set_issues(
 series_id TEXT PRIMARY KEY CHECK(length(series_id)=64),
 message TEXT NOT NULL CHECK(length(CAST(message AS BLOB))<=1024)
);
DROP TABLE schema_version;
CREATE TABLE schema_version(version INTEGER PRIMARY KEY CHECK(version=9));
INSERT INTO schema_version VALUES(9);
";

pub(crate) const MIGRATION_10: &str = "
CREATE TABLE capture_settings(
 singleton INTEGER PRIMARY KEY CHECK(singleton=1),
 paused INTEGER NOT NULL CHECK(paused IN(0,1))
);
INSERT INTO capture_settings VALUES(1,COALESCE(
 (SELECT CASE WHEN granted=1 AND enabled=0 THEN 1 ELSE 0 END FROM companion_preferences WHERE singleton=1),0));
DROP TABLE companion_preferences;
CREATE TABLE paired_extensions(
 id INTEGER PRIMARY KEY AUTOINCREMENT,
 token_hash TEXT NOT NULL UNIQUE CHECK(length(token_hash)=64 AND token_hash NOT GLOB '*[^0-9a-f]*'),
 origin TEXT NOT NULL UNIQUE CHECK(length(origin) BETWEEN 17 AND 96 AND (origin GLOB 'chrome-extension://*' OR origin GLOB 'moz-extension://*') AND origin NOT GLOB '*/'),
 name TEXT NOT NULL CHECK(length(name) BETWEEN 1 AND 64),
 created_at TEXT NOT NULL,
 last_seen_at TEXT NOT NULL
);
CREATE TRIGGER paired_extensions_limit BEFORE INSERT ON paired_extensions
WHEN (SELECT count(*) FROM paired_extensions)>=16
BEGIN SELECT RAISE(ABORT,'paired extension limit'); END;
DROP TABLE schema_version;
CREATE TABLE schema_version(version INTEGER PRIMARY KEY CHECK(version=10));
INSERT INTO schema_version VALUES(10);
";

pub(crate) const RESTORE_PAIRED_EXTENSIONS: &str = "
CREATE TABLE paired_extensions(
 id INTEGER PRIMARY KEY AUTOINCREMENT,
 token_hash TEXT NOT NULL UNIQUE CHECK(length(token_hash)=64 AND token_hash NOT GLOB '*[^0-9a-f]*'),
 origin TEXT NOT NULL UNIQUE CHECK(length(origin) BETWEEN 17 AND 96 AND (origin GLOB 'chrome-extension://*' OR origin GLOB 'moz-extension://*') AND origin NOT GLOB '*/'),
 name TEXT NOT NULL CHECK(length(name) BETWEEN 1 AND 64),
 created_at TEXT NOT NULL,
 last_seen_at TEXT NOT NULL
);
CREATE TRIGGER paired_extensions_limit BEFORE INSERT ON paired_extensions
WHEN (SELECT count(*) FROM paired_extensions)>=16
BEGIN SELECT RAISE(ABORT,'paired extension limit'); END;
";

pub(crate) const MIGRATION_12: &str = "
DROP TABLE schema_version;
CREATE TABLE schema_version(version INTEGER PRIMARY KEY CHECK(version=12));
INSERT INTO schema_version VALUES(12);
";

pub(crate) const MIGRATION_13: &str = "
CREATE TABLE update_settings(
 singleton INTEGER PRIMARY KEY CHECK(singleton=1),
 auto_check INTEGER CHECK(auto_check IS NULL OR auto_check IN(0,1)),
 last_checked_at TEXT CHECK(last_checked_at IS NULL OR length(last_checked_at) BETWEEN 20 AND 32),
 skipped_version TEXT CHECK(skipped_version IS NULL OR (length(skipped_version) BETWEEN 5 AND 64 AND skipped_version NOT GLOB '*[^0-9A-Za-z.+-]*'))
);
INSERT INTO update_settings VALUES(1,NULL,NULL,NULL);
DROP TABLE schema_version;
CREATE TABLE schema_version(version INTEGER PRIMARY KEY CHECK(version=13));
INSERT INTO schema_version VALUES(13);
";
