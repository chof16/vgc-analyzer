use super::contracts::*;
use crate::imports::provider as replay_provider;
use crate::*;
use std::sync::atomic::AtomicBool;

use vgc_core::{
    GameTeamLink, MAX_TEAM_BYTES, Side, TeamPage, TeamRuleset, TeamSource, TeamSummary,
    TeamVersion, TeamVersionSummary,
};

enum TeamInput {
    Text(String),
    Link(String),
}

pub(crate) fn automatic_filter_games(
    library: &Library,
    team_id: Option<&str>,
) -> Result<Vec<String>, AppError> {
    let Some(team_id) = team_id else {
        return Ok(vec![]);
    };
    validate_id(team_id)?;
    Ok(
        vgc_analytics::automatic_team_record(team_id, &library.team_record_population(team_id)?)?
            .automatic_game_ids,
    )
}

fn team_error(mut failure: AppError) -> AppError {
    failure.message = match failure.code {
        ErrorCode::InvalidInput => "Invalid team input. Use a specific Poképaste, VRPastes or Showdown link, or paste a bounded Showdown/Poképaste team export.",
        ErrorCode::Unsupported => "This team response or generation is unsupported. Use a Gen 9 Scarlet/Violet or Champions paste.",
        ErrorCode::Inaccessible => "This paste is unavailable, deleted or protected. Use an accessible share link.",
        ErrorCode::RateLimited => "The paste provider is busy. Retry later.",
        ErrorCode::Conflict => "This game's team link changed. Reload its links before replacing it.",
        ErrorCode::Busy => "Another data operation is active. Retry shortly.",
        _ => return failure,
    }.into();
    failure
}

impl Application {
    pub async fn team_record_revision(&self) -> Result<[i64; 7], AppError> {
        self.with_manual_sets(|library| library.team_record_revision())
            .await
    }
    pub async fn linked_team_record(
        &self,
        team_id: String,
    ) -> Result<vgc_analytics::LinkedTeamRecord, AppError> {
        validate_id(&team_id)?;
        let permit = self
            .processing
            .clone()
            .acquire_owned()
            .await
            .map_err(|_| error(ErrorCode::Busy))?;
        let path = self.jobs.db.clone();
        blocking(move || {
            let _permit = permit;
            vgc_analytics::automatic_team_record(
                &team_id,
                &Library::open(&path)?.team_record_population(&team_id)?,
            )
        })
        .await
    }
    /// Explicit raw-text import; the same bounded parser and immutable save path
    /// are used for provider links. This does not expose a custom team builder.
    pub async fn preview_team(
        &self,
        text: String,
        generation: Option<u8>,
        format: Option<String>,
        cancel: TeamCancellation,
    ) -> Result<TeamDraft, AppError> {
        self.preview_team_in_ruleset(text, generation, format, TeamRuleset::Standard, cancel)
            .await
    }

    pub async fn preview_team_in_ruleset(
        &self,
        text: String,
        generation: Option<u8>,
        format: Option<String>,
        ruleset: TeamRuleset,
        cancel: TeamCancellation,
    ) -> Result<TeamDraft, AppError> {
        self.preview_team_using(
            TeamInput::Text(text),
            generation,
            format,
            ruleset,
            cancel,
            |_, _| Err(error(ErrorCode::Unsupported)),
        )
        .await
    }

    pub async fn preview_team_link(
        &self,
        url: String,
        ruleset: TeamRuleset,
        format: Option<String>,
        cancel: TeamCancellation,
    ) -> Result<TeamDraft, AppError> {
        self.preview_team_using(
            TeamInput::Link(url),
            Some(9),
            format,
            ruleset,
            cancel,
            |location, cancel| {
                replay_provider::download_validated(
                    location.url.clone(),
                    location.host,
                    if location.source == TeamSource::Pokepaste {
                        "text/plain"
                    } else {
                        "application/json"
                    },
                    MAX_TEAM_BYTES,
                    cancel,
                    |_| {},
                )
            },
        )
        .await
    }

    async fn preview_team_using(
        &self,
        input: TeamInput,
        generation: Option<u8>,
        format: Option<String>,
        ruleset: TeamRuleset,
        cancel: TeamCancellation,
        download: impl FnOnce(&super::provider::Location, Arc<AtomicBool>) -> Result<Vec<u8>, AppError>
        + Send
        + 'static,
    ) -> Result<TeamDraft, AppError> {
        // Provider locations and generation are rejected before any request.
        if generation.is_some_and(|g| g != 9) {
            return Err(team_error(error(ErrorCode::Unsupported)));
        }
        let (text, location) = match input {
            TeamInput::Text(text) => {
                vgc_pokemon_data::preflight(text.as_bytes())?;
                (Some(text), None)
            }
            TeamInput::Link(url) => (
                None,
                Some(super::provider::location(&url).map_err(team_error)?),
            ),
        };
        let permit = self
            .processing
            .clone()
            .try_acquire_owned()
            .map_err(|_| team_error(error(ErrorCode::Busy)))?;
        blocking(move || {
            let _permit = permit;
            cancel.check()?;
            let (acquired, source) = if let Some(location) = location {
                let bytes = download(&location, cancel.0.clone())?;
                cancel.check()?;
                let acquired = super::provider::decode(&location, &bytes)?;
                (acquired, location.source)
            } else {
                (
                    super::provider::Acquired {
                        text: text.ok_or_else(|| error(ErrorCode::InvalidInput))?,
                        title: None,
                        original: None,
                        format: None,
                        note: None,
                    },
                    TeamSource::Manual,
                )
            };
            let format = format.or(acquired.format);
            if format.as_ref().is_some_and(|f| {
                let id = vgc_pokemon_data::showdown_id(f);
                id.strip_prefix("gen")
                    .and_then(|s| s.chars().next())
                    .is_some_and(|g| g.is_ascii_digit() && g != '9')
            }) {
                return Err(error(ErrorCode::Unsupported));
            }
            let mut preview = vgc_pokemon_data::parse_with_ruleset(
                acquired.text.as_bytes(),
                generation,
                format,
                ruleset,
            )?;
            preview.original_import = acquired.original;
            if let Some(note) = acquired.note {
                preview.diagnostics.push(vgc_core::TeamDiagnostic {
                    line: 0,
                    blocking: false,
                    message: note.into(),
                });
            }
            cancel.check()?;
            Ok(TeamDraft {
                preview,
                source,
                note: acquired.note,
                suggested_name: acquired.title.unwrap_or_else(|| "Imported team".into()),
            })
        })
        .await
        .map_err(team_error)
    }

    pub async fn save_team(
        &self,
        team_id: Option<String>,
        name: String,
        draft: TeamDraft,
    ) -> Result<TeamVersion, AppError> {
        if let Some(id) = &team_id {
            validate_id(id)?;
        }
        let name = if name.trim().is_empty() {
            draft.suggested_name.clone()
        } else {
            name
        };
        if !vgc_pokemon_data::label(&name) {
            return Err(team_error(error(ErrorCode::InvalidInput)));
        }
        let permit = self
            .processing
            .clone()
            .try_acquire_owned()
            .map_err(|_| team_error(error(ErrorCode::Busy)))?;
        let path = self.jobs.db.clone();
        blocking(move || {
            let _permit = permit;
            let mut preview = vgc_pokemon_data::parse_with_ruleset(
                draft.preview.text.as_bytes(),
                draft.preview.generation,
                draft.preview.format,
                draft.preview.ruleset,
            )?;
            preview.original_import = draft.preview.original_import;
            if let Some(note) = draft.note {
                preview.diagnostics.push(vgc_core::TeamDiagnostic {
                    line: 0,
                    blocking: false,
                    message: note.into(),
                });
            }
            Library::open(&path)?.save_team_version(
                team_id.as_deref(),
                &name,
                &preview,
                draft.source,
            )
        })
        .await
        .map_err(team_error)
    }

    pub async fn teams(&self, offset: u32) -> Result<Vec<TeamSummary>, AppError> {
        let path = self.jobs.db.clone();
        blocking(move || Library::open(&path)?.teams(offset)).await
    }
    pub async fn team_page(&self, offset: u32, page_size: u32) -> Result<TeamPage, AppError> {
        let path = self.jobs.db.clone();
        blocking(move || Library::open(&path)?.team_page(offset, page_size)).await
    }
    pub async fn archive_team(&self, id: String) -> Result<(), AppError> {
        validate_id(&id)?;
        let path = self.jobs.db.clone();
        blocking(move || Library::open(&path)?.archive_team(&id)).await
    }
    pub async fn team_player(&self) -> Result<String, AppError> {
        let path = self.jobs.db.clone();
        blocking(move || Library::open(&path)?.team_player()).await
    }
    pub async fn set_team_player(&self, player: String) -> Result<(), AppError> {
        let path = self.jobs.db.clone();
        blocking(move || Library::open(&path)?.set_team_player(player.trim())).await
    }
    pub async fn team_versions(
        &self,
        team_id: String,
        offset: u32,
    ) -> Result<Vec<TeamVersionSummary>, AppError> {
        let path = self.jobs.db.clone();
        blocking(move || Library::open(&path)?.team_versions(&team_id, offset)).await
    }
    pub async fn team_version(&self, id: String) -> Result<TeamVersion, AppError> {
        let path = self.jobs.db.clone();
        blocking(move || Library::open(&path)?.team_version(&id)).await
    }
    pub async fn game_team_links(&self, id: String) -> Result<Vec<GameTeamLink>, AppError> {
        let path = self.jobs.db.clone();
        blocking(move || Library::open(&path)?.game_team_links(&id)).await
    }
    pub async fn link_team(
        &self,
        game_id: String,
        side: Side,
        version_id: Option<String>,
        expected: Option<String>,
    ) -> Result<Vec<GameTeamLink>, AppError> {
        let path = self.jobs.db.clone();
        blocking(move || {
            Library::open(&path)?.link_team_version(
                &game_id,
                side,
                version_id.as_deref(),
                expected.as_deref(),
            )
        })
        .await
        .map_err(team_error)
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
