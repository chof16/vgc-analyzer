use super::*;
use crate::workspace::Event;
use gpui_component::select::Select;
use vgc_application::TeamStatistics;

pub(crate) struct TeamStatsState {
    pub(super) insights: super::team_insights::InsightsState,
    id: Option<String>,
    pub(super) response: Option<TeamStatistics>,
    epoch: u64,
    pub(super) loading: bool,
    dirty: bool,
    pub(super) failure: Option<String>,
    format: Choices,
    labels: Vec<String>,
    _subscription: Subscription,
    return_scroll: Point<Pixels>,
    pub(crate) origin: Page,
    games_page: usize,
    sets_page: usize,
}

impl TeamStatsState {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Workspace>) -> Self {
        let format = ui::choices(vec![], None, window, cx);
        let subscription = cx
            .subscribe(&format, |_, _, _: &select::SelectEvent<Vec<String>>, cx| {
                cx.notify()
            });
        Self {
            insights: super::team_insights::InsightsState::new(window, cx),
            id: None,
            response: None,
            epoch: 0,
            loading: false,
            dirty: false,
            failure: None,
            format,
            labels: vec![],
            _subscription: subscription,
            return_scroll: point(px(0.), px(0.)),
            origin: Page::Home,
            games_page: 0,
            sets_page: 0,
        }
    }
}

fn result_label(result: GameResult) -> &'static str {
    match result {
        GameResult::Win => "Win",
        GameResult::Loss => "Loss",
        GameResult::Draw => "Draw",
        GameResult::Unknown => "Unknown",
    }
}

pub(super) fn player_format(player: &str, format: &str, generation: u8) -> String {
    let generation_label = format!("Gen {generation}");
    if format.starts_with(&format!("[{generation_label}]")) {
        format!("{player} · {format}")
    } else {
        format!("{player} · {format} · {generation_label}")
    }
}

impl Workspace {
    pub(crate) fn statistics_preview_ids(&self) -> std::collections::HashSet<String> {
        let mut ids = std::collections::HashSet::new();
        if let Some(response) = &self.reports.team_stats.response {
            for game in response
                .games
                .iter()
                .skip(self.reports.team_stats.games_page * 10)
                .take(10)
            {
                if let Some(replay) = &game.replay {
                    ids.insert(replay.id.clone());
                }
            }
            for set in response
                .sets
                .iter()
                .skip(self.reports.team_stats.sets_page * 10)
                .take(10)
            {
                if let Some(link) = set.saved.games.iter().find_map(|g| g.replay.as_ref()) {
                    ids.insert(link.canonical_id.clone());
                }
            }
        }
        ids
    }

    fn load_statistics_preview_ratings(&mut self) {
        self.trim_evidence();
        for id in self.statistics_preview_ids() {
            self.load_ratings(&id);
        }
    }

    pub(crate) fn open_team_statistics(&mut self, id: String, cx: &mut Context<Self>) {
        let scroll = self.scroll.offset();
        if self.reports.team_stats.id.as_ref() != Some(&id) {
            self.reports.team_stats.insights.reset();
            self.reports.team_stats.response = None;
            self.reports.team_stats.failure = None;
            self.reports.team_stats.games_page = 0;
            self.reports.team_stats.sets_page = 0;
            self.reports.team_stats.labels.clear();
        }
        self.reports.team_stats.id = Some(id);
        self.reports.team_stats.return_scroll = scroll;
        self.reports.team_stats.origin = self.page;
        self.navigate(Page::TeamStatistics, cx);
    }

    pub(crate) fn refresh_team_statistics(&mut self) {
        self.reports.team_stats.epoch += 1;
        self.reports.team_stats.dirty = true;
        if !self.reports.team_stats.loading {
            self.load_team_statistics();
        }
    }

    fn load_team_statistics(&mut self) {
        let (Some(service), Some(id)) = (self.service.clone(), self.reports.team_stats.id.clone())
        else {
            return;
        };
        self.reports.team_stats.dirty = false;
        self.reports.team_stats.loading = true;
        let epoch = self.reports.team_stats.epoch;
        self.launch(async move { Event::TeamStatistics(epoch, service.team_statistics(id).await) });
    }

    pub(crate) fn receive_team_statistics(
        &mut self,
        epoch: u64,
        result: Result<TeamStatistics, vgc_core::AppError>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.reports.team_stats.loading = false;
        if epoch == self.reports.team_stats.epoch {
            match result {
                Ok(response) => {
                    self.sync_team_insights(&response, window, cx);
                    let selected = ui::selected(&self.reports.team_stats.format, cx);
                    let labels: Vec<_> = response
                        .ratings
                        .iter()
                        .map(|r| player_format(&r.player, &r.format, r.generation))
                        .collect();
                    if labels != self.reports.team_stats.labels {
                        let index = labels.iter().position(|s| s == &selected).unwrap_or(0);
                        self.reports.team_stats.format.update(cx, |s, cx| {
                            s.set_items(labels.clone(), window, cx);
                            s.set_selected_index(
                                (!labels.is_empty()).then(|| IndexPath::new(index)),
                                window,
                                cx,
                            );
                        });
                        self.reports.team_stats.labels = labels;
                    }
                    self.reports.team_stats.games_page = self
                        .reports
                        .team_stats
                        .games_page
                        .min(response.games.len().saturating_sub(1) / 10);
                    self.reports.team_stats.sets_page = self
                        .reports
                        .team_stats
                        .sets_page
                        .min(response.sets.len().saturating_sub(1) / 10);
                    self.reports.team_stats.response = Some(response);
                    self.reports.team_stats.failure = None;
                    self.load_statistics_preview_ratings();
                }
                Err(error) => self.reports.team_stats.failure = Some(error.message),
            }
        }
        if self.reports.team_stats.dirty {
            self.load_team_statistics();
        }
    }

    pub(crate) fn render_team_statistics(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let state = &self.reports.team_stats;
        let mut view = ui::panel()
            .w(ui::content_width(window))
            .min_w_0()
            .when(
                state.insights.tab != super::team_insights::StatsTab::Overview,
                |v| v.gap_2(),
            )
            .child(
                ui::row()
                    .items_center()
                    .child(ui::back("team-stats-back", "Back").on_click(cx.listener(
                        |v, _, _, cx| {
                            let offset = v.reports.team_stats.return_scroll;
                            v.navigate(v.reports.team_stats.origin, cx);
                            v.scroll.set_offset(offset);
                        },
                    )))
                    .child(
                        ui::section(
                            state
                                .response
                                .as_ref()
                                .map(|r| format!("{} · Stats", r.team.team_name))
                                .unwrap_or("Team stats".into()),
                        )
                        .flex_1()
                        .min_w_0(),
                    )
                    .child(
                        ui::action("team-stats-refresh", "Refresh")
                            .icon(ui::glyph("restart"))
                            .disabled(state.loading)
                            .on_click(cx.listener(|v, _, _, cx| {
                                v.refresh_team_statistics();
                                cx.notify();
                            })),
                    ),
            );
        if state.loading {
            view = view.child(ui::muted("Loading team statistics…"));
        }
        if let Some(error) = &state.failure {
            view = view.child(ui::error(error.clone()));
        }
        view = view.child(self.team_insight_tabs(cx));
        let Some(response) = &state.response else {
            return view;
        };
        if state.insights.tab != super::team_insights::StatsTab::Overview {
            return view.child(self.render_team_insights(response, window, cx));
        }
        let game_record = &response.record.record;
        let set_record = &response.set_report.record;
        let games = response.games.len();
        let sets = response.set_report.sets as usize;
        let byes: usize = response
            .set_report
            .groups
            .iter()
            .map(|g| g.coverage.byes as usize)
            .sum();
        let rates = [
            (
                "Game win rate",
                game_record,
                games,
                ui::quantity(games, "game", "games"),
                0,
                "No games attributed to this team.",
            ),
            (
                "Set win rate",
                set_record,
                sets,
                format!("{} containing this team", ui::quantity(sets, "set", "sets")),
                byes,
                "No sets containing this team.",
            ),
        ];
        let rates = rates
            .into_iter()
            .map(|(title, record, total, sample, byes, empty)| {
                let panel = div()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(ui::section(title));
                if total == 0 {
                    return panel.child(ui::muted(empty));
                }
                let decisive = record.win_rate.denominator as usize;
                let rate = match record.win_rate.value {
                    Some(value) => format!("{:.1}%", value * 100.),
                    None => "No decisive results".into(),
                };
                let mut outcomes = super::view::result_counts(record);
                if byes > 0 {
                    outcomes.push_str(&format!(" · {}", ui::quantity(byes, "bye", "byes")));
                }
                let sample = if decisive > 0 && decisive < total {
                    format!("{sample} ({decisive} decisive)")
                } else {
                    sample
                };
                panel
                    .child(
                        ui::row()
                            .items_center()
                            .child(div().text_size(px(20.)).font_semibold().child(rate))
                            .child(ui::muted(outcomes)),
                    )
                    .child(ui::muted(sample))
            });
        let summary = ui::record_card(false)
            .min_w_0()
            .child(div().w_full().grid().grid_cols(2).gap_4().children(rates));
        let mut history = ui::panel()
            .min_w_0()
            .gap_3()
            .pt_4()
            .border_t_1()
            .border_color(rgb(ui::palette::BORDER_SOFT))
            .child(ui::section("Rating history"));
        if state.labels.len() > 1 {
            history = history.child(
                ui::filter_field(
                    "Player and format",
                    Select::new(&state.format)
                        .large()
                        .w_full()
                        .placeholder("Choose a series"),
                )
                .w_full()
                .min_w_0()
                .flex_none(),
            );
        } else if let Some(label) = state.labels.first() {
            history = history.child(ui::muted(label.clone()));
        }
        let series = state
            .format
            .read(cx)
            .selected_index(cx)
            .and_then(|i| response.ratings.get(i.row));
        if let Some(series) = series {
            let known = series.samples.iter().filter(|s| s.rating.is_some()).count();
            history = history
                .when(known > 0 && known < series.samples.len(), |view| {
                    view.child(ui::muted(format!(
                        "{known} of {} games have ratings",
                        series.samples.len()
                    )))
                })
                .child(super::rating_chart::chart(&series.samples));
        } else {
            history = history.child(ui::muted("No recorded ratings for this team yet."));
        }
        if response.unavailable_ratings > 0 {
            history = history.child(ui::muted(format!(
                "{} unavailable",
                ui::quantity(
                    response.unavailable_ratings as usize,
                    "rating observation",
                    "rating observations"
                )
            )));
        }
        view = view
            .child(ui::muted("All saved versions and formats"))
            .child(summary.child(history));
        if response.record.ambiguous_games > 0 {
            view = view.child(ui::muted(format!(
                "{} excluded",
                ui::quantity(
                    response.record.ambiguous_games as usize,
                    "ambiguous game",
                    "ambiguous games"
                )
            )));
        }
        if response.record.conflicting_games > 0 {
            view = view.child(ui::muted(format!(
                "{} counted as unknown",
                ui::quantity(
                    response.record.conflicting_games as usize,
                    "conflict",
                    "conflicts"
                )
            )));
        }
        let mut games = ui::panel()
            .min_w_0()
            .child(ui::section(format!("Games · {}", response.games.len())));
        for game in response.games.iter().skip(state.games_page * 10).take(10) {
            let mut row = div()
                .w_full()
                .min_w_0()
                .flex()
                .flex_col()
                .items_start()
                .gap_2()
                .child(ui::muted(format!(
                    "Team result · {}",
                    result_label(game.result)
                )));
            if let Some(replay) = &game.replay {
                row = row.child(self.summary_row(replay, true, cx));
            } else {
                row = row.child(ui::muted(format!(
                    "Manual game {} · Saved {}",
                    game.number
                        .map(|n| n.to_string())
                        .unwrap_or("unknown".into()),
                    ui::saved_at(&game.saved_at)
                )));
            }
            if let Some(set_id) = &game.set_id {
                let id = set_id.clone();
                row = row.child(
                    ui::action(
                        SharedString::from(format!("team-game-set-{}", game.id)),
                        format!(
                            "Open set · game {}",
                            game.number
                                .map(|n| n.to_string())
                                .unwrap_or("unknown".into())
                        ),
                    )
                    .icon(ui::glyph("sets"))
                    .on_click(cx.listener(move |v, _, _, cx| v.open_report_set(id.clone(), cx))),
                );
            }
            games = games.child(row);
        }
        if response.games.len() > 10 {
            games = games.child(self.statistics_pager(false, response.games.len(), cx));
        }
        let mut sets = ui::panel()
            .min_w_0()
            .child(ui::section(format!("Sets · {}", response.sets.len())));
        for set in response.sets.iter().skip(state.sets_page * 10).take(10) {
            sets = sets.child(self.home_set(set, cx));
        }
        if response.sets.len() > 10 {
            sets = sets.child(self.statistics_pager(true, response.sets.len(), cx));
        }
        let has_games = !response.games.is_empty();
        let has_sets = !response.sets.is_empty();
        let side_by_side = has_games && has_sets && window.viewport_size().width >= px(1120.);
        view.when(has_games || has_sets, |view| {
            view.child(
                div()
                    .w_full()
                    .min_w_0()
                    .grid()
                    .grid_cols(if side_by_side { 2 } else { 1 })
                    .gap_6()
                    .when(has_games, |grid| grid.child(games))
                    .when(has_sets, |grid| grid.child(sets)),
            )
        })
    }

    pub(super) fn open_report_set(&mut self, id: String, cx: &mut Context<Self>) {
        let origin = (self.page, self.scroll.offset());
        self.navigate(Page::Sets, cx);
        self.reports.activity_set_return = Some(origin);
        self.open_set(id);
        cx.notify();
    }

    fn statistics_pager(&self, sets: bool, total: usize, cx: &mut Context<Self>) -> Div {
        let page = if sets {
            self.reports.team_stats.sets_page
        } else {
            self.reports.team_stats.games_page
        };
        let prefix = if sets { "stats-sets" } else { "stats-games" };
        ui::row()
            .child(
                ui::action(SharedString::from(format!("{prefix}-previous")), "Newer")
                    .icon(IconName::ChevronLeft)
                    .disabled(page == 0)
                    .on_click(cx.listener(move |v, _, _, cx| {
                        if sets {
                            v.reports.team_stats.sets_page = page.saturating_sub(1)
                        } else {
                            v.reports.team_stats.games_page = page.saturating_sub(1)
                        }
                        v.load_statistics_preview_ratings();
                        cx.notify();
                    })),
            )
            .child(ui::muted(format!(
                "Page {} of {}",
                page + 1,
                total.div_ceil(10)
            )))
            .child(
                ui::action(SharedString::from(format!("{prefix}-next")), "Older")
                    .icon(IconName::ChevronRight)
                    .disabled((page + 1) * 10 >= total)
                    .on_click(cx.listener(move |v, _, _, cx| {
                        if sets {
                            v.reports.team_stats.sets_page = page + 1
                        } else {
                            v.reports.team_stats.games_page = page + 1
                        }
                        v.load_statistics_preview_ratings();
                        cx.notify();
                    })),
            )
    }
}
