use gpui::{prelude::*, *};

use gpui_component::{button::ButtonVariants, *};

use vgc_application::Welcome;

use vgc_core::AppError;

use crate::ui;
use crate::workspace::{Event as WorkspaceEvent, Page, Workspace};

mod handlers;
mod state;
mod view;

pub(crate) use state::*;
