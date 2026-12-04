use super::*;

#[cfg(target_os = "linux")]
const LINUX_REQUIREMENTS: &str = "VGC Analyzer needs GTK 3, WebKitGTK 4.1, libxkbcommon-x11, Vulkan and OpenSSL from your distribution. Updates replace only the program file and never install these.";

fn banner() -> Div {
    ui::row()
        .items_center()
        .px_6()
        .py_2()
        .border_b_1()
        .border_color(rgb(ui::palette::BORDER_SOFT))
}

impl Workspace {
    pub(crate) fn render_update_banner(&self, cx: &mut Context<Self>) -> Option<Div> {
        let updates = &self.updates;
        match &updates.install {
            Install::Downloading { version, progress } => {
                let (downloaded, total) = progress.snapshot();
                let mut row = banner().child(ui::muted(labels::download_status(
                    version, downloaded, total,
                )));
                if let Some(percent) = labels::percent(downloaded, total) {
                    row = row.child(Progress::new().value(percent).w(px(160.)));
                }
                return Some(row);
            }
            Install::Restarting(version) => {
                return Some(banner().child(ui::muted(format!(
                    "Restarting into VGC Analyzer {version}…"
                ))));
            }
            Install::Installed(version) => {
                return Some(
                    banner()
                        .child(div().font_semibold().child(format!(
                            "VGC Analyzer {version} is installed. Restart to finish updating."
                        )))
                        .child(
                            ui::action("restart-into-update", "Restart now")
                                .icon(ui::glyph("restart"))
                                .primary()
                                .on_click(cx.listener(|v, _, _, cx| {
                                    v.restart_into_update();
                                    cx.notify();
                                })),
                        )
                        .when_some(updates.install_failure.clone(), |row, failure| {
                            row.child(ui::error(failure))
                        }),
                );
            }
            Install::Idle => {}
        }
        if let Some(failure) = &updates.install_failure {
            let version = updates
                .available
                .as_ref()
                .map(|update| update.version.clone());
            return Some(
                banner()
                    .child(ui::error(format!("The update did not finish. {failure}")))
                    .child(
                        ui::action("update-release-page", "Open release page")
                            .icon(ui::glyph("link"))
                            .on_click(cx.listener(move |v, _, _, cx| {
                                v.open_release_page(version.as_deref(), cx)
                            })),
                    )
                    .child(
                        ui::action("dismiss-update-failure", "Dismiss")
                            .icon(ui::glyph("close"))
                            .on_click(cx.listener(|v, _, _, cx| {
                                v.updates.install_failure = None;
                                cx.notify();
                            })),
                    ),
            );
        }
        if let Some(update) = updates.offered() {
            let version = update.version.clone();
            let current = updates
                .settings
                .as_ref()
                .map_or("", |settings| settings.current_version);
            return Some(
                banner()
                    .child(div().font_semibold().child(format!(
                        "VGC Analyzer {version} is available. You have {current}."
                    )))
                    .child(self.update_button("banner-update", &version, cx))
                    .child({
                        let version = version.clone();
                        ui::action("postpone-update", "Later").on_click(cx.listener(
                            move |v, _, _, cx| {
                                v.postpone_update(version.clone());
                                cx.notify();
                            },
                        ))
                    })
                    .child(
                        ui::action("skip-update", "Skip this version")
                            .ghost()
                            .on_click(cx.listener(move |v, _, _, cx| {
                                v.skip_update(version.clone());
                                cx.notify();
                            })),
                    ),
            );
        }
        if updates.asks_for_consent() && !self.welcome.showing() {
            return Some(
                banner()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .flex_1()
                            .min_w(px(280.))
                            .child(div().font_semibold().child("Check for new versions automatically?"))
                            .child(ui::muted(
                                "Once a day, VGC Analyzer asks GitHub for its newest release. Nothing from your library is sent. You can change this in Settings.",
                            )),
                    )
                    .child(
                        ui::action("enable-update-checks", "Check automatically")
                            .primary()
                            .disabled(updates.saving)
                            .on_click(cx.listener(|v, _, _, cx| {
                                v.set_update_auto_check(true);
                                cx.notify();
                            })),
                    )
                    .child(
                        ui::action("decline-update-checks", "Not now")
                            .disabled(updates.saving)
                            .on_click(cx.listener(|v, _, _, cx| {
                                v.set_update_auto_check(false);
                                cx.notify();
                            })),
                    ),
            );
        }
        None
    }

    fn update_button(&self, id: &'static str, version: &str, cx: &mut Context<Self>) -> Button {
        let version = version.to_owned();
        if self.updates.in_place() {
            ui::action(id, "Update")
                .icon(ui::glyph("import"))
                .primary()
                .disabled(self.updates.busy_installing())
                .on_click(cx.listener(move |v, _, _, cx| {
                    v.install_update(version.clone());
                    cx.notify();
                }))
        } else {
            ui::action(id, "Open download page")
                .icon(ui::glyph("link"))
                .primary()
                .on_click(cx.listener(move |v, _, _, cx| v.open_release_page(Some(&version), cx)))
        }
    }

    pub(crate) fn render_settings(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let updates = &self.updates;
        let mut page = ui::panel()
            .w(ui::content_width(window))
            .gap_4()
            .child(ui::heading("Settings"));
        let Some(settings) = &updates.settings else {
            return page.child(match &updates.check_failure {
                Some(failure) => ui::error(failure.clone()),
                None => ui::muted("Loading settings…"),
            });
        };

        let mut card = ui::record_card(false)
            .child(ui::section("Updates"))
            .child(ui::muted(format!(
                "You have VGC Analyzer {}.",
                settings.current_version
            )))
            .child(
                Switch::new("auto-update-check")
                    .checked(settings.auto_check == Some(true))
                    .disabled(updates.saving)
                    .label("Check for new versions automatically")
                    .on_click(cx.listener(|v, checked: &bool, _, cx| {
                        v.set_update_auto_check(*checked);
                        cx.notify();
                    })),
            )
            .child(ui::muted(
                "Once a day, the app asks GitHub for its newest release. Nothing from your library is sent. Check now asks right away, even when this is off.",
            ));
        if let InstallMode::DownloadOnly(reason) = settings.install {
            card = card.child(ui::muted(labels::manual_reason(reason)));
        }
        card = card.child(
            ui::row().child(
                ui::action("check-for-update", "Check now")
                    .icon(ui::glyph("restart"))
                    .disabled(updates.checking || updates.busy_installing())
                    .on_click(cx.listener(|v, _, _, cx| {
                        v.check_for_update(false);
                        cx.notify();
                    })),
            ),
        );
        if updates.checking {
            card = card.child(ui::muted("Checking GitHub for a new version…"));
        } else if let Some(update) = &updates.available {
            let version = update.version.clone();
            card = card
                .child(div().font_semibold().child(format!(
                    "VGC Analyzer {version} is available."
                )))
                .when(update.skipped, |card| {
                    card.child(ui::muted(
                        "You chose to skip this version, so the banner stays hidden. You can still update here.",
                    ))
                })
                .child(
                    ui::row()
                        .child(self.update_button("settings-update", &version, cx))
                        .child(
                            ui::action("release-notes", "Release notes")
                                .icon(ui::glyph("link"))
                                .on_click(cx.listener(move |v, _, _, cx| {
                                    v.open_release_page(Some(&version), cx)
                                })),
                        ),
                );
        } else if updates.checked_manually {
            card = card.child(ui::muted("You have the newest version."));
        }
        if let Some(failure) = &updates.check_failure {
            card = card.child(ui::error(failure.clone()));
        }
        page = page.child(card).child(
            ui::record_card(false)
                .child(ui::section("Your library"))
                .child(ui::muted(
                    "Your teams, replays, sets and notes are saved here. Updating the app keeps them; deleting this folder deletes them.",
                ))
                .child(
                    div()
                        .font_family(cx.theme().mono_font_family.clone())
                        .child(updates.data_directory.display().to_string()),
                ),
        );
        #[cfg(target_os = "linux")]
        {
            page = page.child(
                ui::record_card(false)
                    .child(ui::section("System requirements"))
                    .child(ui::muted(LINUX_REQUIREMENTS)),
            );
        }
        page
    }
}
