use super::{processing, results};
use crate::*;

impl Application {
    pub async fn battle_results(
        &self,
        id: String,
    ) -> Result<vgc_analytics::CapturedSeriesResult, AppError> {
        validate_id(&id)?;
        let permit = self
            .processing
            .clone()
            .acquire_owned()
            .await
            .map_err(|_| error(ErrorCode::Busy))?;
        let path = self.jobs.db.clone();
        blocking(move || {
            let _permit = permit;
            results::resolve(&Library::open(&path)?, &id)
        })
        .await
    }

    pub async fn battle_observations(&self, id: String) -> Result<ProcessedGame, AppError> {
        self.process_game(id, false).await
    }

    pub async fn battle_reprocess(&self, id: String) -> Result<ProcessedGame, AppError> {
        self.process_game(id, true).await
    }

    async fn process_game(&self, id: String, force: bool) -> Result<ProcessedGame, AppError> {
        validate_id(&id)?;
        let permit = self
            .processing
            .clone()
            .acquire_owned()
            .await
            .map_err(|_| error(ErrorCode::Busy))?;
        let path = self.jobs.db.clone();
        blocking(move || {
            let _permit = permit;
            let mut library = Library::open(&path)?;
            if force {
                processing::reprocess(&mut library, &id)
            } else {
                processing::observations(&mut library, &id)
            }
        })
        .await
    }

    pub async fn battle_report(
        &self,
        filter: vgc_analytics::ReportFilter,
    ) -> Result<ReportResponse, AppError> {
        filter.validate()?;
        let permit = self
            .processing
            .clone()
            .acquire_owned()
            .await
            .map_err(|_| error(ErrorCode::Busy))?;
        let path = self.jobs.db.clone();
        blocking(move || {
            let _permit = permit;
            processing::report(&path, &filter)
        })
        .await
    }
}
