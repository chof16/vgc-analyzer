use super::*;
use vgc_analytics::{ManualSetAssessment, SetResultBasis};
use vgc_application::{HomeActivity, HomeTeam, ManualSetView};
use vgc_core::ReportedResult;

fn section(title: &'static str) -> Div {
    div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_col()
        .gap_3()
        .child(ui::section(title))
}

pub(crate) fn win_rate_summary(record: &GameRecord) -> Div {
    let win_rate = match record.win_rate.value {
        Some(rate) => format!("{:.1}% win rate", rate * 100.),
        None => "No decisive results".into(),
    };
    ui::row()
        .items_center()
        .child(div().font_semibold().child(win_rate))
        .child(ui::muted(super::view::result_counts(record)))
}

fn activity_set_result(assessment: &ManualSetAssessment) -> String {
    let result = match (assessment.basis, assessment.resolved) {
        (SetResultBasis::Conflict, _) => "Needs review",
        (_, ReportedResult::Unknown) => "Result unknown",
        (_, result) => result.label(),
    };
    let mut summary = vec![result.to_owned()];
    if assessment.wins + assessment.losses > 0 {
        summary.push(format!("{}–{}", assessment.wins, assessment.losses));
    }
    if assessment.draws > 0 {
        summary.push(ui::quantity(assessment.draws as usize, "draw", "draws"));
    }
    if assessment.unknown_games > 0 {
        summary.push(format!("{} unknown", assessment.unknown_games));
    }
    if assessment.missing_games > 0 {
        summary.push(format!("{} missing", assessment.missing_games));
    }
    summary.join(" · ")
}

impl Workspace {
    pub(super) fn render_home(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        // 24px workspace gutters + two equal columns + 24px gap. Below 1120px
        // the same three sections stack; no enclosing dashboard frame.
        let columns = if f32::from(window.viewport_size().width) >= 1120. {
            2
        } else {
            1
        };
        div()
            .w(ui::content_width(window))
            .min_w_0()
            .flex()
            .flex_col()
            .gap_6()
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .grid()
                    .grid_cols(columns)
                    .gap_6()
                    .child(
                        ui::record_card(false)
                            .id("home-rating-scroll")
                            .w_full()
                            .min_w_0()
                            .when(columns == 2, |view| view.min_h(px(520.)))
                            .child(self.home_rating(cx)),
                    )
                    .child(
                        ui::record_card(false)
                            .id("home-teams-scroll")
                            .w_full()
                            .min_w_0()
                            .when(columns == 2, |view| {
                                view.min_h(px(520.)).max_h(px(620.)).overflow_y_scroll()
                            })
                            .child(self.home_teams(cx)),
                    ),
            )
            .child(self.home_activity(cx))
    }

    fn home_rating(&self, cx: &mut Context<Self>) -> Div {
        let mut view = section("Rating evolution & win rate").child(
            ui::row()
                .child(ui::select(
                    &if self.reports.home_player.is_empty() {
                        "Format".into()
                    } else {
                        format!("Format · {}", self.reports.home_player)
                    },
                    &self.reports.home_format,
                    "No recorded formats",
                ))
                .child(
                    crate::ui::button("home-refresh-rating")
                        .large()
                        .label("Refresh")
                        .icon(ui::glyph("restart"))
                        .ghost()
                        .disabled(
                            self.reports.home_rating_loading
                                || self.reports.home_rating_filter.is_none(),
                        )
                        .on_click(cx.listener(|v, _, _, cx| {
                            v.refresh_home_rating();
                            cx.notify();
                        })),
                ),
        );
        if self.reports.home_player.is_empty() && !self.reports.home_loading {
            view = view
                .child(ui::muted(
                    "Save your Showdown name in Connect to load your ratings automatically.",
                ))
                .child(
                    ui::action("home-set-identity", "Set Showdown name")
                        .icon(ui::glyph("plug"))
                        .on_click(cx.listener(|v, _, _, cx| v.navigate(Page::Capture, cx))),
                );
        } else if self.reports.home_rating_filter.is_none() && !self.reports.home_loading {
            view = view.child(ui::muted(
                "No saved format with an explicitly recorded generation yet.",
            ));
        }
        if self.reports.home_loading || self.reports.home_rating_loading {
            view = view.child(ui::muted("Updating saved observations…"));
        }
        if let Some(error) = &self.reports.home_rating_failure {
            view = view
                .child(ui::error(format!("Ratings could not update: {error}")))
                .child(self.home_retry("home-retry-rating-options", cx));
        }
        if let Some(response) = &self.reports.home_rating {
            let report = &response.report;
            let total = report.ratings.len();
            let known = report.ratings.iter().filter(|s| s.rating.is_some()).count();
            view = view
                .child(win_rate_summary(&report.record).text_size(px(20.)))
                .when(known < total, |view| {
                    view.child(ui::muted(format!("{known} of {total} games have ratings")))
                })
                .when(!response.unavailable.is_empty(), |view| {
                    let replays = ui::quantity(response.unavailable.len(), "replay", "replays");
                    view.child(ui::muted(format!("{replays} unavailable")))
                })
                .child(super::rating_chart::chart(&report.ratings));
        }
        view
    }

    fn home_teams(&self, cx: &mut Context<Self>) -> Div {
        let mut view = self.home_status(section("Recent teams"), cx);
        match self.reports.home.as_ref().map(|h| &h.teams) {
            Some(Ok(teams)) if teams.is_empty() => {
                view = view.child(ui::muted("No saved teams yet. Import one in Teams."));
            }
            Some(Ok(teams)) => {
                view = view.children(teams.iter().enumerate().map(|(index, team)| {
                    self.home_team(team, cx)
                        .when(index + 1 < teams.len(), |row| {
                            row.pb_3()
                                .border_b_1()
                                .border_color(rgb(ui::palette::BORDER_SOFT))
                        })
                }));
            }
            Some(Err(error)) => {
                view = view
                    .child(ui::error(error.message.clone()))
                    .child(self.home_retry("home-retry-teams", cx))
            }
            None => {}
        }
        view
    }

    fn home_team(&self, team: &HomeTeam, cx: &mut Context<Self>) -> Div {
        let team_id = team.version.team_id.clone();
        let preview = team.version.preview.clone();
        let species: Vec<_> = preview
            .members
            .iter()
            .filter_map(|m| {
                m.species
                    .as_ref()
                    .map(|s| s.name.as_ref().unwrap_or(&s.submitted).clone())
            })
            .collect();
        let identity = div()
            .min_w_0()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_x_2()
            .gap_y_1()
            .child(
                div()
                    .font_semibold()
                    .text_size(px(18.))
                    .child(team.version.team_name.clone()),
            )
            .child(ui::muted(format!(
                "Version {} · saved {}",
                team.version.number,
                ui::saved_at(&team.version.created_at)
            )));
        let sheet = ui::button(SharedString::from(format!("home-team-{team_id}")))
            .large()
            .label("Team sheet")
            .icon(ui::glyph("eye"))
            .ghost()
            .on_click(cx.listener(move |v, _, window, cx| {
                v.open_team_sheet(preview.clone(), false, window, cx)
            }));
        let stats = ui::button(SharedString::from(format!("home-team-stats-{team_id}")))
            .large()
            .label("Stats")
            .icon(ui::glyph("notes"))
            .ghost()
            .on_click(cx.listener(move |v, _, _, cx| v.open_team_statistics(team_id.clone(), cx)));
        let mut row = div()
            .w_full()
            .min_w_0()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                ui::row()
                    .items_center()
                    .justify_between()
                    .child(identity)
                    .child(div().flex().flex_wrap().gap_3().child(stats).child(sheet)),
            )
            .child(crate::assets::roster(&species));
        match &team.record {
            Ok(report) => {
                row = row.child(win_rate_summary(&report.record)).when(
                    report.conflicting_games > 0 || report.ambiguous_games > 0,
                    |view| {
                        view.child(ui::muted(format!(
                            "{} conflicts · {} ambiguous games excluded",
                            report.conflicting_games, report.ambiguous_games
                        )))
                    },
                );
            }
            Err(error) => {
                row = row
                    .child(ui::error(format!(
                        "Game total unavailable: {}",
                        error.message
                    )))
                    .child(self.home_retry("home-retry-team-record", cx))
            }
        }
        row
    }

    fn home_status(&self, mut view: Div, cx: &mut Context<Self>) -> Div {
        if self.reports.home_loading {
            view = view.child(ui::muted("Refreshing saved data…"));
        }
        if let Some(error) = &self.reports.home_failure {
            view = view
                .child(ui::error(format!("Saved data could not update: {error}")))
                .child(self.home_retry("home-retry-overview", cx));
        }
        view
    }

    fn home_retry(&self, id: &'static str, cx: &mut Context<Self>) -> Button {
        ui::action(id, "Retry")
            .icon(ui::glyph("restart"))
            .disabled(self.reports.home_loading)
            .on_click(cx.listener(|v, _, _, cx| {
                v.refresh_home();
                cx.notify();
            }))
    }

    fn home_activity(&self, cx: &mut Context<Self>) -> Div {
        let mut view = section("Recent games and sets")
            .child(ui::muted("Last 10 saved or edited, across all formats."));
        view = self.home_status(view, cx);
        match self.reports.home.as_ref().map(|h| &h.activity) {
            Some(Ok(items)) if items.is_empty() => {
                view = view.child(ui::muted("No saved games or sets yet. Import a replay from Replays, connect automatic capture, or record a set in Sets."));
            }
            Some(Ok(items)) => {
                for item in items {
                    view = view.child(match item {
                        HomeActivity::Game(game) => {
                            let summary = self.summary_row(game, true, cx).py_0().border_b_0();
                            ui::record_card(false)
                                .child(ui::record_kind("REPLAY · SINGLE GAME"))
                                .child(summary)
                                .when_some(game.series.as_ref(), |row, series| {
                                    row.child(ui::muted(format!(
                                        "Explicit captured series · game {} of BO{} · not attached to a saved set",
                                        series.game, series.best_of
                                    )))
                                })
                        }
                        HomeActivity::Set(set) => self.home_set(set, cx),
                    });
                }
            }
            Some(Err(error)) => {
                view = view
                    .child(ui::error(error.message.clone()))
                    .child(self.home_retry("home-retry-activity", cx));
            }
            None => {}
        }
        div()
            .w_full()
            .flex()
            .child(view.flex_1().max_w(px(ui::MATCHUP_CARD_WIDTH)))
    }

    pub(super) fn home_set(&self, set: &ManualSetView, cx: &mut Context<Self>) -> Div {
        let id = set.saved.id.clone();
        let compact = self.page == Page::Home;
        let a = &set.assessment;
        let d = &set.saved.details;
        let best_of = format!("BO{}", d.best_of);
        let title = if compact {
            crate::features::sets::set_title(set)
        } else {
            let event = d
                .event
                .as_deref()
                .unwrap_or(if set.saved.capture.is_some() {
                    "Showdown"
                } else {
                    "Event unknown"
                });
            let opponent = d.opponent.as_deref().unwrap_or("opponent unknown");
            format!("Set · {event} · vs {opponent}")
        };
        let mut row = ui::record_card(true)
            .min_w_0()
            .flex()
            .flex_col()
            .gap_2()
            .when(!compact, |row| {
                row.child(ui::record_kind(format!("SET · {best_of}")))
            })
            .child(
                ui::row()
                    .when(compact, |row| row.items_center())
                    .child(div().flex_1().min_w_0().font_semibold().child(title))
                    .child(
                        ui::action(
                            SharedString::from(format!("home-open-set-{id}")),
                            "Open set",
                        )
                        .icon(ui::glyph("sets"))
                        .on_click(
                            cx.listener(move |v, _, _, cx| v.open_report_set(id.clone(), cx)),
                        ),
                    ),
            );
        let format = d.format.as_deref().unwrap_or("Format unknown");
        let edited = ui::saved_at(&set.saved.updated_at);
        if compact {
            let format_includes_best_of = format
                .split_ascii_whitespace()
                .any(|word| word.trim_matches(['(', ')']).eq_ignore_ascii_case(&best_of));
            let context = if format_includes_best_of {
                format!("{format} · Edited {edited}")
            } else {
                format!("{format} · {best_of} · Edited {edited}")
            };
            row = row
                .child(ui::muted(context))
                .child(div().font_semibold().child(activity_set_result(a)));
        } else {
            row = row
                .child(ui::muted(format!(
                    "{format} · {best_of} · {} · Edited {edited}",
                    a.resolved.label(),
                )))
                .child(ui::muted(format!(
                    "{} W · {} L · {} draws · {} unknown · {} missing games · {} linked replays · {}",
                    a.wins,
                    a.losses,
                    a.draws,
                    a.unknown_games,
                    a.missing_games,
                    a.linked_games,
                    crate::features::sets::set_result_basis(a.basis)
                )));
        }
        if let Some(game) = set.saved.games.iter().find(|g| g.replay.is_some())
            && let Some(link) = &game.replay
        {
            row = row.child(ui::muted(format!(
                "Game {} · {} vs {}",
                game.details.number,
                self.rated_player_name(
                    &link.canonical_id,
                    link.p1.as_deref().unwrap_or("Player 1"),
                    vgc_core::Side::P1
                ),
                self.rated_player_name(
                    &link.canonical_id,
                    link.p2.as_deref().unwrap_or("Player 2"),
                    vgc_core::Side::P2
                )
            )));
        }
        let mut games = ui::row();
        for game in set.saved.games.iter().take(5) {
            if let Some(link) = &game.replay {
                let replay_id = link.canonical_id.clone();
                games = games.child(
                    ui::action(
                        SharedString::from(format!("home-set-game-{}", game.id)),
                        format!("Watch game {}", game.details.number),
                    )
                    .icon(ui::glyph("play"))
                    .on_click(cx.listener(move |v, _, _, cx| v.open_replay(replay_id.clone(), cx))),
                );
            } else {
                games = games.child(ui::muted(format!(
                    "Game {} · no replay",
                    game.details.number
                )));
            }
        }
        if !set.saved.games.is_empty() {
            row = row.child(games);
        }
        if set.saved.games.len() > 5 {
            row = row.child(ui::muted(format!(
                "{} more games in Open set",
                set.saved.games.len() - 5
            )));
        }
        row
    }
}
