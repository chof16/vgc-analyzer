use super::*;

impl Workspace {
    pub(crate) fn render_game_notes(&self, dialog: bool, cx: &mut Context<Self>) -> Div {
        self.render_record_notes(if dialog { Kind::Dialog } else { Kind::Player }, cx)
    }

    pub(crate) fn render_set_notes(&self, cx: &mut Context<Self>) -> Div {
        self.render_record_notes(Kind::Set, cx)
    }

    pub(super) fn render_record_notes(&self, kind: Kind, cx: &mut Context<Self>) -> Div {
        let editor = self.notes.editor(kind);
        let prefix = match kind {
            Kind::Player => "player",
            Kind::Dialog => "dialog",
            Kind::Set => "set",
        };
        let mut body = div()
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .flex_shrink_0()
            // Leave room for focus outlines inside the player scroll viewport.
            .when(kind == Kind::Player, |body| body.px_1().pb_1())
            .when(kind != Kind::Dialog, |body| {
                body.child(ui::section(if kind == Kind::Set {
                    "Set notes"
                } else {
                    "Game notes"
                }))
            });
        if editor.loading {
            body = body.child(ui::muted("Loading saved notes…"));
        }
        body = body
            .child(
                Input::new(&editor.input)
                    .large()
                    .w_full()
                    .disabled(editor.busy || !editor.loaded),
            )
            .child(
                ui::row()
                    .child(
                        ui::action(
                            SharedString::from(format!("{prefix}-save-note")),
                            if editor.busy {
                                "Saving…"
                            } else if editor.editing.is_some() {
                                "Save changes"
                            } else {
                                "Add note"
                            },
                        )
                        .icon(ui::glyph(if editor.editing.is_some() {
                            "save"
                        } else {
                            "plus"
                        }))
                        .disabled(
                            editor.loading
                                || editor.busy
                                || !editor.loaded
                                || editor.input.read(cx).value().trim().is_empty(),
                        )
                        .on_click(cx.listener(move |v, _, _, cx| {
                            v.save_record_note(kind, None, cx);
                            cx.notify();
                        })),
                    )
                    .when(editor.editing.is_some(), |row| {
                        row.child(
                            ui::action(
                                SharedString::from(format!("{prefix}-cancel-edit")),
                                "Cancel edit",
                            )
                            .icon(ui::glyph("close"))
                            .disabled(editor.busy)
                            .on_click(cx.listener(
                                move |v, _, w, cx| {
                                    let e = v.notes.editor_mut(kind);
                                    e.editing = None;
                                    e.draft_id = uuid::Uuid::new_v4().to_string();
                                    e.input.update(cx, |s, cx| s.set_value("", w, cx));
                                    cx.notify();
                                },
                            )),
                        )
                    })
                    .child(
                        ui::action(
                            SharedString::from(format!("{prefix}-reload-notes")),
                            "Reload notes",
                        )
                        .icon(ui::glyph("restart"))
                        .disabled(editor.busy || editor.loading)
                        .on_click(cx.listener(move |v, _, _, cx| {
                            v.reload_record_notes(kind);
                            cx.notify();
                        })),
                    ),
            );
        if let Some(notice) = &editor.notice {
            body = body.child(
                div()
                    .text_color(rgb(0x20633e))
                    .font_semibold()
                    .child(notice.clone()),
            );
        }
        if let Some(error) = &editor.failure {
            body = body.child(ui::error(error.clone()));
        }
        let mut saved = div().w_full().min_w_0().flex().flex_col().gap_3();
        if editor.items.is_empty() && editor.loaded && !editor.loading && editor.failure.is_none() {
            saved = saved.child(ui::muted(if editor.offset == 0 {
                "No saved notes yet."
            } else {
                "No notes on this page."
            }));
        }
        for note in &editor.items {
            let edit = note.id.clone();
            let remove = note.id.clone();
            let revision = note.revision;
            let confirming = editor.confirm_remove.as_ref() == Some(&remove);
            saved = saved.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .border_t_1()
                    .border_color(rgb(crate::ui::palette::BORDER_SOFT))
                    .pt_3()
                    .child(div().child(note.text.clone()))
                    .child(
                        ui::row()
                            .items_center()
                            .child(ui::muted(ui::saved_at(&note.updated_at)))
                            .child(
                                ui::action(
                                    SharedString::from(format!("{prefix}-edit-{edit}")),
                                    "Edit",
                                )
                                .icon(ui::glyph("edit"))
                                .disabled(editor.busy || editor.loading)
                                .on_click(cx.listener(
                                    move |v, _, w, cx| {
                                        v.edit_record_note(kind, edit.clone(), w, cx);
                                        cx.notify();
                                    },
                                )),
                            )
                            .child(
                                ui::action(
                                    SharedString::from(format!("{prefix}-remove-{remove}")),
                                    if confirming {
                                        "Confirm removal"
                                    } else {
                                        "Remove"
                                    },
                                )
                                .icon(ui::glyph("remove"))
                                .disabled(editor.busy || editor.loading)
                                .on_click(cx.listener(
                                    move |v, _, _, cx| {
                                        if confirming {
                                            v.save_record_note(
                                                kind,
                                                Some((remove.clone(), revision)),
                                                cx,
                                            );
                                        } else {
                                            v.notes.editor_mut(kind).confirm_remove =
                                                Some(remove.clone());
                                        }
                                        cx.notify();
                                    },
                                )),
                            )
                            .when(confirming, |row| {
                                row.child(
                                    ui::action(
                                        SharedString::from(format!("{prefix}-keep-{}", note.id)),
                                        "Keep note",
                                    )
                                    .disabled(editor.busy)
                                    .on_click(cx.listener(
                                        move |v, _, _, cx| {
                                            v.notes.editor_mut(kind).confirm_remove = None;
                                            cx.notify();
                                        },
                                    )),
                                )
                            }),
                    ),
            );
        }
        body.child(
            div()
                .id(SharedString::from(format!("{prefix}-saved-notes")))
                .max_h(px(220.))
                .overflow_y_scroll()
                .when(kind == Kind::Player, |list| list.p_1())
                .child(saved),
        )
        .when(editor.offset > 0 || editor.has_more, |body| {
            body.child(
                ui::row()
                    .child(
                        ui::action(
                            SharedString::from(format!("{prefix}-notes-prev")),
                            "Previous notes",
                        )
                        .icon(ui::glyph("chevron-left"))
                        .disabled(editor.loading || editor.busy || editor.offset == 0)
                        .on_click(cx.listener(move |v, _, _, cx| {
                            v.notes.editor_mut(kind).offset =
                                v.notes.editor(kind).offset.saturating_sub(10);
                            v.reload_record_notes(kind);
                            cx.notify();
                        })),
                    )
                    .child(ui::muted(format!("Page {}", editor.offset / 10 + 1)))
                    .child(
                        ui::action(
                            SharedString::from(format!("{prefix}-notes-next")),
                            "Next notes",
                        )
                        .icon(ui::glyph("chevron-right"))
                        .disabled(editor.loading || editor.busy || !editor.has_more)
                        .on_click(cx.listener(move |v, _, _, cx| {
                            v.notes.editor_mut(kind).offset += 10;
                            v.reload_record_notes(kind);
                            cx.notify();
                        })),
                    ),
            )
        })
    }
}
