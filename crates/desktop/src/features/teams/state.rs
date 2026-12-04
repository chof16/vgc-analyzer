use super::*;

pub(super) const TEAM_TEXT_ROWS: (usize, usize) = (12, 80);

pub(crate) enum Event {
    RecordRevision(Result<[i64; 7], AppError>),
    List(u64, Result<TeamPage, AppError>),
    Versions(u64, Result<Vec<TeamVersionSummary>, AppError>),
    Version(u64, Result<TeamVersion, AppError>),
    Preview(u64, Result<TeamDraft, AppError>),
    Saved(Result<TeamVersion, AppError>),
    Archived(String, Result<(), AppError>),
    Player(Result<String, AppError>),
}

pub(crate) struct State {
    pub(super) paste: Entity<InputState>,
    pub(super) raw_text: Entity<InputState>,
    pub(super) input_mode: Choices,
    pub(super) name: Entity<InputState>,
    pub(super) ruleset: Choices,
    pub(super) confirmed_player: String,
    pub(super) team_choice: Choices,
    pub(super) version_choice: Choices,
    pub(super) items: Vec<TeamSummary>,
    pub(super) rows: HashMap<String, Entity<rows::TeamRow>>,
    pub(super) record_revision: Option<[i64; 7]>,
    pub(crate) record_checking: bool,
    pub(crate) record_watch_failure: Option<String>,
    pub(super) list: ListState,
    pub(super) page_size: u32,
    pub(super) page_size_choice: Choices,
    pub(super) pager: ui::PageJump,
    pub(super) has_more: bool,
    pub(super) versions: Vec<TeamVersionSummary>,
    pub(super) team_id: Option<String>,
    pub(super) version: Option<TeamVersion>,
    pub(super) draft: Option<TeamDraft>,
    pub(super) epoch: u64,
    pub(super) list_epoch: u64,
    pub(super) browse_epoch: u64,
    pub(super) detail_epoch: u64,
    pub(super) offset: u32,
    pub(super) version_offset: u32,
    pub(super) loading: bool,
    pub(super) versions_loading: bool,
    pub(super) detail_loading: bool,
    pub(super) busy: bool,
    pub(super) saving: bool,
    pub(super) archiving: bool,
    pub(super) archive_target: Option<(String, String)>,
    pub(super) archive_failure: Option<String>,
    pub(super) cancel: TeamCancellation,
    pub(super) failure: Option<String>,
    pub(super) notice: Option<String>,
    pub(super) review_open: bool,
    pub(super) _subscriptions: Vec<Subscription>,
}

pub(super) struct SheetView {
    pub(super) preview: TeamPreview,
}

impl State {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Workspace>) -> Self {
        let paste = ui::input("", 2048, window, cx);
        let ruleset = ui::choices(
            vec!["Scarlet / Violet".into(), "Pokémon Champions".into()],
            Some(1),
            window,
            cx,
        );
        let raw_text =
            cx.new(|cx| InputState::new(window, cx).auto_grow(TEAM_TEXT_ROWS.0, TEAM_TEXT_ROWS.1));
        let input_mode = ui::choices(
            vec!["Link".into(), "Paste text".into()],
            Some(0),
            window,
            cx,
        );
        let name = ui::input("", 128, window, cx);
        let team_choice = ui::choices(vec!["New team".into()], Some(0), window, cx);
        let version_choice = ui::choices(vec![], None, window, cx);
        let page_size_choice = ui::choices(
            vec!["10".into(), "25".into(), "50".into()],
            Some(2),
            window,
            cx,
        );
        let subscriptions = vec![
            cx.subscribe(&raw_text, |v, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    v.invalidate_team_preview();
                    cx.notify();
                }
            }),
            cx.subscribe(&input_mode, |v, _, _: &SelectEvent<Vec<String>>, cx| {
                v.invalidate_team_preview();
                cx.notify();
            }),
            cx.subscribe(
                &page_size_choice,
                |v, _, _: &SelectEvent<Vec<String>>, cx| {
                    v.teams.page_size = match ui::selected(&v.teams.page_size_choice, cx).as_str() {
                        "10" => 10,
                        "25" => 25,
                        _ => 50,
                    };
                    v.teams.offset = 0;
                    v.teams.pager.cancel();
                    v.refresh_teams();
                    cx.notify();
                },
            ),
            cx.subscribe(&paste, |v, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    v.invalidate_team_preview();
                    cx.notify();
                }
            }),
            cx.subscribe(&ruleset, |v, _, _: &SelectEvent<Vec<String>>, cx| {
                v.invalidate_team_preview();
                cx.notify();
            }),
            cx.subscribe(&name, |_, _, _: &InputEvent, cx| cx.notify()),
            cx.subscribe(&team_choice, |v, _, _: &SelectEvent<Vec<String>>, cx| {
                v.select_team(cx)
            }),
            cx.subscribe(&version_choice, |v, _, _: &SelectEvent<Vec<String>>, cx| {
                v.select_team_version(cx)
            }),
        ];
        Self {
            paste,
            raw_text,
            input_mode,
            name,
            ruleset,
            confirmed_player: String::new(),
            team_choice,
            version_choice,
            items: vec![],
            rows: HashMap::new(),
            record_revision: None,
            record_checking: false,
            record_watch_failure: None,
            list: ListState::new(0, ListAlignment::Top, px(200.)),
            page_size: 50,
            page_size_choice,
            pager: ui::PageJump::new(window, cx, Workspace::jump_team_page),
            has_more: false,
            versions: vec![],
            team_id: None,
            version: None,
            draft: None,
            epoch: 0,
            list_epoch: 0,
            browse_epoch: 0,
            detail_epoch: 0,
            offset: 0,
            version_offset: 0,
            loading: false,
            versions_loading: false,
            detail_loading: false,
            busy: false,
            saving: false,
            archiving: false,
            archive_target: None,
            archive_failure: None,
            cancel: TeamCancellation::default(),
            failure: None,
            notice: None,
            review_open: false,
            _subscriptions: subscriptions,
        }
    }
}

#[cfg(test)]
#[path = "state_tests.rs"]
mod tests;
