use crate::GameRecord;

#[derive(Debug, Clone, serde::Serialize)]
pub struct AttributedTeamGame {
    pub id: String,
    pub replay: bool,
    pub side: Option<vgc_core::Side>,
    pub result: crate::GameResult,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct LinkedTeamRecord {
    pub metric_version: String,
    pub record: GameRecord,
    pub linked_games: u32,
    pub ambiguous_games: u32,
    pub contexts: u32,
    pub roster_matched_games: u32,
    pub matching_player: Option<String>,
    pub manual_games: u32,
    pub reported_claims: u32,
    pub conflicting_games: u32,
    /// Read-time roster attribution for shared library/set filtering; no links are written.
    pub automatic_game_ids: Vec<String>,
    /// Exactly the counted population, after canonical/manual reconciliation.
    pub games: Vec<AttributedTeamGame>,
}
