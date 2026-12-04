use super::contracts::*;
use std::path::Path;

use vgc_analytics::ReportFilter;

use vgc_core::{AppError, ErrorCode, MAX_PROCESSED_BYTES, ProcessedGame, error};

use vgc_persistence::Library;

pub fn observations(library: &mut Library, id: &str) -> Result<ProcessedGame, AppError> {
    match library.processed(id)? {
        Some(game) => Ok(game),
        None => reprocess(library, id),
    }
}

pub fn reprocess(library: &mut Library, id: &str) -> Result<ProcessedGame, AppError> {
    let source = library.source(id)?;
    let processed = vgc_replay_parser::process_log(&source.log)?;
    library.replace_processed(&source.id, &processed)
}

pub fn report(path: &Path, filter: &ReportFilter) -> Result<ReportResponse, AppError> {
    filter.validate()?;
    let mut library = Library::open(path)?;
    let ids = library.report_ids(
        &filter.format,
        filter.saved_from.as_deref(),
        filter.saved_through.as_deref(),
    )?;
    let mut games = Vec::new();
    let mut unavailable = Vec::new();
    let mut reprocessed = 0;
    let mut bytes = 0;
    for id in ids {
        let processed = match library.processed(&id)? {
            Some(game) => Ok(game),
            None => {
                let result = reprocess(&mut library, &id);
                reprocessed += u32::from(result.is_ok());
                result
            }
        };
        match processed {
            Ok(game) => {
                // Bound retained aggregate allocations as well as each individual replay.
                bytes += serde_json::to_vec(&game.battle)
                    .map_err(|_| error(ErrorCode::Persistence))?
                    .len();
                if bytes > MAX_PROCESSED_BYTES {
                    return Err(error(ErrorCode::LimitExceeded));
                }
                games.push(game);
            }
            Err(failure)
                if matches!(
                    failure.code,
                    ErrorCode::InvalidInput | ErrorCode::Unsupported | ErrorCode::LimitExceeded
                ) =>
            {
                unavailable.push(ProcessingFailure { id, error: failure });
            }
            Err(failure) => return Err(failure),
        }
    }
    let report = vgc_analytics::analyze(&games, filter)?;
    let mut summaries = report
        .games
        .iter()
        .map(|id| library.source(id).map(|source| source.summary))
        .collect::<Result<Vec<_>, _>>()?;
    summaries.sort_by(|a, b| b.imported_at.cmp(&a.imported_at).then(a.id.cmp(&b.id)));
    Ok(ReportResponse {
        report,
        summaries,
        unavailable,
        reprocessed,
    })
}

#[cfg(test)]
#[path = "processing_tests.rs"]
mod tests;
