use super::*;
use gpui_component::select::Select;

impl Workspace {
    pub(super) fn render_set_replay_picker(&self, cx: &mut Context<Self>) -> Div {
        let game_number = self.sets.selected.as_ref().and_then(|set| {
            set.saved
                .games
                .iter()
                .find(|game| Some(&game.id) == self.sets.replay_target.as_ref())
                .map(|game| game.details.number)
        });
        let mut view = ui::panel()
            .max_w(px(960.))
            .child(ui::heading(game_number.map_or_else(
                || "Attach saved replay".to_owned(),
                |number| format!("Attach replay to game {number}"),
            )))
            .child(
                ui::row()
                    .child(ui::field("Player or format", &self.sets.replay_search))
                    .child(
                        ui::action("set-replay-search", "Search")
                            .icon(ui::glyph("search"))
                            .disabled(self.sets.busy)
                            .on_click(cx.listener(|v, _, _, cx| {
                                v.sets.replay_offset = 0;
                                v.sets.replay_filter.search =
                                    ui::optional(&v.sets.replay_search, cx);
                                v.load_set_replays();
                                cx.notify();
                            })),
                    )
                    .child(
                        ui::action("set-replay-cancel", "Cancel")
                            .icon(ui::glyph("close"))
                            .disabled(self.sets.busy)
                            .on_click(cx.listener(|v, _, _, cx| {
                                v.cancel_game_editor();
                                cx.notify();
                            })),
                    ),
            );
        if let Some(e) = &self.sets.picker_failure
            && self.sets.chosen_replay.is_none()
        {
            view = view.child(ui::error(e.clone()));
        }
        if self.sets.replay_loading {
            return view.child(ui::muted("Loading saved replay choices…"));
        }
        if self.sets.replays.is_empty() && self.sets.picker_failure.is_none() {
            view = view.child(ui::muted(if self.sets.replay_offset > 0 {
                "No replays on this page. Try the previous page."
            } else if self.sets.replay_filter.search.is_some() {
                "No matching replays. Try another player or format."
            } else {
                "No saved replays yet. Import one in Replays."
            }));
        }
        for replay in &self.sets.replays {
            let id = replay.id.clone();
            let p1 = replay.p1.clone().unwrap_or("Player 1".into());
            let p2 = replay.p2.clone().unwrap_or("Player 2".into());
            let labels = vec![format!("Player 1 · {p1}"), format!("Player 2 · {p2}")];
            let chosen = self.sets.chosen_replay.as_ref() == Some(&id);
            let reference = id.get(..8).unwrap_or(&id);
            let context = replay.series.as_ref().map_or_else(
                || "Single game".to_owned(),
                |series| format!("Game {} · BO{}", series.game, series.best_of),
            );
            view = view.child(
                ui::record_card(false)
                    .p_3()
                    .gap_2()
                    .child(
                        ui::row()
                            .items_center()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(220.))
                                    .child(
                                        div()
                                            .font_semibold()
                                            .child(format!("{p1} vs {p2} · {context}")),
                                    )
                                    .child(ui::muted(format!(
                                        "{} · {}",
                                        replay.format.as_deref().unwrap_or("Format unknown"),
                                        ui::outcome(&replay.outcome, replay),
                                    )))
                                    .child(ui::muted(format!(
                                        "Saved {} · Replay {reference}",
                                        ui::saved_at(&replay.imported_at)
                                    ))),
                            )
                            .child(
                                ui::action(
                                    SharedString::from(format!("set-replay-choice-{id}")),
                                    if chosen { "Selected" } else { "Select replay" },
                                )
                                .when(chosen, |button| button.icon(ui::glyph("check")))
                                .selected(chosen)
                                .disabled(self.sets.busy || chosen)
                                .on_click(cx.listener(
                                    move |v, _, w, cx| {
                                        v.sets.chosen_replay = Some(id.clone());
                                        v.sets.picker_failure = None;
                                        v.sets.side.update(cx, |s, cx| {
                                            s.set_items(labels.clone(), w, cx);
                                            s.set_selected_index(None, w, cx);
                                        });
                                        cx.notify();
                                    },
                                )),
                            ),
                    )
                    .when(chosen, |card| card.child(self.render_replay_attachment(cx))),
            );
        }
        view.child(
            ui::row()
                .child(
                    ui::action("set-replay-prev", "Previous replays")
                        .icon(ui::glyph("chevron-left"))
                        .disabled(self.sets.replay_offset == 0 || self.sets.busy)
                        .on_click(cx.listener(|v, _, _, cx| {
                            v.sets.replay_offset = v.sets.replay_offset.saturating_sub(10);
                            v.load_set_replays();
                            cx.notify();
                        })),
                )
                .child(
                    ui::action("set-replay-next", "Next replays")
                        .icon(ui::glyph("chevron-right"))
                        .disabled(!self.sets.replay_more || self.sets.busy)
                        .on_click(cx.listener(|v, _, _, cx| {
                            v.sets.replay_offset += 10;
                            v.load_set_replays();
                            cx.notify();
                        })),
                ),
        )
    }

    fn render_replay_attachment(&self, cx: &mut Context<Self>) -> Div {
        ui::panel()
            .gap_2()
            .child(
                ui::row()
                    .child(
                        ui::filter_field(
                            "Your recorded side",
                            Select::new(&self.sets.side)
                                .large()
                                .w_full()
                                .h_11()
                                .placeholder("Choose a side"),
                        )
                        .w(px(300.))
                        .flex_none(),
                    )
                    .child(
                        ui::action(
                            "set-replay-attach",
                            if self.sets.busy {
                                "Attaching…"
                            } else {
                                "Attach replay"
                            },
                        )
                        .icon(ui::glyph("link"))
                        .disabled(self.sets.busy)
                        .on_click(cx.listener(|v, _, _, cx| {
                            v.attach_set_replay(None, cx);
                            cx.notify();
                        })),
                    ),
            )
            .when_some(self.sets.picker_failure.as_ref(), |view, error| {
                view.child(ui::error(error.clone()))
            })
            .child(ui::muted(
                "If the replay and your reported result disagree, the game needs review.",
            ))
    }
}
