use super::*;

impl Workspace {
    pub(super) fn confirm_archive_team(
        &mut self,
        id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.teams.saving || self.teams.archiving || self.teams.loading {
            return;
        }
        let Some(team) = self.teams.items.iter().find(|t| t.id == id) else {
            return;
        };
        self.teams.archive_target = Some((team.id.clone(), team.name.clone()));
        self.teams.archive_failure = None;
        let entity = cx.entity();
        window.open_dialog(cx, move |dialog, _, cx| {
            let state = &entity.read(cx).teams;
            let name = state
                .archive_target
                .as_ref()
                .map(|(_, name)| name.as_str())
                .unwrap_or("Selected team");
            let busy = state.archiving;
            let mut body = div()
                .flex()
                .flex_col()
                .gap_3()
                .child(format!("Archiving ‘{name}’ removes it from saved teams and prevents new imports or links. Existing versions, links and history stay in your library."));
            if let Some(error) = &state.archive_failure {
                body = body.child(ui::error(error.clone()));
            }
            if busy {
                body = body.child(ui::muted("Archiving team…"));
            }
            let clear_target = |v: &mut Workspace, cx: &mut Context<Workspace>| {
                v.teams.archive_target = None;
                v.teams.archive_failure = None;
                cx.notify();
            };
            let cancel_entity = entity.clone();
            let close_entity = entity.clone();
            let ok_entity = entity.clone();
            let footer_entity = entity.clone();
            dialog
                .title("Archive team")
                .child(body)
                .close_button(false)
                .keyboard(!busy)
                .overlay_closable(!busy)
                .on_cancel(move |_, _, cx| !cancel_entity.read(cx).teams.archiving)
                .on_close(move |_, _, cx| close_entity.update(cx, clear_target))
                .on_ok(move |_, _, cx| {
                    ok_entity.update(cx, |v, cx| v.archive_team(cx));
                    false
                })
                .footer(move |_, _, _, _| {
                    let cancel = footer_entity.clone();
                    let confirm = footer_entity.clone();
                    let button = |id: &'static str| ui::button(id).w(px(176.)).disabled(busy);
                    vec![
                        button("cancel-archive-team")
                            .label("Cancel")
                            .on_click(move |_, window, cx| {
                                if !cancel.read(cx).teams.archiving {
                                    cancel.update(cx, clear_target);
                                    window.close_dialog(cx);
                                }
                            }),
                        button("confirm-archive-team")
                            .icon(ui::glyph("archive"))
                            .label("Archive team")
                            .danger()
                            .on_click(move |_, _, cx| {
                                confirm.update(cx, |v, cx| v.archive_team(cx));
                            }),
                    ]
                })
        });
    }

    pub(super) fn open_team_review(
        &mut self,
        draft: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let preview = if draft {
            self.teams.draft.as_ref().map(|d| d.preview().clone())
        } else {
            self.teams.version.as_ref().map(|v| v.preview.clone())
        };
        let Some(preview) = preview else {
            return;
        };
        self.open_team_sheet(preview, draft, window, cx);
    }

    pub(crate) fn open_team_sheet(
        &mut self,
        preview: TeamPreview,
        draft: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let members = preview.members.len();
        let sheet = cx.new(|_| SheetView { preview });
        self.teams.review_open = true;
        let entity = cx.entity();
        window.open_dialog(cx, move |dialog, window, cx| {
            let v = entity.read(cx);
            let saveable = draft
                && v.teams
                    .draft
                    .as_ref()
                    .is_some_and(|d| d.preview().saveable())
                && !v.teams.saving;
            let (width, _) = sheet_layout(window, members);
            let height = (f32::from(window.viewport_size().height) - 230.).max(140.);
            let mut body = div()
                .id("read-only-team-sheet")
                .w(width - px(SHEET_HORIZONTAL_INSETS))
                .min_w_0()
                .max_h(px(height))
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap_3();
            if draft && v.teams.team_id.is_none() {
                body = body.child(ui::field("Team name", &v.teams.name).flex_none());
            }
            body = body.child(sheet.clone());
            if draft {
                body = body.child(ui::muted(
                    "Omitted fields stay unspecified in the saved version.",
                ));
            }
            if let Some(error) = &v.teams.failure {
                body = body.child(ui::error(error.clone()));
            }
            if v.teams.saving {
                body = body.child(ui::muted("Saving team version…"));
            }
            let close_entity = entity.clone();
            let cancel_entity = entity.clone();
            let save_entity = entity.clone();
            let footer_entity = entity.clone();
            dialog
                .title(if draft {
                    "Confirm imported team"
                } else {
                    "Saved team sheet"
                })
                .w(width)
                .px(px(SHEET_PADDING))
                .margin_top(px(24.))
                .close_button(false)
                .overlay_closable(!v.teams.saving)
                .child(body)
                .on_cancel(move |_, _, cx| !cancel_entity.read(cx).teams.saving)
                .on_close(move |_, _, cx| {
                    close_entity.update(cx, |v, cx| {
                        v.teams.review_open = false;
                        cx.notify();
                    })
                })
                .on_ok(move |_, _, cx| {
                    if saveable {
                        save_entity.update(cx, |v, cx| v.save_team(cx));
                    }
                    false
                })
                .button_props(
                    gpui_component::dialog::DialogButtonProps::default().cancel_text(if draft {
                        "Back"
                    } else {
                        "Close"
                    }),
                )
                .footer(move |_, cancel, window, cx| {
                    if !draft {
                        return vec![cancel(window, cx)];
                    }
                    let back = footer_entity.clone();
                    let save = footer_entity.clone();
                    let teams = &footer_entity.read(cx).teams;
                    vec![
                        ui::back("back-paste-review", "Back")
                            .disabled(teams.saving)
                            .on_click(move |_, window, cx| {
                                if !back.read(cx).teams.saving {
                                    back.update(cx, |v, cx| {
                                        v.teams.review_open = false;
                                        cx.notify();
                                    });
                                    window.close_dialog(cx);
                                }
                            })
                            .into_any_element(),
                        ui::button("confirm-paste-save")
                            .icon(ui::glyph("save"))
                            .label(if teams.team_id.is_some() {
                                "Save version"
                            } else {
                                "Save team"
                            })
                            .primary()
                            .disabled(!saveable)
                            .on_click(move |_, _, cx| save.update(cx, |v, cx| v.save_team(cx)))
                            .into_any_element(),
                    ]
                })
        });
    }
}
