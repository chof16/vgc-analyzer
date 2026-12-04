use super::*;

pub(crate) struct State {
    pub(crate) import_url: Entity<InputState>,
    pub(crate) import_id: Option<String>,
    pub(crate) import_status: Option<ImportStatus>,
    pub(crate) preview_page: usize,
    pub(crate) import_loading: bool,
    pub(crate) import_failure: Option<String>,
}
