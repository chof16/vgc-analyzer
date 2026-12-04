use crate::GameRecord;
use serde::Serialize;
use vgc_core::ReportedResult as R;

pub const SET_METRIC_VERSION: &str = "explicit-sets-1";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum SetResultBasis {
    Unavailable,
    Reported,
    OrderedGames,
    Agreement,
    Conflict,
    Bye,
}

#[derive(Debug, Clone, Serialize)]
pub struct ManualGameAssessment {
    pub id: String,
    pub number: u32,
    pub reported: R,
    pub observed: R,
    pub resolved: R,
    pub conflict: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ManualSetAssessment {
    pub id: String,
    pub reported: R,
    pub derived: R,
    pub resolved: R,
    pub basis: SetResultBasis,
    pub issues: Vec<String>,
    pub games: Vec<ManualGameAssessment>,
    pub missing_games: u32,
    pub unknown_games: u32,
    pub linked_games: u32,
    pub wins: u32,
    pub losses: u32,
    pub draws: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct SetReportContext {
    pub event: Option<String>,
    pub format: Option<String>,
    pub generation: Option<u8>,
    pub best_of: u32,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct SetCoverage {
    pub sets: u32,
    pub byes: u32,
    pub conflicts: u32,
    pub incomplete: u32,
    pub reported_completions: u32,
    pub derived_completions: u32,
    pub games: u32,
    pub linked_games: u32,
    pub unknown_games: u32,
    pub missing_games: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct SetReportGroup {
    pub context: SetReportContext,
    pub record: GameRecord,
    pub coverage: SetCoverage,
    pub set_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ManualSetReport {
    pub metric_version: String,
    pub groups: Vec<SetReportGroup>,
    pub sets: u32,
    pub record: GameRecord,
}
