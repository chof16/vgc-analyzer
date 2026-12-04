use super::*;

pub(crate) enum SetChange {
    Edit,
    AttachReplay,
    DetachReplay,
}

pub(crate) enum Event {
    List(u64, Result<ManualSetListing, AppError>),
    Detail(u64, Result<ManualSetView, AppError>),
    Saved(u64, SetChange, Result<ManualSetView, AppError>),
    Replays(u64, Result<LibraryPage, AppError>),
    Teams(u64, Result<TeamPage, AppError>),
    Versions(u64, Result<Vec<TeamVersionSummary>, AppError>),
    Options(u64, Result<ManualSetOptions, AppError>),
}

pub(super) struct SetFields {
    pub(super) event: Entity<InputState>,
    pub(super) stage: Entity<InputState>,
    pub(super) round: Entity<InputState>,
    pub(super) opponent: Entity<InputState>,
    pub(super) format: Choices,
    pub(super) generation: Choices,
    pub(super) date: Entity<InputState>,
    pub(super) best_of: Entity<InputState>,
    pub(super) result: Choices,
    pub(super) notes: Entity<InputState>,
}

impl SetFields {
    pub(super) fn new(window: &mut Window, cx: &mut Context<Workspace>) -> Self {
        Self {
            event: ui::input("", 256, window, cx),
            stage: ui::input("Swiss, top cut…", 256, window, cx),
            round: ui::input("", 256, window, cx),
            opponent: ui::input("", 256, window, cx),
            format: ui::choices(
                std::iter::once("Unknown".into())
                    .chain(vgc_core::MANUAL_SET_FORMATS.iter().map(|s| s.to_string()))
                    .collect(),
                Some(0),
                window,
                cx,
            ),
            generation: ui::choices(vec!["Unknown".into(), "Gen 9".into()], Some(0), window, cx),
            date: ui::input("YYYY-MM-DD", 10, window, cx),
            best_of: ui::input("", 2, window, cx),
            result: ui::choices(
                RESULTS.iter().map(|r| r.label().into()).collect(),
                Some(0),
                window,
                cx,
            ),
            notes: ui::notes_input("Notes for the whole set…", window, cx),
        }
    }
    pub(super) fn load(
        &self,
        value: &SetDetails,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        for (input, text) in [
            (&self.event, value.event.clone().unwrap_or_default()),
            (&self.stage, value.stage.clone().unwrap_or_default()),
            (&self.round, value.round.clone().unwrap_or_default()),
            (&self.opponent, value.opponent.clone().unwrap_or_default()),
            (&self.date, value.played_date.clone().unwrap_or_default()),
            (&self.best_of, value.best_of.to_string()),
            (&self.notes, value.notes.clone()),
        ] {
            input.update(cx, |s, cx| s.set_value(text, window, cx));
        }
        let mut formats: Vec<String> = std::iter::once("Unknown".into())
            .chain(vgc_core::MANUAL_SET_FORMATS.iter().map(|s| s.to_string()))
            .collect();
        if let Some(format) = &value.format {
            if !formats.contains(format) {
                formats.push(format.clone());
            }
        }
        self.format.update(cx, |s, cx| {
            s.set_items(formats, window, cx);
            s.set_selected_value(
                &value.format.clone().unwrap_or("Unknown".into()),
                window,
                cx,
            );
        });
        self.generation.update(cx, |s, cx| {
            let mut choices = vec!["Unknown".into(), "Gen 9".into()];
            let selected = value
                .generation
                .map(|g| format!("Gen {g}"))
                .unwrap_or_else(|| "Unknown".into());
            if !choices.contains(&selected) {
                choices.push(selected.clone());
            }
            s.set_items(choices, window, cx);
            s.set_selected_value(&selected, window, cx);
        });
        self.result.update(cx, |s, cx| {
            s.set_selected_value(&value.reported.label().to_string(), window, cx)
        });
    }
    pub(super) fn value(&self, cx: &App) -> Result<SetDetails, String> {
        let best_of = ui::text(&self.best_of, cx)
            .parse()
            .map_err(|_| "Enter a best-of from 1 to 99.")?;
        let generation = ui::selected(&self.generation, cx)
            .strip_prefix("Gen ")
            .map(|g| g.parse::<u8>())
            .transpose()
            .map_err(|_| "Choose a generation or Unknown.")?;
        let format = ui::selected(&self.format, cx);
        let value = SetDetails {
            event: ui::optional(&self.event, cx),
            stage: ui::optional(&self.stage, cx),
            round: ui::optional(&self.round, cx),
            opponent: ui::optional(&self.opponent, cx),
            format: (!format.is_empty() && format != "Unknown").then_some(format),
            generation,
            played_date: ui::optional(&self.date, cx),
            best_of,
            reported: selected_result(&self.result, cx),
            notes: self.notes.read(cx).value().to_string(),
        };
        value.validate().map_err(|e| e.message)?;
        Ok(value)
    }
    pub(super) fn render(&self) -> Div {
        ui::panel()
            .child(
                ui::row()
                    .child(ui::field("Event", &self.event))
                    .child(ui::field("Stage", &self.stage))
                    .child(ui::field("Round", &self.round)),
            )
            .child(
                ui::row()
                    .child(ui::field("Opponent", &self.opponent))
                    .child(ui::field("Best-of (1–99)", &self.best_of))
                    .child(ui::select("Your reported result", &self.result, "Unknown")),
            )
            .child(
                ui::row()
                    .child(ui::field("Date played", &self.date))
                    .child(ui::select("Format", &self.format, "Unknown"))
                    .child(ui::select("Generation", &self.generation, "Unknown")),
            )
            .child(ui::muted(
                "Leave unknown dates and event details blank. A bye has no games. Add set notes after saving.",
            ))
    }
}

pub(crate) struct State {
    pub(super) filter: ManualSetFilter,
    pub(super) filter_teams: Choices,
    pub(super) formats: Choices,
    pub(super) tournaments: Choices,
    pub(super) filter_options: Option<ManualSetOptions>,
    pub(super) options_epoch: u64,
    pub(super) options_loading: bool,
    pub(super) options_dirty: bool,
    pub(super) options_failure: Option<String>,
    pub(super) from: Entity<DatePickerState>,
    pub(super) through: Entity<DatePickerState>,
    pub(super) page_size: Choices,
    pub(super) pager: ui::PageJump,
    pub(super) per_page: u32,
    pub(super) filter_failure: Option<String>,
    pub(super) table_list: ListState,
    pub(super) row_focus: Vec<FocusHandle>,
    pub(super) expanded: Option<String>,
    pub(super) expanded_page: usize,
    pub(super) detail_pages: [usize; 2],
    pub(super) fields: SetFields,
    pub(super) number: Entity<InputState>,
    pub(super) game_result: Choices,
    pub(super) game_date: Entity<InputState>,
    pub(super) game_notes: Entity<InputState>,
    pub(super) selected: Option<ManualSetView>,
    pub(super) items: Vec<ManualSetView>,
    pub(super) offset: u32,
    pub(super) has_more: bool,
    pub(super) epoch: u64,
    pub(super) detail_epoch: u64,
    pub(super) picker_epoch: u64,
    pub(super) loading: bool,
    pub(super) detail_loading: bool,
    pub(super) busy: bool,
    pub(super) failure: Option<String>,
    pub(super) notice: Option<String>,
    pub(super) filters_open: bool,
    pub(super) editing: bool,
    pub(super) draft_id: Option<String>,
    pub(super) game_id: Option<String>,
    pub(super) game_editing: bool,
    pub(super) replay_target: Option<String>,
    pub(super) replay_search: Entity<InputState>,
    pub(super) replay_filter: LibraryFilter,
    pub(super) replays: Vec<BattleSummary>,
    pub(super) replay_offset: u32,
    pub(super) replay_more: bool,
    pub(super) replay_loading: bool,
    pub(super) chosen_replay: Option<String>,
    pub(super) side: Choices,
    pub(super) picker_failure: Option<String>,
    pub(super) team_choice: Choices,
    pub(super) version_choice: Choices,
    pub(super) team_items: Vec<vgc_core::TeamSummary>,
    pub(super) versions: Vec<TeamVersionSummary>,
    pub(super) team_offset: u32,
    pub(super) team_more: bool,
    pub(super) version_offset: u32,
    pub(super) team_loading: bool,
    pub(super) version_loading: bool,
    pub(super) team_epoch: u64,
    pub(super) version_epoch: u64,
    pub(super) retained_version: Option<String>,
    pub(super) _subscriptions: Vec<Subscription>,
}

impl State {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Workspace>) -> Self {
        let team_choice = ui::choices(
            vec!["Keep current / unspecified".into()],
            Some(0),
            window,
            cx,
        );
        let filter_teams = ui::choices(vec!["All teams".into()], Some(0), window, cx);
        let formats = ui::choices(vec!["All formats".into()], Some(0), window, cx);
        let tournaments = ui::choices(vec!["All tournaments".into()], Some(0), window, cx);
        let from = cx.new(|cx| DatePickerState::new(window, cx).date_format("%-d %b %Y"));
        let through = cx.new(|cx| DatePickerState::new(window, cx).date_format("%-d %b %Y"));
        let page_size = ui::choices(
            vec!["10".into(), "25".into(), "50".into()],
            Some(0),
            window,
            cx,
        );
        let subscriptions = vec![
            cx.subscribe(&formats, |v, _, _: &SelectEvent<Vec<String>>, cx| {
                v.apply_set_filters(cx)
            }),
            cx.subscribe(&team_choice, |v, _, _: &SelectEvent<Vec<String>>, cx| {
                v.choose_set_team(cx)
            }),
            cx.subscribe(&filter_teams, |v, _, _: &SelectEvent<Vec<String>>, cx| {
                v.apply_set_filters(cx)
            }),
            cx.subscribe(&tournaments, |v, _, _: &SelectEvent<Vec<String>>, cx| {
                v.apply_set_filters(cx)
            }),
            cx.subscribe(&from, |v, _, _: &DatePickerEvent, cx| {
                v.apply_set_filters(cx)
            }),
            cx.subscribe(&through, |v, _, _: &DatePickerEvent, cx| {
                v.apply_set_filters(cx)
            }),
            cx.subscribe(&page_size, |v, _, _: &SelectEvent<Vec<String>>, cx| {
                v.apply_set_filters(cx)
            }),
        ];
        Self {
            filter: ManualSetFilter::default(),
            filter_teams,
            formats,
            tournaments,
            filter_options: None,
            options_epoch: 0,
            options_loading: false,
            options_dirty: false,
            options_failure: None,
            from,
            through,
            page_size,
            pager: ui::PageJump::new(window, cx, Workspace::jump_set_page),
            per_page: 10,
            filter_failure: None,
            table_list: ListState::new(0, ListAlignment::Top, px(200.)),
            row_focus: vec![],
            expanded: None,
            expanded_page: 0,
            detail_pages: [0; 2],
            fields: SetFields::new(window, cx),
            number: ui::input("", 2, window, cx),
            game_result: ui::choices(
                RESULTS
                    .iter()
                    .filter(|r| **r != R::Bye)
                    .map(|r| r.label().into())
                    .collect(),
                Some(0),
                window,
                cx,
            ),
            game_date: ui::input("YYYY-MM-DD", 10, window, cx),
            game_notes: ui::notes_input("", window, cx),
            selected: None,
            items: vec![],
            offset: 0,
            has_more: false,
            epoch: 0,
            detail_epoch: 0,
            picker_epoch: 0,
            loading: false,
            detail_loading: false,
            busy: false,
            failure: None,
            notice: None,
            filters_open: false,
            editing: false,
            draft_id: None,
            game_id: None,
            game_editing: false,
            replay_target: None,
            replay_search: ui::input("", 128, window, cx),
            replay_filter: LibraryFilter::default(),
            replays: vec![],
            replay_offset: 0,
            replay_more: false,
            replay_loading: false,
            chosen_replay: None,
            side: ui::choices(vec![], None, window, cx),
            picker_failure: None,
            team_choice,
            version_choice: ui::choices(vec![], None, window, cx),
            team_items: vec![],
            versions: vec![],
            team_offset: 0,
            team_more: false,
            version_offset: 0,
            team_loading: false,
            version_loading: false,
            team_epoch: 0,
            version_epoch: 0,
            retained_version: None,
            _subscriptions: subscriptions,
        }
    }
}
