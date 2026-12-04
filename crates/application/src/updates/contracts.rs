use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManualReason {
    TestLibrary,
    DevelopmentBuild,
    UnknownLocation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallMode {
    InPlace,
    DownloadOnly(ManualReason),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateSettings {
    pub current_version: &'static str,
    pub auto_check: Option<bool>,
    pub check_due: bool,
    pub skipped_version: Option<String>,
    pub install: InstallMode,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AvailableUpdate {
    pub version: String,
    pub release_page: String,
    pub skipped: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateCheck {
    NotDue,
    UpToDate,
    Available(AvailableUpdate),
}

#[derive(Debug, Default)]
pub struct UpdateProgress {
    downloaded: AtomicU64,
    total: AtomicU64,
}

impl UpdateProgress {
    pub fn snapshot(&self) -> (u64, Option<u64>) {
        let total = self.total.load(Ordering::Relaxed);
        (
            self.downloaded.load(Ordering::Relaxed),
            (total > 0).then_some(total),
        )
    }

    pub(super) fn record(&self, downloaded: u64, total: Option<u64>) {
        self.downloaded.store(downloaded, Ordering::Relaxed);
        self.total.store(total.unwrap_or(0), Ordering::Relaxed);
    }
}
