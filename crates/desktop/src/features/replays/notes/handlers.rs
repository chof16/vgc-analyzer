use super::*;

impl Workspace {
    pub(crate) fn load_game_notes(&mut self, dialog: bool, id: String) {
        self.open_note_target(
            if dialog { Kind::Dialog } else { Kind::Player },
            NoteTarget::Game(id),
        );
    }

    pub(crate) fn load_set_notes(&mut self, id: String) {
        let target = NoteTarget::Set(id);
        if self.notes.set.target.as_ref() != Some(&target) {
            self.open_note_target(Kind::Set, target);
        }
    }

    pub(super) fn open_note_target(&mut self, kind: Kind, target: NoteTarget) {
        let editor = self.notes.editor_mut(kind);
        editor.target = Some(target);
        editor.items.clear();
        editor.offset = 0;
        editor.reset_draft = true;
        editor.editing = None;
        editor.confirm_remove = None;
        editor.notice = None;
        editor.notice_task = None;
        editor.busy = false;
        editor.loaded = false;
        editor.draft_id = uuid::Uuid::new_v4().to_string();
        self.reload_record_notes(kind);
    }

    pub(super) fn reload_record_notes(&mut self, kind: Kind) {
        let Some(service) = self.service.clone() else {
            return;
        };
        let editor = self.notes.editor_mut(kind);
        let Some(target) = editor.target.clone() else {
            return;
        };
        editor.epoch += 1;
        editor.loading = true;
        editor.failure = None;
        let epoch = editor.epoch;
        let offset = editor.offset;
        self.launch(async move {
            crate::workspace::Event::Note(Event::Loaded(
                kind,
                epoch,
                service.record_notes(target, offset).await,
            ))
        });
    }

    pub(super) fn save_record_note(
        &mut self,
        kind: Kind,
        remove: Option<(String, u32)>,
        cx: &mut Context<Self>,
    ) {
        let Some(service) = self.service.clone() else {
            return;
        };
        let editor = self.notes.editor_mut(kind);
        if editor.loading || editor.busy || !editor.loaded {
            return;
        }
        let Some(target) = editor.target.clone() else {
            return;
        };
        let text = editor.input.read(cx).value().to_string();
        let removing = remove.is_some();
        if !removing && text.trim().is_empty() {
            return;
        }
        if !removing && let Err(error) = vgc_core::validate_notes(&text) {
            editor.failure = Some(error.message);
            return;
        }
        let (id, revision, change) = if let Some((id, revision)) = remove {
            (id, revision, Change::Removed)
        } else if let Some((id, revision)) = &editor.editing {
            (id.clone(), *revision, Change::Edited)
        } else {
            (editor.draft_id.clone(), 0, Change::Added)
        };
        let text = if removing { String::new() } else { text };
        let epoch = editor.epoch;
        editor.busy = true;
        editor.failure = None;
        editor.notice = None;
        self.launch(async move {
            crate::workspace::Event::Note(Event::Saved(
                kind,
                epoch,
                change,
                service
                    .write_record_note(target, id, revision, text, removing)
                    .await,
            ))
        });
    }

    pub(crate) fn receive_note(
        &mut self,
        event: Event,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            Event::Loaded(kind, epoch, result) => {
                let editor = self.notes.editor_mut(kind);
                if epoch != editor.epoch {
                    return;
                }
                editor.loading = false;
                match result {
                    Ok(page) => {
                        editor.items = page.notes;
                        editor.has_more = page.has_more;
                        editor.loaded = true;
                        if editor.reset_draft {
                            editor.input.update(cx, |s, cx| s.set_value("", window, cx));
                            editor.reset_draft = false;
                        }
                    }
                    Err(e) => editor.failure = Some(e.message),
                }
            }
            Event::Saved(kind, epoch, change, result) => {
                let editor = self.notes.editor_mut(kind);
                if epoch != editor.epoch {
                    return;
                }
                editor.busy = false;
                match result {
                    Ok(note) => {
                        if !matches!(change, Change::Removed)
                            || editor
                                .editing
                                .as_ref()
                                .is_some_and(|(id, _)| id == &note.id)
                        {
                            editor.input.update(cx, |s, cx| s.set_value("", window, cx));
                            editor.editing = None;
                            editor.draft_id = uuid::Uuid::new_v4().to_string();
                        }
                        editor.confirm_remove = None;
                        editor.notice = Some(change.message().into());
                        editor.failure = None;
                        editor.offset = 0;
                        self.reload_record_notes(kind);
                        let task = cx.spawn_in(window, async move |view, cx| {
                            cx.background_executor().timer(Duration::from_secs(3)).await;
                            let _ = view.update_in(cx, |v, window, cx| {
                                v.notes.editor_mut(kind).notice = None;
                                if v.notes.dialog_open {
                                    window.refresh();
                                }
                                cx.notify();
                            });
                        });
                        self.notes.editor_mut(kind).notice_task = Some(task);
                    }
                    Err(e) => editor.failure = Some(e.message),
                }
            }
        }
        if self.notes.dialog_open {
            window.refresh();
        }
    }

    pub(super) fn edit_record_note(
        &mut self,
        kind: Kind,
        id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let editor = self.notes.editor_mut(kind);
        if editor.busy {
            return;
        }
        let Some(note) = editor.items.iter().find(|n| n.id == id) else {
            return;
        };
        editor.editing = Some((note.id.clone(), note.revision));
        editor.confirm_remove = None;
        editor.input.update(cx, |s, cx| {
            s.set_value(note.text.clone(), window, cx);
            s.focus(window, cx);
        });
        editor.notice = None;
        editor.failure = None;
    }

    pub(crate) fn open_game_notes_dialog(
        &mut self,
        id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.notes.dialog_open = true;
        self.load_game_notes(true, id);
        let entity = cx.entity();
        window.open_dialog(cx, move |dialog, window, cx| {
            let body = entity.update(cx, |v, cx| v.render_game_notes(true, cx));
            let cancel = entity.clone();
            let closed = entity.clone();
            dialog
                .title("Game notes")
                .button_props(
                    gpui_component::dialog::DialogButtonProps::default().cancel_text("Close"),
                )
                .w(px(
                    (f32::from(window.viewport_size().width) - 48.).clamp(280., 720.)
                ))
                .child(body)
                .close_button(false)
                .overlay_closable(!entity.read(cx).notes.dialog.busy)
                .on_cancel(move |_, _, cx| !cancel.read(cx).notes.dialog.busy)
                .on_close(move |_, _, cx| {
                    closed.update(cx, |v, cx| {
                        v.notes.dialog_open = false;
                        v.notes.dialog.epoch += 1;
                        cx.notify();
                    });
                })
                .footer(move |_, cancel, window, cx| vec![cancel(window, cx)])
        });
    }

    pub(crate) fn game_notes_button(&self, id: String, cx: &mut Context<Self>) -> Button {
        ui::action(SharedString::from(format!("game-notes-{id}")), "Notes")
            .icon(ui::glyph("notes"))
            .on_click(cx.listener(move |v, _, w, cx| {
                v.open_game_notes_dialog(id.clone(), w, cx);
                cx.notify();
            }))
    }
}
