use serde::{Deserialize, Serialize};

pub const PROCESSOR_VERSION: &str = "doubles-3";
pub const MAX_PROCESSED_BYTES: usize = 64 * 1024 * 1024;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    P1,
    P2,
}

impl Side {
    pub fn index(self) -> usize {
        match self {
            Self::P1 => 0,
            Self::P2 => 1,
        }
    }

    pub fn opponent(self) -> Self {
        match self {
            Self::P1 => Self::P2,
            Self::P2 => Self::P1,
        }
    }
}

/// One-based line and zero-based UTF-8 byte offset in the retained protocol log.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SourceLocation {
    pub line: u32,
    pub byte: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Diagnostic {
    pub code: String,
    pub location: SourceLocation,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Participant {
    pub side: Side,
    pub name: String,
    pub rating: Option<u32>,
    pub name_location: Option<SourceLocation>,
    pub rating_location: Option<SourceLocation>,
}

/// An observed identity is distinct from both preview index and active position.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ObservedPokemon {
    pub side: Side,
    pub member: u8,
    pub nickname: String,
    pub species: String,
    pub current_species: String,
    pub preview_index: Option<u8>,
    pub identity_reliable: bool,
    pub first_seen: SourceLocation,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Actor {
    pub side: Side,
    pub slot: u8,
    pub member: Option<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum EventData {
    Start,
    Turn {
        number: u32,
    },
    Switch {
        actor: Actor,
        species: String,
        condition: String,
        forced: bool,
    },
    Move {
        actor: Actor,
        name: String,
        target: Option<Actor>,
        spread: Vec<Actor>,
    },
    Faint {
        actor: Actor,
    },
    FormChange {
        actor: Actor,
        species: String,
        permanent: bool,
    },
    Replace {
        actor: Actor,
        species: String,
    },
    /// Recorded fields only; these do not imply original held item/ability/stats.
    Observation {
        token: String,
        actor: Option<Actor>,
        fields: Vec<String>,
    },
    Outcome {
        outcome: crate::Outcome,
    },
    Unknown {
        token: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BattleEvent {
    pub order: u32,
    pub turn: Option<u32>,
    pub location: SourceLocation,
    pub data: EventData,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SideCoverage {
    pub preview_known: bool,
    /// Unknown when teamsize was absent; never filled with a format default.
    pub selected_size: Option<u8>,
    pub leads: Vec<u8>,
    pub backs: Vec<u8>,
    pub leads_known: bool,
    pub selection_known: bool,
    pub identity_complete: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProcessedBattle {
    pub processor_version: String,
    pub source_hash: String,
    pub format: String,
    pub generation: Option<u8>,
    pub doubles: bool,
    pub participants: Vec<Participant>,
    pub preview: crate::BattlePreview,
    pub preview_locations: [Vec<SourceLocation>; 2],
    pub roster: Vec<ObservedPokemon>,
    pub coverage: [SideCoverage; 2],
    pub outcome: crate::Outcome,
    pub events: Vec<BattleEvent>,
    pub diagnostics: Vec<Diagnostic>,
    pub diagnostics_truncated: bool,
}

/// Canonical saved game plus reproducible normalized evidence, for analytics.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessedGame {
    pub id: String,
    pub imported_at: String,
    pub battle: ProcessedBattle,
}
