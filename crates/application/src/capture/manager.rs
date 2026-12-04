use super::{
    contracts::{CaptureOverview, ConnectedExtension, ListenerState, PairingOffer},
    pairing::PAIRING_TTL,
    server::{self, Bound},
    state::{Shared, locked},
};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::task::AbortHandle;
use vgc_core::{AppError, ErrorCode};
use vgc_persistence::Library;

pub struct Capture {
    shared: Arc<Shared>,
    listener: Mutex<ListenerState>,
    task: Mutex<Option<AbortHandle>>,
}

impl Capture {
    pub fn new(db: PathBuf) -> Self {
        Self {
            shared: Arc::new(Shared::new(db)),
            listener: Mutex::new(ListenerState::Starting),
            task: Mutex::new(None),
        }
    }

    pub async fn start(&self, ports: &[u16]) {
        let bound = server::start(ports, self.shared.clone()).await;
        let state = match &bound {
            Some(Bound { port, .. }) => ListenerState::Listening { port: *port },
            None => ListenerState::Unavailable,
        };
        let previous = std::mem::replace(&mut *locked(&self.task), bound.map(|bound| bound.task));
        if let Some(previous) = previous {
            previous.abort();
        }
        *locked(&self.listener) = state;
    }

    pub fn stop(&self) {
        if let Some(task) = locked(&self.task).take() {
            task.abort();
        }
        locked(&self.shared.pairing).cancel();
        *locked(&self.listener) = ListenerState::Unavailable;
    }

    pub fn begin_pairing(&self) -> Result<PairingOffer, AppError> {
        self.begin_pairing_for(PAIRING_TTL)
    }

    pub(super) fn begin_pairing_for(&self, ttl: Duration) -> Result<PairingOffer, AppError> {
        let ListenerState::Listening { port } = *locked(&self.listener) else {
            return Err(AppError {
                code: ErrorCode::Network,
                message: "No local port is available for pairing. Close other copies of VGC Analyzer and restart it.".into(),
            });
        };
        Ok(locked(&self.shared.pairing).begin(port, ttl, Instant::now()))
    }

    pub fn cancel_pairing(&self) {
        locked(&self.shared.pairing).cancel();
    }

    pub fn overview(&self) -> Result<CaptureOverview, AppError> {
        let library = Library::open(&self.shared.db)?;
        let (received, duplicates, last_error) = {
            let activity = locked(&self.shared.activity);
            (activity.received, activity.duplicates, activity.last_error)
        };
        Ok(CaptureOverview {
            paused: library.capture_paused()?,
            listener: *locked(&self.listener),
            pairing: locked(&self.shared.pairing).view(Instant::now()),
            extensions: library
                .paired_extensions()?
                .into_iter()
                .map(|extension| ConnectedExtension {
                    id: extension.id,
                    name: extension.name,
                    origin: extension.origin,
                    last_seen_seconds_ago: extension.last_seen_seconds_ago,
                })
                .collect(),
            received,
            duplicates,
            last_error,
        })
    }

    pub async fn set_paused(&self, paused: bool) -> Result<(), AppError> {
        let shared = self.shared.clone();
        crate::blocking(move || {
            let _gate = locked(&shared.gate);
            Library::open(&shared.db)?.set_capture_paused(paused)
        })
        .await
    }

    pub async fn revoke(&self, id: i64) -> Result<(), AppError> {
        let shared = self.shared.clone();
        crate::blocking(move || {
            let _gate = locked(&shared.gate);
            Library::open(&shared.db)?.revoke_extension(id)?;
            Ok(())
        })
        .await
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        if let Some(task) = locked(&self.task).take() {
            task.abort();
        }
    }
}
