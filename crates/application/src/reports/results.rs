use vgc_analytics::{CapturedSeriesResult, SeriesGameEvidence};

use vgc_core::AppError;

use vgc_persistence::Library;

pub fn resolve(library: &Library, id: &str) -> Result<CapturedSeriesResult, AppError> {
    let games = library
        .result_sources(id)?
        .into_iter()
        .map(|source| {
            let evidence = vgc_replay_parser::recorded_result_evidence(
                &source.log,
                source.metadata_json.as_deref(),
                &source.summary,
            )?;
            Ok(SeriesGameEvidence {
                summary: source.summary,
                evidence,
            })
        })
        .collect::<Result<Vec<_>, AppError>>()?;
    Ok(vgc_analytics::captured_series_result(&games))
}

#[cfg(test)]
#[path = "results_tests.rs"]
mod tests;
