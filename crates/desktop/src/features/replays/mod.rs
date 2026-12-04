use gpui::{prelude::*, *};

use gpui_component::{button::ButtonVariants, date_picker::DatePickerState, input::InputState, *};

use std::{
    collections::{HashMap, HashSet},
    time::Duration,
};

use vgc_core::{AppError, BattleSummary, LibraryFilter, ProcessedGame, SavedSource};

use crate::ui;
use crate::workspace::{Choices, Page, Workspace};
use gpui_component::{input::Input, select::Select};
use vgc_analytics::CapturedSeriesResult;

use crate::workspace::Event;
use vgc_core::Side;

mod handlers;
pub(crate) mod notes;
mod state;
mod view;

pub(crate) use handlers::ratings_from_game;
pub(crate) use state::*;
