use gpui::{prelude::*, *};

use gpui_component::{
    button::{Button, ButtonVariants},
    progress::Progress,
    switch::Switch,
    *,
};

use std::{
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

use vgc_application::{
    AvailableUpdate, InstallMode, ManualReason, UpdateCheck, UpdateProgress, UpdateSettings,
};

use vgc_core::AppError;

use crate::ui;
use crate::workspace::{Event as WorkspaceEvent, Workspace};

mod handlers;
mod labels;
mod state;
mod view;

pub(crate) use state::*;
