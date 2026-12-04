use super::{jobs, provider};
use crate::*;

impl Application {
    pub async fn library_list(
        &self,
        offset: u32,
        filter: LibraryFilter,
    ) -> Result<Vec<BattleSummary>, AppError> {
        Ok(self.library_page(offset, 50, filter).await?.battles)
    }

    pub async fn library_page(
        &self,
        offset: u32,
        page_size: u32,
        filter: LibraryFilter,
    ) -> Result<LibraryPage, AppError> {
        self.with_manual_sets(move |library| {
            let games = teams::automatic_filter_games(library, filter.team_id.as_deref())?;
            library.list_page_with_team_games(offset, page_size, &filter, &games)
        })
        .await
    }

    pub async fn library_options(&self) -> Result<LibraryOptions, AppError> {
        let path = self.jobs.db.clone();
        blocking(move || Library::open(&path)?.options()).await
    }

    pub async fn grouped_library_page(
        &self,
        offset: u32,
        page_size: u32,
        filter: LibraryFilter,
    ) -> Result<vgc_core::GroupedLibraryPage, AppError> {
        self.with_manual_sets(move |library| {
            let games = teams::automatic_filter_games(library, filter.team_id.as_deref())?;
            library.grouped_battle_page(offset, page_size, &filter, &games)
        })
        .await
    }

    pub async fn library_source(&self, id: String) -> Result<SavedSource, AppError> {
        let path = self.jobs.db.clone();
        blocking(move || {
            let source = Library::open(&path)?.source(&id)?;
            vgc_replay_parser::prepare(source.log.as_bytes(), "saved-local")?;
            Ok(source)
        })
        .await
    }

    /// Explicit persisted series links, including games outside the visible library page.
    pub async fn series_games(&self, id: String) -> Result<Vec<BattleSummary>, AppError> {
        validate_id(&id)?;
        let path = self.jobs.db.clone();
        blocking(move || {
            let library = Library::open(&path)?;
            let anchor = library.source(&id)?.summary;
            Ok(library
                .result_sources(&id)?
                .into_iter()
                .map(|source| source.summary)
                .filter(|game| {
                    game.p1 == anchor.p1
                        && game.p2 == anchor.p2
                        && game.format == anchor.format
                        && game.series.as_ref().map(|s| s.best_of)
                            == anchor.series.as_ref().map(|s| s.best_of)
                })
                .collect())
        })
        .await
    }

    /// Only native, explicitly selected paths reach this method. The open handle
    /// is checked for type/size and bytes are preflighted before parsing.
    pub fn import_file(&self, selected: PathBuf) -> Result<String, AppError> {
        let (id, cancel) = self.jobs.begin(Phase::Reading)?;
        let jobs = self.jobs.clone();
        let job_id = id.clone();
        std::thread::spawn(move || {
            let bytes = jobs::selected_file(selected, &cancel, |bytes| {
                jobs.progress(&job_id, Phase::Reading, bytes)
            });
            jobs.finish_read(&job_id, bytes, "local-file");
        });
        Ok(id)
    }

    pub fn import_url(&self, url: String) -> Result<String, AppError> {
        self.import_url_using(url, provider::download)
    }

    fn import_url_using(
        &self,
        url: String,
        download: impl FnOnce(
            &str,
            Arc<std::sync::atomic::AtomicBool>,
            Box<dyn FnMut(usize) + Send>,
        ) -> Result<Vec<u8>, AppError>
        + Send
        + 'static,
    ) -> Result<String, AppError> {
        provider::replay_url(&url)?;
        let (id, cancel) = self.jobs.begin(Phase::Downloading)?;
        let jobs = self.jobs.clone();
        let job_id = id.clone();
        std::thread::spawn(move || {
            let progress_jobs = jobs.clone();
            let progress_id = job_id.clone();
            let bytes = download(
                &url,
                cancel,
                Box::new(move |bytes| {
                    progress_jobs.progress(&progress_id, Phase::Downloading, bytes)
                }),
            );
            jobs.finish_read(&job_id, bytes, "showdown-url");
        });
        Ok(id)
    }

    pub fn import_status(&self, id: &str) -> Result<ImportStatus, AppError> {
        self.jobs.status(id)
    }

    pub fn import_commit(&self, id: &str) -> Result<(), AppError> {
        self.jobs.commit(id)
    }

    pub fn import_cancel(&self, id: &str) -> Result<(), AppError> {
        self.jobs.cancel(id)
    }
}

#[cfg(all(test, unix))]
#[path = "tests.rs"]
mod tests;
