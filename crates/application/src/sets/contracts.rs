use crate::BattleSummary;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use vgc_analytics::{ManualSetAssessment, assess_manual_set};
use vgc_core::ManualSet;

#[derive(Debug, Clone)]
pub struct ManualSetView {
    pub saved: ManualSet,
    pub assessment: ManualSetAssessment,
    pub games: Vec<ManualSetGameView>,
}

#[derive(Debug, Clone)]
pub struct ManualSetGameView {
    pub id: String,
    pub own_label: String,
    pub own_preview: Vec<String>,
    pub opponent_label: String,
    pub opponent_preview: Vec<String>,
    pub replay: Option<BattleSummary>,
}

impl From<ManualSet> for ManualSetView {
    fn from(saved: ManualSet) -> Self {
        Self {
            assessment: assess_manual_set(&saved),
            saved,
            games: vec![],
        }
    }
}

#[derive(Debug, Clone)]
pub struct ManualSetListing {
    pub sets: Vec<ManualSetView>,
    pub has_more: bool,
}

#[derive(Clone, Default)]
pub struct CaptureSetCancellation(pub(super) Arc<AtomicBool>);

impl CaptureSetCancellation {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }
}
