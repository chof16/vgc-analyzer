use super::*;

impl Workspace {
    pub(crate) fn jump_set_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.sets.loading || self.service.is_none() {
            return;
        }
        if self
            .sets
            .pager
            .request(self.sets.offset, self.sets.per_page, window, cx)
        {
            self.refresh_sets();
        }
        cx.notify();
    }

    pub(super) fn change_set_page(
        &mut self,
        next: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.sets.loading || self.service.is_none() {
            return;
        }
        if self
            .sets
            .pager
            .step(self.sets.offset, self.sets.per_page, next, window, cx)
        {
            self.refresh_sets();
        }
        cx.notify();
    }

    pub(crate) fn retry_set_options(&mut self) {
        if self.sets.options_failure.is_some() && !self.sets.options_loading {
            self.refresh_set_options();
        }
    }

    pub(crate) fn refresh_set_table_after_capture(&mut self) {
        self.refresh_set_options();
        if self.sets.selected.is_none()
            && !self.sets.detail_loading
            && !self.sets.editing
            && !self.sets.busy
        {
            self.refresh_sets();
        }
    }

    pub(super) fn toggle_set_capture_updates(&mut self, cx: &mut Context<Self>) {
        let (Some(service), Some(set)) = (self.service.clone(), self.sets.selected.as_ref()) else {
            return;
        };
        let Some(source) = set.saved.capture.as_ref() else {
            return;
        };
        if self.sets.busy {
            return;
        }
        let (id, revision, enabled) = (set.saved.id.clone(), set.saved.revision, !source.automatic);
        self.sets.busy = true;
        self.sets.failure = None;
        let epoch = self.sets.detail_epoch;
        self.launch(async move {
            crate::workspace::Event::Set(Event::Saved(
                epoch,
                SetChange::Edit,
                service.set_capture_updates(id, revision, enabled).await,
            ))
        });
        cx.notify();
    }

    pub(super) fn apply_set_filters(&mut self, cx: &mut Context<Self>) {
        let team = self
            .sets
            .filter_teams
            .read(cx)
            .selected_index(cx)
            .map(|i| i.row);
        let tournament = self
            .sets
            .tournaments
            .read(cx)
            .selected_index(cx)
            .map(|i| i.row);
        let filter = ManualSetFilter {
            format: {
                let value = ui::selected(&self.sets.formats, cx);
                (!value.is_empty() && value != "All formats").then_some(value)
            },
            team_id: team.and_then(|i| i.checked_sub(1)).and_then(|i| {
                self.sets
                    .filter_options
                    .as_ref()?
                    .teams
                    .get(i)
                    .map(|t| t.id.clone())
            }),
            tournament: tournament.and_then(|i| i.checked_sub(1)).and_then(|i| {
                self.sets
                    .filter_options
                    .as_ref()?
                    .tournaments
                    .get(i)
                    .cloned()
            }),
            played_from: self
                .sets
                .from
                .read(cx)
                .date()
                .start()
                .map(|d| d.format("%Y-%m-%d").to_string()),
            played_through: self
                .sets
                .through
                .read(cx)
                .date()
                .start()
                .map(|d| d.format("%Y-%m-%d").to_string()),
        };
        if let Err(e) = filter.validate() {
            self.sets.filter_failure = Some(e.message);
            cx.notify();
            return;
        }
        let size = match ui::selected(&self.sets.page_size, cx).as_str() {
            "25" => 25,
            "50" => 50,
            _ => 10,
        };
        self.sets.filter_failure = None;
        if self.sets.filter == filter && self.sets.per_page == size {
            return;
        }
        self.sets.filter = filter;
        self.sets.per_page = size;
        self.sets.offset = 0;
        self.sets.pager.cancel();
        self.sets.expanded = None;
        self.sets.table_list.reset(0);
        self.refresh_sets();
        cx.notify();
    }

    pub(crate) fn refresh_set_options(&mut self) {
        self.sets.options_epoch += 1;
        self.sets.options_dirty = true;
        if !self.sets.options_loading {
            self.load_set_options();
        }
    }

    pub(super) fn load_set_options(&mut self) {
        let Some(service) = self.service.clone() else {
            return;
        };
        self.sets.options_dirty = false;
        self.sets.options_loading = true;
        let epoch = self.sets.options_epoch;
        self.launch(async move {
            crate::workspace::Event::Set(Event::Options(epoch, service.manual_set_options().await))
        });
    }

    pub(crate) fn refresh_sets(&mut self) {
        let Some(service) = self.service.clone() else {
            return;
        };
        self.sets.epoch += 1;
        let epoch = self.sets.epoch;
        let offset = self.sets.pager.offset(self.sets.offset);
        self.sets.loading = true;
        self.sets.failure = None;
        let filter = self.sets.filter.clone();
        let size = self.sets.per_page;
        self.launch(async move {
            crate::workspace::Event::Set(Event::List(
                epoch,
                service.manual_sets_filtered(offset, size, filter).await,
            ))
        });
    }

    pub(crate) fn open_set(&mut self, id: String) {
        let Some(service) = self.service.clone() else {
            return;
        };
        self.sets.detail_epoch += 1;
        let epoch = self.sets.detail_epoch;
        self.sets.selected = None;
        self.sets.detail_pages = [0; 2];
        self.sets.detail_loading = true;
        self.sets.failure = None;
        self.sets.notice = None;
        self.sets.editing = false;
        self.cancel_game_editor();
        self.launch(async move {
            crate::workspace::Event::Set(Event::Detail(epoch, service.manual_set(id).await))
        });
    }

    pub(super) fn cancel_game_editor(&mut self) {
        self.sets.game_editing = false;
        self.sets.replay_target = None;
        self.sets.picker_epoch += 1;
        self.sets.team_epoch += 1;
        self.sets.version_epoch += 1;
        self.sets.chosen_replay = None;
        self.sets.replay_loading = false;
        self.sets.team_loading = false;
        self.sets.version_loading = false;
    }

    fn show_set(&mut self, set: ManualSetView) {
        let id = set.saved.id.clone();
        self.sets.selected = Some(set);
        self.load_set_notes(id);
        self.trim_evidence();
        self.load_set_detail_evidence();
    }

    pub(crate) fn receive_set(
        &mut self,
        event: Event,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            Event::List(epoch, result) if epoch == self.sets.epoch => {
                self.sets.loading = false;
                match result {
                    Ok(page) => {
                        let old_offset = self.sets.offset;
                        if !self.sets.pager.complete(
                            page.sets.is_empty(),
                            &mut self.sets.offset,
                            self.sets.per_page,
                            window,
                            cx,
                        ) {
                            return;
                        }
                        if old_offset != self.sets.offset {
                            self.sets.expanded = None;
                            self.sets.table_list.reset(0);
                        }
                        let previous = self
                            .sets
                            .items
                            .iter()
                            .zip(&self.sets.row_focus)
                            .map(|(set, focus)| (set.saved.id.clone(), focus.clone()))
                            .collect::<HashMap<_, _>>();
                        self.sets.items = page.sets;
                        self.sets.has_more = page.has_more;
                        self.sets.row_focus = self
                            .sets
                            .items
                            .iter()
                            .map(|set| {
                                previous
                                    .get(&set.saved.id)
                                    .cloned()
                                    .unwrap_or_else(|| cx.focus_handle())
                            })
                            .collect();
                        self.invalidate_set_table();
                        self.trim_evidence();
                    }
                    Err(e) => {
                        self.sets
                            .pager
                            .failed(self.sets.offset, self.sets.per_page, window, cx);
                        self.sets.failure = Some(e.message);
                    }
                }
            }
            Event::Detail(epoch, result) if epoch == self.sets.detail_epoch => {
                self.sets.detail_loading = false;
                match result {
                    Ok(set) => self.show_set(set),
                    Err(e) => self.sets.failure = Some(e.message),
                }
            }
            Event::Saved(epoch, change, result) if epoch == self.sets.detail_epoch => {
                self.sets.busy = false;
                match result {
                    Ok(set) => {
                        self.show_set(set);
                        self.sets.editing = false;
                        self.cancel_game_editor();
                        let notice = match change {
                            SetChange::Edit => "Saved locally.",
                            SetChange::AttachReplay => "Replay attached.",
                            SetChange::DetachReplay => "Replay detached.",
                        };
                        self.sets.notice = Some(notice.into());
                        if !matches!(change, SetChange::Edit) {
                            self.scroll.set_offset(point(px(0.), px(0.)));
                        }
                        self.refresh_team_records(cx);
                        self.refresh_sets();
                        self.refresh_set_options();
                    }
                    Err(e) if matches!(change, SetChange::AttachReplay) => {
                        self.sets.picker_failure = Some(e.message);
                    }
                    Err(e) => self.sets.failure = Some(e.message),
                }
            }
            Event::Replays(epoch, result) if epoch == self.sets.picker_epoch => {
                self.sets.replay_loading = false;
                match result {
                    Ok(page) => {
                        self.sets.replays = page.battles;
                        self.sets.replay_more = page.has_more;
                    }
                    Err(e) => self.sets.picker_failure = Some(e.message),
                }
            }
            Event::Teams(epoch, result) if epoch == self.sets.team_epoch => {
                self.sets.team_loading = false;
                match result {
                    Ok(page) => {
                        self.sets.team_items = page.teams;
                        self.sets.team_more = page.has_more;
                        let mut labels = vec![
                            "Keep current / unspecified".into(),
                            "Clear manual assignment".into(),
                        ];
                        labels.extend(
                            self.sets
                                .team_items
                                .iter()
                                .enumerate()
                                .map(|(i, t)| format!("{}. {}", i + 1, t.name)),
                        );
                        self.sets.team_choice.update(cx, |s, cx| {
                            s.set_items(labels, window, cx);
                            s.set_selected_index(Some(IndexPath::new(0)), window, cx);
                        });
                    }
                    Err(e) => self.sets.picker_failure = Some(e.message),
                }
            }
            Event::Versions(epoch, result) if epoch == self.sets.version_epoch => {
                self.sets.version_loading = false;
                match result {
                    Ok(versions) => {
                        self.sets.versions = versions;
                        let labels = self
                            .sets
                            .versions
                            .iter()
                            .map(|v| {
                                format!("Version {} · {}", v.number, ui::saved_at(&v.created_at))
                            })
                            .collect::<Vec<_>>();
                        self.sets.version_choice.update(cx, |s, cx| {
                            s.set_items(labels, window, cx);
                            s.set_selected_index(None, window, cx);
                        });
                    }
                    Err(e) => self.sets.picker_failure = Some(e.message),
                }
            }
            Event::Options(epoch, result) => {
                self.sets.options_loading = false;
                if epoch == self.sets.options_epoch {
                    match result {
                        Ok(mut options) => {
                            self.sets.options_failure = None;
                            // Keep selected identities, even when no current row matches.
                            if let Some(previous) = &self.sets.filter_options {
                                if let Some(team) = previous
                                    .teams
                                    .iter()
                                    .find(|t| Some(&t.id) == self.sets.filter.team_id.as_ref())
                                {
                                    if !options.teams.iter().any(|t| t.id == team.id) {
                                        options.teams.push(team.clone());
                                    }
                                }
                            }
                            if let Some(tournament) = &self.sets.filter.tournament {
                                if !options.tournaments.contains(tournament) {
                                    options.tournaments.push(tournament.clone());
                                }
                            }
                            if let Some(format) = &self.sets.filter.format {
                                if !options.formats.contains(format) {
                                    options.formats.push(format.clone());
                                }
                            }
                            let unchanged = self.sets.filter_options.as_ref().is_some_and(|old| {
                                old.tournaments == options.tournaments
                                    && old.formats == options.formats
                                    && old.teams.iter().map(|t| (&t.id, &t.name, t.versions)).eq(
                                        options.teams.iter().map(|t| (&t.id, &t.name, t.versions)),
                                    )
                            });
                            if !unchanged {
                                let mut teams = vec!["All teams".into()];
                                teams.extend(
                                    options
                                        .teams
                                        .iter()
                                        .enumerate()
                                        .map(|(i, t)| format!("{}. {}", i + 1, t.name)),
                                );
                                let mut tournaments = vec!["All tournaments".into()];
                                tournaments.extend(options.tournaments.clone());
                                let mut formats = vec!["All formats".into()];
                                formats.extend(options.formats.clone());
                                let selected_format = self
                                    .sets
                                    .filter
                                    .format
                                    .clone()
                                    .unwrap_or("All formats".into());
                                let team = self
                                    .sets
                                    .filter
                                    .team_id
                                    .as_ref()
                                    .and_then(|id| options.teams.iter().position(|t| &t.id == id))
                                    .map_or(0, |i| i + 1);
                                let tournament = self
                                    .sets
                                    .filter
                                    .tournament
                                    .as_ref()
                                    .and_then(|s| options.tournaments.iter().position(|t| t == s))
                                    .map_or(0, |i| i + 1);
                                self.sets.filter_options = Some(options);
                                self.sets.filter_teams.update(cx, |s, cx| {
                                    s.set_items(teams, window, cx);
                                    s.set_selected_index(Some(IndexPath::new(team)), window, cx);
                                });
                                self.sets.tournaments.update(cx, |s, cx| {
                                    s.set_items(tournaments, window, cx);
                                    s.set_selected_index(
                                        Some(IndexPath::new(tournament)),
                                        window,
                                        cx,
                                    );
                                });
                                self.sets.formats.update(cx, |s, cx| {
                                    s.set_items(formats, window, cx);
                                    s.set_selected_value(&selected_format, window, cx);
                                });
                            }
                        }
                        Err(e) => self.sets.options_failure = Some(e.message),
                    }
                }
                if self.sets.options_dirty {
                    self.load_set_options();
                }
            }
            _ => {}
        }
    }

    pub(super) fn new_set(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sets.detail_epoch += 1;
        self.sets.selected = None;
        self.sets.detail_pages = [0; 2];
        self.sets.editing = true;
        self.sets.draft_id = Some(uuid::Uuid::new_v4().to_string());
        self.sets.failure = None;
        self.sets.notice = None;
        self.cancel_game_editor();
        self.sets.fields.load(&SetDetails::default(), window, cx);
        self.sets
            .fields
            .event
            .update(cx, |s, cx| s.focus(window, cx));
    }

    pub(super) fn save_set(&mut self, cx: &mut Context<Self>) {
        let Some(service) = self.service.clone() else {
            return;
        };
        if self.sets.busy {
            return;
        }
        let details = match self.sets.fields.value(cx) {
            Ok(v) => v,
            Err(e) => {
                self.sets.failure = Some(e);
                return;
            }
        };
        let epoch = self.sets.detail_epoch;
        self.sets.busy = true;
        self.sets.failure = None;
        if let Some(set) = &self.sets.selected {
            let id = set.saved.id.clone();
            let rev = set.saved.revision;
            self.launch(async move {
                crate::workspace::Event::Set(Event::Saved(
                    epoch,
                    SetChange::Edit,
                    service.update_manual_set(id, rev, details).await,
                ))
            });
        } else if let Some(id) = self.sets.draft_id.clone() {
            self.launch(async move {
                crate::workspace::Event::Set(Event::Saved(
                    epoch,
                    SetChange::Edit,
                    service.create_manual_set(id, details).await,
                ))
            });
        }
    }

    pub(super) fn edit_manual_game(
        &mut self,
        game_id: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.cancel_game_editor();
        self.sets.failure = None;
        self.sets.notice = None;
        self.scroll.set_offset(point(px(0.), px(0.)));
        let Some(set) = &self.sets.selected else {
            return;
        };
        let existing = game_id
            .as_ref()
            .and_then(|id| set.saved.games.iter().find(|g| &g.id == id));
        let number = existing.map_or_else(
            || {
                set.saved
                    .games
                    .iter()
                    .map(|g| g.details.number)
                    .max()
                    .unwrap_or(0)
                    + 1
            },
            |g| g.details.number,
        );
        let details = existing
            .map(|g| g.details.clone())
            .unwrap_or(ManualGameDetails {
                number,
                reported: R::Unknown,
                played_date: None,
                notes: String::new(),
                version_id: None,
            });
        self.sets.retained_version = details.version_id.clone();
        self.sets.game_id = Some(game_id.unwrap_or_else(|| uuid::Uuid::new_v4().to_string()));
        self.sets.game_editing = true;
        for (input, text) in [
            (&self.sets.number, details.number.to_string()),
            (
                &self.sets.game_date,
                details.played_date.unwrap_or_default(),
            ),
            (&self.sets.game_notes, details.notes),
        ] {
            input.update(cx, |s, cx| s.set_value(text, window, cx));
        }
        self.sets.game_result.update(cx, |s, cx| {
            s.set_selected_value(&details.reported.label().to_string(), window, cx)
        });
        self.sets.team_choice.update(cx, |s, cx| {
            s.set_items(
                vec![
                    "Keep current / unspecified".into(),
                    "Clear manual assignment".into(),
                ],
                window,
                cx,
            );
            s.set_selected_index(Some(IndexPath::new(0)), window, cx);
        });
        self.sets.picker_failure = None;
        self.sets.team_offset = 0;
        self.sets.versions.clear();
        self.load_set_teams();
        self.sets.number.update(cx, |s, cx| s.focus(window, cx));
    }

    pub(super) fn load_set_teams(&mut self) {
        let Some(service) = self.service.clone() else {
            return;
        };
        self.sets.team_epoch += 1;
        self.sets.version_epoch += 1;
        let epoch = self.sets.team_epoch;
        let offset = self.sets.team_offset;
        self.sets.team_loading = true;
        self.sets.versions.clear();
        self.launch(async move {
            crate::workspace::Event::Set(Event::Teams(epoch, service.team_page(offset, 10).await))
        });
    }

    pub(super) fn choose_set_team(&mut self, cx: &mut Context<Self>) {
        self.sets.version_offset = 0;
        self.sets.versions.clear();
        self.sets.version_epoch += 1;
        self.sets.version_loading = false;
        self.load_set_versions(cx);
    }

    pub(super) fn load_set_versions(&mut self, cx: &mut Context<Self>) {
        let Some(index) = self
            .sets
            .team_choice
            .read(cx)
            .selected_index(cx)
            .map(|i| i.row)
        else {
            return;
        };
        let Some(team) = index
            .checked_sub(2)
            .and_then(|i| self.sets.team_items.get(i))
        else {
            return;
        };
        let Some(service) = self.service.clone() else {
            return;
        };
        let id = team.id.clone();
        let offset = self.sets.version_offset;
        self.sets.version_epoch += 1;
        let epoch = self.sets.version_epoch;
        self.sets.version_loading = true;
        self.launch(async move {
            crate::workspace::Event::Set(Event::Versions(
                epoch,
                service.team_versions(id, offset).await,
            ))
        });
    }

    pub(super) fn save_set_game(&mut self, cx: &mut Context<Self>) {
        let (Some(service), Some(set), Some(game_id)) = (
            self.service.clone(),
            self.sets.selected.as_ref(),
            self.sets.game_id.clone(),
        ) else {
            return;
        };
        if self.sets.busy {
            return;
        }
        let number = match ui::text(&self.sets.number, cx).parse::<u32>() {
            Ok(n) => n,
            Err(_) => {
                self.sets.failure = Some("Enter a game number from 1 to 99.".into());
                return;
            }
        };
        let team_index = self
            .sets
            .team_choice
            .read(cx)
            .selected_index(cx)
            .map_or(0, |i| i.row);
        let version_id = match team_index {
            0 => self.sets.retained_version.clone(),
            1 => None,
            _ => {
                let index = self
                    .sets
                    .version_choice
                    .read(cx)
                    .selected_index(cx)
                    .map(|i| i.row);
                let Some(version) = index.and_then(|i| self.sets.versions.get(i)) else {
                    self.sets.failure =
                        Some("Select a saved version or keep the current assignment.".into());
                    return;
                };
                Some(version.id.clone())
            }
        };
        let details = ManualGameDetails {
            number,
            reported: selected_result(&self.sets.game_result, cx),
            played_date: ui::optional(&self.sets.game_date, cx),
            notes: self.sets.game_notes.read(cx).value().to_string(),
            version_id,
        };
        if let Err(e) = details.validate() {
            self.sets.failure = Some(e.message);
            return;
        }
        let id = set.saved.id.clone();
        let rev = set.saved.revision;
        let epoch = self.sets.detail_epoch;
        self.sets.busy = true;
        self.sets.failure = None;
        self.launch(async move {
            crate::workspace::Event::Set(Event::Saved(
                epoch,
                SetChange::Edit,
                service.save_manual_game(id, rev, game_id, details).await,
            ))
        });
    }

    pub(super) fn pick_set_replay(&mut self, game_id: String) {
        self.cancel_game_editor();
        self.sets.notice = None;
        self.sets.failure = None;
        self.scroll.set_offset(point(px(0.), px(0.)));
        self.sets.replay_target = Some(game_id);
        self.sets.replay_offset = 0;
        self.sets.picker_failure = None;
        self.load_set_replays();
    }

    pub(super) fn load_set_replays(&mut self) {
        // Search text is captured by the click handlers before this request.
        let Some(service) = self.service.clone() else {
            return;
        };
        self.sets.picker_epoch += 1;
        let epoch = self.sets.picker_epoch;
        self.sets.replay_loading = true;
        self.sets.chosen_replay = None;
        self.sets.picker_failure = None;
        self.sets.replays.clear();
        let offset = self.sets.replay_offset;
        let filter = self.sets.replay_filter.clone();
        self.launch(async move {
            crate::workspace::Event::Set(Event::Replays(
                epoch,
                service.library_page(offset, 10, filter).await,
            ))
        });
    }

    pub(super) fn attach_set_replay(&mut self, detach: Option<String>, cx: &mut Context<Self>) {
        let (Some(service), Some(set)) = (self.service.clone(), self.sets.selected.as_ref()) else {
            return;
        };
        if self.sets.busy {
            return;
        }
        let (game_id, replay, side) = if let Some(game) = detach {
            (game, None, Side::P1)
        } else {
            let (Some(game), Some(replay)) = (
                self.sets.replay_target.clone(),
                self.sets.chosen_replay.clone(),
            ) else {
                return;
            };
            let Some(index) = self.sets.side.read(cx).selected_index(cx).map(|i| i.row) else {
                self.sets.picker_failure =
                    Some("Choose your recorded player side before attaching.".into());
                return;
            };
            (
                game,
                Some(replay),
                if index == 0 { Side::P1 } else { Side::P2 },
            )
        };
        self.sets.busy = true;
        self.sets.failure = None;
        self.sets.notice = None;
        self.sets.picker_failure = None;
        let id = set.saved.id.clone();
        let rev = set.saved.revision;
        let epoch = self.sets.detail_epoch;
        self.launch(async move {
            crate::workspace::Event::Set(Event::Saved(
                epoch,
                if replay.is_some() {
                    SetChange::AttachReplay
                } else {
                    SetChange::DetachReplay
                },
                service
                    .reconcile_manual_game(id, rev, game_id, replay, side)
                    .await,
            ))
        });
    }

    pub(super) fn remove_set_game(&mut self, game_id: String) {
        let (Some(service), Some(set)) = (self.service.clone(), self.sets.selected.as_ref()) else {
            return;
        };
        if self.sets.busy {
            return;
        }
        self.sets.busy = true;
        self.sets.failure = None;
        let id = set.saved.id.clone();
        let rev = set.saved.revision;
        let epoch = self.sets.detail_epoch;
        self.launch(async move {
            crate::workspace::Event::Set(Event::Saved(
                epoch,
                SetChange::Edit,
                service.remove_manual_game(id, rev, game_id).await,
            ))
        });
    }

    pub(super) fn load_set_detail_evidence(&mut self) {
        let ids: Vec<_> = self
            .sets
            .selected
            .iter()
            .flat_map(|set| {
                set.saved.games[ui::page_range(self.sets.detail_pages[0], set.saved.games.len())]
                    .iter()
                    .chain(set.saved.games.first())
                    .filter_map(|game| game.replay.as_ref().map(|r| r.canonical_id.clone()))
            })
            .collect();
        for id in ids {
            self.observe(&id);
        }
    }

    pub(crate) fn set_replay_ids(&self) -> HashSet<String> {
        self.sets
            .selected
            .iter()
            .chain(self.sets.items.iter())
            .flat_map(|s| {
                let range = if self
                    .sets
                    .selected
                    .as_ref()
                    .is_some_and(|selected| selected.saved.id == s.saved.id)
                {
                    ui::page_range(self.sets.detail_pages[0], s.saved.games.len())
                } else if self.sets.expanded.as_ref() == Some(&s.saved.id) {
                    ui::page_range(self.sets.expanded_page, s.saved.games.len())
                } else {
                    0..0
                };
                s.saved.games[range]
                    .iter()
                    .chain(s.saved.games.first())
                    .filter_map(|g| g.replay.as_ref().map(|r| r.canonical_id.clone()))
            })
            .collect()
    }

    pub(crate) fn new_set_shortcut(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.sets.busy {
            self.new_set(window, cx);
            cx.notify();
        }
    }
}
