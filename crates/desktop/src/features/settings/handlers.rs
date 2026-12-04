use super::*;

impl Workspace {
    pub(crate) fn load_update_settings(&mut self) {
        let Some(service) = self.service.clone() else {
            return;
        };
        if self.updates.loading {
            return;
        }
        self.updates.loading = true;
        let isolated = self.isolated;
        self.launch(async move {
            WorkspaceEvent::Update(Event::Settings(service.update_settings(isolated).await))
        });
    }

    pub(crate) fn review_update_schedule(&mut self) {
        if Instant::now() >= self.updates.next_due_review {
            self.updates.next_due_review = Instant::now() + RECHECK_INTERVAL;
            self.load_update_settings();
        }
    }

    pub(super) fn set_update_auto_check(&mut self, enabled: bool) {
        let Some(service) = self.service.clone() else {
            return;
        };
        self.updates.prompt_answered = true;
        self.updates.saving = true;
        self.updates.check_failure = None;
        if let Some(settings) = &mut self.updates.settings {
            settings.auto_check = Some(enabled);
        }
        self.launch(async move {
            WorkspaceEvent::Update(Event::Saved(service.set_update_auto_check(enabled).await))
        });
    }

    pub(super) fn check_for_update(&mut self, automatic: bool) {
        let Some(service) = self.service.clone() else {
            return;
        };
        if self.updates.checking || self.updates.busy_installing() {
            return;
        }
        self.updates.checking = true;
        if !automatic {
            self.updates.checked_manually = false;
            self.updates.check_failure = None;
        }
        self.launch(async move {
            WorkspaceEvent::Update(Event::Checked(
                automatic,
                service.check_for_update(automatic).await,
            ))
        });
    }

    pub(super) fn postpone_update(&mut self, version: String) {
        self.updates.postponed = Some(version);
    }

    pub(super) fn skip_update(&mut self, version: String) {
        let Some(service) = self.service.clone() else {
            return;
        };
        if let Some(update) = &mut self.updates.available
            && update.version == version
        {
            update.skipped = true;
        }
        self.updates.saving = true;
        self.launch(async move {
            WorkspaceEvent::Update(Event::Saved(service.skip_update_version(version).await))
        });
    }

    pub(super) fn install_update(&mut self, version: String) {
        let Some(service) = self.service.clone() else {
            return;
        };
        if self.updates.busy_installing() || !self.updates.in_place() {
            return;
        }
        let progress = Arc::new(UpdateProgress::default());
        self.updates.install_failure = None;
        self.updates.install = Install::Downloading {
            version: version.clone(),
            progress: progress.clone(),
        };
        let isolated = self.isolated;
        self.launch(async move {
            WorkspaceEvent::Update(Event::Installed(
                service.install_update(version, isolated, progress).await,
            ))
        });
    }

    pub(super) fn restart_into_update(&mut self) {
        let Some(service) = self.service.clone() else {
            return;
        };
        let Install::Installed(version) = &self.updates.install else {
            return;
        };
        self.updates.install_failure = None;
        self.updates.install = Install::Restarting(version.clone());
        self.launch(async move {
            WorkspaceEvent::Update(Event::Restarted(service.restart_into_update().await))
        });
    }

    pub(super) fn open_release_page(&self, version: Option<&str>, cx: &mut Context<Self>) {
        let url = version.map_or_else(
            || vgc_application::RELEASES_PAGE.to_string(),
            vgc_application::release_page,
        );
        cx.open_url(&url);
    }

    pub(crate) fn receive_update(&mut self, event: Event) {
        match event {
            Event::Settings(result) => {
                self.updates.loading = false;
                match result {
                    Ok(settings) => {
                        let due = settings.check_due;
                        self.updates.settings = Some(settings);
                        if due {
                            self.check_for_update(true);
                        }
                    }
                    Err(error) => self.updates.check_failure = Some(error.message),
                }
            }
            Event::Saved(result) => {
                self.updates.saving = false;
                if let Err(error) = result {
                    self.updates.check_failure = Some(error.message);
                }
                self.load_update_settings();
            }
            Event::Checked(automatic, result) => {
                self.updates.checking = false;
                match result {
                    Ok(UpdateCheck::NotDue) => {}
                    Ok(UpdateCheck::UpToDate) => {
                        self.updates.available = None;
                        self.updates.checked_manually = !automatic;
                    }
                    Ok(UpdateCheck::Available(update)) => {
                        self.updates.available = Some(update);
                        self.updates.checked_manually = !automatic;
                    }
                    Err(error) if !automatic => self.updates.check_failure = Some(error.message),
                    Err(_) => {}
                }
                if let Some(settings) = &mut self.updates.settings {
                    settings.check_due = false;
                }
            }
            Event::Installed(result) => match result {
                Ok(version) => {
                    self.updates.available = None;
                    self.updates.install = Install::Installed(version);
                }
                Err(error) => {
                    self.updates.install = Install::Idle;
                    self.updates.install_failure = Some(error.message);
                }
            },
            Event::Restarted(result) => {
                if let (Err(error), Install::Restarting(version)) = (result, &self.updates.install)
                {
                    self.updates.install = Install::Installed(version.clone());
                    self.updates.install_failure = Some(error.message);
                }
            }
        }
    }
}
