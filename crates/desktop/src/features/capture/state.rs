use super::*;

pub(crate) struct State {
    pub(crate) overview: Option<CaptureOverview>,
    pub(crate) capture_loading: bool,
    pub(crate) capture_mutating: bool,
    pub(crate) capture_failure: StatusFailure,
    pub(crate) copied_pairing_code: Option<String>,
    pub(crate) auto_sets: AutoSets,
    pub(crate) advanced: bool,
}
pub(crate) struct AutoSets {
    pub(super) player: Entity<InputState>,
    pub(super) enabled: Choices,
    pub(crate) status: Option<AutoSetStatus>,
    pub(super) loading: bool,
    pub(super) busy: bool,
    pub(super) epoch: u64,
    pub(super) draft_revision: u32,
    pub(super) failure: Option<String>,
    pub(super) notice: Option<String>,
    pub(super) cancel: Option<vgc_application::CaptureSetCancellation>,
}

impl AutoSets {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Workspace>) -> Self {
        Self {
            player: ui::input("", 128, window, cx),
            enabled: ui::choices(vec!["Enabled".into(), "Paused".into()], Some(0), window, cx),
            status: None,
            loading: false,
            busy: false,
            epoch: 0,
            draft_revision: 0,
            failure: None,
            notice: None,
            cancel: None,
        }
    }
}

pub(crate) struct AutoEvent(
    pub u64,
    pub bool,
    pub Result<(AutoSetStatus, Option<AutoSetSyncResult>), AppError>,
);
