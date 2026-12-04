use serde::{Deserialize, Serialize};
use vgc_core::{AppError, ErrorCode, error};

pub const METRIC_VERSION: &str = "descriptive-1";

pub const MAX_REPORT_GAMES: usize = 1_000;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum GameResult {
    Win,
    Loss,
    Draw,
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ReportFilter {
    /// Explicit player identity, never inferred from extension metadata.
    pub player: String,
    /// Exact recorded format and generation keep distinct populations apart.
    pub format: String,
    pub generation: u8,
    pub saved_from: Option<String>,
    pub saved_through: Option<String>,
    pub result: Option<GameResult>,
    pub opponent_species: Option<String>,
    pub own_lead: Option<String>,
    pub own_back: Option<String>,
    pub opponent_lead: Option<String>,
    pub opponent_back: Option<String>,
    pub minimum_matchup_games: u32,
}

impl ReportFilter {
    pub fn validate(&self) -> Result<(), AppError> {
        let bad_text = |s: &str| s.is_empty() || s.len() > 256 || s.chars().any(char::is_control);
        if bad_text(&self.player)
            || player_id(&self.player).is_empty()
            || bad_text(&self.format)
            || !(1..=9).contains(&self.generation)
            || self.opponent_species.as_deref().is_some_and(bad_text)
            || [
                &self.own_lead,
                &self.own_back,
                &self.opponent_lead,
                &self.opponent_back,
            ]
            .into_iter()
            .any(|value| value.as_deref().is_some_and(bad_text))
            || self.minimum_matchup_games == 0
            || self.minimum_matchup_games > MAX_REPORT_GAMES as u32
            || self
                .saved_from
                .as_deref()
                .is_some_and(|date| !valid_date(date))
            || self
                .saved_through
                .as_deref()
                .is_some_and(|date| !valid_date(date))
            || matches!((&self.saved_from, &self.saved_through), (Some(a), Some(b)) if a > b)
        {
            return Err(error(ErrorCode::InvalidInput));
        }
        Ok(())
    }
}

pub fn valid_date(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() != 10
        || bytes[4] != b'-'
        || bytes[7] != b'-'
        || bytes
            .iter()
            .enumerate()
            .any(|(i, b)| i != 4 && i != 7 && !b.is_ascii_digit())
    {
        return false;
    }
    let (Ok(year), Ok(month), Ok(day)) = (
        value[..4].parse::<u32>(),
        value[5..7].parse::<usize>(),
        value[8..].parse::<u32>(),
    ) else {
        return false;
    };
    let leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    let days = [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    year > 0 && (1..=12).contains(&month) && day > 0 && day <= days[month - 1]
}

pub(super) fn player_id(value: &str) -> String {
    value
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Rate {
    pub numerator: u32,
    pub denominator: u32,
    pub value: Option<f64>,
}

impl Rate {
    pub(crate) fn new(numerator: u32, denominator: u32) -> Self {
        Self {
            numerator,
            denominator,
            value: (denominator != 0).then(|| f64::from(numerator) / f64::from(denominator)),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct GameRecord {
    pub wins: u32,
    pub losses: u32,
    pub draws: u32,
    pub unknowns: u32,
    pub win_rate: Rate,
}

impl GameRecord {
    pub(crate) fn add(&mut self, result: GameResult) {
        match result {
            GameResult::Win => self.wins += 1,
            GameResult::Loss => self.losses += 1,
            GameResult::Draw => self.draws += 1,
            GameResult::Unknown => self.unknowns += 1,
        }
        self.win_rate = Rate::new(self.wins, self.wins + self.losses);
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct PokemonUsage {
    pub species: String,
    pub selection: Rate,
    pub lead: Rate,
    pub selected_record: GameRecord,
    pub led_record: GameRecord,
}

#[derive(Debug, Clone, Serialize)]
pub struct LeadPair {
    pub species: [String; 2],
    pub games: u32,
    pub record: GameRecord,
}

#[derive(Debug, Clone, Serialize)]
pub struct OpponentPresence {
    pub species: String,
    pub preview_presence: Rate,
    pub observed_participations: u32,
    pub participation: Rate,
    pub present_record: GameRecord,
    pub observed_record: GameRecord,
    pub meets_minimum: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct MoveCount {
    pub species: String,
    pub name: String,
    pub occurrences: u32,
    pub games: u32,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct ReportCoverage {
    pub input_games: u32,
    pub duplicate_inputs: u32,
    pub conflicting_inputs: u32,
    pub incompatible_processor: u32,
    pub missing_perspective: u32,
    pub filtered_out: u32,
    pub eligible_games: u32,
    pub own_preview: u32,
    pub own_selection: u32,
    pub own_leads: u32,
    pub opponent_preview: u32,
    pub opponent_selection: u32,
    pub move_games: u32,
    pub unresolved_move_events: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct RecordedRating {
    pub game_id: String,
    /// Import chronology, never a played date or a post-match ladder update.
    pub saved_at: String,
    pub rating: Option<u32>,
    pub location: Option<vgc_core::SourceLocation>,
}

#[derive(Debug, Clone, Serialize)]
pub struct BattleReport {
    pub metric_version: String,
    pub processor_version: String,
    pub filter: ReportFilter,
    pub record: GameRecord,
    pub coverage: ReportCoverage,
    pub games: Vec<String>,
    /// Exactly the eligible canonical population, oldest saved first; gaps stay None.
    pub ratings: Vec<RecordedRating>,
    pub pokemon: Vec<PokemonUsage>,
    pub lead_pairs: Vec<LeadPair>,
    pub opponents: Vec<OpponentPresence>,
    pub moves: Vec<MoveCount>,
}
