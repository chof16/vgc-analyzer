use gpui::{prelude::*, *};

use gpui_component::{button::Button, input::InputState, *};

use std::time::Duration;

use crate::ui;
use crate::workspace::Workspace;
use gpui_component::input::Input;
use vgc_core::AppError;

use vgc_core::{NotePage, NoteTarget, RecordNote};

mod handlers;
mod state;
mod view;

pub(crate) use state::*;
