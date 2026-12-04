use gpui::{prelude::*, *};

use gpui_component::{
    button::ButtonVariants,
    date_picker::{DatePickerEvent, DatePickerState},
    input::InputEvent,
    select::{SelectEvent, SelectState},
    *,
};

use std::{
    collections::{HashMap, HashSet},
    future::Future,
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

use vgc_application::{Application as Services, ImportStatus, ReportResponse};

use vgc_core::{
    AppError, BattleSummary, LibraryFilter, LibraryOptions, ProcessedGame, SavedSource,
};

use vgc_analytics::CapturedSeriesResult;

use crate::{
    features::{capture, imports, replays, reports, sets, settings, teams, welcome},
    ui,
};

use crate::features::replays::notes;
mod data;
mod events;
mod navigation;
mod runtime;
mod startup;
mod state;

pub(crate) use events::Event;
pub(crate) use navigation::Page;
pub use state::Workspace;
pub(crate) type Choices = Entity<SelectState<Vec<String>>>;
