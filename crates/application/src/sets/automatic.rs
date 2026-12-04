use super::contracts::CaptureSetCancellation;
use crate::*;

use std::sync::atomic::Ordering;

use vgc_core::{AutoSetSettings, AutoSetStatus, AutoSetSyncResult};

impl Application {
    pub async fn auto_set_status(&self) -> Result<AutoSetStatus, AppError> {
        self.with_manual_sets(|library| library.auto_set_status())
            .await
    }
    pub async fn configure_auto_sets(
        &self,
        settings: AutoSetSettings,
    ) -> Result<AutoSetStatus, AppError> {
        settings.validate()?;
        self.with_manual_sets(move |library| library.configure_auto_sets(&settings))
            .await
    }
    pub async fn sync_captured_sets(&self) -> Result<(AutoSetSyncResult, AutoSetStatus), AppError> {
        self.sync_captured_sets_cancellable(CaptureSetCancellation::default())
            .await
    }
    pub async fn sync_captured_sets_cancellable(
        &self,
        cancel: CaptureSetCancellation,
    ) -> Result<(AutoSetSyncResult, AutoSetStatus), AppError> {
        self.with_manual_sets(move |library| {
            let result =
                library.sync_captured_sets_cancelled(|| cancel.0.load(Ordering::SeqCst))?;
            Ok((result, library.auto_set_status()?))
        })
        .await
    }
}
