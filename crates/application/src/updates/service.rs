use super::{client, contracts::*, policy};
use crate::*;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Default)]
pub(crate) struct UpdateState {
    installing: AtomicBool,
    installed: AtomicBool,
}

fn manual_only() -> AppError {
    AppError {
        code: ErrorCode::Unsupported,
        message: "This copy of VGC Analyzer updates by download. Open the release page to get the new version.".into(),
    }
}

impl Application {
    pub async fn update_settings(&self, isolated: bool) -> Result<UpdateSettings, AppError> {
        let db = self.jobs.db.clone();
        blocking(move || {
            let preferences = Library::open(&db)?.update_preferences()?;
            Ok(UpdateSettings {
                current_version: policy::CURRENT_VERSION,
                auto_check: preferences.auto_check,
                check_due: policy::check_due(&preferences),
                skipped_version: preferences.skipped_version,
                install: policy::current_install_mode(isolated),
            })
        })
        .await
    }

    pub async fn set_update_auto_check(&self, enabled: bool) -> Result<(), AppError> {
        let db = self.jobs.db.clone();
        blocking(move || Library::open(&db)?.set_update_auto_check(enabled)).await
    }

    pub async fn skip_update_version(&self, version: String) -> Result<(), AppError> {
        if !policy::valid_version(&version) {
            return Err(error(ErrorCode::InvalidInput));
        }
        let db = self.jobs.db.clone();
        blocking(move || Library::open(&db)?.skip_update_version(Some(&version))).await
    }

    pub async fn check_for_update(&self, automatic: bool) -> Result<UpdateCheck, AppError> {
        let db = self.jobs.db.clone();
        blocking(move || {
            let library = Library::open(&db)?;
            let preferences = library.update_preferences()?;
            if automatic && !policy::check_due(&preferences) {
                return Ok(UpdateCheck::NotDue);
            }
            library.record_update_check()?;
            drop(library);
            let latest = client::latest_release()?;
            if !latest.installable || !policy::is_newer(&latest.version) {
                return Ok(UpdateCheck::UpToDate);
            }
            Ok(UpdateCheck::Available(AvailableUpdate {
                release_page: policy::release_page(&latest.version),
                skipped: preferences.skipped_version.as_deref() == Some(latest.version.as_str()),
                version: latest.version,
            }))
        })
        .await
    }

    pub async fn install_update(
        &self,
        version: String,
        isolated: bool,
        progress: Arc<UpdateProgress>,
    ) -> Result<String, AppError> {
        if policy::current_install_mode(isolated) != InstallMode::InPlace {
            return Err(manual_only());
        }
        let version = policy::requested_version(&version)?;
        if self.updates.installing.swap(true, Ordering::SeqCst) {
            return Err(AppError {
                code: ErrorCode::Busy,
                message: "An update is already being installed.".into(),
            });
        }
        let installed = blocking(move || client::install(&version, progress)).await;
        if installed.is_ok() {
            self.updates.installed.store(true, Ordering::SeqCst);
        }
        self.updates.installing.store(false, Ordering::SeqCst);
        installed
    }

    pub async fn restart_into_update(&self) -> Result<(), AppError> {
        if !self.updates.installed.load(Ordering::SeqCst) {
            return Err(AppError {
                code: ErrorCode::InvalidInput,
                message: "No update has been installed yet.".into(),
            });
        }
        if self.jobs.busy() {
            return Err(AppError {
                code: ErrorCode::Busy,
                message: "Finish or cancel the replay import, then restart.".into(),
            });
        }
        let _processing = self
            .processing
            .clone()
            .acquire_owned()
            .await
            .map_err(|_| error(ErrorCode::Busy))?;
        self.capture.stop();
        blocking(|| match self_update::restart::restart() {
            Ok(never) => match never {},
            Err(_) => Err(AppError {
                code: ErrorCode::Inaccessible,
                message: "The new version is installed but could not be started. Close VGC Analyzer and open it again.".into(),
            }),
        })
        .await
    }
}
