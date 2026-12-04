//! Native presentations over the existing observed report contract.
use super::*;
use gpui_component::select::Select;
use vgc_analytics::{BattleReport, LeadPair, MoveCount, OpponentPresence};
use vgc_application::TeamStatistics;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum StatsTab {
    Overview,
    Usage,
    Matchups,
    Moves,
}

pub(super) struct InsightsState {
    pub(super) tab: StatsTab,
    context: Choices,
    labels: Vec<String>,
    opponent: Choices,
    selected: Vec<String>,
    pages: [usize; 3],
    move_pages: std::collections::BTreeMap<String, usize>,
    show_games: bool,
    games_page: usize,
    participation: bool,
    selection_view: bool,
    _subscriptions: Vec<Subscription>,
}

impl InsightsState {
    pub(super) fn new(window: &mut Window, cx: &mut Context<Workspace>) -> Self {
        let context = ui::choices(vec![], None, window, cx);
        let opponent = ui::choices(vec![], None, window, cx);
        let subscriptions = vec![
            cx.subscribe_in(
                &context,
                window,
                |v, _, event: &select::SelectEvent<Vec<String>>, window, cx| {
                    if matches!(event, select::SelectEvent::Confirm(_)) {
                        v.reports.team_stats.insights.pages = [0; 3];
                        v.reports.team_stats.insights.move_pages.clear();
                        v.reports.team_stats.insights.games_page = 0;
                        v.sync_insight_opponents(window, cx);
                    }
                    cx.notify();
                },
            ),
            cx.subscribe(
                &opponent,
                |_, _, _: &select::SelectEvent<Vec<String>>, cx| cx.notify(),
            ),
        ];
        Self {
            tab: StatsTab::Overview,
            context,
            labels: vec![],
            opponent,
            selected: vec![],
            pages: [0; 3],
            move_pages: Default::default(),
            show_games: false,
            games_page: 0,
            participation: true,
            selection_view: false,
            _subscriptions: subscriptions,
        }
    }

    pub(super) fn reset(&mut self) {
        self.tab = StatsTab::Overview;
        self.labels.clear();
        self.selected.clear();
        self.pages = [0; 3];
        self.move_pages.clear();
        self.show_games = false;
        self.games_page = 0;
        self.selection_view = false;
    }
}

fn context_label(report: &BattleReport) -> String {
    super::team_statistics::player_format(
        &report.filter.player,
        &report.filter.format,
        report.filter.generation,
    )
}

fn roomy_report(window: &Window) -> bool {
    let width = f32::from(window.viewport_size().width);
    let height = f32::from(window.viewport_size().height);
    (width >= 1100. && height >= 850.) || (width >= 900. && height >= 950.)
}

fn sample(record: &GameRecord) -> String {
    format!(
        "{} W · {} L · {} draws · {} unknown",
        record.wins, record.losses, record.draws, record.unknowns
    )
}

pub(super) fn win_rate(rate: &Rate) -> String {
    if rate.value.is_none() {
        "Unavailable (0 W/L)".into()
    } else {
        view::rate(rate)
    }
}

fn compact_range(page: usize, count: usize, size: usize) -> std::ops::Range<usize> {
    let start = page.min(count.saturating_sub(1) / size) * size;
    start..(start + size).min(count)
}

fn compact_rate(rate: &Rate) -> String {
    rate.value
        .map(|v| format!("{}/{} · {:.0}%", rate.numerator, rate.denominator, v * 100.))
        .unwrap_or("—".into())
}

fn insight_card(roomy: bool) -> Div {
    ui::record_card(false)
        .min_w_0()
        .gap_1()
        .p_2()
        .when(roomy, |v| v.p_4().gap_2().text_size(px(20.)))
}

fn compact_card(title: &'static str, roomy: bool) -> Div {
    insight_card(roomy).child(ui::section(title))
}

fn compact_species(name: &str, roomy: bool) -> Stateful<Div> {
    let full_name = name.to_string();
    div()
        .id(SharedString::from(format!("species-{name}")))
        .min_w_0()
        .flex_1()
        .flex()
        .items_center()
        .gap_1()
        .child(crate::assets::pokemon(
            &crate::assets::species_sprite(name),
            if roomy { 40. } else { 24. },
        ))
        .child(
            div()
                .min_w_0()
                .flex_1()
                .truncate()
                .font_semibold()
                .child(name.to_string()),
        )
        .tooltip(move |window, cx| {
            gpui_component::tooltip::Tooltip::new(full_name.clone()).build(window, cx)
        })
}

fn pair_row(
    pair: &LeadPair,
    value: String,
    roomy: bool,
    stacked: bool,
    separator: bool,
) -> impl IntoElement {
    let details = format!(
        "{} + {} · {} games · {} · Win {}",
        pair.species[0],
        pair.species[1],
        pair.games,
        sample(&pair.record),
        win_rate(&pair.record.win_rate)
    );
    let names = format!("{} + {}", pair.species[0], pair.species[1]);
    let icons: Vec<_> = pair
        .species
        .iter()
        .map(|name| {
            crate::assets::pokemon(
                &crate::assets::species_sprite(name),
                if roomy { 40. } else { 24. },
            )
        })
        .collect();
    let row = div()
        .id(SharedString::from(format!(
            "pair-{}-{}",
            pair.species[0], pair.species[1]
        )))
        .w_full()
        .min_w_0()
        .flex()
        .gap_1()
        .py(px(2.))
        .when(separator, |v| {
            v.border_b_1().border_color(rgb(ui::palette::BORDER_SOFT))
        });
    let row = if stacked {
        row.flex_col()
            .child(div().w_full().text_size(px(18.)).child(names))
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .gap_1()
                    .children(icons)
                    .child(div().flex_1().text_right().child(value)),
            )
    } else {
        row.items_center()
            .children(icons)
            .child(div().min_w_0().flex_1().truncate().child(names))
            .child(div().flex_shrink_0().text_right().child(value))
    };
    row.tooltip(move |window, cx| {
        gpui_component::tooltip::Tooltip::new(details.clone()).build(window, cx)
    })
}
fn compact_matchup(
    row: &OpponentPresence,
    attendance: bool,
    roomy: bool,
    separator: bool,
) -> impl IntoElement {
    let metric = if attendance {
        &row.participation
    } else {
        &row.present_record.win_rate
    };
    let details = format!(
        "{} · {} {}\nPreview {} · observed appearances {}\nPreview result: {}\nObserved result: {}",
        row.species,
        if attendance {
            "Participation"
        } else {
            "Win rate"
        },
        view::rate(metric),
        view::rate(&row.preview_presence),
        row.observed_participations,
        sample(&row.present_record),
        sample(&row.observed_record)
    );
    div()
        .id(SharedString::from(format!(
            "matchup-{}-{attendance}",
            row.species
        )))
        .w_full()
        .min_w_0()
        .flex()
        .items_center()
        .gap_1()
        .py_0()
        .when(separator, |v| {
            v.border_b_1().border_color(rgb(ui::palette::BORDER_SOFT))
        })
        .child(compact_species(&row.species, roomy))
        .child(
            div()
                .flex_shrink_0()
                .text_right()
                .child(compact_rate(metric)),
        )
        .tooltip(move |window, cx| {
            gpui_component::tooltip::Tooltip::new(details.clone()).build(window, cx)
        })
}
fn ranked_opponents(
    report: &BattleReport,
    attendance: bool,
    descending: bool,
) -> Vec<&OpponentPresence> {
    let metric = |row: &OpponentPresence| {
        if attendance {
            row.participation.clone()
        } else {
            row.present_record.win_rate.clone()
        }
    };
    let mut rows: Vec<_> = report
        .opponents
        .iter()
        .filter(|r| {
            r.meets_minimum
                && metric(r).value.is_some()
                && (!attendance
                    || r.participation.denominator >= report.filter.minimum_matchup_games)
        })
        .collect();
    rows.sort_by(|a, b| {
        let order = metric(a)
            .value
            .unwrap_or_default()
            .total_cmp(&metric(b).value.unwrap_or_default());
        (if descending { order.reverse() } else { order })
            .then(metric(b).denominator.cmp(&metric(a).denominator))
            .then(a.species.cmp(&b.species))
    });
    rows
}

fn move_share(uses: u32, total: u32) -> Option<f64> {
    (total > 0).then(|| f64::from(uses) / f64::from(total))
}

fn add_opponent(selected: &mut Vec<String>, name: String) {
    if !name.is_empty() && selected.len() < 8 && !selected.contains(&name) {
        selected.push(name);
    }
}

impl Workspace {
    pub(super) fn sync_team_insights(
        &mut self,
        response: &TeamStatistics,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Ok(reports) = &response.observations else {
            return;
        };
        let state = &mut self.reports.team_stats.insights;
        let old = if state.labels.is_empty() {
            String::new()
        } else {
            ui::selected(&state.context, cx)
        };
        let labels: Vec<_> = reports.iter().map(context_label).collect();
        if labels != state.labels {
            let index = labels.iter().position(|s| s == &old).unwrap_or(0);
            state.context.update(cx, |s, cx| {
                s.set_items(labels.clone(), window, cx);
                s.set_selected_index(
                    (!labels.is_empty()).then(|| IndexPath::new(index)),
                    window,
                    cx,
                );
            });
            state.labels = labels;
        }
        let report = state
            .context
            .read(cx)
            .selected_index(cx)
            .and_then(|i| reports.get(i.row));
        let names = report
            .map(|r| r.opponents.iter().map(|o| o.species.clone()).collect())
            .unwrap_or_default();
        Self::set_insight_opponents(state, names, window, cx);
    }

    fn set_insight_opponents(
        state: &mut InsightsState,
        names: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let old = ui::selected(&state.opponent, cx);
        let index = names.iter().position(|n| n == &old).unwrap_or(0);
        state.opponent.update(cx, |s, cx| {
            let selected = (!names.is_empty()).then(|| IndexPath::new(index));
            s.set_items(names, window, cx);
            s.set_selected_index(selected, window, cx);
        });
    }

    fn sync_insight_opponents(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let index = self
            .reports
            .team_stats
            .insights
            .context
            .read(cx)
            .selected_index(cx)
            .map(|i| i.row);
        let names = self
            .reports
            .team_stats
            .response
            .as_ref()
            .and_then(|r| r.observations.as_ref().ok())
            .and_then(|r| index.and_then(|i| r.get(i)))
            .map(|r| r.opponents.iter().map(|o| o.species.clone()).collect())
            .unwrap_or_default();
        Self::set_insight_opponents(&mut self.reports.team_stats.insights, names, window, cx);
    }

    pub(super) fn team_insight_tabs(&self, cx: &mut Context<Self>) -> Div {
        let mut row = ui::row();
        for (index, (tab, label)) in [
            (StatsTab::Overview, "Overview"),
            (StatsTab::Usage, "Usage"),
            (StatsTab::Matchups, "Matchups"),
            (StatsTab::Moves, "Move usage"),
        ]
        .into_iter()
        .enumerate()
        {
            row = row.child(
                ui::action(SharedString::from(format!("team-stats-tab-{index}")), label)
                    .selected(self.reports.team_stats.insights.tab == tab)
                    .on_click(cx.listener(move |v, _, _, cx| {
                        v.reports.team_stats.insights.tab = tab;
                        v.scroll.set_offset(point(px(0.), px(0.)));
                        cx.notify();
                    })),
            );
        }
        row
    }

    pub(super) fn render_team_insights(
        &self,
        response: &TeamStatistics,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let state = &self.reports.team_stats.insights;
        let page = ui::panel().gap_2().min_w_0();
        let reports = match &response.observations {
            Ok(reports) => reports,
            Err(error) => {
                return page.child(ui::error(format!("{} Refresh to retry.", error.message)));
            }
        };
        let Some(report) = state
            .context
            .read(cx)
            .selected_index(cx)
            .and_then(|i| reports.get(i.row))
        else {
            return page.child(ui::muted("No replay observations for this team."));
        };
        let context = div().flex_1().min_w(px(180.));
        let context = if reports.len() == 1 {
            context.child(context_label(report))
        } else {
            context.child(
                Select::new(&state.context)
                    .large()
                    .w_full()
                    .menu_width(ui::content_width(window))
                    .placeholder("Player and format"),
            )
        };
        let mut toolbar = ui::row()
            .items_center()
            .child(context)
            .child(ui::muted(ui::quantity(
                report.coverage.eligible_games as usize,
                "replay",
                "replays",
            )));
        if state.tab == StatsTab::Matchups {
            toolbar = toolbar.child(
                ui::action(
                    "matchup-selection-view",
                    if state.selection_view {
                        "Rankings".to_string()
                    } else {
                        format!("Selection ({})", state.selected.len())
                    },
                )
                .selected(state.selection_view)
                .on_click(cx.listener(|v, _, _, cx| {
                    v.reports.team_stats.insights.selection_view =
                        !v.reports.team_stats.insights.selection_view;
                    v.scroll.set_offset(point(px(0.), px(0.)));
                    cx.notify();
                })),
            );
        }
        toolbar = toolbar.child(
            ui::action(
                "insight-games",
                if state.show_games {
                    "Hide replays"
                } else {
                    "Show replays"
                },
            )
            .icon(ui::glyph("play"))
            .selected(state.show_games)
            .on_click(cx.listener(|v, _, _, cx| {
                v.reports.team_stats.insights.show_games =
                    !v.reports.team_stats.insights.show_games;
                cx.notify();
            })),
        );
        let page = page.child(toolbar);
        let mut content = match state.tab {
            StatsTab::Usage => page.child(self.insight_usage(report, window, cx)),
            StatsTab::Matchups => page.child(self.insight_matchups(report, window, cx)),
            StatsTab::Moves => page.child(self.insight_moves(report, window, cx)),
            StatsTab::Overview => page,
        };
        if state.show_games {
            content = content.child(ui::section_pager(
                "insight-games-page",
                state.games_page,
                report.games.len(),
                cx,
                |v, p| v.reports.team_stats.insights.games_page = p,
            ));
            for id in &report.games[ui::page_range(state.games_page, report.games.len())] {
                if let Some(game) = response.games.iter().find(|g| &g.id == id) {
                    if let Some(replay) = &game.replay {
                        content = content.child(
                            ui::panel()
                                .gap_2()
                                .child(ui::muted(format!("Team result · {:?}", game.result)))
                                .child(self.summary_row(replay, true, cx)),
                        );
                    }
                }
            }
        }
        content
    }

    fn insight_pager(&self, index: usize, count: usize, cx: &Context<Self>) -> Div {
        let range = compact_range(self.reports.team_stats.insights.pages[index], count, 6);
        if count <= 6 {
            return div().hidden();
        }
        let page = range.start / 6;
        ui::row()
            .items_center()
            .child(
                ui::action(
                    SharedString::from(format!("insight-{index}-previous")),
                    "Previous",
                )
                .disabled(page == 0)
                .on_click(cx.listener(move |v, _, _, cx| {
                    v.reports.team_stats.insights.pages[index] = page.saturating_sub(1);
                    cx.notify();
                })),
            )
            .child(ui::muted(format!(
                "{}–{} / {count}",
                range.start + 1,
                range.end
            )))
            .child(
                ui::action(SharedString::from(format!("insight-{index}-next")), "Next")
                    .disabled(range.end == count)
                    .on_click(cx.listener(move |v, _, _, cx| {
                        v.reports.team_stats.insights.pages[index] = page + 1;
                        cx.notify();
                    })),
            )
    }

    fn insight_usage(&self, report: &BattleReport, window: &Window, cx: &Context<Self>) -> Div {
        let roomy = roomy_report(window);
        let mut pokemon = insight_card(roomy)
            .child(
                ui::row()
                    .items_center()
                    .justify_between()
                    .child(ui::section("Win rate"))
                    .child(compact_rate(&report.record.win_rate)),
            )
            .when(!report.pokemon.is_empty(), |card| {
                card.child(
                    div()
                        .w_full()
                        .flex()
                        .justify_between()
                        .child(ui::muted("Selected"))
                        .child(ui::muted("Leading")),
                )
            });
        let range = compact_range(
            self.reports.team_stats.insights.pages[0],
            report.pokemon.len(),
            6,
        );
        let rows = &report.pokemon[range];
        for (index, row) in rows.iter().enumerate() {
            let details = format!(
                "{} · Selection {} · Lead {}\nSelected: {} · Win {}\nLeading: {} · Win {}",
                row.species,
                view::rate(&row.selection),
                view::rate(&row.lead),
                sample(&row.selected_record),
                win_rate(&row.selected_record.win_rate),
                sample(&row.led_record),
                win_rate(&row.led_record.win_rate)
            );
            pokemon = pokemon.child(
                div()
                    .id(SharedString::from(format!("usage-{}", row.species)))
                    .w_full()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .pb_2()
                    .when(roomy, |v| v.pb_0())
                    .when(index + 1 < rows.len(), |v| {
                        v.border_b_1().border_color(rgb(ui::palette::BORDER_SOFT))
                    })
                    .child(compact_species(&row.species, roomy))
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_wrap()
                            .justify_between()
                            .gap_1()
                            .when(
                                roomy && f32::from(window.viewport_size().width) < 1100.,
                                |v| v.text_size(px(18.)),
                            )
                            .child(compact_rate(&row.selected_record.win_rate))
                            .child(compact_rate(&row.led_record.win_rate)),
                    )
                    .tooltip(move |window, cx| {
                        gpui_component::tooltip::Tooltip::new(details.clone()).build(window, cx)
                    }),
            );
        }
        if report.pokemon.is_empty() {
            pokemon = pokemon.child(ui::muted("No observations."));
        }
        let mut common: Vec<_> = report.lead_pairs.iter().collect();
        common.sort_by(|a, b| b.games.cmp(&a.games).then(a.species.cmp(&b.species)));
        let mut best: Vec<_> = report
            .lead_pairs
            .iter()
            .filter(|p| p.games >= 4 && p.record.win_rate.value.is_some())
            .collect();
        best.sort_by(|a, b| {
            b.record
                .win_rate
                .value
                .unwrap_or_default()
                .total_cmp(&a.record.win_rate.value.unwrap_or_default())
                .then(b.games.cmp(&a.games))
                .then(a.species.cmp(&b.species))
        });
        let mut grid = div()
            .w_full()
            .min_w_0()
            .grid()
            .grid_cols(3)
            .items_start()
            .gap_2()
            .when(roomy, |v| v.gap_4())
            .child(pokemon);
        for (title, rows, by_frequency) in
            [("Common leads", common, true), ("Best leads", best, false)]
        {
            let mut panel = compact_card(title, roomy);
            if rows.is_empty() {
                panel = panel.child(ui::muted(if by_frequency {
                    "No observed lead pairs."
                } else {
                    "Requires four games together and a decisive result."
                }));
            }
            let count = rows.len().min(6);
            for (index, pair) in rows.into_iter().take(6).enumerate() {
                panel = panel.child(pair_row(
                    pair,
                    if by_frequency {
                        ui::quantity(pair.games as usize, "game", "games")
                    } else {
                        compact_rate(&pair.record.win_rate)
                    },
                    roomy,
                    f32::from(window.viewport_size().width) < 1600.,
                    index + 1 < count,
                ));
            }
            grid = grid.child(panel);
        }
        ui::panel()
            .gap_2()
            .child(self.insight_pager(0, report.pokemon.len(), cx))
            .child(grid)
    }

    fn insight_matchups(&self, report: &BattleReport, window: &Window, cx: &Context<Self>) -> Div {
        let roomy = roomy_report(window);
        let state = &self.reports.team_stats.insights;
        if state.selection_view {
            return self.insight_matchup_selection(report, window, cx);
        }
        let mut grid = div()
            .w_full()
            .min_w_0()
            .grid()
            .items_start()
            .grid_cols(if f32::from(window.viewport_size().width) >= 1100. {
                4
            } else {
                2
            })
            .gap_2()
            .when(roomy, |v| v.gap_4());
        let rankings = [
            ("Best matchups", false, true),
            ("Worst matchups", false, false),
            ("Highest attendance", true, true),
            ("Lowest attendance", true, false),
        ]
        .map(|(title, attendance, descending)| {
            (
                title,
                attendance,
                ranked_opponents(report, attendance, descending),
            )
        });
        if rankings.iter().all(|(_, _, rows)| rows.is_empty()) {
            return insight_card(roomy)
                .child(ui::section("No ranked matchups"))
                .child(ui::muted(if report.opponents.is_empty() {
                    "No opponent species observed in this context.".to_owned()
                } else {
                    format!("Rankings require at least {} covered games per species. Open Selection to inspect individual opponents.", report.filter.minimum_matchup_games)
                }));
        }
        for (title, attendance, rows) in rankings {
            let mut panel = compact_card(title, roomy);
            if rows.is_empty() {
                panel = panel.child(ui::muted("Not enough games."));
            }
            let count = rows.len().min(5);
            for (index, row) in rows.into_iter().take(5).enumerate() {
                panel = panel.child(compact_matchup(row, attendance, roomy, index + 1 < count));
            }
            grid = grid.child(panel);
        }
        ui::panel().gap_2().child(grid)
    }

    fn insight_matchup_selection(
        &self,
        report: &BattleReport,
        window: &Window,
        cx: &Context<Self>,
    ) -> Div {
        let roomy = roomy_report(window);
        let state = &self.reports.team_stats.insights;
        let chosen = ui::selected(&state.opponent, cx);
        let mut page = ui::panel().gap_2().child(
            ui::row()
                .items_center()
                .child(
                    div().flex_1().min_w_0().child(
                        Select::new(&state.opponent)
                            .large()
                            .w_full()
                            .placeholder("Opponent species"),
                    ),
                )
                .child(
                    ui::action("insight-add-opponent", "Add")
                        .disabled(
                            chosen.is_empty()
                                || state.selected.len() >= 8
                                || state.selected.contains(&chosen),
                        )
                        .on_click(cx.listener(|v, _, _, cx| {
                            let s = &mut v.reports.team_stats.insights;
                            add_opponent(&mut s.selected, ui::selected(&s.opponent, cx));
                            cx.notify();
                        })),
                )
                .child(
                    ui::action("matchup-preview", "Win rate")
                        .selected(!state.participation)
                        .on_click(cx.listener(|v, _, _, cx| {
                            v.reports.team_stats.insights.participation = false;
                            cx.notify();
                        })),
                )
                .child(
                    ui::action("matchup-participation", "Attendance")
                        .selected(state.participation)
                        .on_click(cx.listener(|v, _, _, cx| {
                            v.reports.team_stats.insights.participation = true;
                            cx.notify();
                        })),
                ),
        );
        if state.selected.is_empty() {
            return page.child(ui::muted("Choose up to 8 species."));
        }
        let mut grid = div()
            .w_full()
            .min_w_0()
            .grid()
            .grid_cols(if f32::from(window.viewport_size().width) >= 1100. {
                4
            } else {
                2
            })
            .gap_2()
            .when(roomy, |v| v.gap_4());
        for name in &state.selected {
            let remove = name.clone();
            let mut panel = insight_card(roomy)
                .id(SharedString::from(format!("selected-{name}")))
                .child(
                    div()
                        .w_full()
                        .min_w_0()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(div().flex_1().min_w_0().child(compact_species(name, roomy)))
                        .child(
                            ui::button(SharedString::from(format!("remove-matchup-{name}")))
                                .icon(ui::glyph("close"))
                                .ghost()
                                .w(px(44.))
                                .tooltip(format!("Remove {name}"))
                                .on_click(cx.listener(move |v, _, _, cx| {
                                    v.reports
                                        .team_stats
                                        .insights
                                        .selected
                                        .retain(|n| n != &remove);
                                    cx.notify();
                                })),
                        ),
                );
            if let Some(row) = report.opponents.iter().find(|r| &r.species == name) {
                let metric = if state.participation {
                    &row.participation
                } else {
                    &row.present_record.win_rate
                };
                let details = format!(
                    "{} · Preview {} · {} observed appearances\nPreview result: {}\nObserved result: {}",
                    row.species,
                    view::rate(&row.preview_presence),
                    row.observed_participations,
                    sample(&row.present_record),
                    sample(&row.observed_record)
                );
                panel = panel
                    .child(compact_rate(metric))
                    .tooltip(move |window, cx| {
                        gpui_component::tooltip::Tooltip::new(details.clone()).build(window, cx)
                    });
                if !row.meets_minimum || (state.participation && row.participation.denominator < 4)
                {
                    panel = panel.child(ui::muted("Small sample"));
                }
            } else {
                panel = panel.child(ui::muted("No observations."));
            }
            grid = grid.child(panel);
        }
        page = page.child(grid);
        page
    }

    fn insight_moves(&self, report: &BattleReport, window: &Window, cx: &Context<Self>) -> Div {
        let roomy = roomy_report(window);
        let mut groups = std::collections::BTreeMap::<String, Vec<&MoveCount>>::new();
        for row in &report.pokemon {
            groups.entry(row.species.clone()).or_default();
        }
        for row in &report.moves {
            groups.entry(row.species.clone()).or_default().push(row);
        }
        let groups: Vec<_> = groups.into_iter().collect();
        let mut page = ui::panel()
            .gap_2()
            .child(self.insight_pager(2, groups.len(), cx));
        if groups.is_empty() {
            return page.child(ui::muted("No move observations."));
        }
        let mut grid = div()
            .w_full()
            .min_w_0()
            .grid()
            .grid_cols(3)
            .gap_2()
            .when(roomy, |v| v.gap_4());
        for (name, rows) in
            &groups[compact_range(self.reports.team_stats.insights.pages[2], groups.len(), 6)]
        {
            let total: u32 = rows.iter().map(|r| r.occurrences).sum();
            let mut rows = rows.clone();
            rows.sort_by(|a, b| b.occurrences.cmp(&a.occurrences).then(a.name.cmp(&b.name)));
            let mut panel = insight_card(roomy)
                .id(SharedString::from(format!("move-panel-{name}")))
                .gap_2()
                .child(
                    div()
                        .w_full()
                        .min_w_0()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap_1()
                        .when(total > 0, |v| {
                            v.pb_1()
                                .border_b_1()
                                .border_color(rgb(ui::palette::BORDER_SOFT))
                        })
                        .child(compact_species(name, roomy).min_w(px(144.)))
                        .when(total > 0, |header| {
                            header.child(ui::muted(ui::quantity(total as usize, "use", "uses")))
                        }),
                );
            if total == 0 {
                panel = panel.child(ui::muted("No observed moves."));
            }
            let move_page = self
                .reports
                .team_stats
                .insights
                .move_pages
                .get(name)
                .copied()
                .unwrap_or(0);
            let range = compact_range(move_page, rows.len(), 4);
            for row in &rows[range.clone()] {
                let fraction = move_share(row.occurrences, total).unwrap_or_default();
                let details = format!(
                    "{} · {} / {total} observed uses ({:.1}%) · {} games",
                    row.name,
                    row.occurrences,
                    fraction * 100.,
                    row.games
                );
                panel = panel.child(
                    div()
                        .id(SharedString::from(format!("move-{name}-{}", row.name)))
                        .w_full()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .w_full()
                                .min_w_0()
                                .flex()
                                .items_center()
                                .gap_1()
                                .child(div().flex_1().min_w_0().truncate().child(row.name.clone()))
                                .child(div().flex_shrink_0().text_right().child(format!(
                                    "{} · {:.0}%",
                                    row.occurrences,
                                    fraction * 100.
                                ))),
                        )
                        .child(
                            div()
                                .w_full()
                                .h(px(if roomy { 6. } else { 4. }))
                                .bg(rgb(ui::palette::GROUP))
                                .child(
                                    div()
                                        .h_full()
                                        .w(relative(fraction as f32))
                                        .bg(rgb(ui::palette::CHART)),
                                ),
                        )
                        .tooltip(move |window, cx| {
                            gpui_component::tooltip::Tooltip::new(details.clone()).build(window, cx)
                        }),
                );
            }
            if rows.len() > 4 {
                let page_index = range.start / 4;
                let previous = name.clone();
                let next = name.clone();
                let count = rows.len();
                panel = panel.child(
                    ui::row()
                        .items_center()
                        .child(
                            ui::button(SharedString::from(format!("moves-{name}-previous")))
                                .icon(IconName::ChevronLeft)
                                .ghost()
                                .w(px(44.))
                                .tooltip("Previous moves")
                                .disabled(page_index == 0)
                                .on_click(cx.listener(move |v, _, _, cx| {
                                    v.reports
                                        .team_stats
                                        .insights
                                        .move_pages
                                        .insert(previous.clone(), page_index.saturating_sub(1));
                                    cx.notify();
                                })),
                        )
                        .child(ui::muted(format!(
                            "{}–{} / {count}",
                            range.start + 1,
                            range.end
                        )))
                        .child(
                            ui::button(SharedString::from(format!("moves-{name}-next")))
                                .icon(IconName::ChevronRight)
                                .ghost()
                                .w(px(44.))
                                .tooltip("Next moves")
                                .disabled(range.end == count)
                                .on_click(cx.listener(move |v, _, _, cx| {
                                    v.reports
                                        .team_stats
                                        .insights
                                        .move_pages
                                        .insert(next.clone(), page_index + 1);
                                    cx.notify();
                                })),
                        ),
                );
            }
            grid = grid.child(panel);
        }
        page = page.child(grid);
        page
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[::core::prelude::v1::test]
    fn compact_pages_keep_six_species_and_four_moves_without_losing_overflow() {
        assert_eq!(compact_range(0, 0, 6), 0..0);
        assert_eq!(compact_range(0, 7, 6), 0..6);
        assert_eq!(compact_range(1, 7, 6), 6..7);
        assert_eq!(compact_range(usize::MAX, 3, 6), 0..3);
        assert_eq!(compact_range(0, 5, 4), 0..4);
        assert_eq!(compact_range(1, 5, 4), 4..5);
    }
    #[::core::prelude::v1::test]
    fn shares_use_observed_occurrences_and_keep_zero_unavailable() {
        assert_eq!(move_share(0, 0), None);
        assert_eq!(move_share(0, 10), Some(0.));
        assert_eq!(move_share(3, 12), Some(0.25));
    }
    #[::core::prelude::v1::test]
    fn matchup_selection_is_unique_and_bounded_at_eight() {
        let mut selected = vec![];
        add_opponent(&mut selected, String::new());
        for i in 0..10 {
            add_opponent(&mut selected, format!("Species {i}"));
        }
        add_opponent(&mut selected, "Species 1".into());
        assert_eq!(selected.len(), 8);
        selected.remove(0);
        add_opponent(&mut selected, "Replacement".into());
        assert_eq!(selected.len(), 8);
        assert_eq!(selected.last().unwrap(), "Replacement");
    }

    #[::core::prelude::v1::test]
    fn rankings_exclude_small_or_unavailable_samples_and_keep_attendance_separate() {
        let mut report = vgc_analytics::analyze(
            &[],
            &ReportFilter {
                player: "Aster".into(),
                format: "test".into(),
                generation: 9,
                saved_from: None,
                saved_through: None,
                result: None,
                opponent_species: None,
                own_lead: None,
                own_back: None,
                opponent_lead: None,
                opponent_back: None,
                minimum_matchup_games: 4,
            },
        )
        .unwrap();
        let rate = |n, d| Rate {
            numerator: n,
            denominator: d,
            value: move_share(n, d),
        };
        for (name, wins, decisive, covered, participated, selection) in [
            ("Small", 1, 1, 1, 1, 1),
            ("Unknown", 0, 0, 4, 0, 0),
            ("High", 3, 4, 4, 1, 4),
            ("Low", 1, 4, 4, 3, 4),
            ("Partial", 2, 4, 4, 1, 2),
        ] {
            report.opponents.push(OpponentPresence {
                species: name.into(),
                preview_presence: rate(covered, 10),
                observed_participations: participated,
                participation: rate(participated, selection),
                present_record: GameRecord {
                    wins,
                    losses: decisive - wins,
                    win_rate: rate(wins, decisive),
                    ..Default::default()
                },
                observed_record: GameRecord::default(),
                meets_minimum: covered >= 4,
            });
        }
        let names = |rows: Vec<&OpponentPresence>| {
            rows.into_iter()
                .map(|r| r.species.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            names(ranked_opponents(&report, false, true)),
            ["High", "Partial", "Low"]
        );
        assert_eq!(
            names(ranked_opponents(&report, false, false)),
            ["Low", "Partial", "High"]
        );
        assert_eq!(
            names(ranked_opponents(&report, true, true)),
            ["Low", "High"]
        );
        assert_eq!(
            names(ranked_opponents(&report, true, false)),
            ["High", "Low"]
        );
    }
}
