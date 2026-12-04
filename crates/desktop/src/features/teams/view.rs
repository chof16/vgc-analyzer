use super::*;

pub(super) fn team_label(t: &TeamSummary) -> String {
    format!("{} · {} versions · {}", t.name, t.versions, &t.id[..8])
}

pub(super) fn version_label(v: &TeamVersionSummary) -> String {
    format!("Version {} · {}", v.number, ui::saved_at(&v.created_at))
}

pub(super) fn version_roster(version: &TeamVersion) -> Vec<String> {
    version
        .preview
        .members
        .iter()
        .map(|member| {
            member
                .species
                .as_ref()
                .map(|s| s.name.as_ref().unwrap_or(&s.submitted).clone())
                .unwrap_or_else(|| "Unresolved species".into())
        })
        .collect()
}

pub(super) const SHEET_PADDING: f32 = 24.;
pub(super) const SHEET_HORIZONTAL_INSETS: f32 = 2. * (SHEET_PADDING + 1.);
const CARD_GAP: f32 = 12.;
const MIN_CARD_WIDTH: f32 = 368.;
const MAX_CARD_WIDTH: f32 = 432.;

pub(super) fn sheet_layout(window: &Window, members: usize) -> (Pixels, u16) {
    let available = f32::from(window.viewport_size().width) - 2. * SHEET_PADDING;
    let columns = ((available - SHEET_HORIZONTAL_INSETS + CARD_GAP) / (MIN_CARD_WIDTH + CARD_GAP))
        .floor() as usize;
    let columns = columns.clamp(1, members.clamp(1, 3)) as u16;
    let preferred = MAX_CARD_WIDTH * f32::from(columns)
        + CARD_GAP * f32::from(columns - 1)
        + SHEET_HORIZONTAL_INSETS;
    (px(available.min(preferred)), columns)
}

fn stat_table(member: &vgc_core::SubmittedMember, champions: bool) -> Div {
    let mut table = div()
        .w_full()
        .min_w_0()
        .mt_auto()
        .pt_2()
        .border_t_1()
        .border_color(rgb(ui::palette::BORDER_SOFT))
        .grid()
        .grid_cols(7)
        .gap_y_1()
        .text_size(px(15.))
        .text_center()
        .child(div())
        .children(["HP", "Atk", "Def", "SpA", "SpD", "Spe"].map(ui::muted));
    let training = if champions {
        ("SP", member.stat_points, Some(0))
    } else {
        ("EVs", member.evs, Some(0))
    };
    let ivs =
        (champions || member.ivs.is_some()).then_some(("IVs", member.ivs, champions.then_some(31)));
    for (label, spread, fallback) in [Some(training), ivs].into_iter().flatten() {
        table = table
            .child(div().text_left().font_semibold().child(label))
            .children(spread.unwrap_or([None; 6]).into_iter().map(|value| {
                div().child(
                    value
                        .or(fallback)
                        .map(|n| n.to_string())
                        .unwrap_or_else(|| "—".into()),
                )
            }));
    }
    table
}

fn render_preview(preview: &TeamPreview, columns: u16) -> Div {
    let mut roster = div()
        .w_full()
        .min_w_0()
        .grid()
        .grid_cols(columns)
        .gap(px(CARD_GAP));
    let champions = preview.ruleset == TeamRuleset::Champions;
    for member in &preview.members {
        let species = member
            .species
            .as_ref()
            .map(|s| s.name.as_ref().unwrap_or(&s.submitted).clone())
            .unwrap_or_else(|| "Unresolved species".into());
        let mut attributes = Vec::new();
        if let Some(nick) = &member.nickname {
            attributes.push(format!("Nickname: {nick}"));
        }
        if let Some(gender) = &member.gender {
            attributes.push(format!("Gender: {gender}"));
        }
        if let Some(ability) = &member.ability {
            attributes.push(format!("Ability: {ability}"));
        }
        if let Some(nature) = &member.nature {
            attributes.push(format!("{nature} Nature"));
        }
        if let Some(level) = member.level.or(champions.then_some(50)) {
            attributes.push(format!("Lv. {level}"));
        }
        let mut card = div()
            .w_full()
            .min_w_0()
            .p_4()
            .border_1()
            .border_color(rgb(ui::palette::BORDER))
            .rounded_lg()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .text_size(px(19.))
                                    .font_semibold()
                                    .child(species.clone()),
                            )
                            .when_some(member.item.as_ref(), |header, item| {
                                header.child(ui::muted(format!("@ {item}")))
                            }),
                    )
                    .child(crate::assets::pokemon(
                        &crate::assets::species_sprite(&species),
                        56.,
                    )),
            )
            .when(!attributes.is_empty(), |card| {
                card.child(ui::muted(attributes.join(" · ")))
            })
            .when(!member.moves.is_empty(), |card| {
                card.child(
                    div()
                        .w_full()
                        .grid()
                        .grid_cols(2)
                        .gap_x_3()
                        .gap_y_1()
                        .children(
                            member
                                .moves
                                .iter()
                                .map(|name| div().min_w_0().child(name.clone())),
                        ),
                )
            })
            .child(stat_table(member, champions));
        card = card.children(
            member
                .extra
                .iter()
                .map(|(key, value)| div().child(format!("{key}: {value}"))),
        );
        roster = roster.child(card);
    }
    let mut view = div()
        .w_full()
        .min_w_0()
        .flex_none()
        .flex()
        .flex_col()
        .gap_3()
        .child(roster);
    for d in preview.diagnostics.iter().filter(|d| d.blocking) {
        view = view.child(ui::error(if d.line == 0 {
            d.message.clone()
        } else {
            format!("Line {}: {}", d.line, d.message)
        }));
    }
    view
}

impl Render for SheetView {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let (_, columns) = sheet_layout(window, self.preview.members.len());
        render_preview(&self.preview, columns)
    }
}

impl Workspace {
    pub(super) fn render_team_row(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(team) = self.teams.items.get(index).cloned() else {
            return div().into_any_element();
        };
        if !self.teams.rows.contains_key(&team.id) {
            let Some(service) = self.service.clone() else {
                return div().into_any_element();
            };
            let workspace = cx.entity().downgrade();
            let runtime = self.runtime.clone();
            let id = team.id.clone();
            let row =
                cx.new(|cx| rows::TeamRow::new(team, workspace, service, runtime, window, cx));
            self.teams.rows.insert(id, row);
        }
        div()
            .w(ui::content_width(window))
            .min_w_0()
            .pb_3()
            .when(index == 0, |row| {
                row.child(ui::muted(
                    "Records include all versions and formats. A unique six-Pokémon roster match identifies only the team.",
                ).pb_2())
            })
            .child(self.teams.rows[&self.teams.items[index].id].clone())
            .into_any_element()
    }

    pub(crate) fn render_teams(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let t = &self.teams;
        let compact = f32::from(window.viewport_size().width) < 900.
            || f32::from(window.viewport_size().height) < 600.;
        let mut header = ui::panel().gap_3().flex_shrink_0().child(
            ui::row()
                .when(!compact, |row| {
                    row.child(div().w(px(220.)).child(ui::select(
                        "Game",
                        &t.ruleset,
                        "Choose game",
                    )))
                    .child(ui::field(
                        "Poképaste, VRPastes or Showdown team link",
                        &t.paste,
                    ))
                })
                .child(
                    crate::ui::button("import-team")
                        .large()
                        .icon(ui::glyph("import"))
                        .label("Import team")
                        .primary()
                        .disabled(t.loading || t.busy || t.saving || t.archiving)
                        .on_click(cx.listener(move |v, _, window, cx| {
                            v.teams.input_mode.update(cx, |s, cx| {
                                s.set_selected_index(Some(IndexPath::new(0)), window, cx)
                            });
                            if compact {
                                v.begin_team_import(None, window, cx);
                            } else if v.prepare_team_import(None, window, cx) {
                                v.preview_team(cx);
                            }
                        })),
                )
                .child(
                    ui::action("import-team-text", "Paste team text")
                        .icon(ui::glyph("notes"))
                        .disabled(t.loading || t.busy || t.saving || t.archiving)
                        .on_click(cx.listener(|v, _, window, cx| {
                            v.teams.input_mode.update(cx, |s, cx| {
                                s.set_selected_index(Some(IndexPath::new(1)), window, cx)
                            });
                            v.begin_team_import(None, window, cx);
                        })),
                ),
        );
        if t.busy {
            header = header.child(
                ui::row().child(ui::muted("Checking team…")).child(
                    ui::action("cancel-team-import", "Cancel")
                        .icon(ui::glyph("close"))
                        .on_click(cx.listener(|v, _, _, cx| {
                            v.invalidate_team_preview();
                            cx.notify();
                        })),
                ),
            );
        }
        if let Some(notice) = &t.notice {
            header = header.child(ui::muted(notice.clone()));
        }
        if let Some(error) = &t.failure {
            header = header.child(ui::error(error.clone()));
        }
        if t.loading {
            header = header.child(ui::muted("Opening saved teams…"));
        }
        if t.items.is_empty() && !t.loading && t.failure.is_none() {
            header = header.child(ui::muted("No saved teams on this page."));
        }
        let entity = cx.entity();
        let footer = ui::pagination(
            "Teams per page",
            &t.page_size_choice,
            ui::action("previous-teams", "Previous")
                .icon(IconName::ChevronLeft)
                .tooltip("Previous page")
                .disabled(t.offset == 0 || t.loading || t.saving || t.archiving)
                .on_click(cx.listener(|v, _, window, cx| v.change_team_page(false, window, cx))),
            t.pager.control(
                ui::action("go-team-page", "Go")
                    .on_click(cx.listener(|v, _, window, cx| v.jump_team_page(window, cx))),
                t.loading || t.saving || t.archiving,
            ),
            ui::action("next-teams", "Next")
                .icon(IconName::ChevronRight)
                .tooltip("Next page")
                .disabled(
                    !t.has_more
                        || t.loading
                        || t.saving
                        || t.archiving
                        || t.offset + t.page_size > 1_000_000,
                )
                .on_click(cx.listener(|v, _, window, cx| v.change_team_page(true, window, cx))),
            ui::quantity(t.items.len(), "team", "teams"),
        );
        div()
            .w(ui::content_width(window))
            .h_full()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .gap_3()
            .child(header)
            .child(
                list(t.list.clone(), move |index, window, cx| {
                    entity.update(cx, |v, cx| v.render_team_row(index, window, cx))
                })
                .flex_1()
                .min_h_0()
                .w_full(),
            )
            .child(footer)
    }

    pub(crate) fn render_team_import(&self, cx: &mut Context<Self>) -> Div {
        let t = &self.teams;
        let title = match &t.team_id {
            Some(id) => t
                .items
                .iter()
                .find(|team| &team.id == id)
                .map(|team| format!("New version of {}", team.name))
                .unwrap_or_else(|| "Import next version".into()),
            None => "Import a team".into(),
        };
        let mut page = ui::panel()
            .child(
                ui::back("back-to-teams", "Back to Teams")
                    .disabled(t.saving)
                    .on_click(cx.listener(|v, _, _, cx| {
                        v.invalidate_team_preview();
                        v.navigate(Page::TeamVersions, cx);
                    })),
            )
            .child(ui::section(title));
        if t.team_id.is_none() {
            page = page.child(ui::field("New team name", &t.name));
        }
        page = page.child(
            ui::row()
                .child(ui::select("Game", &t.ruleset, "Choose game"))
                .child(ui::select("Import from", &t.input_mode, "Choose input")),
        );
        if ui::selected(&t.input_mode, cx) == "Paste text" {
            page = page
                .child(ui::muted(
                    "Poképaste or Showdown export (up to 6 Pokémon, 256 KiB)",
                ))
                .child(
                    gpui_component::input::Input::new(&t.raw_text)
                        .large()
                        .w_full()
                        .disabled(t.busy || t.saving || t.archiving),
                );
        } else {
            page = page.child(ui::field(
                "Poképaste, VRPastes or Showdown team link",
                &t.paste,
            ));
        }
        page = page.child(
            ui::row().child(
                crate::ui::button("team-paste-preview")
                    .large()
                    .icon(ui::glyph("import"))
                    .label("Preview team")
                    .primary()
                    .disabled(t.busy || t.saving || t.archiving)
                    .on_click(cx.listener(|v, _, _, cx| v.preview_team(cx))),
            ),
        );
        if t.busy {
            page = page.child(
                ui::row().child(ui::muted("Checking team…")).child(
                    ui::action("team-cancel", "Cancel")
                        .icon(ui::glyph("close"))
                        .on_click(cx.listener(|v, _, _, cx| {
                            v.invalidate_team_preview();
                            v.teams.notice = Some("Import cancelled.".into());
                            cx.notify();
                        })),
                ),
            );
        }
        if t.draft.is_some() {
            page = page.child(
                ui::action("reopen-team-preview", "Review team sheet")
                    .icon(ui::glyph("eye"))
                    .on_click(cx.listener(|v, _, window, cx| v.open_team_review(true, window, cx))),
            );
        }
        if let Some(failure) = &t.failure {
            page = page.child(ui::error(failure.clone())).child(
                ui::action("teams-retry", "Reload saved teams")
                    .icon(ui::glyph("restart"))
                    .on_click(cx.listener(|v, _, _, cx| {
                        v.teams.failure = None;
                        v.refresh_teams();
                        v.refresh_team_versions();
                        cx.notify();
                    })),
            );
        }
        if let Some(notice) = &t.notice {
            page = page.child(ui::muted(notice.clone()));
        }
        page
    }
}
