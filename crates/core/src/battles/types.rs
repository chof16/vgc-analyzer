use crate::ProcessedBattle;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const MAX_BYTES: usize = 10 * 1024 * 1024;

pub const MAX_STRING: usize = 64 * 1024;

pub const MAX_EVENTS: usize = 100_000;

pub const MAX_BATCH: usize = 100;

pub const PARSER_VERSION: &str = "capture-3";

pub const CAPTURED_BATTLE_SOURCE: &str = "companion-auto";

pub fn fingerprint(value: &[u8]) -> String {
    format!("{:x}", Sha256::digest(value))
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    P1Win,
    P2Win,
    Draw,
    Unknown,
}

/// Explicit Showdown series identity; the remote room locator is never exposed.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ReplaySeries {
    pub id: String,
    pub game: u32,
    pub best_of: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SeriesScore {
    pub p1: u32,
    pub p2: u32,
}

/// Additional retained result evidence; it never overwrites the original protocol outcome.
#[derive(Debug, Clone, Default)]
pub struct RecordedResultEvidence {
    pub winner: Option<Outcome>,
    pub score_before: Option<SeriesScore>,
    pub conflict: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LibraryFilter {
    #[serde(default)]
    pub team_id: Option<String>,
    pub saved_from: Option<String>,
    pub saved_through: Option<String>,
    pub search: Option<String>,
    pub format: Option<String>,
    #[serde(default)]
    pub series_only: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LibraryPage {
    pub battles: Vec<BattleSummary>,
    pub has_more: bool,
}

pub struct GroupedLibraryPage {
    pub groups: Vec<Vec<BattleSummary>>,
    pub has_more: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct BattlePreview {
    pub p1: Vec<String>,
    pub p2: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LibraryOptions {
    pub teams: Vec<crate::TeamSummary>,
    pub formats: Vec<String>,
    pub saved_from: Option<String>,
    pub saved_through: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BattleSummary {
    pub id: String,
    pub format: Option<String>,
    pub p1: Option<String>,
    pub p2: Option<String>,
    pub outcome: Outcome,
    pub source: String,
    pub imported_at: String,
    pub parser_version: String,
    pub warnings: Vec<String>,
    pub series: Option<ReplaySeries>,
    pub acquisitions: Vec<String>,
    pub preview: BattlePreview,
}

/// Validated capture with optional normalized observations; semantic failures retain the source.
#[derive(Debug, Clone)]
pub struct PreparedBattle {
    pub identity_hash: Option<String>,
    pub content_hash: String,
    pub log: String,
    pub format: Option<String>,
    pub p1: Option<String>,
    pub p2: Option<String>,
    pub outcome: Outcome,
    pub source: String,
    pub warnings: Vec<String>,
    pub metadata_json: Option<String>,
    pub series: Option<ReplaySeries>,
    pub preview: BattlePreview,
    pub processed: Option<ProcessedBattle>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedSource {
    pub id: String,
    pub summary: BattleSummary,
    pub log: String,
    pub metadata_json: Option<String>,
    pub identity_hash: Option<String>,
    pub content_hash: String,
    pub series_score_before: Option<SeriesScore>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportResult {
    pub saved: u32,
    pub duplicates: u32,
    #[serde(default)]
    pub sets_created: u32,
    #[serde(default)]
    pub sets_updated: u32,
}

#[cfg(test)]
mod import_result_tests {
    #[test]
    fn earlier_save_acknowledgements_leave_new_set_counts_at_zero() {
        let result: super::ImportResult =
            serde_json::from_str(r#"{"saved":1,"duplicates":0}"#).unwrap();
        assert_eq!(
            (result.saved, result.sets_created, result.sets_updated),
            (1, 0, 0)
        );
    }
}
