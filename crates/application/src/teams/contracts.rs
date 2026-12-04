use crate::{AppError, ErrorCode, error};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use vgc_core::{TeamPreview, TeamSource};

#[derive(Clone, Default)]
pub struct TeamCancellation(pub(super) Arc<AtomicBool>);

impl TeamCancellation {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }
    pub(super) fn check(&self) -> Result<(), AppError> {
        if self.0.load(Ordering::SeqCst) {
            Err(error(ErrorCode::Cancelled))
        } else {
            Ok(())
        }
    }
}

/// Only these services construct drafts. Saving reparses the retained bytes;
/// callers cannot manufacture provider provenance or bypass the parser.
#[derive(Clone)]
pub struct TeamDraft {
    pub(super) preview: TeamPreview,
    pub(super) source: TeamSource,
    pub(super) note: Option<&'static str>,
    pub(super) suggested_name: String,
}

impl TeamDraft {
    pub fn preview(&self) -> &TeamPreview {
        &self.preview
    }
    pub fn suggested_name(&self) -> &str {
        &self.suggested_name
    }
}
