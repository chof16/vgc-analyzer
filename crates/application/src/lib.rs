//! Desktop-independent application services with bounded background workers.
mod artwork;
mod capture;
mod imports;
mod onboarding;
mod reports;
mod sets;
mod teams;
mod updates;

pub use artwork::ArtworkCache;
pub use capture::{
    CaptureFailure, CaptureOverview, ConnectedExtension, ListenerState, PairingOffer,
};
pub use imports::{ImportStatus, Phase};
pub use onboarding::Welcome;
pub use reports::{
    HomeActivity, HomeOverview, HomeRatingContext, HomeRatingOptions, HomeTeam, ProcessingFailure,
    ReportResponse, TeamRatingSeries, TeamStatistics, TeamStatisticsGame, TeamVersionComparison,
    VersionStatistics,
};
pub use sets::{CaptureSetCancellation, ManualSetGameView, ManualSetListing, ManualSetView};
pub use teams::{TeamCancellation, TeamDraft};
pub use updates::{
    AvailableUpdate, InstallMode, ManualReason, RELEASES_PAGE, UpdateCheck, UpdateProgress,
    UpdateSettings, release_page,
};

use imports::jobs;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use vgc_core::{
    AppError, BattleSummary, ErrorCode, LibraryFilter, LibraryOptions, LibraryPage, ProcessedGame,
    SavedSource, error,
};

use vgc_persistence::Library;

pub struct Application {
    artwork: Arc<ArtworkCache>,
    jobs: Arc<jobs::Jobs>,
    capture: Arc<capture::Capture>,
    processing: Arc<tokio::sync::Semaphore>,
    updates: updates::UpdateState,
}

pub fn app_directory() -> std::io::Result<PathBuf> {
    dirs::data_dir()
        .map(|path| path.join("local.vgc.analyzer"))
        .ok_or_else(|| std::io::ErrorKind::NotFound.into())
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, AppError> + Send + 'static,
) -> Result<T, AppError> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|_| error(ErrorCode::Persistence))?
}

fn validate_id(id: &str) -> Result<(), AppError> {
    uuid::Uuid::parse_str(id)
        .map(|_| ())
        .map_err(|_| error(ErrorCode::InvalidInput))
}

impl Application {
    /// The desktop chooses its platform data directory; tests supply isolated roots.
    /// Opening an incompatible database fails without deleting or replacing it.
    pub async fn open(directory: PathBuf) -> Result<Arc<Self>, AppError> {
        blocking(move || Self::initialize(&directory).map(Arc::new)).await
    }

    fn initialize(directory: &Path) -> Result<Self, AppError> {
        std::fs::create_dir_all(directory).map_err(|_| error(ErrorCode::Persistence))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(directory, std::fs::Permissions::from_mode(0o700))
                .map_err(|_| error(ErrorCode::Persistence))?;
        }
        let db = directory.join("library.db");
        let mut options = std::fs::OpenOptions::new();
        options.create(true).append(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600).custom_flags(libc::O_NOFOLLOW);
        }
        options
            .open(&db)
            .map_err(|_| error(ErrorCode::Persistence))?;
        Library::open(&db)?;
        Ok(Self {
            artwork: ArtworkCache::new(directory.join("artwork-v1")),
            jobs: Arc::new(jobs::Jobs::new(db.clone())),
            capture: Arc::new(capture::Capture::new(db)),
            processing: Arc::new(tokio::sync::Semaphore::new(1)),
            updates: updates::UpdateState::default(),
        })
    }
    pub fn artwork(&self) -> Arc<ArtworkCache> {
        self.artwork.clone()
    }
}
