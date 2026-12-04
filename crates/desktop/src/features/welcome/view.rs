use super::*;

fn step(number: &'static str, title: &'static str, detail: &'static str) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .flex_1()
        .min_w(px(240.))
        .child(div().font_semibold().child(format!("{number}. {title}")))
        .child(ui::muted(detail))
}

impl Workspace {
    pub(crate) fn render_welcome(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let store_url = self
            .welcome
            .welcome
            .as_ref()
            .and_then(|welcome| welcome.store_url.clone());
        let extension = ui::row().items_center().child(step(
            "1",
            "Get the browser extension",
            "It saves the Showdown battles you play and sends them only to this app, on this computer.",
        ));
        let extension = match store_url {
            Some(url) => extension.child(
                ui::action("welcome-get-extension", "Get the extension")
                    .icon(ui::glyph("import"))
                    .primary()
                    .on_click(move |_, _, cx| cx.open_url(&url)),
            ),
            None => extension,
        };
        ui::panel()
            .w(ui::content_width(window))
            .gap_6()
            .child(ui::heading("Welcome to VGC Analyzer"))
            .child(ui::muted(
                "Review your Showdown battles, teams and sets on this computer. Nothing is uploaded.",
            ))
            .child(ui::record_card(false).gap_4().child(extension).child(
                ui::row()
                    .items_center()
                    .child(step(
                        "2",
                        "Pair it with this app",
                        "Connect shows a one-time code to enter in the extension.",
                    ))
                    .child(
                        ui::action("welcome-pair", "Pair in Connect")
                            .icon(ui::glyph("plug"))
                            .on_click(cx.listener(|v, _, _, cx| v.pair_from_welcome(cx))),
                    ),
            ))
            .child(
                ui::row()
                    .items_center()
                    .child(ui::muted(
                        "You can also import replays and teams yourself, and pair later from Connect.",
                    ))
                    .child(
                        ui::action("welcome-skip", "Skip for now")
                            .ghost()
                            .on_click(cx.listener(|v, _, _, cx| v.skip_welcome(cx))),
                    ),
            )
    }
}
