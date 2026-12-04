use super::*;
use crate::workspace::Event;
use vgc_core::LibraryFilter;

impl Workspace {
    pub(super) fn apply_report(&mut self, cx: &mut Context<Self>) {
        let filter = self.reports.report_fields.filter(cx);
        if filter.validate().is_err() {
            self.reports.report_failure = Some("Choose a player, exact saved format and generation. Dates must be valid YYYY-MM-DD values in increasing order.".into());
        } else {
            self.reports.report_epoch += 1;
            self.reports.report_loading = false;
            self.reports.report = None;
            self.reports.report_pages = [0; 6];
            self.reports.report_filter = Some(filter);
            self.reports.report_editing = false;
            self.reports.report_failure = None;
            self.refresh_report();
        }
        cx.notify();
    }
}

impl Workspace {
    pub(crate) fn home_preview_ids(&self) -> std::collections::HashSet<String> {
        let mut ids = std::collections::HashSet::new();
        if let Some(Ok(items)) = self.reports.home.as_ref().map(|h| &h.activity) {
            for item in items {
                match item {
                    vgc_application::HomeActivity::Game(game) => {
                        ids.insert(game.id.clone());
                    }
                    vgc_application::HomeActivity::Set(set) => {
                        if let Some(link) = set.saved.games.iter().find_map(|g| g.replay.as_ref()) {
                            ids.insert(link.canonical_id.clone());
                        }
                    }
                }
            }
        }
        ids
    }

    pub(crate) fn refresh_home(&mut self) {
        self.reports.home_epoch += 1;
        self.reports.home_dirty = true;
        self.reports.home_rating_epoch += 1;
        self.reports.home_rating_dirty = false;
        if !self.reports.home_loading {
            self.load_home();
        }
    }

    pub(crate) fn set_home_rating_options(
        &mut self,
        options: &Result<vgc_application::HomeRatingOptions, vgc_core::AppError>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let options = match options {
            Ok(options) => options,
            Err(error) => {
                self.reports.home_rating_failure = Some(error.message.clone());
                return;
            }
        };
        let previous =
            self.reports
                .home_rating_filter
                .as_ref()
                .map(|f| vgc_application::HomeRatingContext {
                    format: f.format.clone(),
                    generation: f.generation,
                });
        let selected = previous
            .as_ref()
            .and_then(|p| options.contexts.iter().position(|c| c == p))
            .unwrap_or(0);
        if self.reports.home_contexts != options.contexts {
            let labels = options
                .contexts
                .iter()
                .map(|c| format!("{} · Gen {}", c.format, c.generation))
                .collect();
            self.reports.home_contexts = options.contexts.clone();
            self.reports.home_format.update(cx, |s, cx| {
                s.set_items(labels, window, cx);
                s.set_selected_index(
                    (!options.contexts.is_empty()).then(|| IndexPath::new(selected)),
                    window,
                    cx,
                );
            });
        }
        self.reports.home_player = options.player.clone();
        let epoch = self.reports.home_rating_epoch;
        self.apply_home_format(cx);
        // Data invalidation refreshes the same selection without a scope reset.
        if self.reports.home_rating_epoch == epoch {
            self.refresh_home_rating();
        }
    }

    pub(crate) fn apply_home_format(&mut self, cx: &mut Context<Self>) {
        let context = self
            .reports
            .home_format
            .read(cx)
            .selected_index(cx)
            .and_then(|i| self.reports.home_contexts.get(i.row));
        let filter = context
            .filter(|_| !self.reports.home_player.is_empty())
            .map(|c| ReportFilter {
                player: self.reports.home_player.clone(),
                format: c.format.clone(),
                generation: c.generation,
                saved_from: None,
                saved_through: None,
                result: None,
                opponent_species: None,
                own_lead: None,
                own_back: None,
                opponent_lead: None,
                opponent_back: None,
                minimum_matchup_games: 4,
            });
        if self.reports.home_rating_filter != filter {
            self.reports.home_rating_filter = filter;
            self.reports.home_rating = None;
            self.reports.home_rating_failure = None;
            self.refresh_home_rating();
        }
        cx.notify();
    }

    pub(crate) fn refresh_home_rating(&mut self) {
        self.reports.home_rating_epoch += 1;
        self.reports.home_rating_dirty = self.reports.home_rating_filter.is_some();
        if !self.reports.home_rating_loading {
            self.load_home_rating();
        }
    }

    pub(crate) fn load_home_rating(&mut self) {
        let (Some(service), Some(filter)) = (
            self.service.clone(),
            self.reports.home_rating_filter.clone(),
        ) else {
            self.reports.home_rating_dirty = false;
            return;
        };
        self.reports.home_rating_dirty = false;
        self.reports.home_rating_loading = true;
        let epoch = self.reports.home_rating_epoch;
        self.launch(async move { Event::HomeRating(epoch, service.battle_report(filter).await) });
    }

    pub(crate) fn load_home(&mut self) {
        let Some(service) = self.service.clone() else {
            return;
        };
        self.reports.home_dirty = false;
        self.reports.home_loading = true;
        let epoch = self.reports.home_epoch;
        self.launch(async move { Event::Home(epoch, service.home_overview().await) });
    }

    pub(crate) fn refresh_recent(&mut self) {
        let Some(service) = self.service.clone() else {
            return;
        };
        if self.reports.recent_loading {
            return;
        }
        self.reports.recent_loading = true;
        self.launch(async move {
            Event::Recent(
                service
                    .library_page(0, 10, LibraryFilter::default())
                    .await
                    .map(|page| page.battles),
            )
        });
    }

    pub(crate) fn refresh_report(&mut self) {
        let (Some(service), Some(filter)) =
            (self.service.clone(), self.reports.report_filter.clone())
        else {
            return;
        };
        if self.reports.report_loading {
            return;
        }
        self.reports.report_loading = true;
        let epoch = self.reports.report_epoch;
        self.launch(async move { Event::Report(epoch, service.battle_report(filter).await) });
    }
}
