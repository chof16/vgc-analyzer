use rusqlite::{Connection, OptionalExtension, params};

use std::{path::Path, time::Duration};

use vgc_core::{
    AppError, BattleSummary, ErrorCode, ImportResult, LibraryFilter, LibraryOptions, LibraryPage,
    MAX_PROCESSED_BYTES, Outcome, PARSER_VERSION, PROCESSOR_VERSION, PreparedBattle,
    ProcessedBattle, ProcessedGame, ReplaySeries, SavedSource, SeriesScore, error,
};

pub struct Library(Connection);

pub use extensions::{ExtensionKey, PairedExtension};
pub use sets::RecentActivity;
pub use teams::VersionComparisonSnapshot;
pub use updates::UpdatePreferences;

fn storage(_: impl std::fmt::Debug) -> AppError {
    error(ErrorCode::Persistence)
}

mod battles;
mod extensions;
mod migrations;
mod notes;
mod sets;
mod teams;
mod updates;
