use super::policy::*;
use crate::{AppError, ErrorCode, Outcome, Side};
use serde::{Deserialize, Serialize};

pub const MAX_SET_GAMES: u32 = 99;

pub const MAX_SET_POPULATION: usize = 1_000;

pub const MANUAL_SET_FORMATS: [&str; 3] = ["Regulation M-A", "Regulation M-B", "Regulation M-C"];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportedResult {
    #[default]
    Unknown,
    Win,
    Loss,
    Draw,
    Bye,
    Conceded,
    OpponentConceded,
    Disqualified,
    OpponentDisqualified,
}

impl ReportedResult {
    pub fn label(self) -> &'static str {
        match self {
            Self::Unknown => "Unknown",
            Self::Win => "Win",
            Self::Loss => "Loss",
            Self::Draw => "Draw",
            Self::Bye => "Bye",
            Self::Conceded => "Conceded",
            Self::OpponentConceded => "Opponent conceded",
            Self::Disqualified => "Disqualified",
            Self::OpponentDisqualified => "Opponent disqualified",
        }
    }
    /// Administrative wins/losses are set evidence, never protocol observations.
    pub fn competitive(self) -> Self {
        match self {
            Self::Conceded | Self::Disqualified => Self::Loss,
            Self::OpponentConceded | Self::OpponentDisqualified => Self::Win,
            other => other,
        }
    }
    pub fn administrative(self) -> bool {
        matches!(
            self,
            Self::Conceded
                | Self::OpponentConceded
                | Self::Disqualified
                | Self::OpponentDisqualified
        )
    }
}

/// Optional context labels describe this explicit set; labels never establish identity.
/// A played date has day precision only. It is never converted to midnight UTC.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetDetails {
    pub event: Option<String>,
    pub stage: Option<String>,
    pub round: Option<String>,
    pub opponent: Option<String>,
    pub format: Option<String>,
    pub generation: Option<u8>,
    pub played_date: Option<String>,
    pub best_of: u32,
    pub reported: ReportedResult,
    pub notes: String,
}

impl Default for SetDetails {
    fn default() -> Self {
        Self {
            event: None,
            stage: None,
            round: None,
            opponent: None,
            format: None,
            generation: None,
            played_date: None,
            best_of: 3,
            reported: ReportedResult::Unknown,
            notes: String::new(),
        }
    }
}

impl SetDetails {
    pub fn validate(&self) -> Result<(), AppError> {
        for value in [
            &self.event,
            &self.stage,
            &self.round,
            &self.opponent,
            &self.format,
        ]
        .into_iter()
        .flatten()
        {
            validate_set_text(value, 256, false)?;
        }
        validate_notes(&self.notes)?;
        validate_played_date(self.played_date.as_deref())?;
        if !(1..=MAX_SET_GAMES).contains(&self.best_of)
            || self.generation.is_some_and(|g| !(1..=9).contains(&g))
        {
            return Err(set_error(
                ErrorCode::InvalidInput,
                "Best-of must be 1–99; generation must be 1–9 or unknown.",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManualGameDetails {
    pub number: u32,
    pub reported: ReportedResult,
    pub played_date: Option<String>,
    pub notes: String,
    pub version_id: Option<String>,
}

impl ManualGameDetails {
    pub fn validate(&self) -> Result<(), AppError> {
        if !(1..=MAX_SET_GAMES).contains(&self.number) || self.reported == ReportedResult::Bye {
            return Err(set_error(
                ErrorCode::InvalidInput,
                "Game order must be 1–99. Record a bye on the set, without played games.",
            ));
        }
        validate_notes(&self.notes)?;
        validate_played_date(self.played_date.as_deref())?;
        if self
            .version_id
            .as_ref()
            .is_some_and(|id| uuid::Uuid::parse_str(id).is_err())
        {
            return Err(set_error(
                ErrorCode::InvalidInput,
                "Select a saved team version.",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManualReplayLink {
    pub requested_id: String,
    pub canonical_id: String,
    pub own_side: Side,
    pub linked_at: String,
    pub source_hash: String,
    pub p1: Option<String>,
    pub p2: Option<String>,
    /// Protocol-only outcome. Display fallbacks remain outside manual set metrics.
    pub observed: Outcome,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManualGame {
    pub id: String,
    pub details: ManualGameDetails,
    pub replay: Option<ManualReplayLink>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManualSet {
    pub id: String,
    pub revision: u32,
    pub created_at: String,
    pub updated_at: String,
    pub details: SetDetails,
    pub games: Vec<ManualGame>,
    #[serde(default)]
    pub capture: Option<CapturedSetOrigin>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapturedSetOrigin {
    pub series_id: String,
    pub own_player: String,
    pub automatic: bool,
    pub issue: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutoSetSettings {
    pub player: String,
    pub enabled: bool,
    pub revision: u32,
}

impl AutoSetSettings {
    pub fn validate(&self) -> Result<(), AppError> {
        if self.player.len() > 128
            || self.player.chars().any(char::is_control)
            || (!self.player.is_empty() && showdown_player_id(&self.player).is_empty())
        {
            return Err(set_error(
                ErrorCode::InvalidInput,
                "Enter your Showdown name (up to 128 bytes), or leave it blank to keep your side unknown.",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutoSetStatus {
    pub settings: AutoSetSettings,
    pub issue_count: u32,
    pub issues: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutoSetSyncResult {
    pub created: u32,
    pub updated: u32,
    pub unchanged: u32,
    pub needs_review: u32,
}

/// Only explicit server identities and a unique configured participant authorize
/// grouping. Source labels, dates, ratings and nearby opponents are not identities.
pub struct CapturedSetPlan {
    pub own_side: Side,
    pub opponent: String,
    pub best_of: u32,
    pub format: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManualSetPage {
    pub sets: Vec<ManualSet>,
    pub has_more: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManualReplayTabs {
    pub set_id: String,
    pub best_of: u32,
    pub games: Vec<ManualReplayGame>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManualReplayGame {
    pub number: u32,
    pub replay_id: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManualSetFilter {
    pub team_id: Option<String>,
    #[serde(default)]
    pub format: Option<String>,
    pub tournament: Option<String>,
    pub played_from: Option<String>,
    pub played_through: Option<String>,
}

impl ManualSetFilter {
    pub fn validate(&self) -> Result<(), AppError> {
        if self
            .team_id
            .as_ref()
            .is_some_and(|id| uuid::Uuid::parse_str(id).is_err())
        {
            return Err(set_error(ErrorCode::InvalidInput, "Select a saved team."));
        }
        if let Some(tournament) = &self.tournament {
            validate_set_text(tournament, 256, false)?;
        }
        if let Some(format) = &self.format {
            validate_set_text(format, 256, false)?;
        }
        validate_played_date(self.played_from.as_deref())?;
        validate_played_date(self.played_through.as_deref())?;
        if matches!((&self.played_from,&self.played_through),(Some(a),Some(b)) if a>b) {
            return Err(set_error(
                ErrorCode::InvalidInput,
                "Choose an end date on or after the start date.",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManualSetOptions {
    pub teams: Vec<crate::TeamSummary>,
    pub tournaments: Vec<String>,
    pub formats: Vec<String>,
}

/// Private user text, scoped to one canonical game; independent of replay bytes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameNote {
    pub game_id: String,
    pub revision: u32,
    pub text: String,
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "id", rename_all = "snake_case")]
pub enum NoteTarget {
    Game(String),
    Set(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordNote {
    pub id: String,
    pub target: NoteTarget,
    pub revision: u32,
    pub text: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NotePage {
    pub notes: Vec<RecordNote>,
    pub has_more: bool,
}
