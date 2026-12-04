use super::*;

impl Workspace {
    pub(super) fn render_set_detail(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        if self.sets.replay_target.is_some() {
            return self.render_set_replay_picker(cx);
        }
        if self.sets.game_editing {
            return self.render_set_game_editor(cx);
        }
        let mut view = ui::panel();
        if let Some(error) = &self.sets.failure {
            view = view.child(ui::error(error.clone()));
            if let Some(set) = &self.sets.selected {
                let id = set.saved.id.clone();
                view = view.child(
                    ui::action("reload-changed-set", "Reload set")
                        .icon(ui::glyph("restart"))
                        .tooltip("Reload this set and discard unsaved set/game edits")
                        .disabled(self.sets.busy)
                        .on_click(cx.listener(move |v, _, _, cx| {
                            v.open_set(id.clone());
                            cx.notify();
                        })),
                );
            }
        }
        if let Some(notice) = &self.sets.notice {
            view = view.child(ui::muted(notice.clone()));
        }
        if self.sets.detail_loading {
            return view.child(ui::muted("Opening saved set…"));
        }
        if self.sets.editing {
            let editing = self.sets.selected.is_some();
            return view
                .child(ui::heading(if editing { "Edit set" } else { "Add set" }))
                .child(self.sets.fields.render())
                .child(
                    ui::row()
                        .child(
                            ui::action(
                                "save-set",
                                if self.sets.busy {
                                    "Saving…"
                                } else if editing {
                                    "Save changes"
                                } else {
                                    "Save set"
                                },
                            )
                            .icon(ui::glyph("save"))
                            .disabled(self.sets.busy)
                            .on_click(cx.listener(|v, _, _, cx| {
                                v.save_set(cx);
                                cx.notify();
                            })),
                        )
                        .child(
                            ui::action("cancel-set", "Cancel")
                                .icon(ui::glyph("close"))
                                .disabled(self.sets.busy)
                                .on_click(cx.listener(|v, _, _, cx| {
                                    v.sets.editing = false;
                                    v.sets.failure = None;
                                    cx.notify();
                                })),
                        ),
                );
        }
        if let Some(set) = &self.sets.selected {
            if let Some(source) = &set.saved.capture {
                view=view.child(ui::row()
                    .child(ui::muted(format!("Showdown series · perspective {} · automatic updates {}",source.own_player,if source.automatic{"allowed"}else{"paused"})))
                    .child(ui::action("set-capture-updates",if source.automatic{"Pause automatic updates"}else{"Resume automatic updates"})
                        .icon(ui::glyph(if source.automatic{"pause"}else{"play"})).disabled(self.sets.busy)
                        .on_click(cx.listener(|v,_,_,cx|v.toggle_set_capture_updates(cx)))))
                    .child(ui::muted("Changing game order or replay links pauses updates for this set. Capture settings in Connect apply to all sets. This set keeps its original player."));
                if let Some(issue) = &source.issue {
                    view = view.child(ui::error(issue.clone()));
                }
            }
            view = view.child(
                ui::row()
                    .items_center()
                    .child(ui::section(title(set)))
                    .child(
                        ui::back("set-back", "Back")
                            .disabled(self.sets.busy)
                            .on_click(cx.listener(|v, _, _, cx| {
                                v.sets.selected = None;
                                v.sets.detail_epoch += 1;
                                v.cancel_game_editor();
                                v.sets.failure = None;
                                if let Some((page, offset)) = v.reports.activity_set_return.take() {
                                    v.navigate(page, cx);
                                    v.scroll.set_offset(offset);
                                    return;
                                }
                                v.refresh_sets();
                                v.refresh_set_options();
                                cx.notify();
                            })),
                    )
                    .child(
                        ui::action("set-edit", "Edit set")
                            .icon(ui::glyph("edit"))
                            .disabled(self.sets.busy)
                            .on_click(cx.listener(|v, _, w, cx| {
                                if let Some(s) = &v.sets.selected {
                                    v.sets.fields.load(&s.saved.details, w, cx);
                                }
                                v.scroll.set_offset(point(px(0.), px(0.)));
                                v.sets.editing = true;
                                v.cancel_game_editor();
                                cx.notify();
                            })),
                    )
                    .child(
                        ui::action("set-game-new", "Add game")
                            .icon(ui::glyph("plus"))
                            .disabled(self.sets.busy || set.saved.games.len() >= 99)
                            .on_click(cx.listener(|v, _, w, cx| {
                                v.edit_manual_game(None, w, cx);
                                cx.notify();
                            })),
                    ),
            );
            let details = &set.saved.details;
            let generation = details.generation.map(|g| format!("Gen {g}"));
            let played = details
                .played_date
                .as_ref()
                .map(|date| format!("Played {date}"));
            let best_of = format!("BO{}", details.best_of);
            let context = [
                Some(best_of.as_str()),
                details.stage.as_deref(),
                details.format.as_deref(),
                generation.as_deref(),
                played.as_deref(),
            ]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" · ");
            view = view.child(ui::muted(context));
            if !set.saved.games.is_empty() || details.reported != R::Unknown {
                let assessment = &set.assessment;
                let mut result = match assessment.basis {
                    SetResultBasis::Bye => "Set result: Bye".to_owned(),
                    SetResultBasis::Unavailable => "Set result unknown".to_owned(),
                    SetResultBasis::Conflict => "Set result needs review".to_owned(),
                    basis_value => format!(
                        "Set result: {} · {}",
                        assessment.resolved.label(),
                        basis(basis_value)
                    ),
                };
                if details.reported != R::Unknown && details.reported != assessment.resolved {
                    result.push_str(&format!(" · Reported {}", details.reported.label()));
                }
                if assessment.derived != R::Unknown && assessment.derived != assessment.resolved {
                    result.push_str(&format!(" · From games: {}", assessment.derived.label()));
                }
                view = view.child(div().child(result));
                if !set.saved.games.is_empty() {
                    view = view.child(ui::muted(format!(
                        "Games {}–{}–{} (W–L–D) · {} unknown · {} · Replays linked: {}/{}",
                        assessment.wins,
                        assessment.losses,
                        assessment.draws,
                        assessment.unknown_games,
                        ui::quantity(
                            assessment.missing_games as usize,
                            "missing slot",
                            "missing slots"
                        ),
                        assessment.linked_games,
                        set.saved.games.len(),
                    )));
                }
            }
            view = view.child(ui::section_pager(
                "set-issues",
                self.sets.detail_pages[1],
                set.assessment.issues.len(),
                cx,
                |view, page| view.sets.detail_pages[1] = page,
            ));
            for issue in &set.assessment.issues
                [ui::page_range(self.sets.detail_pages[1], set.assessment.issues.len())]
            {
                view = view.child(ui::error(issue.clone()));
            }
            if let Some(preview) = set.games.first() {
                view = view.child(
                    ui::record_card(true)
                        .max_w(px(ui::MATCHUP_CARD_WIDTH))
                        .mx_auto()
                        .p_3()
                        .child(self.set_previews(set, preview, window)),
                );
            }
            view = view.child(self.render_set_notes(cx));
            if set.saved.games.is_empty() {
                view = view.child(ui::muted("No games recorded yet."));
            }
            view = view.child(ui::section_pager(
                "set-detail-games",
                self.sets.detail_pages[0],
                set.saved.games.len(),
                cx,
                |view, page| {
                    view.sets.detail_pages[0] = page;
                    view.trim_evidence();
                    view.load_set_detail_evidence();
                },
            ));
            for game in
                &set.saved.games[ui::page_range(self.sets.detail_pages[0], set.saved.games.len())]
            {
                let edit_id = game.id.clone();
                let attach_id = game.id.clone();
                let remove_id = game.id.clone();
                let mut row = div()
                    .w_full()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .border_t_1()
                    .border_color(rgb(crate::ui::palette::BORDER_SOFT))
                    .pt_4()
                    .child(
                        ui::row()
                            .items_center()
                            .child(ui::section(format!("Game {}", game.details.number)))
                            .child(ui::muted(game_outcome(set, game)))
                            .child(
                                ui::action(
                                    SharedString::from(format!("game-edit-{}", game.id)),
                                    "Edit game",
                                )
                                .icon(ui::glyph("edit"))
                                .disabled(self.sets.busy)
                                .on_click(cx.listener(
                                    move |v, _, w, cx| {
                                        v.edit_manual_game(Some(edit_id.clone()), w, cx);
                                        cx.notify();
                                    },
                                )),
                            ),
                    );
                if let Some(link) = &game.replay {
                    let watch = link.canonical_id.clone();
                    row =
                        row.child(
                            ui::row()
                                .items_center()
                                .child(ui::muted(format!(
                                    "{} vs {} · Your side: {}",
                                    link.p1.as_deref().unwrap_or("Player 1"),
                                    link.p2.as_deref().unwrap_or("Player 2"),
                                    if link.own_side == Side::P1 {
                                        "Player 1"
                                    } else {
                                        "Player 2"
                                    }
                                )))
                                .child(self.game_notes_button(link.canonical_id.clone(), cx))
                                .child(
                                    ui::action(
                                        SharedString::from(format!("manual-watch-{}", game.id)),
                                        "Watch replay",
                                    )
                                    .icon(ui::glyph("play"))
                                    .on_click(cx.listener(
                                        move |v, _, _, cx| v.open_replay(watch.clone(), cx),
                                    )),
                                )
                                .child(
                                    ui::action(
                                        SharedString::from(format!("manual-detach-{}", game.id)),
                                        "Detach replay",
                                    )
                                    .icon(ui::glyph("unlink"))
                                    .disabled(self.sets.busy)
                                    .on_click(cx.listener(
                                        move |v, _, _, cx| {
                                            v.attach_set_replay(Some(attach_id.clone()), cx);
                                            cx.notify();
                                        },
                                    )),
                                ),
                        );
                } else {
                    row = row.child(
                        ui::row()
                            .child(ui::muted("Replay not attached"))
                            .child(
                                ui::action(
                                    SharedString::from(format!("manual-attach-{}", game.id)),
                                    "Attach saved replay",
                                )
                                .icon(ui::glyph("link"))
                                .disabled(self.sets.busy)
                                .on_click(cx.listener(
                                    move |v, _, _, cx| {
                                        v.sets.replay_filter = LibraryFilter::default();
                                        v.sets.replay_filter.search =
                                            ui::optional(&v.sets.replay_search, cx);
                                        v.pick_set_replay(attach_id.clone());
                                        cx.notify();
                                    },
                                )),
                            )
                            .child(
                                ui::action(
                                    SharedString::from(format!("manual-remove-{}", game.id)),
                                    "Remove manual entry",
                                )
                                .icon(ui::glyph("remove"))
                                .disabled(self.sets.busy)
                                .on_click(cx.listener(
                                    move |v, _, _, cx| {
                                        v.remove_set_game(remove_id.clone());
                                        cx.notify();
                                    },
                                )),
                            ),
                    );
                }
                row = row.child(ui::muted(format!(
                    "Played: {} · Team: {}",
                    game.details.played_date.as_deref().unwrap_or("unknown"),
                    if game.details.version_id.is_some() {
                        "saved version"
                    } else {
                        "unspecified"
                    }
                )));
                if !game.details.notes.is_empty() {
                    row = row.child(div().child(game.details.notes.clone()));
                }
                if let Some(summary) = set
                    .games
                    .iter()
                    .find(|p| p.id == game.id)
                    .and_then(|g| g.replay.as_ref())
                {
                    if let Some(link) = &game.replay {
                        row = row.child(self.ordered_game_details(summary, link.own_side, cx));
                    }
                } else {
                    row = row.child(ui::muted("Leads and backs unknown"));
                }
                view = view.child(row);
            }
            return view;
        }
        view
    }
}
