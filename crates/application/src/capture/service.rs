use super::{server::PORTS, store_config};
use crate::*;

impl Application {
    pub async fn start_capture(&self) {
        self.capture.start(&PORTS).await;
    }

    pub async fn capture_overview(&self) -> Result<CaptureOverview, AppError> {
        let capture = self.capture.clone();
        blocking(move || capture.overview()).await
    }

    pub fn capture_begin_pairing(&self) -> Result<PairingOffer, AppError> {
        self.capture.begin_pairing()
    }

    pub fn capture_cancel_pairing(&self) {
        self.capture.cancel_pairing()
    }

    pub async fn capture_set_paused(&self, paused: bool) -> Result<(), AppError> {
        self.capture.set_paused(paused).await
    }

    pub async fn capture_revoke_extension(&self, id: i64) -> Result<(), AppError> {
        self.capture.revoke(id).await
    }

    pub fn extension_store_url(&self) -> Option<String> {
        store_config::install_url(env!("VGC_COMPANION_STORE_URL"))
            .ok()
            .flatten()
            .map(String::from)
    }
}
