use super::*;

pub(crate) struct State {
    pub(crate) home: Option<vgc_application::HomeOverview>,
    pub(crate) home_epoch: u64,
    pub(crate) home_loading: bool,
    pub(crate) home_dirty: bool,
    pub(crate) home_failure: Option<String>,
    pub(crate) activity_set_return: Option<(Page, Point<Pixels>)>,
    pub(crate) team_stats: TeamStatsState,
    pub(crate) comparison: ComparisonState,
    pub(crate) home_format: Choices,
    pub(crate) _home_format_subscription: Subscription,
    pub(crate) home_contexts: Vec<vgc_application::HomeRatingContext>,
    pub(crate) home_player: String,
    pub(crate) home_rating_filter: Option<ReportFilter>,
    pub(crate) home_rating: Option<ReportResponse>,
    pub(crate) home_rating_epoch: u64,
    pub(crate) home_rating_loading: bool,
    pub(crate) home_rating_dirty: bool,
    pub(crate) home_rating_failure: Option<String>,
    pub(crate) recent: Vec<BattleSummary>,
    pub(crate) recent_loading: bool,
    pub(crate) recent_failure: Option<String>,
    pub(crate) report_fields: Fields,
    pub(crate) report_filter: Option<ReportFilter>,
    pub(crate) report: Option<ReportResponse>,
    pub(crate) report_epoch: u64,
    pub(crate) report_loading: bool,
    pub(crate) report_failure: Option<String>,
    pub(crate) report_editing: bool,
    pub(crate) report_pages: [usize; 6],
}
pub(crate) struct Fields {
    pub(super) player: Entity<InputState>,
    pub(super) format: Choices,
    pub(super) generation: Choices,
    pub(super) result: Choices,
    pub(super) from: Entity<InputState>,
    pub(super) through: Entity<InputState>,
    pub(super) opponent: Entity<InputState>,
    pub(super) own_lead: Entity<InputState>,
    pub(super) own_back: Entity<InputState>,
    pub(super) opponent_lead: Entity<InputState>,
    pub(super) opponent_back: Entity<InputState>,
    pub(super) formats: Vec<String>,
}

impl Fields {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Workspace>) -> Self {
        Self {
            player: ui::input("Your Showdown name", 256, window, cx),
            format: ui::choices(vec![], None, window, cx),
            generation: ui::choices(
                (1..=9).map(|n| n.to_string()).collect(),
                Some(8),
                window,
                cx,
            ),
            result: ui::choices(
                ["All results", "Win", "Loss", "Draw", "Unknown"]
                    .map(String::from)
                    .to_vec(),
                Some(0),
                window,
                cx,
            ),
            from: ui::input("YYYY-MM-DD", 10, window, cx),
            through: ui::input("YYYY-MM-DD", 10, window, cx),
            opponent: ui::input("Any species", 256, window, cx),
            own_lead: ui::input("Any observed lead", 256, window, cx),
            own_back: ui::input("Any observed back", 256, window, cx),
            opponent_lead: ui::input("Any observed lead", 256, window, cx),
            opponent_back: ui::input("Any observed back", 256, window, cx),
            formats: vec![],
        }
    }
    pub(crate) fn set_formats(
        &mut self,
        mut formats: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        let selected = ui::selected(&self.format, cx);
        if !selected.is_empty() && !formats.contains(&selected) {
            formats.push(selected.clone());
        }
        if self.formats == formats {
            return;
        }
        self.formats = formats.clone();
        self.format.update(cx, |state, cx| {
            state.set_items(formats, window, cx);
            state.set_selected_value(&selected, window, cx);
        });
    }
    pub(super) fn filter(&self, cx: &App) -> ReportFilter {
        ReportFilter {
            player: ui::text(&self.player, cx),
            format: ui::selected(&self.format, cx),
            generation: ui::selected(&self.generation, cx).parse().unwrap_or(0),
            result: match ui::selected(&self.result, cx).as_str() {
                "Win" => Some(GameResult::Win),
                "Loss" => Some(GameResult::Loss),
                "Draw" => Some(GameResult::Draw),
                "Unknown" => Some(GameResult::Unknown),
                _ => None,
            },
            saved_from: ui::optional(&self.from, cx),
            saved_through: ui::optional(&self.through, cx),
            opponent_species: ui::optional(&self.opponent, cx),
            own_lead: ui::optional(&self.own_lead, cx),
            own_back: ui::optional(&self.own_back, cx),
            opponent_lead: ui::optional(&self.opponent_lead, cx),
            opponent_back: ui::optional(&self.opponent_back, cx),
            minimum_matchup_games: 4,
        }
    }
}
