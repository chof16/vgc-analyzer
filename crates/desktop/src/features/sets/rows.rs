use super::*;

impl Workspace {
    pub(crate) fn invalidate_set_table(&self) {
        let top = self.sets.table_list.logical_scroll_top();
        self.sets.table_list.splice_focusable(
            0..self.sets.table_list.item_count(),
            self.sets.row_focus.iter().cloned().map(Some),
        );
        self.sets.table_list.scroll_to(top);
    }

    pub(crate) fn invalidate_set_evidence(&self, id: &str) {
        let top = self.sets.table_list.logical_scroll_top();
        for (index, set) in self.sets.items.iter().enumerate() {
            if index >= self.sets.table_list.item_count() {
                break;
            }
            if set
                .games
                .iter()
                .any(|game| game.replay.as_ref().is_some_and(|replay| replay.id == id))
            {
                self.sets
                    .table_list
                    .splice_focusable(index..index + 1, [Some(self.sets.row_focus[index].clone())]);
            }
        }
        self.sets.table_list.scroll_to(top);
    }

    pub(super) fn render_set_table_row(
        &mut self,
        index: usize,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let Some(set) = self.sets.items.get(index).cloned() else {
            return div();
        };
        let id = set.saved.id.clone();
        let open = id.clone();
        let expanded = self.sets.expanded.as_ref() == Some(&id);
        let details = &set.saved.details;
        let context = if set.saved.capture.is_some() {
            details.event.as_deref().unwrap_or("Showdown").to_owned()
        } else {
            title(&set)
        };
        let mut row = ui::record_card(true)
            .track_focus(&self.sets.row_focus[index])
            .child(
                ui::row()
                    .items_center()
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(160.))
                            .child(ui::record_kind(format!(
                                "SET · BO{} · {context}",
                                details.best_of
                            ))),
                    )
                    .child(
                        ui::action(
                            SharedString::from(format!("set-open-{id}")),
                            "Open set / notes",
                        )
                        .icon(ui::glyph("notes"))
                        .on_click(cx.listener(move |v, _, _, cx| {
                            v.open_set(open.clone());
                            cx.notify();
                        })),
                    )
                    .child(
                        ui::disclosure(
                            SharedString::from(format!("set-games-{id}")),
                            format!("Games ({})", set.saved.games.len()),
                            expanded,
                        )
                        .disabled(set.saved.games.is_empty())
                        .on_click(cx.listener(move |v, _, _, cx| {
                            v.sets.expanded =
                                (v.sets.expanded.as_ref() != Some(&id)).then(|| id.clone());
                            v.sets.expanded_page = 0;
                            v.invalidate_set_table();
                            v.trim_evidence();
                            cx.notify();
                        })),
                    ),
            );
        if let Some(issue) = set
            .saved
            .capture
            .as_ref()
            .and_then(|source| source.issue.as_ref())
        {
            row = row.child(ui::error(issue.clone()));
        }
        if let Some(preview) = set.games.first() {
            if let Some(replay) = &preview.replay {
                self.load_ratings(&replay.id);
            }
            row = row.child(self.set_previews(&set, preview, window));
        } else {
            row = row.child(ui::muted("No team preview recorded."));
        }
        if expanded {
            row = row.child(ui::section_pager(
                "expanded-set-games",
                self.sets.expanded_page,
                set.saved.games.len(),
                cx,
                |view, page| {
                    view.sets.expanded_page = page;
                    view.invalidate_set_table();
                    view.trim_evidence();
                },
            ));
            for game in
                &set.saved.games[ui::page_range(self.sets.expanded_page, set.saved.games.len())]
            {
                let mut header =
                    ui::game_card_header(game.details.number, game_outcome(&set, game));
                if let Some(link) = &game.replay {
                    let play = link.canonical_id.clone();
                    header = header
                        .child(self.game_notes_button(link.canonical_id.clone(), cx))
                        .child(
                            ui::action(
                                SharedString::from(format!("set-play-{}", game.id)),
                                "Watch replay",
                            )
                            .icon(ui::glyph("play"))
                            .on_click(
                                cx.listener(move |v, _, _, cx| v.open_replay(play.clone(), cx)),
                            ),
                        );
                } else {
                    header = header.child(ui::muted("Replay not attached"));
                }
                let mut child = ui::record_card(false).p_3().gap_2().child(header);
                if let Some(summary) = set
                    .games
                    .iter()
                    .find(|p| p.id == game.id)
                    .and_then(|g| g.replay.as_ref())
                {
                    self.observe(&summary.id);
                    if let Some(link) = &game.replay {
                        child = child.child(self.ordered_game_details(summary, link.own_side, cx));
                    }
                } else {
                    child = child.child(ui::muted("Leads and backs unknown"));
                }
                row = row.child(child);
            }
        }
        ui::matchup_list_item(row)
    }
}
