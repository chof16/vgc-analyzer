use super::{
    contracts::CaptureFailure,
    limits::{NonceCache, RateLimiter},
    pairing::Pairing,
};
use std::{
    path::PathBuf,
    sync::{Mutex, MutexGuard, PoisonError},
};

#[derive(Default)]
pub(super) struct Activity {
    pub(super) received: u32,
    pub(super) duplicates: u32,
    pub(super) last_error: Option<CaptureFailure>,
}

#[derive(Default)]
pub(super) struct Shared {
    pub(super) db: PathBuf,
    pub(super) gate: Mutex<()>,
    pub(super) pairing: Mutex<Pairing>,
    pub(super) limiter: Mutex<RateLimiter>,
    pub(super) nonces: Mutex<NonceCache>,
    pub(super) activity: Mutex<Activity>,
}

impl Shared {
    pub(super) fn new(db: PathBuf) -> Self {
        Self {
            db,
            ..Self::default()
        }
    }
}

pub(super) fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
