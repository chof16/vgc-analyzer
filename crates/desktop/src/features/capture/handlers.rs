use super::*;

impl Workspace {
    pub(crate) fn refresh_auto_sets(&mut self, reset: bool) {
        let Some(service) = self.service.clone() else {
            return;
        };
        if self.capture.auto_sets.busy || self.capture.auto_sets.loading {
            return;
        }
        self.capture.auto_sets.loading = true;
        self.capture.auto_sets.epoch += 1;
        let epoch = self.capture.auto_sets.epoch;
        self.launch(async move {
            Event::AutoSets(AutoEvent(
                epoch,
                reset,
                service.auto_set_status().await.map(|s| (s, None)),
            ))
        });
    }

    pub(crate) fn receive_auto_sets(
        &mut self,
        event: AutoEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let AutoEvent(epoch, reset, result) = event;
        if epoch != self.capture.auto_sets.epoch {
            return;
        }
        self.capture.auto_sets.loading = false;
        self.capture.auto_sets.busy = false;
        self.capture.auto_sets.cancel = None;
        match result {
            Ok((status, sync)) => {
                let identity_changed = self
                    .capture
                    .auto_sets
                    .status
                    .as_ref()
                    .is_some_and(|old| old.settings.player != status.settings.player);
                let catch_up = status.settings.enabled
                    && !status.settings.player.is_empty()
                    && (self.capture.auto_sets.status.is_none()
                        || identity_changed
                        || self
                            .capture
                            .auto_sets
                            .status
                            .as_ref()
                            .is_some_and(|old| !old.settings.enabled));
                if reset || self.capture.auto_sets.status.is_none() {
                    self.capture.auto_sets.draft_revision = status.settings.revision;
                    self.capture.auto_sets.player.update(cx, |s, cx| {
                        s.set_value(status.settings.player.clone(), window, cx)
                    });
                    self.capture.auto_sets.enabled.update(cx, |s, cx| {
                        s.set_selected_index(
                            Some(IndexPath::new(usize::from(!status.settings.enabled))),
                            window,
                            cx,
                        )
                    });
                }
                self.capture.auto_sets.status = Some(status);
                self.capture.auto_sets.failure = None;
                if identity_changed {
                    self.refresh_team_records(cx);
                }
                if let Some(result) = sync {
                    self.capture.auto_sets.notice = Some(format!(
                        "{} sets created · {} updated · {} unchanged · {} need review",
                        result.created, result.updated, result.unchanged, result.needs_review
                    ));
                    self.refresh_sets();
                    self.refresh_set_options();
                    self.refresh_manual_tabs();
                    self.refresh_team_records(cx);
                }
                if catch_up {
                    self.sync_saved_capture_sets();
                }
            }
            Err(e) => self.capture.auto_sets.failure = Some(e.message),
        }
    }

    pub(super) fn save_auto_set_settings(&mut self, cx: &mut Context<Self>) {
        let Some(service) = self.service.clone() else {
            return;
        };
        if self.capture.auto_sets.status.is_none() {
            return;
        }
        if self.capture.auto_sets.busy {
            return;
        }
        let next = AutoSetSettings {
            player: ui::text(&self.capture.auto_sets.player, cx),
            enabled: ui::selected(&self.capture.auto_sets.enabled, cx) == "Enabled",
            revision: self.capture.auto_sets.draft_revision,
        };
        if let Err(e) = next.validate() {
            self.capture.auto_sets.failure = Some(e.message);
            return;
        }
        self.capture.auto_sets.busy = true;
        self.capture.auto_sets.epoch += 1;
        self.capture.auto_sets.notice = None;
        self.capture.auto_sets.failure = None;
        let epoch = self.capture.auto_sets.epoch;
        self.launch(async move {
            Event::AutoSets(AutoEvent(
                epoch,
                true,
                service.configure_auto_sets(next).await.map(|s| (s, None)),
            ))
        });
    }

    pub(super) fn sync_saved_capture_sets(&mut self) {
        let Some(service) = self.service.clone() else {
            return;
        };
        if self.capture.auto_sets.busy {
            return;
        }
        self.capture.auto_sets.busy = true;
        self.capture.auto_sets.epoch += 1;
        self.capture.auto_sets.notice = None;
        self.capture.auto_sets.failure = None;
        let epoch = self.capture.auto_sets.epoch;
        let cancel = vgc_application::CaptureSetCancellation::default();
        self.capture.auto_sets.cancel = Some(cancel.clone());
        self.launch(async move {
            let result = service
                .sync_captured_sets_cancellable(cancel)
                .await
                .map(|(r, s)| (s, Some(r)));
            Event::AutoSets(AutoEvent(epoch, false, result))
        });
    }

    pub(crate) fn refresh_capture(&mut self) {
        let Some(service) = self.service.clone() else {
            return;
        };
        if self.capture.capture_loading {
            return;
        }
        self.capture.capture_loading = true;
        self.launch(async move { Event::Capture(service.capture_overview().await) });
    }

    pub(super) fn set_capture_paused(&mut self, paused: bool) {
        let Some(service) = self.service.clone() else {
            return;
        };
        self.capture.capture_mutating = true;
        self.launch(async move { Event::CaptureChanged(service.capture_set_paused(paused).await) });
    }

    pub(super) fn revoke_extension(&mut self, id: i64) {
        let Some(service) = self.service.clone() else {
            return;
        };
        self.capture.capture_mutating = true;
        self.launch(
            async move { Event::CaptureChanged(service.capture_revoke_extension(id).await) },
        );
    }

    pub(super) fn begin_pairing(&mut self) {
        let Some(service) = self.service.clone() else {
            return;
        };
        match service.capture_begin_pairing() {
            Ok(offer) => {
                if let Some(overview) = &mut self.capture.overview {
                    overview.pairing = Some(offer);
                }
                self.capture.capture_failure.action_finished(None);
            }
            Err(failure) => self
                .capture
                .capture_failure
                .action_finished(Some(failure.message)),
        }
        self.refresh_capture();
    }

    pub(super) fn cancel_pairing(&mut self) {
        if let Some(overview) = &mut self.capture.overview {
            overview.pairing = None;
        }
        if let Some(service) = &self.service {
            service.capture_cancel_pairing();
        }
        self.refresh_capture();
    }

    pub(super) fn copy_pairing_code(&mut self, code: String, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(code.clone()));
        self.capture.copied_pairing_code = Some(code);
        cx.notify();
    }

    pub(crate) fn release_copied_pairing_code(&mut self, cx: &mut Context<Self>) {
        let still_open = self.open_pairing().map(|(offer, _)| offer.code.clone());
        let Some(copied) = self
            .capture
            .copied_pairing_code
            .take_if(|copied| still_open.as_ref() != Some(copied))
        else {
            return;
        };
        let clipboard_holds_code = cx
            .read_from_clipboard()
            .and_then(|item| item.text())
            .is_some_and(|text| text == copied);
        if clipboard_holds_code {
            cx.write_to_clipboard(ClipboardItem::new_string(String::new()));
        }
    }

    pub(crate) fn open_pairing(&self) -> Option<(&PairingOffer, Duration)> {
        let offer = self.capture.overview.as_ref()?.pairing.as_ref()?;
        let remaining = offer
            .expires
            .checked_duration_since(Instant::now())
            .filter(|remaining| !remaining.is_zero())?;
        Some((offer, remaining))
    }
}
