use super::*;
use crate::workspace::Event;
use vgc_application::{TeamVersionComparison, VersionStatistics};
use vgc_core::{AppError, TeamRuleset, TeamVersion, TeamVersionSummary};

pub(crate) struct ComparisonState {
    team: Option<String>,
    versions: Vec<TeamVersionSummary>,
    left: Choices,
    right: Choices,
    _subscriptions: Vec<Subscription>,
    options_epoch: u64,
    epoch: u64,
    options_loading: bool,
    loading: bool,
    dirty: bool,
    failure: Option<String>,
    response: Option<TeamVersionComparison>,
    selected: Option<(String, String)>,
    pages: [usize; 2],
    context_pages: [usize; 2],
    origin: Page,
    return_scroll: Point<Pixels>,
}

impl ComparisonState {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Workspace>) -> Self {
        let left = ui::choices(vec![], None, window, cx);
        let right = ui::choices(vec![], None, window, cx);
        let subscriptions = [&left, &right]
            .into_iter()
            .map(|choice| {
                cx.subscribe_in(
                    choice,
                    window,
                    |v, _, _: &select::SelectEvent<Vec<String>>, window, cx| {
                        if !v.reports.comparison.options_loading {
                            v.refresh_version_pair(cx);
                            window.refresh();
                        }
                    },
                )
            })
            .collect();
        Self {
            team: None,
            versions: vec![],
            left,
            right,
            _subscriptions: subscriptions,
            options_epoch: 0,
            epoch: 0,
            options_loading: false,
            loading: false,
            dirty: false,
            failure: None,
            response: None,
            selected: None,
            pages: [0; 2],
            context_pages: [0; 2],
            origin: Page::TeamVersions,
            return_scroll: point(px(0.), px(0.)),
        }
    }

    fn pair(&self, cx: &App) -> Option<(String, String)> {
        let left = self.left.read(cx).selected_index(cx)?.row;
        let right = self.right.read(cx).selected_index(cx)?.row;
        Some((
            self.versions.get(left)?.id.clone(),
            self.versions.get(right)?.id.clone(),
        ))
    }
}

impl Workspace {
    pub(crate) fn open_team_comparison(&mut self, team: String, cx: &mut Context<Self>) {
        let state = &mut self.reports.comparison;
        state.team = Some(team);
        state.versions.clear();
        state.response = None;
        state.failure = None;
        state.selected = None;
        state.pages = [0; 2];
        state.context_pages = [0; 2];
        state.origin = self.page;
        state.return_scroll = self.scroll.offset();
        self.navigate(Page::TeamComparison, cx);
    }

    pub(crate) fn refresh_team_comparison(&mut self) {
        let (Some(service), Some(team)) =
            (self.service.clone(), self.reports.comparison.team.clone())
        else {
            return;
        };
        let state = &mut self.reports.comparison;
        state.options_epoch += 1;
        state.epoch += 1;
        state.options_loading = true;
        state.dirty = false;
        state.response = None;
        let epoch = state.options_epoch;
        self.launch(async move {
            Event::ComparisonOptions(epoch, service.team_comparison_options(team).await)
        });
    }

    pub(crate) fn receive_comparison_options(
        &mut self,
        epoch: u64,
        result: Result<Vec<TeamVersionSummary>, AppError>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if epoch != self.reports.comparison.options_epoch {
            return;
        }
        let selected = self.reports.comparison.pair(cx);
        match result {
            Ok(versions) => {
                let labels: Vec<_> = versions
                    .iter()
                    .map(|v| format!("Version {} · {}", v.number, ui::saved_at(&v.created_at)))
                    .collect();
                let left = selected
                    .as_ref()
                    .and_then(|(id, _)| versions.iter().position(|v| &v.id == id))
                    .unwrap_or(usize::from(versions.len() > 1));
                let right = selected
                    .as_ref()
                    .and_then(|(_, id)| versions.iter().position(|v| &v.id == id))
                    .unwrap_or(0);
                self.reports.comparison.versions = versions;
                for (choice, index) in [
                    (&self.reports.comparison.left, left),
                    (&self.reports.comparison.right, right),
                ] {
                    choice.update(cx, |s, cx| {
                        s.set_items(labels.clone(), window, cx);
                        s.set_selected_index(Some(IndexPath::new(index)), window, cx);
                    });
                }
                self.reports.comparison.options_loading = false;
                self.refresh_version_pair(cx);
            }
            Err(e) => {
                self.reports.comparison.options_loading = false;
                self.reports.comparison.failure = Some(e.message);
            }
        }
        cx.notify();
        window.refresh();
    }

    fn refresh_version_pair(&mut self, cx: &mut Context<Self>) {
        let state = &mut self.reports.comparison;
        let selected = state.pair(cx);
        if state.selected != selected {
            state.pages = [0; 2];
            state.context_pages = [0; 2];
        }
        state.selected = selected;
        state.epoch += 1;
        state.dirty = true;
        state.response = None;
        state.failure = None;
        self.load_version_pair(cx);
        cx.notify();
    }

    fn load_version_pair(&mut self, cx: &App) {
        let Some(service) = self.service.clone() else {
            return;
        };
        let state = &mut self.reports.comparison;
        if state.loading || state.options_loading {
            return;
        }
        state.dirty = false;
        let Some((left, right)) = state.pair(cx) else {
            return;
        };
        if left == right {
            return;
        }
        state.loading = true;
        let epoch = state.epoch;
        self.launch(async move {
            Event::VersionComparison(
                epoch,
                service
                    .compare_team_versions(left, right)
                    .await
                    .map(Box::new),
            )
        });
    }

    pub(crate) fn receive_version_comparison(
        &mut self,
        epoch: u64,
        result: Result<TeamVersionComparison, AppError>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let state = &mut self.reports.comparison;
        state.loading = false;
        if epoch == state.epoch {
            match result {
                Ok(response) => {
                    if let Ok(records) = &response.records {
                        for (i, record) in records.iter().enumerate() {
                            state.pages[i] =
                                state.pages[i].min(record.summaries.len().saturating_sub(1) / 10);
                        }
                    }
                    state.response = Some(response);
                }
                Err(e) => state.failure = Some(e.message),
            }
        }
        if state.dirty {
            self.load_version_pair(cx);
        }
        cx.notify();
        window.refresh();
    }

    pub(crate) fn render_team_comparison(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let state = &self.reports.comparison;
        let wide = f32::from(window.viewport_size().width) >= 1000.;
        let mut view = ui::panel()
            .id(if wide {
                "comparison-wide"
            } else {
                "comparison-narrow"
            })
            .min_w_0()
            .child(
                ui::row()
                    .child(
                        ui::action("comparison-back", "Back")
                            .icon(IconName::ArrowLeft)
                            .on_click(cx.listener(|v, _, _, cx| {
                                let origin = v.reports.comparison.origin;
                                let scroll = v.reports.comparison.return_scroll;
                                v.navigate(origin, cx);
                                v.scroll.set_offset(scroll);
                            })),
                    )
                    .child(ui::heading("Compare versions"))
                    .child(
                        ui::action("comparison-refresh", "Refresh")
                            .icon(ui::glyph("restart"))
                            .disabled(state.options_loading || state.loading)
                            .on_click(cx.listener(|v, _, _, cx| {
                                v.refresh_team_comparison();
                                cx.notify();
                            })),
                    ),
            );
        view = view.child(
            div()
                .grid()
                .min_w_0()
                .grid_cols(if wide { 2 } else { 1 })
                .gap_6()
                .w_full()
                .child(ui::select("Left version", &state.left, "Select a version").w_full())
                .child(ui::select("Right version", &state.right, "Select a version").w_full()),
        );
        if state.options_loading || state.loading {
            view = view.child(ui::muted("Loading version comparison…"));
        }
        if let Some(error) = &state.failure {
            view = view.child(ui::error(error.clone()));
        }
        if !state.options_loading && state.versions.len() == 1 {
            return view.child(ui::muted("This team has one saved version. Import another version from Teams to compare changes."));
        }
        if state.pair(cx).is_some_and(|(a, b)| a == b) {
            return view.child(ui::muted("Select two different versions of this team."));
        }
        let Some(response) = &state.response else {
            return view;
        };
        view = view
            .child(ui::heading(response.left.team_name.clone()))
            .child(
                div()
                    .grid()
                    .grid_cols(if wide { 2 } else { 1 })
                    .gap_6()
                    .w_full()
                    .child(self.comparison_context(&response.left, "left", cx))
                    .child(self.comparison_context(&response.right, "right", cx)),
            )
            .child(ui::section("Submitted changes"));
        for member in &response.differences {
            use vgc_analytics::MemberChange::*;
            let label = match member.change {
                Unchanged => "Unchanged",
                Changed => "Changed",
                Added => "Added in right version",
                Removed => "Removed from right version",
                Ambiguous => "Ambiguous · submissions shown without matching members",
            };
            let mut block = div()
                .w_full()
                .min_w_0()
                .py_3()
                .border_b_1()
                .border_color(rgb(crate::ui::palette::BORDER_SOFT))
                .child(ui::section(format!("{} · {label}", member.species)));
            for field in &member.fields {
                let values = [
                    (&response.left, &field.left),
                    (&response.right, &field.right),
                ];
                block = block.child(
                    div()
                        .w_full()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .py_1()
                        .child(ui::muted(field.field.clone()))
                        .child(
                            div()
                                .grid()
                                .grid_cols(if wide { 2 } else { 1 })
                                .gap_6()
                                .w_full()
                                .min_w_0()
                                .children(values.into_iter().map(|(version, value)| {
                                    let missing = if (member.change == Added
                                        && version.id == response.left.id)
                                        || (member.change == Removed
                                            && version.id == response.right.id)
                                    {
                                        "Not in version"
                                    } else {
                                        "Omitted"
                                    };
                                    div().min_w_0().child(format!(
                                        "v{} · {}",
                                        version.number,
                                        value.as_deref().unwrap_or(missing)
                                    ))
                                })),
                        ),
                );
            }
            view = view.child(block);
        }
        view = view.child(ui::section("Linked replay records"))
            .child(ui::muted("Only replay results explicitly linked to each version count. Roster matches and manual results are excluded."));
        match &response.records {
            Ok(records) => view.child(
                div()
                    .w_full()
                    .min_w_0()
                    .grid()
                    .grid_cols(if wide { 2 } else { 1 })
                    .gap_6()
                    .child(self.comparison_record(&response.left, &records[0], 0, cx))
                    .child(self.comparison_record(&response.right, &records[1], 1, cx)),
            ),
            Err(error) => view.child(ui::error(if error.code == vgc_core::ErrorCode::LimitExceeded {
                "Records exceed the comparison budget (1000 games per version, 64 MiB and one million events combined). Submitted changes remain available.".into()
            } else {format!("Records unavailable: {} Refresh to retry.", error.message)})),
        }
    }

    fn comparison_context(
        &self,
        version: &TeamVersion,
        side: &'static str,
        cx: &mut Context<Self>,
    ) -> Div {
        let preview = version.preview.clone();
        ui::panel()
            .min_w_0()
            .child(ui::section(format!("Version {}", version.number)))
            .child(ui::muted(format!(
                "{} · Generation {} · {}",
                match version.preview.ruleset {
                    TeamRuleset::Standard => "Standard",
                    TeamRuleset::Champions => "Pokémon Champions",
                },
                version
                    .preview
                    .generation
                    .map(|g| g.to_string())
                    .unwrap_or("unknown".into()),
                version
                    .preview
                    .format
                    .as_deref()
                    .unwrap_or("Format unspecified")
            )))
            .child(
                ui::action(side, "Team sheet")
                    .icon(ui::glyph("eye"))
                    .on_click(cx.listener(move |v, _, window, cx| {
                        v.open_team_sheet(preview.clone(), false, window, cx)
                    })),
            )
    }

    fn comparison_record(
        &self,
        version: &TeamVersion,
        statistics: &VersionStatistics,
        side: usize,
        cx: &mut Context<Self>,
    ) -> Div {
        let report = &statistics.record;
        let mut panel = ui::record_card(false)
            .min_w_0()
            .gap_3()
            .child(ui::section(format!("Version {}", version.number)));
        if report.linked == 0 {
            return panel.child(ui::muted("No replays linked to this version."));
        }
        let excluded = [
            (report.ambiguous, "ambiguous"),
            (report.unavailable, "unavailable"),
            (report.incompatible, "incompatible with this version"),
            (report.missing_context, "missing format or generation"),
        ]
        .into_iter()
        .filter(|(count, _)| *count > 0)
        .map(|(count, reason)| format!("{count} {reason}"))
        .collect::<Vec<_>>();
        let linked = ui::quantity(report.linked as usize, "linked replay", "linked replays");
        panel = if excluded.is_empty() {
            panel.child(ui::muted(linked))
        } else {
            panel
                .child(ui::muted(format!(
                    "{} of {linked} eligible",
                    report.games.len()
                )))
                .child(ui::muted(format!("Excluded: {}", excluded.join(", "))))
        };
        panel = panel.child(ui::section_pager(
            if side == 0 {
                "left-contexts"
            } else {
                "right-contexts"
            },
            self.reports.comparison.context_pages[side],
            report.contexts.len(),
            cx,
            move |view, page| view.reports.comparison.context_pages[side] = page,
        ));
        for context in &report.contexts[ui::page_range(
            self.reports.comparison.context_pages[side],
            report.contexts.len(),
        )] {
            let record = &context.record;
            panel = panel
                .child(ui::section(format!(
                    "{} · Gen {}",
                    context.format, context.generation
                )))
                .child(win_rate_summary(record));
        }
        let page = self.reports.comparison.pages[side];
        for game in statistics.summaries.iter().skip(page * 10).take(10) {
            let counted = report.games.iter().find(|g| g.id == game.id);
            let result = counted
                .map(|g| match g.result {
                    GameResult::Win => "Win",
                    GameResult::Loss => "Loss",
                    GameResult::Draw => "Draw",
                    GameResult::Unknown => "Unknown",
                })
                .unwrap_or("Excluded from record");
            let id = game.id.clone();
            panel = panel.child(
                div()
                    .w_full()
                    .min_w_0()
                    .py_2()
                    .border_b_1()
                    .border_color(rgb(crate::ui::palette::BORDER_SOFT))
                    .child(format!(
                        "{} vs {} · {result}",
                        game.p1.as_deref().unwrap_or("Unknown"),
                        game.p2.as_deref().unwrap_or("Unknown")
                    ))
                    .child(ui::muted(format!(
                        "Saved {}",
                        ui::saved_at(&game.imported_at)
                    )))
                    .child(
                        ui::action(
                            SharedString::from(format!("comparison-game-{side}-{}", game.id)),
                            "Open replay",
                        )
                        .icon(ui::glyph("play"))
                        .on_click(cx.listener(move |v, _, _, cx| v.open_replay(id.clone(), cx))),
                    ),
            );
        }
        if statistics.summaries.len() > 10 {
            let total = statistics.summaries.len();
            panel = panel.child(
                ui::row()
                    .child(
                        ui::action(
                            SharedString::from(format!("comparison-prev-{side}")),
                            "Newer",
                        )
                        .disabled(page == 0)
                        .on_click(cx.listener(move |v, _, _, cx| {
                            v.reports.comparison.pages[side] = page.saturating_sub(1);
                            cx.notify();
                        })),
                    )
                    .child(ui::muted(format!(
                        "Page {} of {}",
                        page + 1,
                        total.div_ceil(10)
                    )))
                    .child(
                        ui::action(
                            SharedString::from(format!("comparison-next-{side}")),
                            "Older",
                        )
                        .disabled((page + 1) * 10 >= total)
                        .on_click(cx.listener(move |v, _, _, cx| {
                            v.reports.comparison.pages[side] = page + 1;
                            cx.notify();
                        })),
                    ),
            );
        }
        panel
    }
}
