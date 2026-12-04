use serde::Serialize;
use vgc_core::{AppError, BattleSummary, ImportResult};

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Reading,
    Downloading,
    Validating,
    Review,
    Saving,
    Complete,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Serialize)]
pub struct ImportStatus {
    pub id: String,
    pub phase: Phase,
    pub bytes: u32,
    pub preview: Vec<BattleSummary>,
    pub result: Option<ImportResult>,
    pub error: Option<AppError>,
}
