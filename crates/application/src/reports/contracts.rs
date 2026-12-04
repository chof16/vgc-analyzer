use serde::Serialize;
use vgc_analytics::BattleReport;
use vgc_core::AppError;

#[derive(Debug, Serialize)]
pub struct ProcessingFailure {
    pub id: String,
    pub error: AppError,
}

#[derive(Debug, Serialize)]
pub struct ReportResponse {
    pub report: BattleReport,
    pub summaries: Vec<vgc_core::BattleSummary>,
    pub unavailable: Vec<ProcessingFailure>,
    pub reprocessed: u32,
}

#[derive(Debug)]
pub struct HomeTeam {
    pub version: vgc_core::TeamVersion,
    /// One failed total must not hide the saved roster or other sections.
    pub record: Result<vgc_analytics::LinkedTeamRecord, AppError>,
}

#[derive(Debug)]
pub enum HomeActivity {
    Game(Box<vgc_core::BattleSummary>),
    Set(Box<crate::ManualSetView>),
}

#[derive(Debug)]
pub struct HomeOverview {
    pub rating_options: Result<HomeRatingOptions, AppError>,
    pub teams: Result<Vec<HomeTeam>, AppError>,
    pub activity: Result<Vec<HomeActivity>, AppError>,
}

#[derive(Debug)]
pub struct HomeRatingOptions {
    pub player: String,
    /// Newest saved context first; no all-format/all-generation rating series.
    pub contexts: Vec<HomeRatingContext>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HomeRatingContext {
    pub format: String,
    pub generation: u8,
}

#[derive(Debug)]
pub struct TeamStatistics {
    pub team: vgc_core::TeamVersion,
    pub record: vgc_analytics::LinkedTeamRecord,
    pub ratings: Vec<TeamRatingSeries>,
    pub unavailable_ratings: u32,
    pub games: Vec<TeamStatisticsGame>,
    pub sets: Vec<crate::ManualSetView>,
    pub set_report: vgc_analytics::ManualSetReport,
    /// Existing observed metrics restricted to counted team games and separate contexts.
    pub observations: Result<Vec<BattleReport>, AppError>,
    pub unavailable_observations: u32,
}

#[derive(Debug)]
pub struct TeamRatingSeries {
    pub player: String,
    pub format: String,
    pub generation: u8,
    pub samples: Vec<vgc_analytics::RecordedRating>,
}

#[derive(Debug)]
pub struct TeamStatisticsGame {
    pub id: String,
    pub result: vgc_analytics::GameResult,
    pub replay: Option<vgc_core::BattleSummary>,
    pub set_id: Option<String>,
    pub number: Option<u32>,
    pub saved_at: String,
}

#[derive(Debug)]
pub struct TeamVersionComparison {
    pub left: vgc_core::TeamVersion,
    pub right: vgc_core::TeamVersion,
    pub differences: Vec<vgc_analytics::MemberDifference>,
    /// Metric failure never hides immutable submitted differences.
    pub records: Result<[VersionStatistics; 2], AppError>,
}

#[derive(Debug)]
pub struct VersionStatistics {
    pub record: vgc_analytics::VersionRecord,
    /// All linked candidates, including excluded records, for evidence drill-down.
    pub summaries: Vec<vgc_core::BattleSummary>,
}
