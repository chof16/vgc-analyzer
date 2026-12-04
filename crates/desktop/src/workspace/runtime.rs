use super::*;

impl Workspace {
    pub(crate) fn launch(&self, future: impl Future<Output = Event> + Send + 'static) {
        let sender = self.sender.clone();
        self.runtime.spawn(async move {
            let _ = sender.send(future.await).await;
        });
    }

    pub(crate) fn receive(&mut self, event: Event, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            Event::ComparisonOptions(epoch, result) => {
                self.receive_comparison_options(epoch, result, window, cx)
            }
            Event::VersionComparison(epoch, result) => {
                self.receive_version_comparison(epoch, result.map(|v| *v), window, cx)
            }
            Event::AutoSets(event) => self.receive_auto_sets(event, window, cx),
            Event::Set(event) => self.receive_set(event, window, cx),
            Event::Note(event) => self.receive_note(event, window, cx),
            Event::Team(event) => self.receive_team(event, window, cx),
            Event::TeamStatistics(epoch, result) => {
                self.receive_team_statistics(epoch, result, window, cx)
            }
            Event::Opened(Ok(service)) => {
                self.service = Some(service);
                if self.page == Page::Sets {
                    self.refresh_sets();
                    self.refresh_set_options();
                }
                self.refresh_teams();
                self.load_team_player();
                if self.page == Page::Replays {
                    self.refresh_library();
                }
                self.refresh_recent();
                self.refresh_home();
                self.refresh_options();
                self.refresh_capture();
                self.refresh_team_record_revision();
                self.refresh_auto_sets(true);
                self.load_update_settings();
                self.load_welcome();
            }
            Event::Update(event) => self.receive_update(event),
            Event::Welcome(event) => self.receive_welcome(event),
            Event::Opened(Err(failure)) => self.startup_failure = Some(failure.message),
            Event::Library(epoch, result) if epoch == self.replays.library_epoch => {
                self.replays.library_loading = false;
                match result {
                    Ok(page) => {
                        let old_offset = self.replays.offset;
                        if !self.replays.pager.complete(
                            page.groups.is_empty(),
                            &mut self.replays.offset,
                            self.replays.page_size,
                            window,
                            cx,
                        ) {
                            return;
                        }
                        if old_offset != self.replays.offset {
                            self.replays.library_list.reset(0);
                            self.replays.expanded.clear();
                            self.replays.expanded_pages.clear();
                        }
                        self.replays.library_has_more = page.has_more;
                        self.replays.library_failure = None;
                        let top = self.replays.library_list.logical_scroll_top();
                        self.replays.library_groups = page.groups;
                        self.replays.library_row_focus = self
                            .replays
                            .library_groups
                            .iter()
                            .map(|_| cx.focus_handle())
                            .collect();
                        self.replays.library_list.splice_focusable(
                            0..self.replays.library_list.item_count(),
                            self.replays.library_row_focus.iter().cloned().map(Some),
                        );
                        self.replays.library_list.scroll_to(top);
                        // Cache only currently visible evidence; old pages never accumulate.
                        self.trim_evidence();
                    }
                    Err(failure) => {
                        self.replays.pager.failed(
                            self.replays.offset,
                            self.replays.page_size,
                            window,
                            cx,
                        );
                        self.replays.library_failure = Some(failure.message);
                    }
                }
            }
            Event::Home(epoch, result) => {
                self.reports.home_loading = false;
                if epoch == self.reports.home_epoch {
                    match result {
                        Ok(home) => {
                            self.set_home_rating_options(&home.rating_options, window, cx);
                            self.reports.home = Some(home);
                            self.reports.home_failure = None;
                            self.trim_evidence();
                            for id in self.home_preview_ids() {
                                self.load_ratings(&id);
                            }
                        }
                        Err(error) => self.reports.home_failure = Some(error.message),
                    }
                }
                if self.reports.home_dirty {
                    self.load_home();
                }
            }
            Event::HomeRating(epoch, result) => {
                self.reports.home_rating_loading = false;
                if epoch == self.reports.home_rating_epoch {
                    match result {
                        Ok(report) => {
                            self.reports.home_rating = Some(report);
                            self.reports.home_rating_failure = None;
                        }
                        Err(error) => self.reports.home_rating_failure = Some(error.message),
                    }
                }
                if self.reports.home_rating_dirty {
                    self.load_home_rating();
                }
            }
            Event::Recent(result) => {
                self.reports.recent_loading = false;
                match result {
                    Ok(mut battles) => {
                        battles.truncate(10);
                        self.reports.recent = battles;
                        self.reports.recent_failure = None;
                    }
                    Err(failure) => self.reports.recent_failure = Some(failure.message),
                }
            }
            Event::Options(epoch, result) => {
                self.options_loading = false;
                if epoch == self.options_epoch {
                    match result {
                        Ok(options) => {
                            self.options_failure = None;
                            let changed = !self
                                .replays
                                .library_teams
                                .iter()
                                .map(|t| (&t.id, &t.name, t.versions))
                                .eq(options.teams.iter().map(|t| (&t.id, &t.name, t.versions)));
                            if changed {
                                let selected = self
                                    .replays
                                    .library_filter
                                    .team_id
                                    .as_ref()
                                    .and_then(|id| options.teams.iter().position(|t| &t.id == id))
                                    .map_or(0, |i| i + 1);
                                let mut labels = vec!["All teams".into()];
                                labels.extend(
                                    options
                                        .teams
                                        .iter()
                                        .enumerate()
                                        .map(|(i, t)| format!("{}. {}", i + 1, t.name)),
                                );
                                self.replays.library_teams = options.teams;
                                self.replays.library_team.update(cx, |s, cx| {
                                    s.set_items(labels, window, cx);
                                    s.set_selected_index(
                                        Some(IndexPath::new(selected)),
                                        window,
                                        cx,
                                    );
                                });
                            }
                            if self.option_formats != options.formats {
                                let selected = ui::selected(&self.replays.format, cx);
                                let mut formats = vec!["All formats".into()];
                                formats.extend(options.formats.clone());
                                // Keep the active filter even if its last source was removed.
                                if !formats.contains(&selected) && !selected.is_empty() {
                                    formats.push(selected.clone());
                                }
                                self.replays.format.update(cx, |state, cx| {
                                    state.set_items(formats, window, cx);
                                    state.set_selected_value(&selected, window, cx);
                                });
                                self.option_formats = options.formats.clone();
                            }
                            self.reports
                                .report_fields
                                .set_formats(options.formats, window, cx);
                        }
                        Err(error) => self.options_failure = Some(error.message),
                    }
                }
                if self.options_dirty {
                    self.load_options();
                }
            }
            Event::Report(epoch, result) if epoch == self.reports.report_epoch => {
                self.reports.report_loading = false;
                match result {
                    Ok(report) => {
                        self.reports.report = Some(report);
                        self.reports.report_failure = None;
                    }
                    Err(failure) => self.reports.report_failure = Some(failure.message),
                }
            }
            Event::Source(epoch, result) if epoch == self.replays.source_epoch => {
                self.replays.source_loading = false;
                match result {
                    Ok(source) => {
                        if let Some(player) = self
                            .replays
                            .playback
                            .as_ref()
                            .filter(|player| player.read(cx).can_reuse())
                        {
                            player.update(cx, |player, cx| {
                                player.load_replay(
                                    source.log.clone(),
                                    source.series_score_before.clone(),
                                    window,
                                    cx,
                                )
                            });
                        } else {
                            let artwork = self.service.as_ref().map(|service| service.artwork());
                            self.replays.playback = Some(cx.new(|cx| {
                                crate::playback::Playback::new(
                                    source.log.clone(),
                                    source.series_score_before.clone(),
                                    artwork,
                                    window,
                                    cx,
                                )
                            }));
                        }
                        self.replays.source = Some(source);
                        self.replays.source_failure = None;
                    }
                    Err(failure) => self.replays.source_failure = Some(failure.message),
                }
            }
            Event::Series(epoch, result) if epoch == self.replays.source_epoch => match result {
                Ok(games) => {
                    self.replays.series_games = games;
                    self.replays.series_failure = None;
                }
                Err(failure) => self.replays.series_failure = Some(failure.message),
            },
            Event::ManualTabs(epoch, result) if epoch == self.replays.source_epoch => {
                match result {
                    Ok(tabs) => {
                        self.replays.manual_tabs = tabs;
                        self.replays.manual_tabs_failure = None;
                    }
                    Err(e) => {
                        self.replays.manual_tabs = None;
                        self.replays.manual_tabs_failure = Some(e.message);
                    }
                }
            }
            Event::Observations(epoch, id, result) if epoch == self.replays.evidence_epoch => {
                self.replays.observing.remove(&id);
                if self.visible_id(&id) {
                    self.invalidate_library_row(&id);
                    self.invalidate_set_evidence(&id);
                    self.replays.ratings.insert(
                        id.clone(),
                        result
                            .as_ref()
                            .map(replays::ratings_from_game)
                            .map_err(Clone::clone),
                    );
                    self.replays.observations.insert(id, result);
                }
            }
            Event::Ratings(epoch, id, result) if epoch == self.replays.evidence_epoch => {
                self.replays.loading_ratings.remove(&id);
                if self.visible_id(&id) {
                    self.invalidate_library_row(&id);
                    self.invalidate_set_evidence(&id);
                    self.replays.ratings.insert(id, result);
                }
            }
            Event::Results(epoch, id, result) if epoch == self.replays.evidence_epoch => {
                self.replays.resolving.remove(&id);
                if self.visible_id(&id) {
                    self.invalidate_library_row(&id);
                    self.replays.results.insert(id, result);
                }
            }
            Event::Reprocessed(id, result) => {
                self.replays.reprocessing = false;
                self.invalidate_evidence();
                if self.visible_id(&id) {
                    self.replays.observations.insert(id.clone(), result);
                    self.resolve(&id);
                }
                self.refresh_report();
            }
            Event::ImportStarted(result) => {
                self.imports.import_loading = false;
                match result {
                    Ok(id) => {
                        self.imports.import_id = Some(id);
                        self.imports.import_status = None;
                        self.imports.preview_page = 0;
                        self.imports.import_failure = None;
                        self.poll_import();
                    }
                    Err(e) => self.imports.import_failure = Some(e.message),
                }
            }
            Event::ImportStatus(id, result) => self.receive_import(&id, result, cx),
            Event::Capture(result) => {
                self.capture.capture_loading = false;
                match result {
                    Ok(overview) => {
                        let changed = self.capture.overview.as_ref().is_some_and(|old| {
                            (old.received, old.duplicates)
                                != (overview.received, overview.duplicates)
                        });
                        self.capture.overview = Some(overview);
                        self.capture.capture_failure.refresh_succeeded();
                        if changed {
                            self.refresh_saved_data(cx);
                        } else if self.page != Page::Capture {
                            return;
                        }
                    }
                    Err(e) => self.capture.capture_failure.refresh_failed(e.message),
                }
            }
            Event::CaptureChanged(result) => {
                self.capture.capture_mutating = false;
                self.capture
                    .capture_failure
                    .action_finished(result.err().map(|e| e.message));
                self.refresh_capture();
                self.refresh_library();
            }
            _ => return,
        }
        cx.notify();
    }

    pub(crate) fn poll(&mut self, cx: &mut Context<Self>) {
        if self.imports.import_id.is_some() {
            self.poll_import();
        }
        self.release_copied_pairing_code(cx);
        if matches!(self.updates.install, settings::Install::Downloading { .. }) {
            cx.notify();
        }
        self.review_update_schedule();
        if self.open_pairing().is_some() {
            cx.notify();
            self.refresh_capture();
        }
        if self.last_refresh.elapsed() >= Duration::from_secs(5) {
            self.last_refresh = Instant::now();
            self.refresh_capture();
            if matches!(self.page, Page::Capture | Page::Sets) {
                self.refresh_auto_sets(false);
            }
            self.refresh_team_record_revision();
            if self.options_failure.is_some() && !self.options_loading {
                self.refresh_options();
            }
            self.retry_set_options();
        }
    }
}
