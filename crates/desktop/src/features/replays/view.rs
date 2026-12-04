use super::*;
use crate::ui::{filter_choice, filter_field};

pub(super) fn selection_row(label: &'static str, members: Option<Vec<String>>) -> Div {
    let unknown = members.is_none();
    let value = match members {
        None => "Unknown".into(),
        Some(names) if names.is_empty() => "None observed".into(),
        Some(names) => names.join(" · "),
    };
    div()
        .w_full()
        .min_w_0()
        .pb_2()
        .text_center()
        .when(label == "Leads", |v| {
            v.border_b_1()
                .border_color(rgb(crate::ui::palette::BORDER_SOFT))
        })
        .child(div().font_semibold().child(label))
        .child(
            div()
                .min_w_0()
                .when(unknown, |view| {
                    view.text_color(rgb(crate::ui::palette::MUTED))
                })
                .child(value),
        )
}

impl Workspace {
    fn library_matchup(
        &self,
        battle: &BattleSummary,
        result: Option<&CapturedSeriesResult>,
        window: &Window,
    ) -> Div {
        let left = crate::assets::preview(
            &self.rated_player_name(
                &battle.id,
                battle.p1.as_deref().unwrap_or("Player 1"),
                Side::P1,
            ),
            &battle.preview.p1,
            window,
        );
        let right = crate::assets::preview(
            &self.rated_player_name(
                &battle.id,
                battle.p2.as_deref().unwrap_or("Player 2"),
                Side::P2,
            ),
            &battle.preview.p2,
            window,
        );
        if battle.series.is_some() {
            let score = result
                .and_then(|series| series.score.as_ref())
                .map(|score| format!("{} – {}", score.p1, score.p2));
            let caption = result
                .is_some_and(|series| series.outcome == vgc_core::Outcome::Unknown)
                .then_some("Known games");
            ui::matchup_score(left, right, score, caption)
        } else {
            ui::preview_pair()
                .child(div().flex_1().min_w_0().child(left))
                .child(div().flex_1().min_w_0().child(right))
        }
    }

    pub(crate) fn summary_row(
        &self,
        battle: &BattleSummary,
        show_ratings: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        self.game_summary(battle, Some(self.matchup(battle, show_ratings)), cx)
            .py_3()
            .border_b_1()
            .border_color(rgb(crate::ui::palette::BORDER_SOFT))
    }

    fn game_summary(
        &self,
        battle: &BattleSummary,
        matchup: Option<String>,
        cx: &mut Context<Self>,
    ) -> Div {
        let id = battle.id.clone();
        ui::row()
            .min_w_0()
            .items_center()
            .child(
                div()
                    .flex_1()
                    .min_w(px(220.))
                    .children(matchup)
                    .child(ui::muted(format!(
                        "{} · {} · Saved {}",
                        battle.format.as_deref().unwrap_or("Format unknown"),
                        self.game_result(battle),
                        ui::saved_at(&battle.imported_at)
                    ))),
            )
            .child(self.game_notes_button(battle.id.clone(), cx))
            .child(
                ui::action(SharedString::from(format!("watch-{id}")), "Watch replay")
                    .icon(ui::glyph("play"))
                    .on_click(cx.listener(move |view, _, _, cx| view.open_replay(id.clone(), cx))),
            )
    }

    pub(crate) fn game_details(&self, battle: &BattleSummary, cx: &mut Context<Self>) -> Div {
        self.ordered_game_details(battle, Side::P1, cx)
    }

    pub(crate) fn ordered_game_details(
        &self,
        battle: &BattleSummary,
        left: Side,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut details = div()
            .w_full()
            .min_w_0()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap_3();
        match self.replays.observations.get(&battle.id) {
            Some(Ok(game)) => {
                let mut players = ui::preview_pair();
                for side in [left, left.opponent()] {
                    let name = match side {
                        Side::P1 => battle.p1.as_deref().unwrap_or("Player 1"),
                        Side::P2 => battle.p2.as_deref().unwrap_or("Player 2"),
                    };
                    let roles = vgc_analytics::observed_roles(&game.battle, side);
                    let back_label = if roles.backs.is_some() && !roles.backs_complete {
                        "Backs (partial)"
                    } else {
                        "Backs"
                    };
                    players = players.child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .child(
                                div()
                                    .w_full()
                                    .text_center()
                                    .font_semibold()
                                    .child(self.rated_player_name(&battle.id, name, side)),
                            )
                            .child(selection_row("Leads", roles.leads))
                            .child(selection_row(back_label, roles.backs)),
                    );
                }
                details = details.child(players);
            }
            Some(Err(failure)) => {
                details = details.child(ui::error(format!(
                    "Leads and backs unavailable. {}",
                    failure.message
                )))
            }
            None => details = details.child(ui::muted("Loading observed leads and backs…")),
        }
        let id = battle.id.clone();
        details = details.children(
            battle
                .warnings
                .iter()
                .filter(|warning| {
                    !warning.starts_with("Played time and user perspective remain unknown.")
                        && !warning.starts_with("Extension/JSON metadata is unverified;")
                })
                .map(|warning| ui::muted(warning.clone())),
        );
        if self
            .replays
            .observations
            .get(&battle.id)
            .is_some_and(Result::is_err)
        {
            details = details.child(
                div().flex().child(
                    ui::action(
                        SharedString::from(format!("reprocess-{id}")),
                        if self.replays.reprocessing {
                            "Retrying…"
                        } else {
                            "Retry leads & backs"
                        },
                    )
                    .icon(ui::glyph("restart"))
                    .large()
                    .disabled(self.replays.reprocessing)
                    .on_click(cx.listener(move |view, _, _, cx| {
                        if let Some(service) = view.service.clone() {
                            let id = id.clone();
                            view.replays.reprocessing = true;
                            view.launch(async move {
                                let result = service.battle_reprocess(id.clone()).await;
                                Event::Reprocessed(id, result)
                            });
                            cx.notify();
                        }
                    })),
                ),
            );
        }
        details
    }

    pub(super) fn render_library_group(
        &mut self,
        index: usize,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let Some(group) = self.replays.library_groups.get(index).cloned() else {
            return div();
        };
        let first = &group[0];
        self.load_ratings(&first.id);
        let row = if let Some(series) = &first.series {
            self.resolve(&first.id);
            let key = first.id.clone();
            let game_page = self.replays.expanded_pages.get(&key).copied().unwrap_or(0);
            let pager_key = key.clone();
            let ids: Vec<_> = group.iter().map(|battle| battle.id.clone()).collect();
            let expanded = self.replays.expanded.contains(&key);
            let result = self
                .replays
                .results
                .get(&first.id)
                .and_then(|result| result.as_ref().ok());
            let mut row = ui::record_card(true)
                .child(
                    ui::row()
                        .items_center()
                        .child(div().flex_1().min_w_0().child(ui::record_kind(format!(
                            "SERIES · BO{} · {}",
                            series.best_of,
                            first.format.as_deref().unwrap_or("Unknown format")
                        ))))
                        .child(
                            ui::disclosure(
                                SharedString::from(format!("games-{key}")),
                                format!("Games ({})", group.len()),
                                expanded,
                            )
                            .tooltip(if expanded {
                                "Hide the saved games in this series"
                            } else {
                                "Show the saved games in this series"
                            })
                            .on_click(cx.listener(
                                move |view, _, _, cx| {
                                    if !view.replays.expanded.remove(&key) {
                                        view.replays.expanded.insert(key.clone());
                                        for id in &ids[ui::page_range(game_page, ids.len())] {
                                            view.observe(id);
                                        }
                                    }
                                    view.invalidate_library_row(&ids[0]);
                                    cx.notify();
                                },
                            )),
                        ),
                )
                .child(self.library_matchup(first, result, window));
            if let Some(result) =
                result.filter(|r| r.score.is_none() && r.outcome != vgc_core::Outcome::Unknown)
            {
                row = row.child(ui::muted(ui::outcome(&result.outcome, first)));
            }
            if result.is_some_and(|result| result.conflict) {
                row = row.child(ui::muted(
                    "Series result unavailable. The saved games are incomplete or disagree.",
                ));
            }
            if expanded {
                let page_ids: Vec<_> = group.iter().map(|game| game.id.clone()).collect();
                row = row.child(ui::section_pager(
                    SharedString::from(format!("series-games-{pager_key}")),
                    game_page,
                    group.len(),
                    cx,
                    move |view, page| {
                        view.replays.expanded_pages.insert(pager_key.clone(), page);
                        for id in &page_ids[ui::page_range(page, page_ids.len())] {
                            view.observe(id);
                        }
                        view.invalidate_library_row(&page_ids[0]);
                    },
                ));
                for battle in &group[ui::page_range(game_page, group.len())] {
                    row = row.child(self.series_game(battle, cx));
                }
            }
            row
        } else {
            let id = first.id.clone();
            let expanded = self.replays.expanded.contains(&id);
            let mut row = ui::record_card(false)
                .child(ui::record_kind("REPLAY · SINGLE GAME"))
                .child(self.game_summary(first, None, cx))
                .child(self.library_matchup(first, None, window))
                .child(
                    div().flex().child(
                        ui::disclosure(
                            SharedString::from(format!("details-{id}")),
                            "Leads & backs",
                            expanded,
                        )
                        .tooltip(if expanded {
                            "Hide observed leads and backs"
                        } else {
                            "Show observed leads and backs for both players"
                        })
                        .on_click(cx.listener(move |view, _, _, cx| {
                            if !view.replays.expanded.remove(&id) {
                                view.replays.expanded.insert(id.clone());
                                view.observe(&id);
                            }
                            view.invalidate_library_row(&id);
                            cx.notify();
                        })),
                    ),
                );
            if expanded {
                row = row.child(self.game_details(first, cx));
            }
            row
        };
        ui::matchup_list_item(row).track_focus(&self.replays.library_row_focus[index])
    }

    pub(crate) fn render_library(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let compact =
            window.viewport_size().width < px(1000.) || window.viewport_size().height < px(620.);
        let show_filters = !compact || self.replays.filters_open;
        let compact_pager = window.viewport_size().width < px(810.);
        let filter = &self.replays.library_filter;
        let filters_active = filter.team_id.is_some()
            || filter.format.is_some()
            || filter.series_only
            || filter.saved_from.is_some()
            || filter.saved_through.is_some();
        let mut header = ui::panel().gap_3().flex_shrink_0().child(
            ui::row()
                .child(
                    crate::ui::button("import-replays")
                        .large()
                        .icon(ui::glyph("import"))
                        .label("Import by URL or file")
                        .primary()
                        .on_click(cx.listener(|view, _, _, cx| view.navigate(Page::Import, cx))),
                )
                .child(
                    filter_field(
                        "Search library",
                        Input::new(&self.replays.search).large().w_full().h_11(),
                    )
                    .w(px(185.))
                    .flex_none(),
                )
                .when(compact, |row| {
                    row.child(
                        ui::disclosure(
                            "replay-filters",
                            if filters_active {
                                "Filters active"
                            } else {
                                "Filters"
                            },
                            show_filters,
                        )
                        .on_click(cx.listener(|v, _, _, cx| {
                            v.replays.filters_open = !v.replays.filters_open;
                            cx.notify();
                        })),
                    )
                })
                .when(show_filters, |row| {
                    row.child(filter_choice(
                        "Team",
                        &self.replays.library_team,
                        166.,
                        window,
                    ))
                    .child(filter_choice("Format", &self.replays.format, 204., window))
                    .child(
                        filter_field(
                            "Show",
                            Select::new(&self.replays.library_mode)
                                .large()
                                .placeholder("All games")
                                .w_full()
                                .h_11(),
                        )
                        .w(px(190.))
                        .flex_none(),
                    )
                    .child(
                        ui::row()
                            .w_auto()
                            .child(ui::filter_date("Saved from", &self.replays.saved_from))
                            .child(ui::filter_date(
                                "Saved through",
                                &self.replays.saved_through,
                            )),
                    )
                }),
        );
        if let Some(failure) = &self.replays.library_filter_failure {
            header = header.child(ui::error(failure.clone()));
        }
        let mut page = ui::panel().h_full().min_h_0();
        if self.replays.library_loading {
            page = page.child(ui::muted("Opening saved battles…"));
        }
        if let Some(failure) = &self.replays.library_failure {
            page = page.child(ui::error(failure.clone())).child(
                ui::action("retry-library", "Retry")
                    .icon(ui::glyph("restart"))
                    .on_click(cx.listener(|view, _, _, cx| {
                        view.refresh_library();
                        cx.notify();
                    })),
            );
        }
        if self.replays.library_groups.is_empty()
            && !self.replays.library_loading
            && self.replays.library_failure.is_none()
        {
            page = page.child(ui::muted(if self.replays.offset > 0 {
                "No replays on this page. Try the previous page."
            } else if filters_active || filter.search.is_some() {
                "No replays match. Try a different search or filter."
            } else {
                "No saved replays yet. Import a replay or set up capture in Connect."
            }));
        }
        let entity = cx.entity();
        page = page.child(
            list(
                self.replays.library_list.clone(),
                move |index, window, cx| {
                    entity.update(cx, |view, cx| {
                        view.render_library_group(index, window, cx)
                            .into_any_element()
                    })
                },
            )
            .flex_1()
            .min_h_0()
            .w_full(),
        );
        let footer = ui::pagination(
            "Cards per page",
            &self.replays.page_size_choice,
            crate::ui::button("previous-library")
                .large()
                .icon(IconName::ChevronLeft)
                .when(!compact_pager, |button| button.label("Previous"))
                .outline()
                .border_color(rgb(crate::ui::palette::BORDER))
                .tooltip("Previous page")
                .disabled(self.replays.offset == 0 || self.replays.library_loading)
                .on_click(cx.listener(|view, _, window, cx| view.change_page(false, window, cx))),
            self.replays.pager.control(
                ui::action("go-library-page", "Go").on_click(
                    cx.listener(|view, _, window, cx| view.jump_library_page(window, cx)),
                ),
                self.replays.library_loading,
            ),
            crate::ui::button("next-library")
                .large()
                .icon(IconName::ChevronRight)
                .when(!compact_pager, |button| button.label("Next"))
                .outline()
                .border_color(rgb(crate::ui::palette::BORDER))
                .tooltip("Next page")
                .disabled(
                    !self.replays.library_has_more
                        || self.replays.library_loading
                        || self.replays.offset + self.replays.page_size > 1_000_000,
                )
                .on_click(cx.listener(|view, _, window, cx| view.change_page(true, window, cx))),
            ui::quantity(
                self.replays.library_groups.iter().map(Vec::len).sum(),
                "game",
                "games",
            ),
        );
        div()
            .w(ui::content_width(window))
            .h_full()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .gap_3()
            .child(header)
            .child(div().id("library-battles").flex_1().min_h_0().child(page))
            .child(footer)
    }

    pub(crate) fn render_replay(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let short = window.viewport_size().height < px(620.);
        let selected = self
            .replays
            .source
            .as_ref()
            .map(|source| &source.summary)
            .or_else(|| {
                self.replays
                    .series_games
                    .iter()
                    .find(|game| Some(&game.id) == self.replays.selected.as_ref())
            });
        let title = selected
            .map(|battle| self.matchup(battle, false))
            .unwrap_or_else(|| "Saved replay".into());
        let mut page = ui::panel()
            .w(ui::content_width(window))
            .min_w_0()
            .h_full()
            .min_h_0()
            .gap_2()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .w_full()
                    .min_w_0()
                    .items_center()
                    .gap_3()
                    .child(ui::back("close-replay", "Back").on_click(
                        cx.listener(|view, _, _, cx| view.navigate(view.return_page, cx)),
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(200.))
                            .child(ui::section(title))
                            .when_some(selected.filter(|_| !short), |view, battle| {
                                view.child(ui::muted(
                                    battle
                                        .format
                                        .clone()
                                        .unwrap_or_else(|| "Format unknown".into()),
                                ))
                            }),
                    )
                    .child(
                        crate::ui::button("retry-replay")
                            .large()
                            .icon(ui::glyph("restart"))
                            .label("Reload player")
                            .ghost()
                            .on_click(cx.listener(|view, _, _, cx| {
                                if let Some(id) = view.replays.selected.clone() {
                                    view.open_replay(id, cx);
                                }
                            })),
                    ),
            );
        if self.replays.source_loading {
            page = page.child(ui::muted("Opening saved replay…"));
        }
        if let Some(failure) = &self.replays.source_failure {
            page = page.child(ui::error(failure.clone()));
        }
        if let Some(battle) = selected {
            let mut controls = div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_3()
                .child(ui::muted(ui::outcome(
                    self.replays
                        .results
                        .get(&battle.id)
                        .and_then(|r| r.as_ref().ok())
                        .and_then(|r| r.games.iter().find(|g| g.id == battle.id))
                        .map(|g| &g.outcome)
                        .unwrap_or(&battle.outcome),
                    battle,
                )));
            if let Some(set) = &self.replays.manual_tabs {
                controls = controls.child(ui::muted(format!("Best of {}", set.best_of)));
                let mut tabs = div()
                    .id("replay-game-tabs")
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap_1();
                for game in &set.games {
                    let replay = game.replay_id.clone();
                    let active =
                        replay.as_ref() == self.replays.selected.as_ref() && replay.is_some();
                    tabs = tabs.child(
                        crate::ui::button(SharedString::from(format!(
                            "manual-game-tab-{}",
                            game.number
                        )))
                        .large()
                        .label(format!("Game {}", game.number))
                        .ghost()
                        .selected(active)
                        .disabled(replay.is_none())
                        .tooltip(if replay.is_some() {
                            format!("Watch Game {}", game.number)
                        } else {
                            format!("Game {} has no attached replay", game.number)
                        })
                        .on_click(cx.listener(move |v, _, _, cx| {
                            if let Some(id) = &replay {
                                if v.replays.selected.as_ref() != Some(id) {
                                    v.open_replay(id.clone(), cx);
                                }
                            }
                        })),
                    );
                }
                controls = controls.child(tabs);
            } else if let Some(series) = &battle.series {
                controls = controls.child(ui::muted(format!("Best of {}", series.best_of)));
                let games: Vec<_> = if self.replays.series_games.is_empty() {
                    vec![battle]
                } else {
                    self.replays.series_games.iter().collect()
                };
                let mut tabs = div()
                    .id("replay-game-tabs")
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_1();
                for game in games {
                    let id = game.id.clone();
                    let active = self.replays.selected.as_ref() == Some(&id);
                    let number = game.series.as_ref().map(|series| series.game).unwrap_or(1);
                    tabs = tabs.child(
                        crate::ui::button(SharedString::from(format!("replay-game-{id}")))
                            .large()
                            .label(format!("Game {number}"))
                            .ghost()
                            .selected(active)
                            .tooltip(if active {
                                format!("Selected: Game {number}")
                            } else {
                                format!("Watch Game {number}")
                            })
                            .on_click(cx.listener(move |view, _, _, cx| {
                                if view.replays.selected.as_ref() != Some(&id) {
                                    view.open_replay(id.clone(), cx);
                                }
                            })),
                    );
                }
                controls = controls.child(tabs);
            }
            page = page.child(controls);
        }
        if let Some(failure) = &self.replays.series_failure {
            page = page.child(ui::error(failure.clone())).child(
                div().flex().child(
                    ui::action("retry-series", "Retry game tabs")
                        .icon(ui::glyph("restart"))
                        .on_click(cx.listener(|view, _, _, cx| {
                            view.refresh_series();
                            cx.notify();
                        })),
                ),
            );
        }
        if let Some(failure) = &self.replays.manual_tabs_failure {
            page = page.child(ui::error(failure.clone())).child(
                ui::action("retry-set-tabs", "Retry set games")
                    .icon(ui::glyph("restart"))
                    .on_click(cx.listener(|v, _, _, cx| {
                        v.refresh_manual_tabs();
                        cx.notify();
                    })),
            );
        }
        let layout = crate::playback::replay_layout(
            f32::from(window.viewport_size().width),
            f32::from(window.viewport_size().height),
        );
        if layout.side_by_side {
            let mut review = div()
                .flex()
                .flex_row()
                .gap_6()
                .flex_1()
                .min_h_0()
                .w_full()
                .max_w(px(layout.player_width + layout.notes_width + 24.))
                .mx_auto();
            if let Some(playback) = &self.replays.playback {
                review = review.child(
                    div()
                        .flex()
                        .flex_col()
                        .w(px(layout.player_width))
                        .min_w(px(layout.player_width))
                        .h_full()
                        .min_h_0()
                        .flex_none()
                        .child(playback.clone()),
                );
            }
            review = review.child(
                div()
                    .id("replay-notes-sidebar")
                    .flex()
                    .flex_col()
                    .w(px(layout.notes_width))
                    .min_w(px(layout.notes_width))
                    .h_full()
                    .min_h_0()
                    .flex_none()
                    .overflow_y_scroll()
                    .child(self.render_game_notes(false, cx)),
            );
            page = page.child(review);
        } else {
            let mut review = div()
                .id("replay-review-column")
                .track_scroll(&self.replays.review_scroll)
                .flex()
                .flex_col()
                .gap_3()
                .w(px(layout.player_width))
                .min_w_0()
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .mx_auto();
            if let Some(playback) = &self.replays.playback {
                review = review.child(playback.clone());
            }
            review = review.child(self.render_game_notes(false, cx));
            page = page.child(review);
        }
        page
    }
}
