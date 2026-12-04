use super::*;

impl Workspace {
    pub(crate) fn jump_team_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.teams.loading || self.teams.saving || self.teams.archiving || self.service.is_none()
        {
            return;
        }
        if self
            .teams
            .pager
            .request(self.teams.offset, self.teams.page_size, window, cx)
        {
            self.refresh_teams();
        }
        cx.notify();
    }

    pub(super) fn change_team_page(
        &mut self,
        next: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.teams.loading || self.teams.saving || self.teams.archiving || self.service.is_none()
        {
            return;
        }
        if self
            .teams
            .pager
            .step(self.teams.offset, self.teams.page_size, next, window, cx)
        {
            self.refresh_teams();
        }
        cx.notify();
    }

    pub(super) fn invalidate_team_preview(&mut self) {
        self.teams.cancel.cancel();
        self.teams.epoch += 1;
        self.teams.draft = None;
        self.teams.busy = false;
    }

    pub(crate) fn refresh_teams(&mut self) {
        let Some(service) = self.service.clone() else {
            return;
        };
        self.teams.loading = true;
        self.teams.list_epoch += 1;
        let (epoch, offset, size) = (
            self.teams.list_epoch,
            self.teams.pager.offset(self.teams.offset),
            self.teams.page_size,
        );
        self.launch(async move {
            crate::workspace::Event::Team(Event::List(epoch, service.team_page(offset, size).await))
        });
    }

    pub(crate) fn refresh_team_records(&mut self, cx: &mut Context<Self>) {
        for row in self.teams.rows.values() {
            row.update(cx, |row, cx| row.invalidate_record(cx));
        }
    }

    pub(crate) fn refresh_team_record_revision(&mut self) {
        let Some(service) = self.service.clone() else {
            return;
        };
        if self.teams.record_checking {
            return;
        }
        self.teams.record_checking = true;
        self.launch(async move {
            crate::workspace::Event::Team(Event::RecordRevision(
                service.team_record_revision().await,
            ))
        });
    }

    pub(crate) fn load_team_player(&self) {
        let Some(service) = self.service.clone() else {
            return;
        };
        self.launch(async move {
            crate::workspace::Event::Team(Event::Player(service.team_player().await))
        });
    }

    pub(super) fn select_team(&mut self, cx: &mut Context<Self>) {
        if self.teams.saving || self.teams.archiving {
            return;
        }
        let label = ui::selected(&self.teams.team_choice, cx);
        let id = self
            .teams
            .items
            .iter()
            .find(|t| team_label(t) == label)
            .map(|t| t.id.clone());
        if id == self.teams.team_id {
            return;
        }
        self.teams.team_id = id;
        self.teams.version = None;
        self.teams.versions.clear();
        self.teams.version_offset = 0;
        self.teams.detail_epoch += 1;
        self.teams.detail_loading = false;
        self.invalidate_team_preview();
        self.refresh_team_versions();
        cx.notify();
    }

    pub(super) fn refresh_team_versions(&mut self) {
        self.teams.version = None;
        self.teams.detail_epoch += 1;
        self.teams.detail_loading = false;
        self.teams.browse_epoch += 1;
        let (Some(service), Some(id)) = (self.service.clone(), self.teams.team_id.clone()) else {
            self.teams.versions_loading = false;
            let epoch = self.teams.browse_epoch;
            self.launch(async move {
                crate::workspace::Event::Team(Event::Versions(epoch, Ok(vec![])))
            });
            return;
        };
        let (epoch, offset) = (self.teams.browse_epoch, self.teams.version_offset);
        self.teams.versions_loading = true;
        self.launch(async move {
            crate::workspace::Event::Team(Event::Versions(
                epoch,
                service.team_versions(id, offset).await,
            ))
        });
    }

    pub(super) fn select_team_version(&mut self, cx: &mut Context<Self>) {
        let label = ui::selected(&self.teams.version_choice, cx);
        if let Some(id) = self
            .teams
            .versions
            .iter()
            .find(|v| version_label(v) == label)
            .map(|v| v.id.clone())
        {
            self.load_team_version(id);
            cx.notify();
        }
    }

    pub(super) fn load_team_version(&mut self, id: String) {
        let Some(service) = self.service.clone() else {
            return;
        };
        self.teams.version = None;
        self.teams.detail_epoch += 1;
        self.teams.detail_loading = true;
        let epoch = self.teams.detail_epoch;
        self.launch(async move {
            crate::workspace::Event::Team(Event::Version(epoch, service.team_version(id).await))
        });
    }

    pub(super) fn preview_team(&mut self, cx: &mut Context<Self>) {
        if self.teams.saving || self.teams.busy || self.teams.archiving {
            return;
        }
        let Some(service) = self.service.clone() else {
            return;
        };
        self.invalidate_team_preview();
        self.teams.cancel = TeamCancellation::default();
        self.teams.busy = true;
        self.teams.failure = None;
        self.teams.notice = None;
        let url = ui::text(&self.teams.paste, cx);
        let raw = (ui::selected(&self.teams.input_mode, cx) == "Paste text")
            .then(|| self.teams.raw_text.read(cx).value().to_string());
        let ruleset = if ui::selected(&self.teams.ruleset, cx) == "Pokémon Champions" {
            TeamRuleset::Champions
        } else {
            TeamRuleset::Standard
        };
        let (epoch, cancel) = (self.teams.epoch, self.teams.cancel.clone());
        self.launch(async move {
            let result = if let Some(text) = raw {
                service
                    .preview_team_in_ruleset(text, Some(9), None, ruleset, cancel)
                    .await
            } else {
                service.preview_team_link(url, ruleset, None, cancel).await
            };
            crate::workspace::Event::Team(Event::Preview(epoch, result))
        });
        cx.notify();
    }

    pub(super) fn save_team(&mut self, cx: &mut Context<Self>) {
        if self.teams.saving || self.teams.busy || self.teams.archiving {
            return;
        }
        let (Some(service), Some(draft)) = (self.service.clone(), self.teams.draft.clone()) else {
            return;
        };
        if !draft.preview().saveable() {
            return;
        }
        let id = self.teams.team_id.clone();
        let name = if id.is_some() {
            self.teams
                .items
                .iter()
                .find(|t| Some(&t.id) == id.as_ref())
                .map(|t| t.name.clone())
                .unwrap_or_else(|| "Saved team".into())
        } else {
            ui::text(&self.teams.name, cx)
        };
        self.teams.saving = true;
        self.teams.failure = None;
        self.launch(async move {
            crate::workspace::Event::Team(Event::Saved(service.save_team(id, name, draft).await))
        });
        cx.notify();
    }

    pub(crate) fn receive_team(
        &mut self,
        event: Event,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            Event::RecordRevision(result) => {
                self.teams.record_checking = false;
                match result {
                    Ok(revision) => {
                        if self.teams.record_revision != Some(revision) {
                            self.refresh_saved_data(cx);
                        }
                        self.teams.record_revision = Some(revision);
                        self.teams.record_watch_failure = None;
                    }
                    Err(e) => self.teams.record_watch_failure = Some(e.message),
                }
            }
            Event::List(epoch, result) if epoch == self.teams.list_epoch => {
                self.teams.loading = false;
                match result {
                    Ok(page) => {
                        if !self.teams.pager.complete(
                            page.teams.is_empty(),
                            &mut self.teams.offset,
                            self.teams.page_size,
                            window,
                            cx,
                        ) {
                            return;
                        }
                        self.teams.failure = None;
                        self.teams.has_more = page.has_more;
                        let items = page.teams;
                        if self.teams.team_id.is_some()
                            && !items
                                .iter()
                                .any(|t| Some(&t.id) == self.teams.team_id.as_ref())
                        {
                            self.teams.team_id = None;
                            self.teams.version = None;
                            self.teams.versions.clear();
                            self.teams.detail_epoch += 1;
                            self.teams.detail_loading = false;
                            self.invalidate_team_preview();
                            self.refresh_team_versions();
                        }
                        let selected = items
                            .iter()
                            .find(|t| Some(&t.id) == self.teams.team_id.as_ref())
                            .map(team_label)
                            .unwrap_or_else(|| "New team".into());
                        let mut labels = vec!["New team".into()];
                        labels.extend(items.iter().map(team_label));
                        self.teams.items = items;
                        self.teams.rows.clear();
                        self.teams.list.reset(self.teams.items.len());
                        self.teams.team_choice.update(cx, |s, cx| {
                            s.set_items(labels, window, cx);
                            s.set_selected_value(&selected, window, cx);
                        });
                    }
                    Err(e) => {
                        self.teams.pager.failed(
                            self.teams.offset,
                            self.teams.page_size,
                            window,
                            cx,
                        );
                        self.teams.failure = Some(e.message);
                    }
                }
            }
            Event::Versions(epoch, result) if epoch == self.teams.browse_epoch => {
                self.teams.versions_loading = false;
                match result {
                    Ok(versions) => {
                        let labels = versions.iter().map(version_label).collect();
                        let selected = versions.first().map(version_label).unwrap_or_default();
                        let first = versions.first().map(|v| v.id.clone());
                        self.teams.versions = versions;
                        self.teams.version_choice.update(cx, |s, cx| {
                            s.set_items(labels, window, cx);
                            s.set_selected_value(&selected, window, cx);
                        });
                        if let Some(id) = first {
                            self.load_team_version(id);
                        }
                    }
                    Err(e) => self.teams.failure = Some(e.message),
                }
            }
            Event::Version(epoch, result) if epoch == self.teams.detail_epoch => {
                self.teams.detail_loading = false;
                match result {
                    Ok(v) => self.teams.version = Some(v),
                    Err(e) => self.teams.failure = Some(e.message),
                }
            }
            Event::Preview(epoch, result) if epoch == self.teams.epoch => {
                self.teams.busy = false;
                match result {
                    Ok(draft) => {
                        if self.teams.team_id.is_none() && ui::text(&self.teams.name, cx).is_empty()
                        {
                            self.teams.name.update(cx, |state, cx| {
                                state.set_value(draft.suggested_name().to_string(), window, cx)
                            });
                        }
                        self.teams.draft = Some(draft);
                        self.open_team_review(true, window, cx);
                    }
                    Err(e) => self.teams.failure = Some(e.message),
                }
            }
            Event::Saved(result) => {
                self.teams.saving = false;
                match result {
                    Ok(version) => {
                        if self.teams.review_open {
                            window.close_dialog(cx);
                            self.teams.review_open = false;
                        }
                        self.teams.notice = Some(format!(
                            "Saved {} (version {}).",
                            version.team_name, version.number
                        ));
                        if self.teams.team_id.is_none() {
                            self.teams.offset = 0;
                            self.teams.pager.cancel();
                        }
                        self.teams.team_id = Some(version.team_id.clone());
                        self.teams.version = Some(version);
                        self.teams.draft = None;
                        self.teams.version_offset = 0;
                        self.refresh_team_versions();
                        self.navigate(Page::TeamVersions, cx);
                    }
                    Err(e) => self.teams.failure = Some(e.message),
                }
            }
            Event::Archived(id, result) => {
                self.teams.archiving = false;
                match result {
                    Ok(()) => {
                        if self
                            .teams
                            .archive_target
                            .as_ref()
                            .is_some_and(|(target, _)| target == &id)
                        {
                            window.close_dialog(cx);
                            self.teams.archive_target = None;
                        }
                        if self.teams.team_id.as_ref() == Some(&id) {
                            self.teams.team_id = None;
                            self.teams.version = None;
                            self.teams.versions.clear();
                            self.teams.version_offset = 0;
                            self.teams.detail_epoch += 1;
                            self.teams.detail_loading = false;
                            self.invalidate_team_preview();
                            self.refresh_team_versions();
                        }
                        self.teams.notice = Some("Team archived.".into());
                        self.teams.offset = 0;
                        self.teams.pager.cancel();
                        self.refresh_teams();
                    }
                    Err(e) => {
                        self.teams.archive_failure = Some(format!(
                            "Could not archive the team. {} Reload saved teams if it has already changed.",
                            e.message
                        ))
                    }
                }
                window.refresh();
            }
            Event::Player(result) => match result {
                Ok(player) => {
                    self.teams.confirmed_player = player;
                }
                Err(e) => self.teams.failure = Some(e.message),
            },
            _ => {}
        }
        if self.teams.review_open {
            window.refresh();
        }
    }

    pub(super) fn archive_team(&mut self, cx: &mut Context<Self>) {
        if self.teams.archiving || self.teams.saving {
            return;
        }
        let (Some(service), Some((id, _))) =
            (self.service.clone(), self.teams.archive_target.clone())
        else {
            return;
        };
        self.teams.archiving = true;
        self.teams.archive_failure = None;
        self.invalidate_team_preview();
        self.launch(async move {
            let result = service.archive_team(id.clone()).await;
            crate::workspace::Event::Team(Event::Archived(id, result))
        });
        cx.notify();
    }

    pub(super) fn prepare_team_import(
        &mut self,
        id: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.teams.saving || self.teams.archiving || self.teams.loading {
            return false;
        }
        let label = match id {
            Some(id) => {
                let Some(team) = self.teams.items.iter().find(|t| t.id == id) else {
                    return false;
                };
                team_label(team)
            }
            None => {
                self.teams
                    .name
                    .update(cx, |s, cx| s.set_value("", window, cx));
                "New team".into()
            }
        };
        self.invalidate_team_preview();
        self.teams.failure = None;
        self.teams
            .team_choice
            .update(cx, |s, cx| s.set_selected_value(&label, window, cx));
        self.select_team(cx);
        true
    }

    pub(super) fn begin_team_import(
        &mut self,
        id: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.prepare_team_import(id, window, cx) {
            self.navigate(Page::TeamImport, cx);
        }
    }
}
