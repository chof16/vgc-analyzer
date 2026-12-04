use super::*;

impl Workspace {
    pub(crate) fn render_import(&self, _: &mut Window, cx: &mut Context<Self>) -> Div {
        let busy = self.import_busy();
        let mut page = ui::panel()
            .child(ui::muted("Showdown logs or JSON, up to 10 MiB and 100 games per file. Files stay on this device."))
            .child(ui::row().child(crate::ui::button("choose-replay").large().icon(ui::glyph("import")).label("Choose local file").primary().disabled(busy).on_click(cx.listener(|view, _, window, cx| view.choose_file(window, cx)))))
            .child(ui::row().child(ui::field("Showdown replay URL", &self.imports.import_url))
                .child(crate::ui::button("download-replay").large().icon(ui::glyph("import")).label("Import URL").disabled(busy).on_click(cx.listener(|view, _, _, cx| {
                    if let Some(service) = view.service.clone() { let url = ui::text(&view.imports.import_url, cx); view.imports.import_loading = true; view.launch(async move { Event::ImportStarted(service.import_url(url)) }); cx.notify(); }
                }))))
            .child(ui::muted("URL imports connect to Pokémon Showdown. Saved replays work offline."));
        if let Some(failure) = &self.imports.import_failure {
            page = page.child(ui::error(failure.clone()));
        }
        if let Some(status) = &self.imports.import_status {
            page = page
                .child(ui::section(match status.phase {
                    Phase::Reading => "Reading local file…",
                    Phase::Downloading => "Downloading replay…",
                    Phase::Validating => "Validating replay…",
                    Phase::Review => "Review import",
                    Phase::Saving => "Saving…",
                    Phase::Complete => "Import complete",
                    Phase::Failed => "Import could not finish",
                    Phase::Cancelled => "Import cancelled",
                }))
                .child(ui::muted(format!(
                    "{} received",
                    ui::quantity(status.bytes as usize, "byte", "bytes")
                )));
            if let Some(error) = &status.error {
                page = page.child(ui::error(error.message.clone()));
            }
            if let Some(result) = &status.result {
                page = page.child(format!(
                    "{} saved · {} already in your library",
                    result.saved, result.duplicates
                ));
            }
            page = page.child(ui::section_pager(
                "import-preview",
                self.imports.preview_page,
                status.preview.len(),
                cx,
                |view, page| view.imports.preview_page = page,
            ));
            for battle in
                &status.preview[ui::page_range(self.imports.preview_page, status.preview.len())]
            {
                page = page.child(
                    div()
                        .py_3()
                        .border_b_1()
                        .border_color(rgb(crate::ui::palette::BORDER_SOFT))
                        .child(format!(
                            "{} vs {} · {}",
                            battle.p1.as_deref().unwrap_or("Unknown player"),
                            battle.p2.as_deref().unwrap_or("Unknown player"),
                            battle.format.as_deref().unwrap_or("Unknown format")
                        ))
                        .child(ui::muted(ui::outcome(&battle.outcome, battle)))
                        .children(
                            battle
                                .warnings
                                .iter()
                                .map(|warning| ui::muted(warning.clone())),
                        ),
                );
            }
            if status.phase == Phase::Review {
                page = page.child(
                    crate::ui::button("save-import")
                        .large()
                        .icon(ui::glyph("save"))
                        .label(format!(
                            "Save {}",
                            ui::quantity(status.preview.len(), "game", "games")
                        ))
                        .primary()
                        .disabled(self.imports.import_loading)
                        .on_click(cx.listener(|view, _, _, cx| {
                            view.import_action(true);
                            cx.notify();
                        })),
                );
            }
            if !matches!(
                status.phase,
                Phase::Complete | Phase::Failed | Phase::Cancelled
            ) {
                page = page.child(
                    crate::ui::button("cancel-import")
                        .large()
                        .icon(ui::glyph("close"))
                        .label("Cancel import")
                        .ghost()
                        .on_click(cx.listener(|view, _, _, cx| {
                            view.import_action(false);
                            cx.notify();
                        })),
                );
            }
        } else if self.imports.import_loading {
            page = page.child(ui::muted("Starting import…"));
        }
        page.child(
            ui::back("back-library", "Back to replays")
                .on_click(cx.listener(|view, _, _, cx| view.navigate(Page::Replays, cx))),
        )
    }
}
