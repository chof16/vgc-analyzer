use super::*;

impl Workspace {
    pub(crate) fn invalidate_library_row(&self, id: &str) {
        if let Some(index) = self
            .replays
            .library_groups
            .iter()
            .position(|group| group.iter().any(|battle| battle.id == id))
        {
            let top = self.replays.library_list.logical_scroll_top();
            self.replays.library_list.splice_focusable(
                index..index + 1,
                [Some(self.replays.library_row_focus[index].clone())],
            );
            self.replays.library_list.scroll_to(top);
        }
    }

    pub(crate) fn schedule_library_filter(&mut self, cx: &mut Context<Self>) {
        // Replacing this task cancels the previous typing delay, bounding pending work.
        self.replays.library_search_task = Some(cx.spawn(async move |view, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(250))
                .await;
            let _ = view.update(cx, |view, cx| view.apply_library(cx));
        }));
    }

    pub(crate) fn apply_library(&mut self, cx: &mut Context<Self>) {
        self.replays.library_search_task = None;
        let from = self
            .replays
            .saved_from
            .read(cx)
            .date()
            .start()
            .map(|date| date.format("%Y-%m-%d").to_string());
        let through = self
            .replays
            .saved_through
            .read(cx)
            .date()
            .start()
            .map(|date| date.format("%Y-%m-%d").to_string());
        if from
            .iter()
            .chain(&through)
            .any(|date| !vgc_analytics::valid_date(date))
            || matches!((&from,&through), (Some(a),Some(b)) if a > b)
        {
            self.replays.library_filter_failure = Some("Choose valid saved dates, with the end on or after the start. Showing the last valid filters.".into());
            cx.notify();
            return;
        }
        self.replays.library_filter_failure = None;
        self.replays.page_size = match ui::selected(&self.replays.page_size_choice, cx).as_str() {
            "10" => 10,
            "25" => 25,
            _ => 50,
        };
        let format = ui::selected(&self.replays.format, cx);
        let team_id = self
            .replays
            .library_team
            .read(cx)
            .selected_index(cx)
            .and_then(|i| i.row.checked_sub(1))
            .and_then(|i| self.replays.library_teams.get(i))
            .map(|t| t.id.clone());
        self.replays.library_filter = LibraryFilter {
            team_id,
            search: ui::optional(&self.replays.search, cx),
            saved_from: from,
            saved_through: through,
            format: (format != "All formats" && !format.is_empty()).then_some(format),
            series_only: ui::selected(&self.replays.library_mode, cx) == "Captured series",
        };
        self.replays.offset = 0;
        self.replays.pager.cancel();
        self.replays.library_has_more = false;
        self.replays.library_list.reset(0);
        self.replays.library_groups.clear();
        self.replays.library_epoch += 1;
        self.replays.library_loading = false;
        self.replays.expanded.clear();
        self.replays.expanded_pages.clear();
        self.refresh_library();
        cx.notify();
    }

    pub(super) fn change_page(&mut self, next: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.replays.library_loading || self.service.is_none() {
            return;
        }
        if self.replays.pager.step(
            self.replays.offset,
            self.replays.page_size,
            next,
            window,
            cx,
        ) {
            self.replays.library_epoch += 1;
            self.refresh_library();
        }
        cx.notify();
    }

    pub(crate) fn jump_library_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.replays.library_loading || self.service.is_none() {
            return;
        }
        if self
            .replays
            .pager
            .request(self.replays.offset, self.replays.page_size, window, cx)
        {
            self.replays.library_epoch += 1;
            self.refresh_library();
        }
        cx.notify();
    }

    pub(super) fn matchup(&self, battle: &BattleSummary, show_ratings: bool) -> String {
        let player = |name: Option<&str>, side: Side| {
            let name = name.unwrap_or("Unknown player");
            if !show_ratings {
                return name.to_string();
            }
            self.rated_player_name(&battle.id, name, side)
        };
        format!(
            "{} vs {}",
            player(battle.p1.as_deref(), Side::P1),
            player(battle.p2.as_deref(), Side::P2)
        )
    }

    pub(crate) fn rated_player_name(&self, id: &str, name: &str, side: Side) -> String {
        player_rating_label(name, side, self.replays.ratings.get(id))
    }

    pub(super) fn game_result(&self, battle: &BattleSummary) -> String {
        let resolved = self
            .replays
            .results
            .get(&battle.id)
            .and_then(|r| r.as_ref().ok())
            .and_then(|r| r.games.iter().find(|game| game.id == battle.id));
        let basis = resolved
            .map(|r| match r.basis {
                vgc_analytics::ResultBasis::RecordedWinner => " · Reported winner",
                vgc_analytics::ResultBasis::SeriesScore => " · From recorded series score",
                vgc_analytics::ResultBasis::Conflict => " · Conflicting evidence",
                _ => "",
            })
            .unwrap_or("");
        format!(
            "{}{basis}",
            ui::outcome(
                resolved.map(|r| &r.outcome).unwrap_or(&battle.outcome),
                battle
            )
        )
    }

    pub(super) fn series_game(&self, battle: &BattleSummary, cx: &mut Context<Self>) -> Div {
        let id = battle.id.clone();
        let number = battle.series.as_ref().map_or(1, |series| series.game);
        ui::record_card(false)
            .p_3()
            .gap_2()
            .child(
                ui::game_card_header(number, self.game_result(battle))
                    .child(self.game_notes_button(battle.id.clone(), cx))
                    .child(
                        ui::action(SharedString::from(format!("watch-{id}")), "Watch replay")
                            .icon(ui::glyph("play"))
                            .on_click(
                                cx.listener(move |view, _, _, cx| view.open_replay(id.clone(), cx)),
                            ),
                    ),
            )
            .child(self.game_details(battle, cx))
    }
}

impl Workspace {
    pub(crate) fn visible_id(&self, id: &str) -> bool {
        self.replays.selected.as_deref() == Some(id)
            || self
                .replays
                .library_groups
                .iter()
                .flatten()
                .chain(&self.reports.recent)
                .chain(&self.replays.series_games)
                .any(|b| b.id == id)
            || self.set_replay_ids().contains(id)
            || self.home_preview_ids().contains(id)
            || self.statistics_preview_ids().contains(id)
    }

    pub(crate) fn trim_evidence(&mut self) {
        let mut ids = self.set_replay_ids();
        ids.extend(
            self.replays
                .library_groups
                .iter()
                .flatten()
                .chain(&self.reports.recent)
                .chain(&self.replays.series_games)
                .map(|b| b.id.clone()),
        );
        ids.extend(self.replays.selected.iter().cloned());
        ids.extend(self.home_preview_ids());
        ids.extend(self.statistics_preview_ids());
        self.replays.observations.retain(|id, _| ids.contains(id));
        self.replays.ratings.retain(|id, _| ids.contains(id));
        self.replays.results.retain(|id, _| ids.contains(id));
    }

    pub(crate) fn invalidate_evidence(&mut self) {
        self.replays.evidence_epoch += 1;
        self.replays.observations.clear();
        self.replays.results.clear();
        self.replays.observing.clear();
        self.replays.resolving.clear();
        self.replays.ratings.clear();
        self.replays.loading_ratings.clear();
        self.reports.report_epoch += 1;
        self.reports.report_loading = false;
        if let Some(id) = self.replays.selected.clone() {
            self.observe(&id);
        }
    }

    pub(crate) fn refresh_library(&mut self) {
        let Some(service) = self.service.clone() else {
            return;
        };
        if self.replays.library_loading {
            return;
        }
        self.replays.library_loading = true;
        let (epoch, offset, page_size, filter) = (
            self.replays.library_epoch,
            self.replays.pager.offset(self.replays.offset),
            self.replays.page_size,
            self.replays.library_filter.clone(),
        );
        self.launch(async move {
            Event::Library(
                epoch,
                service
                    .grouped_library_page(offset, page_size, filter)
                    .await,
            )
        });
    }

    pub(crate) fn load_ratings(&mut self, id: &str) {
        let Some(service) = self.service.clone() else {
            return;
        };
        if self.replays.ratings.contains_key(id) || !self.replays.loading_ratings.insert(id.into())
        {
            return;
        }
        let epoch = self.replays.evidence_epoch;
        let id = id.to_string();
        // Keep only two scalar values on the UI thread. Processing/cache reads
        // use the service's bounded background gate, as expanded details do.
        self.launch(async move {
            let result = service
                .battle_observations(id.clone())
                .await
                .map(|game| ratings_from_game(&game));
            Event::Ratings(epoch, id, result)
        });
    }

    pub(crate) fn observe(&mut self, id: &str) {
        let Some(service) = self.service.clone() else {
            return;
        };
        let epoch = self.replays.evidence_epoch;
        if !self.replays.observations.contains_key(id) && self.replays.observing.insert(id.into()) {
            let id = id.to_string();
            let service = service.clone();
            self.launch(async move {
                let result = service.battle_observations(id.clone()).await;
                Event::Observations(epoch, id, result)
            });
        }
        self.resolve(id);
    }

    pub(crate) fn resolve(&mut self, id: &str) {
        let Some(service) = self.service.clone() else {
            return;
        };
        let epoch = self.replays.evidence_epoch;
        if !self.replays.results.contains_key(id) && self.replays.resolving.insert(id.into()) {
            let id = id.to_string();
            self.launch(async move {
                let result = service.battle_results(id.clone()).await;
                Event::Results(epoch, id, result)
            });
        }
    }

    pub(crate) fn open_replay(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(service) = self.service.clone() else {
            return;
        };
        if self.replays.selected.is_none() {
            self.return_page = self.page;
            self.return_scroll = self.scroll.offset();
        }
        let same_series = self.replays.series_games.iter().any(|game| game.id == id);
        if !self.replays.manual_tabs.as_ref().is_some_and(|set| {
            set.games
                .iter()
                .any(|game| game.replay_id.as_ref() == Some(&id))
        }) {
            self.replays.manual_tabs = None;
        }
        if let Some(player) = &self.replays.playback {
            player.update(cx, |player, _| player.clear());
        }
        // A newly opened game starts at its scene, including after reading
        // notes below the player in a narrow window.
        self.replays.review_scroll.set_offset(point(px(0.), px(0.)));
        self.replays.selected = Some(id.clone());
        self.replays.source = None;
        self.replays.source_failure = None;
        if !same_series {
            self.replays.series_games.clear();
        }
        self.replays.series_failure = None;
        self.replays.source_loading = true;
        self.replays.source_epoch += 1;
        let epoch = self.replays.source_epoch;
        self.load_game_notes(false, id.clone());
        self.refresh_manual_tabs();
        self.observe(&id);
        if !same_series {
            self.refresh_series();
        }
        self.launch(async move { Event::Source(epoch, service.library_source(id).await) });
        cx.notify();
    }

    pub(crate) fn refresh_series(&mut self) {
        let (Some(service), Some(id)) = (self.service.clone(), self.replays.selected.clone())
        else {
            return;
        };
        let epoch = self.replays.source_epoch;
        self.replays.series_failure = None;
        self.launch(async move { Event::Series(epoch, service.series_games(id).await) });
    }

    pub(crate) fn refresh_manual_tabs(&mut self) {
        let (Some(service), Some(id)) = (self.service.clone(), self.replays.selected.clone())
        else {
            return;
        };
        let epoch = self.replays.source_epoch;
        self.replays.manual_tabs_failure = None;
        self.launch(async move { Event::ManualTabs(epoch, service.manual_replay_tabs(id).await) });
    }
}

pub(crate) fn ratings_from_game(game: &ProcessedGame) -> [Option<u32>; 2] {
    [vgc_core::Side::P1, vgc_core::Side::P2].map(|side| {
        game.battle
            .participants
            .iter()
            .find(|player| player.side == side)
            .and_then(|player| player.rating)
    })
}

fn player_rating_label(
    name: &str,
    side: Side,
    ratings: Option<&Result<[Option<u32>; 2], AppError>>,
) -> String {
    let value = match ratings {
        Some(Ok(ratings)) => ratings[side.index()]
            .map(|n| n.to_string())
            .unwrap_or_else(|| "rating unknown".into()),
        Some(Err(_)) => "rating unavailable".into(),
        None => "rating…".into(),
    };
    format!("{name} ({value})")
}

#[cfg(test)]
mod rating_tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn preview_labels_follow_explicit_sides_and_keep_missing_loading_errors_distinct() {
        let values = Ok([Some(1420), Some(1610)]);
        assert_eq!(
            player_rating_label("Mica", Side::P2, Some(&values)),
            "Mica (1610)"
        );
        assert_eq!(
            player_rating_label("Aster", Side::P1, Some(&values)),
            "Aster (1420)"
        );
        assert_eq!(
            player_rating_label("Mica", Side::P2, Some(&Ok([Some(0), None]))),
            "Mica (rating unknown)"
        );
        assert_eq!(
            player_rating_label("Aster", Side::P1, Some(&Ok([Some(0), None]))),
            "Aster (0)"
        );
        assert_eq!(
            player_rating_label("Mica", Side::P2, None),
            "Mica (rating…)"
        );
        assert_eq!(
            player_rating_label(
                "Mica",
                Side::P2,
                Some(&Err(vgc_core::error(vgc_core::ErrorCode::Unsupported)))
            ),
            "Mica (rating unavailable)"
        );
    }
}
