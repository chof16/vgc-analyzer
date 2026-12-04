use gpui::{prelude::*, *};

use gpui_component::{
    button::ButtonVariants,
    date_picker::{DatePickerEvent, DatePickerState},
    input::InputState,
    select::SelectEvent,
    *,
};

use std::collections::{HashMap, HashSet};

use vgc_core::{AppError, BattleSummary, LibraryFilter, LibraryPage};

use crate::ui;
use crate::workspace::{Choices, Workspace};

use vgc_analytics::SetResultBasis;

use vgc_application::{ManualSetListing, ManualSetView};

use vgc_core::{
    ManualGameDetails, ManualSetFilter, ManualSetOptions, ReportedResult as R, SetDetails, Side,
    TeamPage, TeamVersionSummary,
};

mod handlers;
mod state;
mod view;

pub(crate) use view::{basis as set_result_basis, title as set_title};

pub(crate) use state::*;
use view::*;

mod detail;
mod game_editor;
mod replay_picker;
mod rows;
