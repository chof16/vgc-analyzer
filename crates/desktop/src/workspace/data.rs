use super::*;

impl Workspace {
    pub(crate) fn refresh_options(&mut self) {
        self.options_epoch += 1;
        self.options_dirty = true;
        if !self.options_loading {
            self.load_options();
        }
    }

    pub(crate) fn load_options(&mut self) {
        let Some(service) = self.service.clone() else {
            return;
        };
        self.options_dirty = false;
        self.options_loading = true;
        let epoch = self.options_epoch;
        self.launch(async move { Event::Options(epoch, service.library_options().await) });
    }

    /// Shared notification for capture, import and changes made by another window.
    /// Refresh choices without applying filters, reopening players or touching drafts.
    pub(crate) fn refresh_saved_data(&mut self, cx: &mut Context<Self>) {
        self.invalidate_evidence();
        // A pre-save request must not suppress the next committed population.
        self.replays.library_epoch += 1;
        self.replays.library_loading = false;
        self.refresh_library();
        self.refresh_recent();
        self.refresh_home();
        if self.page == Page::TeamComparison
            || (self.replays.selected.is_some() && self.return_page == Page::TeamComparison)
        {
            self.refresh_team_comparison();
        }
        if self.page == Page::TeamStatistics
            || (self.replays.selected.is_some() && self.return_page == Page::TeamStatistics)
        {
            self.refresh_team_statistics();
        }
        self.refresh_options();
        self.refresh_report();
        self.refresh_team_records(cx);
        self.refresh_set_table_after_capture();
        self.refresh_auto_sets(false);
        self.refresh_manual_tabs();
    }
}
