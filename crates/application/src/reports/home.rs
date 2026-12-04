use super::contracts::*;
use crate::*;

fn rating_options(library: &Library) -> Result<HomeRatingOptions, AppError> {
    let mut player = library.auto_set_status()?.settings.player;
    if player.is_empty() {
        player = library.team_player()?;
    }
    let contexts = library
        .recorded_report_contexts()?
        .into_iter()
        .map(|(format, generation)| HomeRatingContext { format, generation })
        .collect();
    Ok(HomeRatingOptions { player, contexts })
}

fn teams(library: &Library) -> Result<Vec<HomeTeam>, AppError> {
    // Match saved Teams: active logical identities, newest creation first.
    // Version append does not turn an older logical team into a new team.
    library
        .team_page(0, 10)?
        .teams
        .into_iter()
        .take(3)
        .map(|team| {
            let latest = library
                .team_versions(&team.id, 0)?
                .into_iter()
                .next()
                .ok_or_else(|| error(ErrorCode::Persistence))?;
            let version = library.team_version(&latest.id)?;
            let record = library
                .team_record_population(&team.id)
                .and_then(|population| vgc_analytics::automatic_team_record(&team.id, &population));
            Ok(HomeTeam { version, record })
        })
        .collect()
}

impl Application {
    /// A finite background read, independent from the observed report scope.
    /// Section failures stay separate so offline/partial data remain usable.
    pub async fn home_overview(&self) -> Result<HomeOverview, AppError> {
        self.with_manual_sets(|library| {
            let rating_options = rating_options(library);
            let teams = teams(library);
            let activity = library.recent_activity().map(|items| {
                items
                    .into_iter()
                    .map(|item| match item {
                        vgc_persistence::RecentActivity::Game(game) => HomeActivity::Game(game),
                        vgc_persistence::RecentActivity::Set(set) => {
                            HomeActivity::Set(Box::new(crate::ManualSetView::from(*set)))
                        }
                    })
                    .collect()
            });
            Ok(HomeOverview {
                rating_options,
                teams,
                activity,
            })
        })
        .await
    }
}

#[cfg(test)]
#[path = "home_tests.rs"]
mod tests;
