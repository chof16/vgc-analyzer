use super::*;

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let narrow = window.viewport_size().width < px(820.);
        let short = window.viewport_size().height < px(620.);
        let active_tab = match self.page {
            Page::TeamStatistics => self.reports.team_stats.origin,
            Page::Teams | Page::TeamImport | Page::TeamComparison => Page::TeamVersions,
            Page::Import => Page::Replays,
            page => page,
        };
        let content = if let Some(failure) = &self.startup_failure {
            ui::panel().child(ui::heading("Local library unavailable")).child(ui::error(failure.clone()))
                .child(ui::muted("Your saved data was preserved. Close the app and check the data directory permissions before reopening.")).into_any_element()
        } else if self.service.is_none() {
            ui::panel()
                .child(ui::heading("Opening your local library…"))
                .into_any_element()
        } else if self.welcome.showing() {
            self.render_welcome(window, cx).into_any_element()
        } else if self.replays.selected.is_some() {
            self.render_replay(window, cx).into_any_element()
        } else {
            match self.page {
                Page::Replays => self.render_library(window, cx).into_any_element(),
                Page::Import => self.render_import(window, cx).into_any_element(),
                Page::Capture => self.render_capture(window, cx).into_any_element(),
                Page::Settings => self.render_settings(window, cx).into_any_element(),
                Page::TeamVersions => self.render_teams(window, cx).into_any_element(),
                Page::TeamImport => self.render_team_import(cx).into_any_element(),
                Page::Sets => self.render_sets(window, cx).into_any_element(),
                Page::Home | Page::Teams => self.render_report(window, cx).into_any_element(),
                Page::TeamStatistics => self.render_team_statistics(window, cx).into_any_element(),
                Page::TeamComparison => self.render_team_comparison(window, cx).into_any_element(),
            }
        };
        div()
            .flex()
            .flex_col()
            .size_full()
            .bg(rgb(ui::palette::BACKGROUND))
            .text_color(rgb(ui::palette::TEXT))
            .on_key_down(cx.listener(|v, event: &KeyDownEvent, window, cx| {
                if v.page == Page::Sets
                    && v.replays.selected.is_none()
                    && event.keystroke.key == "n"
                    && (event.keystroke.modifiers.control || event.keystroke.modifiers.platform)
                {
                    v.new_set_shortcut(window, cx);
                    cx.stop_propagation();
                }
            }))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .px_6()
                    .py_2()
                    .flex_shrink_0()
                    .border_b_1()
                    .border_color(rgb(crate::ui::palette::BORDER_SOFT))
                    .when(!narrow, |nav| {
                        nav.child(div().font_semibold().mr_6().child("VGC Analyzer"))
                    })
                    .children(
                        [
                            (Page::Home, "Home", "home"),
                            (Page::TeamVersions, "Teams", "pokeball"),
                            (Page::Replays, "Replays", "play"),
                            (Page::Sets, "Sets", "sets"),
                            (Page::Capture, "Connect", "plug"),
                            (Page::Settings, "Settings", "settings"),
                        ]
                        .into_iter()
                        .map(|(page, label, icon)| {
                            let selected = active_tab == page;
                            let hovered = self.hovered_nav == Some(page);
                            let color = rgb(if selected || hovered {
                                ui::palette::NAV_ACTIVE
                            } else {
                                ui::palette::NAV_INACTIVE
                            });
                            ui::button(label)
                                .w(px(108.))
                                .px_1()
                                .cursor_pointer()
                                .custom(button::ButtonCustomVariant::new(cx))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .text_color(color)
                                        .child(ui::glyph(icon).large().text_color(color))
                                        .child(
                                            div()
                                                .relative()
                                                .whitespace_nowrap()
                                                .child(div().font_bold().opacity(0.).child(label))
                                                .child(
                                                    div()
                                                        .absolute()
                                                        .top_0()
                                                        .left_0()
                                                        .when(selected, |v| v.font_semibold())
                                                        .when(hovered, |v| v.font_bold())
                                                        .child(label),
                                                ),
                                        ),
                                )
                                .on_hover(cx.listener(move |view, hovered, _, cx| {
                                    let previous = view.hovered_nav;
                                    if *hovered && previous != Some(page) {
                                        view.hovered_nav = Some(page);
                                        cx.notify();
                                    } else if !*hovered && previous == Some(page) {
                                        view.hovered_nav = None;
                                        cx.notify();
                                    }
                                }))
                                .on_click(
                                    cx.listener(move |view, _, _, cx| view.navigate(page, cx)),
                                )
                        }),
                    ),
            )
            .children(self.render_update_banner(cx))
            .when_some(self.options_failure.as_ref(), |view, error| {
                view.child(
                    ui::row()
                        .px_6()
                        .py_2()
                        .child(ui::error(format!(
                            "Filter choices could not update: {error}"
                        )))
                        .child(
                            ui::action("retry-filter-options", "Retry filters")
                                .icon(ui::glyph("restart"))
                                .disabled(self.options_loading)
                                .on_click(cx.listener(|v, _, _, cx| {
                                    v.refresh_options();
                                    cx.notify();
                                })),
                        ),
                )
            })
            .when_some(self.teams.record_watch_failure.as_ref(), |view, error| {
                view.child(
                    ui::row()
                        .px_6()
                        .py_2()
                        .child(ui::error(format!(
                            "Automatic library updates unavailable: {error}"
                        )))
                        .child(
                            ui::action("retry-library-updates", "Retry updates")
                                .icon(ui::glyph("restart"))
                                .disabled(self.teams.record_checking)
                                .on_click(cx.listener(|v, _, _, cx| {
                                    v.refresh_team_record_revision();
                                    cx.notify();
                                })),
                        ),
                )
            })
            .child(
                div()
                    .id("workspace-content")
                    .flex_1()
                    .min_h_0()
                    .when(
                        self.replays.selected.is_none()
                            && !matches!(
                                self.page,
                                Page::Replays | Page::TeamVersions | Page::Sets
                            ),
                        |view| view.overflow_y_scroll().track_scroll(&self.scroll),
                    )
                    .px_6()
                    .when(short, |view| view.py_2())
                    .when(!short, |view| view.py_6())
                    .child(content),
            )
    }
}

impl Workspace {
    pub(crate) fn navigate(&mut self, page: Page, cx: &mut Context<Self>) {
        self.welcome.dismissed = true;
        let returning = self.replays.selected.is_some() && page == self.return_page;
        if !returning {
            self.reports.activity_set_return = None;
        }
        if let Some(player) = &self.replays.playback {
            player.update(cx, |player, _| player.clear());
        }
        self.page = page;
        self.replays.selected = None;
        self.replays.source = None;
        self.replays.series_games.clear();
        self.replays.manual_tabs = None;
        self.replays.manual_tabs_failure = None;
        self.replays.source_epoch += 1;
        self.replays.source_loading = false;
        if page == Page::Replays {
            self.refresh_library();
            self.refresh_options();
        }
        if page == Page::TeamVersions {
            self.refresh_teams();
            self.refresh_team_record_revision();
        }
        if page == Page::Sets {
            self.refresh_sets();
            self.refresh_set_options();
        }
        if page == Page::Capture {
            self.refresh_auto_sets(false);
        }
        if page == Page::Settings {
            self.load_update_settings();
        }
        if matches!(page, Page::Home | Page::Teams) {
            self.refresh_report();
            self.refresh_options();
        }
        if page == Page::Home {
            self.refresh_recent();
            self.refresh_home();
        }
        if page == Page::TeamStatistics {
            self.refresh_team_statistics();
        }
        if page == Page::TeamComparison {
            self.refresh_team_comparison();
        }
        self.scroll.set_offset(if returning {
            self.return_scroll
        } else {
            point(px(0.), px(0.))
        });
        cx.notify();
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Page {
    Home,
    Teams,
    TeamStatistics,
    TeamComparison,
    TeamVersions,
    TeamImport,
    Replays,
    Import,
    Capture,
    Sets,
    Settings,
}
