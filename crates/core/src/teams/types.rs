//! Submitted attributes are independent of replay observations and calculation defaults.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const MAX_TEAM_BYTES: usize = 256 * 1024;
pub const MAX_TEAM_LINE: usize = 16 * 1024;
pub const TEAM_PARSER_VERSION: &str = "showdown-team-2";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TeamRuleset {
    #[default]
    Standard,
    Champions,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubmittedSpecies {
    pub submitted: String,
    pub id: Option<String>,
    pub name: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubmittedMember {
    pub line: usize,
    pub species: Option<SubmittedSpecies>,
    pub nickname: Option<String>,
    pub gender: Option<String>,
    pub item: Option<String>,
    pub ability: Option<String>,
    pub nature: Option<String>,
    pub level: Option<u16>,
    /// Stat order: HP, Atk, Def, SpA, SpD, Spe. None means omitted, including
    /// inside an explicitly supplied partial spread. No implicit zero or 31.
    pub evs: Option<[Option<u16>; 6]>,
    pub ivs: Option<[Option<u16>; 6]>,
    #[serde(default)]
    pub stat_points: Option<[Option<u16>; 6]>,
    pub moves: Vec<String>,
    /// Validated, explicitly supplied generation-specific/cosmetic attributes.
    pub extra: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TeamDiagnostic {
    pub line: usize,
    pub blocking: bool,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TeamPreview {
    pub text: String,
    /// Original packed/provider representation when available. Empty fields in
    /// that source never become inferred defaults in the submitted preview.
    #[serde(default)]
    pub original_import: Option<String>,
    #[serde(default)]
    pub ruleset: TeamRuleset,
    pub generation: Option<u8>,
    pub format: Option<String>,
    pub members: Vec<SubmittedMember>,
    pub diagnostics: Vec<TeamDiagnostic>,
    pub parser_version: String,
    pub reference_version: String,
}

impl TeamPreview {
    pub fn saveable(&self) -> bool {
        !self.members.is_empty() && !self.diagnostics.iter().any(|d| d.blocking)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TeamSource {
    Manual,
    Pokepaste,
    VrPastes,
    ShowdownTeam,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TeamSummary {
    pub id: String,
    pub name: String,
    pub versions: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TeamPage {
    pub teams: Vec<TeamSummary>,
    pub has_more: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TeamVersion {
    pub id: String,
    pub team_id: String,
    pub team_name: String,
    pub number: u32,
    pub created_at: String,
    pub source: TeamSource,
    pub source_hash: String,
    pub preview: TeamPreview,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TeamVersionSummary {
    pub id: String,
    pub team_id: String,
    pub number: u32,
    pub created_at: String,
}

/// An explicit user assertion about one canonical game's participant. It does
/// not assert any submitted member was observed or selected in the replay.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameTeamLink {
    pub game_id: String,
    pub side: crate::Side,
    pub version_id: String,
    pub linked_at: String,
}

/// Current explicit side/version links, resolved to canonical replay identity.
/// Context describes the declared submission and recorded replay format.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkedTeamGame {
    pub id: String,
    pub side: crate::Side,
    pub outcome: crate::Outcome,
    pub ruleset: TeamRuleset,
    pub generation: Option<u8>,
    pub format: Option<String>,
}

/// A submitted roster can identify a logical-team candidate, never the version
/// or hidden submitted attributes actually used in a replay.
#[derive(Debug, Clone)]
pub struct SavedTeamRoster {
    pub team_id: String,
    pub generation: Option<u8>,
    pub format: Option<String>,
    pub species: Vec<Option<String>>,
}
#[derive(Debug, Clone)]
pub struct ObservedTeamGame {
    pub summary: crate::BattleSummary,
    pub generation: Option<u8>,
    /// An existing manual/captured-set link is an explicit perspective assertion.
    pub own_side: Option<crate::Side>,
}
#[derive(Debug, Clone)]
pub struct TeamSideAssertion {
    pub game_id: String,
    pub side: crate::Side,
    /// Includes explicit unlink tombstones: automatic matching cannot undo them.
    pub team_id: Option<String>,
}
#[derive(Debug, Clone, Default)]
pub struct TeamRecordPopulation {
    pub player: String,
    pub explicit: Vec<LinkedTeamGame>,
    pub rosters: Vec<SavedTeamRoster>,
    pub games: Vec<ObservedTeamGame>,
    pub assertions: Vec<TeamSideAssertion>,
    pub manual: Vec<ManualTeamGame>,
}

/// Reported game evidence, independent of an optional canonical replay.
#[derive(Debug, Clone)]
pub struct ManualTeamGame {
    pub id: String,
    pub team_id: Option<String>,
    pub replay_id: Option<String>,
    pub own_side: Option<crate::Side>,
    pub reported: crate::ReportedResult,
    pub set_bye: bool,
    pub ruleset: Option<TeamRuleset>,
    pub generation: Option<u8>,
    pub format: Option<String>,
}
