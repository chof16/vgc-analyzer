use gpui::{prelude::*, *};

use gpui_component::{button::ButtonVariants, input::InputState, *};

use vgc_application::ImportStatus;

use vgc_core::AppError;

use crate::ui;
use crate::workspace::Event;
use crate::workspace::{Page, Workspace};
use vgc_application::Phase;

mod handlers;
mod state;
mod view;

pub(crate) use state::*;
