use super::*;

pub(super) fn rate(value: &Rate) -> String {
    match value.value {
        Some(rate) => format!(
            "{:.1}% ({}/{})",
            rate * 100.,
            value.numerator,
            value.denominator
        ),
        None => "Unavailable (0 covered games)".into(),
    }
}

pub(super) fn record(value: &GameRecord) -> String {
    format!(
        "{} W · {} L · {} draws · {} unknown · Win rate {}",
        value.wins,
        value.losses,
        value.draws,
        value.unknowns,
        rate(&value.win_rate)
    )
}

pub(super) fn result_counts(record: &GameRecord) -> String {
    let mut counts = vec![format!("{} W", record.wins), format!("{} L", record.losses)];
    if record.draws > 0 {
        counts.push(ui::quantity(record.draws as usize, "draw", "draws"));
    }
    if record.unknowns > 0 {
        counts.push(format!("{} unknown", record.unknowns));
    }
    counts.join(" · ")
}

pub(super) fn scope(filter: &ReportFilter) -> String {
    let mut text = format!(
        "{} · {} · Generation {} · {} · Saved {} – {} UTC",
        filter.player,
        filter.format,
        filter.generation,
        match filter.result {
            Some(GameResult::Win) => "Wins",
            Some(GameResult::Loss) => "Losses",
            Some(GameResult::Draw) => "Draws",
            Some(GameResult::Unknown) => "Unknown results",
            None => "All results",
        },
        filter.saved_from.as_deref().unwrap_or("any date"),
        filter.saved_through.as_deref().unwrap_or("any date")
    );
    for (label, value) in [
        ("Opponent preview", &filter.opponent_species),
        ("Own lead", &filter.own_lead),
        ("Own back", &filter.own_back),
        ("Opponent lead", &filter.opponent_lead),
        ("Opponent back", &filter.opponent_back),
    ] {
        if let Some(value) = value {
            text.push_str(&format!(" · {label}: {value}"));
        }
    }
    text
}

impl Workspace {
    fn report_rows(&self, index: usize, count: usize) -> std::ops::Range<usize> {
        ui::page_range(self.reports.report_pages[index], count)
    }

    fn report_pager(&self, index: usize, count: usize, cx: &Context<Self>) -> Div {
        let id = [
            "report-pokemon",
            "report-leads",
            "report-opponents",
            "report-moves",
            "report-unavailable",
            "report-games",
        ][index];
        ui::section_pager(
            id,
            self.reports.report_pages[index],
            count,
            cx,
            move |view, page| view.reports.report_pages[index] = page,
        )
    }

    pub(crate) fn render_report(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        if self.page == Page::Teams {
            self.render_team_report(cx)
        } else {
            self.render_home(window, cx)
        }
    }

    fn render_team_report(&self, cx: &mut Context<Self>) -> Div {
        let fields = &self.reports.report_fields;
        let mut page = ui::panel()
            .child(ui::muted(
                "These records use saved replay observations, regardless of team links.",
            ))
            .child(
                crate::ui::button("report-scope-toggle")
                    .large()
                    .icon(ui::glyph("settings"))
                    .label(if self.reports.report_editing {
                        "Hide report scope"
                    } else {
                        "Change report scope"
                    })
                    .ghost()
                    .on_click(cx.listener(|view, _, _, cx| {
                        view.reports.report_editing = !view.reports.report_editing;
                        cx.notify();
                    })),
            )
            .child(
                ui::action("submitted-teams", "Saved teams and versions")
                    .icon(ui::glyph("notes"))
                    .on_click(cx.listener(|view, _, _, cx| view.navigate(Page::TeamVersions, cx))),
            );
        if self.reports.report_editing {
            page = page.child(ui::panel()
                .child(ui::row().child(ui::field("Player identity", &fields.player)).child(ui::select("Exact format", &fields.format, "Choose a saved format")).child(ui::select("Generation", &fields.generation, "Generation")))
                .child(ui::row().child(ui::select("Result", &fields.result, "All results")).child(ui::field("Saved from (UTC)", &fields.from)).child(ui::field("Saved through (UTC)", &fields.through)).child(ui::field("Opponent preview species", &fields.opponent)))
                .child(ui::row().child(ui::field("Your lead", &fields.own_lead)).child(ui::field("Your back", &fields.own_back)).child(ui::field("Opponent lead", &fields.opponent_lead)).child(ui::field("Opponent back", &fields.opponent_back)))
                .child(ui::muted("Showdown names ignore case. Species and forms must match exactly. Lead and back filters use confirmed observations."))
                .child(ui::row().child(crate::ui::button("apply-report").large().icon(ui::glyph("check")).label("Apply report scope").primary().disabled(self.reports.report_loading).on_click(cx.listener(|view, _, _, cx| view.apply_report(cx))))));
        }
        if let Some(filter) = &self.reports.report_filter {
            page = page.child(ui::muted(scope(filter))).child(
                ui::row()
                    .child(
                        crate::ui::button("refresh-report")
                            .large()
                            .icon(ui::glyph("restart"))
                            .label("Refresh reports")
                            .ghost()
                            .disabled(self.reports.report_loading)
                            .on_click(cx.listener(|view, _, _, cx| {
                                view.refresh_report();
                                cx.notify();
                            })),
                    )
                    .child(
                        crate::ui::button("clear-report")
                            .large()
                            .icon(ui::glyph("close"))
                            .label("Clear report scope")
                            .ghost()
                            .on_click(cx.listener(|view, _, window, cx| {
                                view.reports.report_filter = None;
                                view.reports.report = None;
                                view.reports.report_epoch += 1;
                                view.reports.report_loading = false;
                                view.reports.report_failure = None;
                                view.reports.report_editing = true;
                                view.reports.report_fields = Fields::new(window, cx);
                                view.refresh_options();
                                cx.notify();
                            })),
                    ),
            );
        }
        if self.reports.report_loading {
            page = page.child(ui::muted("Loading report…"));
        }
        if let Some(failure) = &self.reports.report_failure {
            page = page.child(ui::error(failure.clone()));
        }
        if let Some(response) = &self.reports.report {
            let report = &response.report;
            let coverage = &report.coverage;
            page = page.child(ui::section(format!("{} eligible games", coverage.eligible_games)))
                .child(div().text_size(px(19.)).child(record(&report.record)))
                .child(ui::muted("Game win rate excludes draws and unknown results."))
                .child(ui::muted(format!("{} processed candidates · {} outside scope · {} missing / ambiguous perspective · {} incompatible · {} conflicting · {} duplicate inputs excluded · {} unavailable processing records", coverage.input_games, coverage.filtered_out, coverage.missing_perspective, coverage.incompatible_processor, coverage.conflicting_inputs, coverage.duplicate_inputs, response.unavailable.len())))
                .child(ui::muted(format!("Coverage: own preview {} · selection {} · leads {} · opponent preview {} · selection {} · move games {} · {} unresolved move events", coverage.own_preview, coverage.own_selection, coverage.own_leads, coverage.opponent_preview, coverage.opponent_selection, coverage.move_games, coverage.unresolved_move_events)));
            page = page.child(ui::section("Pokémon selection and leads"));
            if report.pokemon.is_empty() {
                page = page.child(ui::muted(
                    "No covered selection observations in this scope.",
                ));
            }
            page = page.child(self.report_pager(0, report.pokemon.len(), cx));
            for row in &report.pokemon[self.report_rows(0, report.pokemon.len())] {
                page = page.child(
                    div()
                        .py_3()
                        .border_b_1()
                        .border_color(rgb(crate::ui::palette::BORDER_SOFT))
                        .child(div().font_semibold().child(row.species.clone()))
                        .child(format!(
                            "Selection {} · Lead {}",
                            rate(&row.selection),
                            rate(&row.lead)
                        ))
                        .child(ui::muted(format!(
                            "When selected: {}",
                            record(&row.selected_record)
                        )))
                        .child(ui::muted(format!(
                            "When leading: {}",
                            record(&row.led_record)
                        ))),
                );
            }
            page = page.child(ui::section("Observed lead pairs"));
            if report.lead_pairs.is_empty() {
                page = page.child(ui::muted("No reliable lead pairs observed."));
            }
            page = page.child(self.report_pager(1, report.lead_pairs.len(), cx));
            for row in &report.lead_pairs[self.report_rows(1, report.lead_pairs.len())] {
                page = page.child(
                    div()
                        .child(format!(
                            "{} + {} · {} games",
                            row.species[0], row.species[1], row.games
                        ))
                        .child(ui::muted(record(&row.record))),
                );
            }
            page = page
                .child(ui::section("Opponent species"))
                .child(ui::muted(format!(
                    "Rankings require at least {} games with a recorded preview.",
                    report.filter.minimum_matchup_games
                )));
            page = page.child(self.report_pager(2, report.opponents.len(), cx));
            for row in &report.opponents[self.report_rows(2, report.opponents.len())] {
                page = page.child(
                    div()
                        .py_3()
                        .border_b_1()
                        .border_color(rgb(crate::ui::palette::BORDER_SOFT))
                        .child(div().font_semibold().child(format!(
                            "{}{}",
                            row.species,
                            if row.meets_minimum {
                                ""
                            } else {
                                " · Small sample, unranked"
                            }
                        )))
                        .child(format!(
                            "Preview {} · Participation {} · {} observed participations",
                            rate(&row.preview_presence),
                            rate(&row.participation),
                            row.observed_participations
                        ))
                        .child(ui::muted(format!(
                            "In preview: {}",
                            record(&row.present_record)
                        )))
                        .child(ui::muted(format!(
                            "Observed participating: {}",
                            record(&row.observed_record)
                        ))),
                );
            }
            page = page.child(ui::section("Observed moves")).child(ui::muted(
                "Counts include visible move attempts, even when they fail.",
            ));
            page = page.child(self.report_pager(3, report.moves.len(), cx));
            for row in &report.moves[self.report_rows(3, report.moves.len())] {
                page = page.child(div().child(format!(
                    "{} · {} · {} occurrences in {} games",
                    row.species, row.name, row.occurrences, row.games
                )));
            }
            if !response.unavailable.is_empty() {
                page = page.child(ui::section("Unavailable observations"));
                page = page.child(self.report_pager(4, response.unavailable.len(), cx));
                for unavailable in
                    &response.unavailable[self.report_rows(4, response.unavailable.len())]
                {
                    let id = unavailable.id.clone();
                    page = page.child(
                        ui::row()
                            .child(ui::muted(unavailable.error.message.clone()))
                            .child(
                                crate::ui::button(SharedString::from(format!("unavailable-{id}")))
                                    .large()
                                    .icon(ui::glyph("play"))
                                    .label("Open preserved replay")
                                    .ghost()
                                    .on_click(cx.listener(move |view, _, _, cx| {
                                        view.open_replay(id.clone(), cx)
                                    })),
                            ),
                    );
                }
            }
        }
        let summaries = self
            .reports
            .report
            .as_ref()
            .map(|r| r.summaries.as_slice())
            .unwrap_or(if self.reports.report_filter.is_none() {
                &self.reports.recent
            } else {
                &[]
            });
        if self.reports.report_filter.is_none() {
            if self.reports.recent_loading {
                page = page.child(ui::muted("Refreshing recent games…"));
            }
            if let Some(failure) = &self.reports.recent_failure {
                page = page.child(ui::error(failure.clone()));
            }
        }
        page = page.child(ui::section(if self.reports.report_filter.is_some() {
            "Games in report scope"
        } else {
            "Recent saved games"
        }));
        if summaries.is_empty() && !self.reports.report_loading {
            page = page.child(ui::muted("No saved games in this scope. Import a replay or connect browser capture to get started."));
        }
        page = page.child(self.report_pager(5, summaries.len(), cx));
        for battle in &summaries[self.report_rows(5, summaries.len())] {
            page = page.child(self.summary_row(battle, false, cx));
        }
        page
    }
}
