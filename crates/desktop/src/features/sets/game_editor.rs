use super::*;

impl Workspace {
    pub(super) fn render_set_game_editor(&self, cx: &mut Context<Self>) -> Div {
        let mut view = ui::panel()
            .child(ui::heading(
                if self.sets.selected.as_ref().is_some_and(|set| {
                    set.saved
                        .games
                        .iter()
                        .any(|game| Some(&game.id) == self.sets.game_id.as_ref())
                }) {
                    "Edit game"
                } else {
                    "Add game"
                },
            ))
            .when_some(self.sets.failure.as_ref(), |view, failure| {
                view.child(ui::error(failure.clone()))
            })
            .child(
                ui::row()
                    .child(ui::field("Game order (1–99)", &self.sets.number))
                    .child(ui::select(
                        "Your reported result",
                        &self.sets.game_result,
                        "Unknown",
                    ))
                    .child(ui::field("Date played (optional)", &self.sets.game_date)),
            )
            .child(
                ui::field("Notes (optional)", &self.sets.game_notes)
                    .w_full()
                    .flex_none(),
            );
        if let Some(e) = &self.sets.picker_failure {
            view = view.child(ui::error(e.clone()));
        }
        if self.sets.team_loading {
            view = view.child(ui::muted("Loading saved teams…"));
        } else {
            view = view.child(
                ui::row()
                    .child(ui::select(
                        "Submitted team (optional)",
                        &self.sets.team_choice,
                        "Keep current / unspecified",
                    ))
                    .child(
                        ui::action("set-team-prev", "Previous teams")
                            .icon(ui::glyph("chevron-left"))
                            .disabled(self.sets.team_offset == 0)
                            .on_click(cx.listener(|v, _, _, cx| {
                                v.sets.team_offset = v.sets.team_offset.saturating_sub(10);
                                v.load_set_teams();
                                cx.notify();
                            })),
                    )
                    .child(
                        ui::action("set-team-next", "Next teams")
                            .icon(ui::glyph("chevron-right"))
                            .disabled(!self.sets.team_more)
                            .on_click(cx.listener(|v, _, _, cx| {
                                v.sets.team_offset += 10;
                                v.load_set_teams();
                                cx.notify();
                            })),
                    ),
            );
        }
        if self.sets.version_loading {
            view = view.child(ui::muted("Loading saved versions…"));
        } else if !self.sets.versions.is_empty() {
            view = view.child(
                ui::row()
                    .child(ui::select(
                        "Saved version",
                        &self.sets.version_choice,
                        "Choose a version",
                    ))
                    .child(
                        ui::action("set-version-prev", "Previous versions")
                            .icon(ui::glyph("chevron-left"))
                            .disabled(self.sets.version_offset == 0)
                            .on_click(cx.listener(|v, _, _, cx| {
                                v.sets.version_offset = v.sets.version_offset.saturating_sub(50);
                                v.load_set_versions(cx);
                                cx.notify();
                            })),
                    )
                    .child(
                        ui::action("set-version-next", "Next versions")
                            .icon(ui::glyph("chevron-right"))
                            .disabled(self.sets.versions.len() < 50)
                            .on_click(cx.listener(|v, _, _, cx| {
                                v.sets.version_offset += 50;
                                v.load_set_versions(cx);
                                cx.notify();
                            })),
                    ),
            );
        }
        view.child(ui::muted("A replay keeps its linked team version. If your side has no version, it uses the one you choose here. A different linked version blocks attachment."))
            .child(ui::row().child(ui::action("set-game-save",if self.sets.busy{"Saving…"}else{"Save game"}).icon(ui::glyph("save")).disabled(self.sets.busy||self.sets.team_loading||self.sets.version_loading).on_click(cx.listener(|v,_,_,cx|{v.save_set_game(cx);cx.notify();})))
                .child(ui::action("set-game-cancel","Cancel").icon(ui::glyph("close")).disabled(self.sets.busy).on_click(cx.listener(|v,_,_,cx|{v.cancel_game_editor();v.sets.failure=None;cx.notify();}))))
    }
}
