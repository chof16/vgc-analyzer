use super::*;

pub(super) const RESULTS: [R; 9] = [
    R::Unknown,
    R::Win,
    R::Loss,
    R::Draw,
    R::Bye,
    R::Conceded,
    R::OpponentConceded,
    R::Disqualified,
    R::OpponentDisqualified,
];

pub(super) fn selected_result(choice: &Choices, cx: &App) -> R {
    let value = ui::selected(choice, cx);
    RESULTS
        .into_iter()
        .find(|r| r.label() == value)
        .unwrap_or(R::Unknown)
}

pub(crate) fn basis(value: SetResultBasis) -> &'static str {
    match value {
        SetResultBasis::Reported => "Reported set result",
        SetResultBasis::OrderedGames => "From ordered games",
        SetResultBasis::Agreement => "Reported and ordered games agree",
        SetResultBasis::Conflict => "Needs review",
        SetResultBasis::Bye => "Bye",
        SetResultBasis::Unavailable => "Incomplete / unknown",
    }
}

pub(crate) fn title(set: &ManualSetView) -> String {
    let details = &set.saved.details;
    let event = details
        .event
        .as_deref()
        .or(set.saved.capture.as_ref().map(|_| "Showdown"));
    let opponent = details.opponent.as_ref().map(|name| format!("vs {name}"));
    let title = [event, details.round.as_deref(), opponent.as_deref()]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ");
    if title.is_empty() {
        "Untitled set".into()
    } else {
        title
    }
}

pub(super) fn game_outcome(set: &ManualSetView, game: &vgc_core::ManualGame) -> String {
    let observed = set
        .assessment
        .games
        .iter()
        .find(|assessment| assessment.id == game.id)
        .map_or(R::Unknown, |assessment| assessment.observed);
    let reported = game.details.reported;
    let observation = match (&game.replay, observed) {
        (Some(link), R::Win | R::Loss) => {
            let winner = if observed == R::Win {
                link.own_side
            } else {
                link.own_side.opponent()
            };
            let name = match winner {
                Side::P1 => link.p1.as_deref().unwrap_or("Player 1"),
                Side::P2 => link.p2.as_deref().unwrap_or("Player 2"),
            };
            format!("{name} won")
        }
        (_, R::Unknown) => {
            return if reported == R::Unknown {
                "Result unknown".into()
            } else {
                format!("Your reported result: {}", reported.label())
            };
        }
        _ => observed.label().to_owned(),
    };
    if reported == observed {
        format!("{observation} (reported and observed)")
    } else if reported == R::Unknown {
        format!("{observation} (observed)")
    } else {
        format!(
            "Your reported result: {} · Replay: {observation}",
            reported.label()
        )
    }
}

impl Workspace {
    pub(super) fn set_previews(
        &self,
        set: &ManualSetView,
        game: &vgc_application::ManualSetGameView,
        window: &Window,
    ) -> Div {
        let own_side = set
            .saved
            .games
            .iter()
            .find(|saved| saved.id == game.id)
            .and_then(|saved| saved.replay.as_ref())
            .map(|link| link.own_side);
        let (own_name, opponent_name) = match (&game.replay, own_side) {
            (Some(replay), Some(Side::P1)) => (replay.p1.as_deref(), replay.p2.as_deref()),
            (Some(replay), Some(Side::P2)) => (replay.p2.as_deref(), replay.p1.as_deref()),
            _ => (None, None),
        };
        let preview = |name: Option<&str>, side: Option<Side>, label: &str, roster: &[String]| {
            let fallback = label.strip_suffix(" · replay preview").unwrap_or(label);
            let title = match (&game.replay, side) {
                (Some(replay), Some(side)) => {
                    self.rated_player_name(&replay.id, name.unwrap_or(fallback), side)
                }
                _ => fallback.to_owned(),
            };
            let source = name.and_then(|name| label.strip_prefix(&format!("{name} · ")));
            crate::assets::preview(&title, roster, window)
                .when_some(source.filter(|s| *s != "replay preview"), |view, source| {
                    view.child(ui::muted(source.to_owned()).w_full().text_center())
                })
        };
        let left = preview(own_name, own_side, &game.own_label, &game.own_preview);
        let right = preview(
            opponent_name,
            own_side.map(|side| side.opponent()),
            &game.opponent_label,
            &game.opponent_preview,
        );
        let assessment = &set.assessment;
        let score = (assessment.wins + assessment.losses + assessment.draws > 0)
            .then(|| format!("{} – {}", assessment.wins, assessment.losses));
        let caption = (assessment.unknown_games > 0
            || assessment.missing_games > 0
            || assessment.resolved == R::Unknown)
            .then_some("Known games");
        ui::matchup_score(left, right, score, caption)
    }

    pub(crate) fn render_sets(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        if self.sets.selected.is_some() || self.sets.editing || self.sets.detail_loading {
            return div().size_full().child(
                div()
                    .id("set-editor-scroll")
                    .flex()
                    .flex_col()
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .child(
                        self.render_set_detail(window, cx)
                            .w(ui::content_width(window)),
                    ),
            );
        }
        let compact =
            window.viewport_size().width < px(1000.) || window.viewport_size().height < px(620.);
        let show_filters = !compact || self.sets.filters_open;
        let compact_pager = window.viewport_size().width < px(810.);
        let filters_active = self.sets.filter != ManualSetFilter::default();
        let mut header = ui::panel().flex_shrink_0().gap_3().child(
            ui::row()
                .child(
                    crate::ui::button("add-set")
                        .large()
                        .icon(ui::glyph("plus"))
                        .label("Add set")
                        .primary()
                        .on_click(cx.listener(|v, _, window, cx| v.new_set_shortcut(window, cx))),
                )
                .when(compact, |row| {
                    row.child(
                        ui::disclosure(
                            "sets-filters",
                            if filters_active {
                                "Filters active"
                            } else {
                                "Filters"
                            },
                            show_filters,
                        )
                        .on_click(cx.listener(|v, _, _, cx| {
                            v.sets.filters_open = !v.sets.filters_open;
                            cx.notify();
                        })),
                    )
                })
                .when(show_filters, |row| {
                    row.child(ui::filter_choice(
                        "Team",
                        &self.sets.filter_teams,
                        166.,
                        window,
                    ))
                    .child(ui::filter_choice(
                        "Format",
                        &self.sets.formats,
                        204.,
                        window,
                    ))
                    .child(ui::filter_choice(
                        "Tournament",
                        &self.sets.tournaments,
                        190.,
                        window,
                    ))
                    .child(ui::filter_date("Played from", &self.sets.from))
                    .child(ui::filter_date("Played through", &self.sets.through))
                }),
        );
        if let Some(e) = &self.sets.filter_failure {
            header = header.child(ui::error(e.clone()));
        }
        if let Some(e) = &self.sets.options_failure {
            header = header
                .child(ui::error(format!("Filter choices could not update: {e}")))
                .child(
                    ui::action("retry-set-filter-options", "Retry filters")
                        .icon(ui::glyph("restart"))
                        .disabled(self.sets.options_loading)
                        .on_click(cx.listener(|v, _, _, cx| {
                            v.refresh_set_options();
                            cx.notify();
                        })),
                );
        }
        if let Some(e) = &self.sets.failure {
            header = header.child(ui::error(e.clone())).child(
                ui::action("retry-sets", "Retry")
                    .icon(ui::glyph("restart"))
                    .on_click(cx.listener(|v, _, _, cx| {
                        v.refresh_sets();
                        v.refresh_set_options();
                        cx.notify();
                    })),
            );
        }
        if self.sets.loading {
            header = header.child(ui::muted("Loading saved sets…"));
        }
        if let Some(status) = &self.capture.auto_sets.status {
            if status.issue_count > 0 {
                header = header.child(ui::error(format!(
                    "Review {} saved series in Connect. Your replays are saved.",
                    status.issue_count
                )));
            }
        }
        if self.sets.items.is_empty() && !self.sets.loading && self.sets.failure.is_none() {
            header = header.child(ui::muted(if self.sets.offset > 0 {
                "No sets on this page. Try the previous page."
            } else if filters_active {
                "No sets match these filters."
            } else {
                "No saved sets yet."
            }));
        }
        let entity = cx.entity();
        let footer = ui::pagination(
            "Sets per page",
            &self.sets.page_size,
            ui::button("sets-prev")
                .outline()
                .icon(ui::glyph("chevron-left"))
                .when(!compact_pager, |button| button.label("Previous"))
                .tooltip("Previous page")
                .disabled(self.sets.loading || self.sets.offset == 0)
                .on_click(cx.listener(|v, _, window, cx| v.change_set_page(false, window, cx))),
            self.sets.pager.control(
                ui::action("go-set-page", "Go")
                    .on_click(cx.listener(|v, _, window, cx| v.jump_set_page(window, cx))),
                self.sets.loading,
            ),
            ui::button("sets-next")
                .outline()
                .icon(ui::glyph("chevron-right"))
                .when(!compact_pager, |button| button.label("Next"))
                .tooltip("Next page")
                .disabled(
                    self.sets.loading
                        || !self.sets.has_more
                        || self.sets.offset + self.sets.per_page > 1_000_000,
                )
                .on_click(cx.listener(|v, _, window, cx| v.change_set_page(true, window, cx))),
            ui::quantity(self.sets.items.len(), "set", "sets"),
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
            .child(
                list(self.sets.table_list.clone(), move |index, window, cx| {
                    entity.update(cx, |view, cx| {
                        view.render_set_table_row(index, window, cx)
                            .into_any_element()
                    })
                })
                .flex_1()
                .min_h_0()
                .w_full(),
            )
            .child(footer)
    }
}
