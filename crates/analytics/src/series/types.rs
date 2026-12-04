use serde::Serialize;

use vgc_core::{BattleSummary, Outcome, RecordedResultEvidence, SeriesScore};
pub struct SeriesGameEvidence {
    pub summary: BattleSummary,
    pub evidence: RecordedResultEvidence,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ResultBasis {
    Protocol,
    RecordedWinner,
    SeriesScore,
    Unknown,
    Conflict,
}

#[derive(Debug, Clone, Serialize)]
pub struct ResolvedGameResult {
    pub id: String,
    pub outcome: Outcome,
    pub basis: ResultBasis,
}

#[derive(Debug, Serialize)]
pub struct CapturedSeriesResult {
    pub outcome: Outcome,
    pub score: Option<SeriesScore>,
    pub games: Vec<ResolvedGameResult>,
    pub conflict: bool,
}
