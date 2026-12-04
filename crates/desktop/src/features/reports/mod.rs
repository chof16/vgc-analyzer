use gpui::{prelude::*, *};

use gpui_component::{
    button::{Button, ButtonVariants},
    input::InputState,
    *,
};

use vgc_application::ReportResponse;

use vgc_core::BattleSummary;

use crate::ui;
use crate::workspace::{Choices, Page, Workspace};
use vgc_analytics::ReportFilter;
use vgc_analytics::{GameRecord, GameResult, Rate};

mod handlers;
mod home;
mod rating_chart;
mod state;
mod team_insights;
mod team_statistics;
mod version_comparison;
mod view;

pub(crate) use home::win_rate_summary;
pub(crate) use state::*;
pub(crate) use team_statistics::TeamStatsState;
pub(crate) use version_comparison::ComparisonState;
