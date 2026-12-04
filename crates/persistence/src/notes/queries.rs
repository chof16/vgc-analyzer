use crate::*;

#[cfg(test)]
use vgc_core::GameNote;

use vgc_core::{NotePage, NoteTarget, RecordNote, set_error, validate_notes};

fn target(db: &Connection, target: &NoteTarget) -> Result<NoteTarget, AppError> {
    match target {
        NoteTarget::Game(id) => Ok(NoteTarget::Game(canonical(db, id)?)),
        NoteTarget::Set(id) => {
            teams::valid_uuid(id)?;
            let exists: bool = db
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM manual_sets WHERE id=?1)",
                    [id],
                    |r| r.get(0),
                )
                .map_err(storage)?;
            if !exists {
                return Err(set_error(
                    ErrorCode::InvalidInput,
                    "That saved set is unavailable. Reload the list.",
                ));
            }
            Ok(target.clone())
        }
    }
}

fn keys(target: &NoteTarget) -> (Option<&str>, Option<&str>) {
    match target {
        NoteTarget::Game(id) => (Some(id), None),
        NoteTarget::Set(id) => (None, Some(id)),
    }
}

fn note(
    db: &Connection,
    id: &str,
    target: &NoteTarget,
) -> Result<Option<(RecordNote, bool)>, AppError> {
    let (game, set) = keys(target);
    db.query_row("SELECT n.created_at,e.revision,e.text,e.deleted,e.updated_at FROM record_notes n JOIN record_note_events e ON e.note_id=n.id
        WHERE n.id=?1 AND n.game_id IS ?2 AND n.set_id IS ?3 ORDER BY e.revision DESC LIMIT 1",params![id,game,set],|r|Ok((RecordNote{id:id.into(),target:target.clone(),created_at:r.get(0)?,revision:r.get(1)?,text:r.get(2)?,updated_at:r.get(4)?},r.get(3)?))).optional().map_err(storage)
}

pub(crate) fn initial_set_note(db: &Connection, id: &str, text: &str) -> Result<(), AppError> {
    if text.trim().is_empty() {
        return Ok(());
    }
    validate_notes(text)?;
    let now = teams::now(db)?;
    let note_id = uuid::Uuid::new_v4().to_string();
    db.execute(
        "INSERT INTO record_notes VALUES(?1,NULL,?2,?3)",
        params![note_id, id, now],
    )
    .map_err(storage)?;
    db.execute(
        "INSERT INTO record_note_events VALUES(?1,1,?2,0,?3)",
        params![note_id, text, now],
    )
    .map_err(storage)?;
    Ok(())
}

impl Library {
    pub fn record_notes(&self, requested: &NoteTarget, offset: u32) -> Result<NotePage, AppError> {
        if offset > 1000 {
            return Err(error(ErrorCode::LimitExceeded));
        }
        let tx = self.0.unchecked_transaction().map_err(storage)?;
        let target = target(&tx, requested)?;
        let (game, set) = keys(&target);
        let ids=tx.prepare("SELECT n.id FROM record_notes n JOIN record_note_events e ON e.note_id=n.id
            WHERE n.game_id IS ?1 AND n.set_id IS ?2 AND e.revision=(SELECT MAX(revision) FROM record_note_events WHERE note_id=n.id) AND e.deleted=0
            ORDER BY n.created_at DESC,n.id LIMIT 11 OFFSET ?3").map_err(storage)?.query_map(params![game,set,offset],|r|r.get::<_,String>(0)).map_err(storage)?.collect::<Result<Vec<_>,_>>().map_err(storage)?;
        let has_more = ids.len() > 10;
        let notes = ids
            .iter()
            .take(10)
            .map(|id| {
                note(&tx, id, &target)?
                    .map(|(n, _)| n)
                    .ok_or_else(|| error(ErrorCode::Persistence))
            })
            .collect::<Result<_, _>>()?;
        tx.commit().map_err(storage)?;
        Ok(NotePage { notes, has_more })
    }
    pub fn write_record_note(
        &mut self,
        requested: &NoteTarget,
        note_id: &str,
        expected: u32,
        text: &str,
        remove: bool,
    ) -> Result<RecordNote, AppError> {
        teams::valid_uuid(note_id)?;
        validate_notes(text)?;
        if !remove && text.trim().is_empty() {
            return Err(set_error(
                ErrorCode::InvalidInput,
                "Write a note before saving.",
            ));
        }
        let tx = self
            .0
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(storage)?;
        let target = target(&tx, requested)?;
        let current = note(&tx, note_id, &target)?;
        let now = teams::now(&tx)?;
        if let Some((current, deleted)) = &current {
            if (*deleted && remove) || (!*deleted && !remove && current.text == text) {
                return Ok(current.clone());
            }
            if *deleted || current.revision != expected {
                return Err(set_error(
                    ErrorCode::Conflict,
                    "This note changed or was removed. Reload the notes before editing it.",
                ));
            }
        } else {
            if expected != 0 || remove {
                return Err(set_error(
                    ErrorCode::Conflict,
                    "That note is unavailable. Reload the notes.",
                ));
            }
            let exists: bool = tx
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM record_notes WHERE id=?1)",
                    [note_id],
                    |r| r.get(0),
                )
                .map_err(storage)?;
            if exists {
                return Err(set_error(
                    ErrorCode::Conflict,
                    "That note belongs to a different game or set.",
                ));
            }
            let (game, set) = keys(&target);
            let count: u32 = tx
                .query_row(
                    "SELECT count(*) FROM record_notes WHERE game_id IS ?1 AND set_id IS ?2",
                    params![game, set],
                    |r| r.get(0),
                )
                .map_err(storage)?;
            if count >= 1000 {
                return Err(set_error(
                    ErrorCode::LimitExceeded,
                    "This game or set has reached the 1000-note limit.",
                ));
            }
            tx.execute(
                "INSERT INTO record_notes VALUES(?1,?2,?3,?4)",
                params![note_id, game, set, now],
            )
            .map_err(storage)?;
        }
        let revision = current.as_ref().map_or(1, |(n, _)| n.revision + 1);
        let text = if remove {
            current
                .as_ref()
                .map(|(n, _)| n.text.as_str())
                .unwrap_or(text)
        } else {
            text
        };
        tx.execute(
            "INSERT INTO record_note_events VALUES(?1,?2,?3,?4,?5)",
            params![note_id, revision, text, remove, now],
        )
        .map_err(storage)?;
        let saved = note(&tx, note_id, &target)?
            .ok_or_else(|| error(ErrorCode::Persistence))?
            .0;
        tx.commit().map_err(storage)?;
        Ok(saved)
    }
}

fn canonical(db: &Connection, id: &str) -> Result<String, AppError> {
    teams::valid_uuid(id)?;
    db.query_row("SELECT id FROM battles WHERE id=COALESCE((SELECT canonical_id FROM battle_aliases WHERE alias_id=?1),?1)",[id],|r|r.get(0)).optional().map_err(storage)?.ok_or_else(||set_error(ErrorCode::InvalidInput,"That saved replay is unavailable. Reload the library."))
}

#[cfg(test)]
fn read(db: &Connection, id: &str) -> Result<GameNote, AppError> {
    let game_id = canonical(db, id)?;
    let row=db.query_row("SELECT revision,text,updated_at FROM game_note_events WHERE game_id=?1 ORDER BY revision DESC LIMIT 1",[&game_id],|r|Ok((r.get::<_,u32>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?))).optional().map_err(storage)?;
    let note = match row {
        Some((revision, text, at)) => GameNote {
            game_id,
            revision,
            text,
            updated_at: Some(at),
        },
        None => GameNote {
            game_id,
            revision: 0,
            text: String::new(),
            updated_at: None,
        },
    };
    validate_notes(&note.text)?;
    Ok(note)
}

impl Library {
    #[cfg(test)]
    pub fn game_note(&self, id: &str) -> Result<GameNote, AppError> {
        read(&self.0, id)
    }
    #[cfg(test)]
    pub fn save_game_note(
        &mut self,
        id: &str,
        expected: u32,
        text: &str,
    ) -> Result<GameNote, AppError> {
        validate_notes(text)?;
        let tx = self
            .0
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(storage)?;
        let current = read(&tx, id)?;
        if current.text == text {
            return Ok(current);
        }
        if current.revision != expected {
            return Err(set_error(
                ErrorCode::Conflict,
                "These game notes changed. Reload them before saving your edits.",
            ));
        }
        let revision = current.revision + 1;
        tx.execute(
            "INSERT INTO game_note_events VALUES(?1,?2,?3,?4)",
            params![current.game_id, revision, text, teams::now(&tx)?],
        )
        .map_err(storage)?;
        let note = read(&tx, &current.game_id)?;
        tx.commit().map_err(storage)?;
        Ok(note)
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
