use super::*;
use gpui_component::select::Select;

enum Loaded {
    Page(Vec<TeamVersionSummary>, TeamVersion),
    Version(TeamVersion),
}

/// One visible saved-team row. Its independent epoch prevents a slow version
/// response from replacing a newer selection; dropping the page drops its cache.
pub(crate) struct TeamRow {
    summary: TeamSummary,
    choice: Choices,
    versions: Vec<TeamVersionSummary>,
    version: Option<TeamVersion>,
    offset: u32,
    epoch: u64,
    loading: bool,
    failure: Option<String>,
    record: Option<Result<vgc_analytics::LinkedTeamRecord, AppError>>,
    record_loading: bool,
    record_epoch: u64,
    record_dirty: bool,
    service: Arc<Services>,
    runtime: Arc<tokio::runtime::Runtime>,
    workspace: WeakEntity<Workspace>,
    _subscription: Subscription,
}

impl TeamRow {
    pub(crate) fn new(
        summary: TeamSummary,
        workspace: WeakEntity<Workspace>,
        service: Arc<Services>,
        runtime: Arc<tokio::runtime::Runtime>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let choice = cx.new(|cx| SelectState::new(vec![], None, window, cx));
        let subscription = cx.subscribe_in(
            &choice,
            window,
            |row, _, _: &SelectEvent<Vec<String>>, window, cx| {
                let label = row
                    .choice
                    .read(cx)
                    .selected_value()
                    .cloned()
                    .unwrap_or_default();
                let id = row
                    .versions
                    .iter()
                    .find(|v| version_label(v) == label)
                    .map(|v| v.id.clone());
                if let Some(id) = id {
                    if row.version.as_ref().is_some_and(|v| v.id == id) {
                        return;
                    }
                    let service = row.service.clone();
                    row.start(
                        async move { service.team_version(id).await.map(Loaded::Version) },
                        window,
                        cx,
                    );
                }
            },
        );
        let mut row = Self {
            summary,
            choice,
            versions: vec![],
            version: None,
            offset: 0,
            epoch: 0,
            loading: false,
            failure: None,
            record: None,
            record_loading: false,
            record_epoch: 0,
            record_dirty: false,
            service,
            runtime,
            workspace,
            _subscription: subscription,
        };
        row.load_page(window, cx);
        row.load_record(window, cx);
        row
    }

    fn load_record(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.record_epoch += 1;
        let epoch = self.record_epoch;
        self.record_loading = true;
        let service = self.service.clone();
        let id = self.summary.id.clone();
        let (sender, receiver) = async_channel::bounded(1);
        self.runtime.spawn(async move {
            let _ = sender.send(service.linked_team_record(id).await).await;
        });
        cx.spawn_in(window, async move |row, cx| {
            let Ok(result) = receiver.recv().await else {
                return;
            };
            let _ = row.update_in(cx, |row, _, cx| {
                if row.record_epoch != epoch {
                    return;
                }
                row.record_loading = false;
                row.record = Some(result);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    pub(crate) fn invalidate_record(&mut self, cx: &mut Context<Self>) {
        self.record_epoch += 1;
        self.record_dirty = true;
        cx.notify();
    }

    fn load_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let service = self.service.clone();
        let (id, offset) = (self.summary.id.clone(), self.offset);
        self.start(
            async move {
                let versions = service.team_versions(id, offset).await?;
                let first = versions
                    .first()
                    .ok_or_else(|| vgc_core::error(vgc_core::ErrorCode::Conflict))?;
                let version = service.team_version(first.id.clone()).await?;
                Ok(Loaded::Page(versions, version))
            },
            window,
            cx,
        );
    }

    fn start(
        &mut self,
        future: impl Future<Output = Result<Loaded, AppError>> + Send + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.epoch += 1;
        let epoch = self.epoch;
        self.loading = true;
        self.version = None;
        self.failure = None;
        let (sender, receiver) = async_channel::bounded(1);
        self.runtime.spawn(async move {
            let _ = sender.send(future.await).await;
        });
        cx.spawn_in(window, async move |row, cx| {
            let Ok(result) = receiver.recv().await else {
                return;
            };
            let _ = row.update_in(cx, |row, window, cx| {
                if row.epoch != epoch {
                    return;
                }
                row.loading = false;
                match result {
                    Ok(Loaded::Page(versions, version)) => {
                        let selected = version_label(&versions[0]);
                        let labels = versions.iter().map(version_label).collect();
                        row.versions = versions;
                        row.version = Some(version);
                        row.choice.update(cx, |s, cx| {
                            s.set_items(labels, window, cx);
                            s.set_selected_value(&selected, window, cx);
                        });
                    }
                    Ok(Loaded::Version(version)) => row.version = Some(version),
                    Err(error) => row.failure = Some(error.message),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}

impl Render for TeamRow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.record_dirty {
            self.record_dirty = false;
            self.load_record(window, cx);
        }
        let id = self.summary.id.clone();
        let workspace = self.workspace.clone();
        let sheet_workspace = self.workspace.clone();
        let stats_workspace = self.workspace.clone();
        let stats_id = self.summary.id.clone();
        let comparison_workspace = self.workspace.clone();
        let comparison_id = self.summary.id.clone();
        let preview = self.version.as_ref().map(|v| v.preview.clone());
        let context = self
            .version
            .as_ref()
            .map(|v| match v.preview.ruleset {
                TeamRuleset::Champions => "Pokémon Champions",
                TeamRuleset::Standard => "Scarlet / Violet",
            })
            .unwrap_or("Opening version…");
        let actions = div()
            .max_w_full()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(
                ui::action("row-team-sheet", "View team sheet")
                    .icon(ui::glyph("eye"))
                    .disabled(preview.is_none())
                    .on_click(move |_, window, cx| {
                        if let Some(preview) = &preview {
                            let _ = sheet_workspace.update(cx, |v, cx| {
                                v.open_team_sheet(preview.clone(), false, window, cx)
                            });
                        }
                    }),
            )
            .child(
                ui::action("row-team-stats", "Stats")
                    .icon(ui::glyph("notes"))
                    .on_click(move |_, _, cx| {
                        let _ = stats_workspace
                            .update(cx, |v, cx| v.open_team_statistics(stats_id.clone(), cx));
                    }),
            )
            .when(self.summary.versions > 1, |row| {
                row.child(
                    ui::action("row-compare-versions", "Compare versions")
                        .icon(ui::glyph("notes"))
                        .on_click(move |_, _, cx| {
                            let _ = comparison_workspace.update(cx, |v, cx| {
                                v.open_team_comparison(comparison_id.clone(), cx)
                            });
                        }),
                )
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        ui::button("import-next-version")
                            .label("Import next version")
                            .icon(ui::glyph("import"))
                            .on_click(move |_, window, cx| {
                                let _ = workspace.update(cx, |v, cx| {
                                    v.begin_team_import(Some(id.clone()), window, cx)
                                });
                            }),
                    )
                    .child(self.archive_button()),
            );
        let mut row = ui::record_card(false).min_w_0().gap_3().child(
            ui::row()
                .items_center()
                .child(
                    div()
                        .flex_1()
                        .min_w(px(160.))
                        .child(ui::section(self.summary.name.clone()))
                        .child(ui::muted(match self.versions.first() {
                            Some(version) if self.summary.versions == 1 => {
                                format!("{context} · {}", version_label(version))
                            }
                            _ => format!(
                                "{context} · {}",
                                ui::quantity(self.summary.versions as usize, "version", "versions")
                            ),
                        })),
                )
                .when(self.summary.versions > 1, |row| {
                    row.child(
                        div()
                            .w(px(240.))
                            .child(ui::muted("Version · newest first"))
                            .child(
                                Select::new(&self.choice)
                                    .large()
                                    .placeholder("Opening versions…")
                                    .disabled(self.loading),
                            ),
                    )
                })
                .child(actions),
        );
        if self.record_loading {
            row = row.child(ui::muted("Loading total team record…"));
        } else if let Some(Ok(report)) = &self.record {
            let record = &report.record;
            let sources = [
                (report.linked_games, "linked replay", "linked replays"),
                (
                    report.roster_matched_games,
                    "roster match",
                    "roster matches",
                ),
                (report.manual_games, "manual game", "manual games"),
                (
                    report.reported_claims,
                    "reported result",
                    "reported results",
                ),
                (report.contexts, "context", "contexts"),
            ]
            .into_iter()
            .filter(|(count, _, _)| *count > 0)
            .map(|(count, singular, plural)| ui::quantity(count as usize, singular, plural))
            .collect::<Vec<_>>();
            row = row.child(
                div().w_full().flex().flex_col().gap_1()
                    .when(report.games.is_empty(), |row| row.child("No games attributed to this team."))
                    .when(!report.games.is_empty(), |row| {
                        row.child(crate::features::reports::win_rate_summary(record))
                    })
                    .when(!sources.is_empty(), |row| row.child(ui::muted(sources.join(" · "))))
                    .when(report.conflicting_games > 0, |row| {
                        row.child(ui::muted(format!(
                            "{} counted as unknown",
                            ui::quantity(report.conflicting_games as usize, "conflict", "conflicts")
                        )))
                    })
                    .when(report.ambiguous_games > 0, |row| {
                        row.child(ui::muted(format!(
                            "{} excluded",
                            ui::quantity(report.ambiguous_games as usize, "ambiguous game", "ambiguous games")
                        )))
                    })
                    .when(report.roster_matched_games > 0, |row| {
                        row.when_some(report.matching_player.as_ref(), |row, player| {
                            row.child(ui::muted(format!("Roster matches use {player} or the side saved in the set.")))
                        })
                    })
                    .when(report.matching_player.is_none(), |row| {
                        row.child(ui::muted("Set your Showdown name in Connect to match games without a saved side."))
                    }),
            );
        } else if let Some(Err(error)) = &self.record {
            row = row.child(ui::error(error.message.clone())).child(
                ui::action("retry-total-team-record", "Retry team record")
                    .icon(ui::glyph("restart"))
                    .on_click(cx.listener(|row, _, window, cx| row.load_record(window, cx))),
            );
        }
        if self.summary.versions > 50 {
            row = row.child(
                ui::row()
                    .child(
                        ui::action("newer-row-versions", "Newer versions")
                            .icon(IconName::ChevronLeft)
                            .disabled(self.offset == 0 || self.loading)
                            .on_click(cx.listener(|row, _, window, cx| {
                                row.offset = row.offset.saturating_sub(50);
                                row.load_page(window, cx);
                            })),
                    )
                    .child(ui::muted(format!("Version page {}", self.offset / 50 + 1)))
                    .child(
                        ui::action("older-row-versions", "Older versions")
                            .icon(IconName::ChevronRight)
                            .disabled(
                                self.offset + self.versions.len() as u32 >= self.summary.versions
                                    || self.loading,
                            )
                            .on_click(cx.listener(|row, _, window, cx| {
                                row.offset += 50;
                                row.load_page(window, cx);
                            })),
                    ),
            );
        }
        if let Some(version) = &self.version {
            let width = f32::from(window.viewport_size().width);
            let columns = if width >= 1500. {
                6
            } else if width >= 820. {
                3
            } else {
                2
            };
            row = row.child(div().w_full().grid().grid_cols(columns).gap_3().children(
                version_roster(version).into_iter().map(|species| {
                    div()
                        .min_w_0()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(crate::assets::pokemon(
                            &crate::assets::species_sprite(&species),
                            56.,
                        ))
                        .child(div().min_w_0().font_semibold().child(species))
                }),
            ));
        }
        if self.loading {
            row = row.child(
                div()
                    .min_h(px(120.))
                    .child(ui::muted("Opening saved roster…")),
            );
        }
        if let Some(error) = &self.failure {
            row = row.child(ui::error(error.clone())).child(
                ui::action("retry-team-row", "Retry team")
                    .icon(ui::glyph("restart"))
                    .on_click(cx.listener(|row, _, window, cx| row.load_page(window, cx))),
            );
        }
        row
    }
}

impl TeamRow {
    fn archive_button(&self) -> Button {
        let workspace = self.workspace.clone();
        let id = self.summary.id.clone();
        crate::ui::button("row-archive-team")
            .icon(ui::glyph("archive"))
            .label("Archive team")
            .ghost()
            .on_click(move |_, window, cx| {
                let _ =
                    workspace.update(cx, |v, cx| v.confirm_archive_team(id.clone(), window, cx));
            })
    }
}
