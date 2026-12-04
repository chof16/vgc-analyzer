use super::*;

pub(crate) const RECHECK_INTERVAL: Duration = Duration::from_secs(60 * 60);

pub(crate) enum Install {
    Idle,
    Downloading {
        version: String,
        progress: Arc<UpdateProgress>,
    },
    Installed(String),
    Restarting(String),
}

pub(crate) struct State {
    pub(crate) data_directory: PathBuf,
    pub(crate) settings: Option<UpdateSettings>,
    pub(crate) loading: bool,
    pub(crate) saving: bool,
    pub(crate) checking: bool,
    pub(crate) checked_manually: bool,
    pub(crate) available: Option<AvailableUpdate>,
    pub(crate) check_failure: Option<String>,
    pub(crate) install: Install,
    pub(crate) install_failure: Option<String>,
    pub(crate) postponed: Option<String>,
    pub(crate) prompt_answered: bool,
    pub(crate) next_due_review: Instant,
}

impl State {
    pub(crate) fn new(data_directory: PathBuf) -> Self {
        Self {
            data_directory,
            settings: None,
            loading: false,
            saving: false,
            checking: false,
            checked_manually: false,
            available: None,
            check_failure: None,
            install: Install::Idle,
            install_failure: None,
            postponed: None,
            prompt_answered: false,
            next_due_review: Instant::now() + RECHECK_INTERVAL,
        }
    }

    pub(crate) fn in_place(&self) -> bool {
        self.settings
            .as_ref()
            .is_some_and(|settings| settings.install == InstallMode::InPlace)
    }

    pub(crate) fn busy_installing(&self) -> bool {
        !matches!(self.install, Install::Idle)
    }

    pub(crate) fn offered(&self) -> Option<&AvailableUpdate> {
        self.available.as_ref().filter(|update| {
            !update.skipped && self.postponed.as_deref() != Some(update.version.as_str())
        })
    }

    pub(crate) fn asks_for_consent(&self) -> bool {
        !self.prompt_answered
            && self
                .settings
                .as_ref()
                .is_some_and(|settings| settings.auto_check.is_none())
    }
}

#[cfg(test)]
#[path = "state_tests.rs"]
mod tests;

pub(crate) enum Event {
    Settings(Result<UpdateSettings, AppError>),
    Saved(Result<(), AppError>),
    Checked(bool, Result<UpdateCheck, AppError>),
    Installed(Result<String, AppError>),
    Restarted(Result<(), AppError>),
}
