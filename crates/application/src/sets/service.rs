use super::contracts::*;
use crate::*;
use vgc_analytics::{ManualSetReport, assess_manual_set, manual_set_report};

use vgc_core::{
    ManualGameDetails, ManualSet, ManualSetFilter, ManualSetOptions, NotePage, NoteTarget,
    RecordNote, SetDetails, Side,
};

fn view(library: &Library, saved: ManualSet) -> Result<ManualSetView, AppError> {
    let mut games = Vec::new();
    let mut bytes = 0;
    for game in &saved.games {
        let mut item = ManualSetGameView {
            id: game.id.clone(),
            own_label: "Your submitted team".into(),
            own_preview: vec![],
            opponent_label: saved
                .details
                .opponent
                .clone()
                .unwrap_or("Opponent unknown".into()),
            opponent_preview: vec![],
            replay: None,
        };
        if let Some(link) = &game.replay {
            let summary = library.manual_replay_summary(&link.canonical_id)?;
            item.replay = Some(summary.clone());
            let (own, opponent) = if link.own_side == Side::P1 {
                (summary.preview.p1, summary.preview.p2)
            } else {
                (summary.preview.p2, summary.preview.p1)
            };
            item.own_preview = own;
            item.opponent_preview = opponent;
            let (own, opponent) = if link.own_side == Side::P1 {
                (summary.p1, summary.p2)
            } else {
                (summary.p2, summary.p1)
            };
            item.own_label = format!("{} · replay preview", own.as_deref().unwrap_or("Your side"));
            item.opponent_label = format!(
                "{} · replay preview",
                opponent.as_deref().unwrap_or("Opponent")
            );
            // Retain each side's identity. A missing replay preview can use
            // only a separately explicit submitted version, with its own label.
            let links = library.game_team_links(&link.canonical_id)?;
            if item.own_preview.is_empty() {
                if let Some(version) = links
                    .iter()
                    .find(|l| l.side == link.own_side)
                    .map(|l| &l.version_id)
                    .or(game.details.version_id.as_ref())
                {
                    let version = library.team_version(version)?;
                    item.own_label = format!(
                        "{} · submitted {} v{}",
                        own.as_deref().unwrap_or("Your side"),
                        version.team_name,
                        version.number
                    );
                    item.own_preview = version
                        .preview
                        .members
                        .iter()
                        .filter_map(|m| {
                            m.species
                                .as_ref()
                                .map(|s| s.name.as_ref().unwrap_or(&s.submitted).clone())
                        })
                        .collect();
                }
            }
            if item.opponent_preview.is_empty() {
                if let Some(version) = links
                    .iter()
                    .find(|l| l.side == link.own_side.opponent())
                    .map(|l| &l.version_id)
                {
                    let version = library.team_version(version)?;
                    item.opponent_label = format!(
                        "{} · submitted {} v{}",
                        opponent.as_deref().unwrap_or("Opponent"),
                        version.team_name,
                        version.number
                    );
                    item.opponent_preview = version
                        .preview
                        .members
                        .iter()
                        .filter_map(|m| {
                            m.species
                                .as_ref()
                                .map(|s| s.name.as_ref().unwrap_or(&s.submitted).clone())
                        })
                        .collect();
                }
            }
        } else if let Some(version) = &game.details.version_id {
            let version = library.team_version(version)?;
            item.own_label = format!("{} · v{} · submitted", version.team_name, version.number);
            item.own_preview = version
                .preview
                .members
                .iter()
                .filter_map(|m| {
                    m.species
                        .as_ref()
                        .map(|s| s.name.as_ref().unwrap_or(&s.submitted).clone())
                })
                .collect();
        }
        bytes += item
            .own_preview
            .iter()
            .chain(&item.opponent_preview)
            .map(String::len)
            .sum::<usize>();
        if bytes > vgc_core::MAX_PROCESSED_BYTES {
            return Err(error(ErrorCode::LimitExceeded));
        }
        games.push(item);
    }
    Ok(ManualSetView {
        assessment: assess_manual_set(&saved),
        saved,
        games,
    })
}

impl Application {
    pub async fn manual_replay_tabs(
        &self,
        replay_id: String,
    ) -> Result<Option<vgc_core::ManualReplayTabs>, AppError> {
        self.with_manual_sets(move |library| library.manual_replay_tabs(&replay_id))
            .await
    }
    pub(crate) async fn with_manual_sets<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mut Library) -> Result<T, AppError> + Send + 'static,
    ) -> Result<T, AppError> {
        let permit = self
            .processing
            .clone()
            .acquire_owned()
            .await
            .map_err(|_| error(ErrorCode::Busy))?;
        let path = self.jobs.db.clone();
        blocking(move || {
            let _permit = permit;
            work(&mut Library::open(&path)?)
        })
        .await
    }
    pub async fn manual_sets(&self, offset: u32) -> Result<ManualSetListing, AppError> {
        self.manual_sets_filtered(offset, 10, ManualSetFilter::default())
            .await
    }
    pub async fn set_capture_updates(
        &self,
        set_id: String,
        expected: u32,
        enabled: bool,
    ) -> Result<ManualSetView, AppError> {
        self.with_manual_sets(move |library| {
            let saved = library.set_capture_updates(&set_id, expected, enabled)?;
            view(library, saved)
        })
        .await
    }
    pub async fn manual_sets_filtered(
        &self,
        offset: u32,
        page_size: u32,
        filter: ManualSetFilter,
    ) -> Result<ManualSetListing, AppError> {
        self.with_manual_sets(move |library| {
            let games = teams::automatic_filter_games(library, filter.team_id.as_deref())?;
            let page =
                library.manual_set_page_with_team_games(offset, page_size, &filter, &games)?;
            Ok(ManualSetListing {
                sets: page
                    .sets
                    .into_iter()
                    .map(|s| view(library, s))
                    .collect::<Result<_, _>>()?,
                has_more: page.has_more,
            })
        })
        .await
    }
    pub async fn manual_set(&self, id: String) -> Result<ManualSetView, AppError> {
        self.with_manual_sets(move |library| view(library, library.manual_set(&id)?))
            .await
    }
    pub async fn manual_set_report(&self) -> Result<ManualSetReport, AppError> {
        self.manual_set_report_filtered(ManualSetFilter::default())
            .await
    }
    pub async fn manual_set_report_filtered(
        &self,
        filter: ManualSetFilter,
    ) -> Result<ManualSetReport, AppError> {
        self.with_manual_sets(move |library| {
            let games = teams::automatic_filter_games(library, filter.team_id.as_deref())?;
            manual_set_report(&library.manual_set_population_with_team_games(&filter, &games)?)
        })
        .await
    }
    pub async fn manual_set_options(&self) -> Result<ManualSetOptions, AppError> {
        self.with_manual_sets(move |library| library.manual_set_options())
            .await
    }
    pub async fn record_notes(
        &self,
        target: NoteTarget,
        offset: u32,
    ) -> Result<NotePage, AppError> {
        self.with_manual_sets(move |library| library.record_notes(&target, offset))
            .await
    }
    pub async fn write_record_note(
        &self,
        target: NoteTarget,
        id: String,
        expected: u32,
        text: String,
        remove: bool,
    ) -> Result<RecordNote, AppError> {
        self.with_manual_sets(move |library| {
            library.write_record_note(&target, &id, expected, &text, remove)
        })
        .await
    }
    /// Caller-owned UUID allows retrying a create request without creating a second set.
    pub async fn create_manual_set(
        &self,
        id: String,
        details: SetDetails,
    ) -> Result<ManualSetView, AppError> {
        self.with_manual_sets(move |library| {
            let saved = library.create_manual_set(&id, &details)?;
            view(library, saved)
        })
        .await
    }
    pub async fn update_manual_set(
        &self,
        id: String,
        expected: u32,
        details: SetDetails,
    ) -> Result<ManualSetView, AppError> {
        self.with_manual_sets(move |library| {
            let saved = library.update_manual_set(&id, expected, &details)?;
            view(library, saved)
        })
        .await
    }
    pub async fn save_manual_game(
        &self,
        set_id: String,
        expected: u32,
        game_id: String,
        details: ManualGameDetails,
    ) -> Result<ManualSetView, AppError> {
        self.with_manual_sets(move |library| {
            let saved = library.save_manual_game(&set_id, expected, &game_id, &details)?;
            view(library, saved)
        })
        .await
    }
    pub async fn reconcile_manual_game(
        &self,
        set_id: String,
        expected: u32,
        game_id: String,
        replay_id: Option<String>,
        own_side: Side,
    ) -> Result<ManualSetView, AppError> {
        self.with_manual_sets(move |library| {
            let saved = library.reconcile_manual_game(
                &set_id,
                expected,
                &game_id,
                replay_id.as_deref(),
                own_side,
            )?;
            view(library, saved)
        })
        .await
    }
    pub async fn remove_manual_game(
        &self,
        set_id: String,
        expected: u32,
        game_id: String,
    ) -> Result<ManualSetView, AppError> {
        self.with_manual_sets(move |library| {
            let saved = library.remove_manual_game(&set_id, expected, &game_id)?;
            view(library, saved)
        })
        .await
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
