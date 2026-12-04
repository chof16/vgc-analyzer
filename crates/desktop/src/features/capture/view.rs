use super::*;

use super::labels;

const GREEN: u32 = 0x16816b;
const GREY: u32 = 0x78868d;
const AMBER: u32 = 0x946600;
const RED: u32 = 0xb13c3c;

impl Workspace {
    pub(super) fn render_auto_sets(&self, cx: &mut Context<Self>) -> Div {
        let state = &self.capture.auto_sets;
        let unavailable = state.busy || state.status.is_none();
        let mut panel = ui::record_card(false)
            .child(ui::section("Automatic sets"))
            .child(ui::muted(
                "Use your Showdown name to group recorded best-of games into sets.",
            ))
            .child(
                ui::row()
                    .child(
                        ui::filter_field(
                            "Your Showdown name",
                            gpui_component::input::Input::new(&state.player)
                                .large()
                                .w_full()
                                .disabled(unavailable),
                        )
                        .w(px(220.)),
                    )
                    .child(
                        ui::filter_field(
                            "Automatic set creation",
                            gpui_component::select::Select::new(&state.enabled)
                                .large()
                                .w_full()
                                .disabled(unavailable),
                        )
                        .w(px(180.)),
                    )
                    .child(
                        ui::action("save-auto-set-settings", "Save settings")
                            .icon(ui::glyph("save"))
                            .disabled(unavailable)
                            .on_click(cx.listener(|v, _, _, cx| {
                                v.save_auto_set_settings(cx);
                                cx.notify();
                            })),
                    ),
            )
            .when(self.capture.advanced, |panel| {
                panel.child(
                    ui::row()
                        .child(
                            ui::action("reload-auto-set-settings", "Reload settings")
                                .icon(ui::glyph("restart"))
                                .disabled(state.busy || state.loading)
                                .on_click(cx.listener(|v, _, _, cx| {
                                    v.refresh_auto_sets(true);
                                    cx.notify();
                                })),
                        )
                        .child(
                            ui::action("sync-captured-sets", "Sync saved series")
                                .icon(ui::glyph("sets"))
                                .disabled(
                                    unavailable
                                        || state.status.as_ref().is_none_or(|s| {
                                            !s.settings.enabled || s.settings.player.is_empty()
                                        }),
                                )
                                .on_click(cx.listener(|v, _, _, cx| {
                                    v.sync_saved_capture_sets();
                                    cx.notify();
                                })),
                        ),
                )
            });
        if state.loading {
            panel = panel.child(ui::muted("Loading automatic set status…"));
        }
        if state.busy {
            panel = panel.child(ui::muted("Saving locally…"));
        }
        if state.cancel.is_some() {
            panel = panel.child(
                ui::row().child(
                    ui::action("cancel-captured-set-sync", "Cancel sync")
                        .icon(ui::glyph("close"))
                        .on_click(cx.listener(|v, _, _, cx| {
                            if let Some(cancel) = &v.capture.auto_sets.cancel {
                                cancel.cancel();
                            }
                            v.capture.auto_sets.notice = Some("Cancelling sync…".into());
                            cx.notify();
                        })),
                ),
            );
        }
        if let Some(status) = &state.status {
            if status.settings.enabled
                && status.settings.player.is_empty()
                && status.issue_count == 0
            {
                panel = panel.child(ui::muted("Save your name to enable grouping."));
            }
            if status.issue_count > 0 {
                panel = panel
                    .child(ui::error(format!(
                        "{} saved series need review; all replays remain saved.",
                        status.issue_count
                    )))
                    .when(self.capture.advanced, |panel| {
                        panel.children(status.issues.iter().map(|issue| ui::muted(issue.clone())))
                    });
            }
        }
        if let Some(message) = &state.notice {
            panel = panel.child(ui::muted(message.clone()));
        }
        if let Some(error) = &state.failure {
            panel = panel.child(ui::error(error.clone()));
        }
        panel
    }

    pub(crate) fn render_capture(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let mut page = ui::panel()
            .w(ui::content_width(window))
            .gap_4()
            .child(ui::heading("Browser connection"))
            .child(ui::muted(
                "Pair a browser extension to save completed Showdown battles on this device.",
            ));
        if self.isolated {
            page = page.child(ui::muted(
                "Test library · captures are saved only to this library.",
            ));
        }
        page = match &self.capture.overview {
            Some(overview) => page
                .child(self.render_connection_status(overview, cx))
                .child(self.render_pairing(overview, cx))
                .child(self.render_paired_extensions(overview, cx)),
            None => page.child(ui::muted("Checking browser connection…")),
        };
        if let Some(failure) = self.capture.capture_failure.message() {
            page = page.child(ui::error(failure.to_owned()));
        }
        page.child(self.render_auto_sets(cx)).child(
            crate::ui::button("advanced-capture")
                .large()
                .icon(ui::glyph("settings"))
                .label(if self.capture.advanced {
                    "Hide advanced options"
                } else {
                    "Advanced options"
                })
                .ghost()
                .on_click(cx.listener(|view, _, _, cx| {
                    view.capture.advanced = !view.capture.advanced;
                    cx.notify();
                })),
        )
    }

    fn render_connection_status(&self, overview: &CaptureOverview, cx: &mut Context<Self>) -> Div {
        let busy = self.capture.capture_mutating;
        let (label, color) = match overview.listener {
            ListenerState::Starting => ("Starting", GREY),
            ListenerState::Unavailable => ("Capture unavailable", RED),
            ListenerState::Listening { .. } if overview.paused => ("Paused", AMBER),
            ListenerState::Listening { .. } if overview.extensions.is_empty() => {
                ("No extension paired", GREY)
            }
            ListenerState::Listening { .. } => ("Connected", GREEN),
        };
        let mut panel = ui::panel().gap_2().child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .child(
                    div()
                        .size(px(10.))
                        .flex_none()
                        .rounded_full()
                        .bg(rgb(color)),
                )
                .child(ui::section(label)),
        );
        if overview.listener == ListenerState::Unavailable {
            panel = panel.child(ui::error(
                "VGC Analyzer could not open any local port from 47615 to 47619, so extensions cannot connect. Close other copies of the app or the program using those ports, then restart. Your library still works.",
            ));
        }
        if overview.paused {
            panel = panel.child(ui::muted(
                "Capture is paused. Paired extensions keep their battles queued and deliver them after you resume.",
            ));
        }
        if overview.received > 0 || overview.duplicates > 0 {
            panel = panel.child(
                ui::muted(format!(
                    "{} received · {}",
                    overview.received,
                    ui::quantity(overview.duplicates as usize, "duplicate", "duplicates")
                ))
                .ml(px(22.)),
            );
        }
        match overview.last_error {
            Some(CaptureFailure::InvalidReplay) => {
                panel = panel.child(ui::error(
                    "The last capture was not a valid Showdown battle. Saved battles were preserved.",
                ));
            }
            Some(CaptureFailure::Storage) => {
                panel = panel.child(ui::error(
                    "The last capture could not be saved. Saved battles were preserved.",
                ));
            }
            None => {}
        }
        let paused = overview.paused;
        panel.child(
            ui::row().child(
                crate::ui::button("toggle-capture")
                    .large()
                    .icon(ui::glyph(if paused { "play" } else { "pause" }))
                    .label(if paused {
                        "Resume capture"
                    } else {
                        "Pause capture"
                    })
                    .disabled(busy)
                    .on_click(cx.listener(move |view, _, _, cx| {
                        view.set_capture_paused(!paused);
                        cx.notify();
                    })),
            ),
        )
    }

    fn render_pairing(&self, overview: &CaptureOverview, cx: &mut Context<Self>) -> Div {
        let busy = self.capture.capture_mutating;
        let listening = matches!(overview.listener, ListenerState::Listening { .. });
        let mut panel = ui::record_card(false).child(ui::section("Pair an extension"));
        match self.open_pairing() {
            Some((offer, remaining)) => {
                let code = offer.code.clone();
                let copy = labels::copy_button(
                    self.capture.copied_pairing_code.as_deref() == Some(code.as_str()),
                );
                panel = panel
                    .child(ui::muted(
                        "In the extension, choose Pair and enter this code. It works once.",
                    ))
                    .child(
                        div()
                            .text_size(px(28.))
                            .font_semibold()
                            .font_family(cx.theme().mono_font_family.clone())
                            .child(code.clone()),
                    )
                    .child(ui::muted(format!(
                        "Expires in {}",
                        labels::countdown(
                            remaining.as_secs() + u64::from(remaining.subsec_nanos() > 0)
                        )
                    )))
                    .child(
                        ui::row()
                            .child(
                                crate::ui::button("copy-pairing-code")
                                    .large()
                                    .icon(ui::glyph(copy.icon))
                                    .label(copy.label)
                                    .on_click(cx.listener(move |view, _, _, cx| {
                                        view.copy_pairing_code(code.clone(), cx)
                                    })),
                            )
                            .child(
                                ui::action("cancel-pairing", "Cancel")
                                    .icon(ui::glyph("close"))
                                    .on_click(cx.listener(|view, _, _, cx| {
                                        view.cancel_pairing();
                                        cx.notify();
                                    })),
                            ),
                    )
                    .when_some(copy.note, |panel, note| panel.child(ui::muted(note)));
            }
            None => {
                panel = panel.child(ui::muted(
                    "Pairing links one browser extension to this app. The code is shown only here, works once and expires after two minutes.",
                ));
                let store_url = self
                    .service
                    .as_ref()
                    .filter(|_| !self.isolated)
                    .and_then(|service| service.extension_store_url());
                panel = panel.child(
                    ui::row()
                        .child(
                            crate::ui::button("pair-extension")
                                .large()
                                .icon(ui::glyph("link"))
                                .label("Pair an extension")
                                .primary()
                                .disabled(busy || !listening)
                                .on_click(cx.listener(|view, _, _, cx| {
                                    view.begin_pairing();
                                    cx.notify();
                                })),
                        )
                        .when_some(store_url, |row, url| {
                            row.child(
                                ui::action("get-extension", "Get the extension")
                                    .icon(ui::glyph("import"))
                                    .on_click(move |_, _, cx| cx.open_url(&url)),
                            )
                        }),
                );
            }
        }
        panel
    }

    fn render_paired_extensions(&self, overview: &CaptureOverview, cx: &mut Context<Self>) -> Div {
        let busy = self.capture.capture_mutating;
        let mut panel = ui::record_card(false).child(ui::section("Paired extensions"));
        if overview.extensions.is_empty() {
            return panel.child(ui::muted(
                "No extension is paired. Pair one to save battles automatically.",
            ));
        }
        for extension in &overview.extensions {
            let id = extension.id;
            panel = panel.child(
                ui::row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .min_w_0()
                            .child(div().font_semibold().child(extension.name.clone()))
                            .child(ui::muted(extension.origin.clone()))
                            .child(ui::muted(format!(
                                "Last seen {}",
                                labels::last_seen(extension.last_seen_seconds_ago)
                            ))),
                    )
                    .child(
                        ui::action(("revoke-extension", id as u64), "Revoke")
                            .icon(ui::glyph("unlink"))
                            .disabled(busy)
                            .on_click(cx.listener(move |view, _, _, cx| {
                                view.revoke_extension(id);
                                cx.notify();
                            })),
                    ),
            );
        }
        panel
    }
}
