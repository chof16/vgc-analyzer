use gpui::{prelude::*, *};

use gpui_component::{button::ButtonVariants, input::InputState, *};

use std::time::{Duration, Instant};

use vgc_application::{CaptureFailure, CaptureOverview, ListenerState, PairingOffer};

use vgc_core::AppError;

use crate::ui;
use crate::workspace::{Choices, Workspace};

use crate::workspace::Event;
use vgc_core::{AutoSetSettings, AutoSetStatus, AutoSetSyncResult};

mod failure;
mod handlers;
mod labels;
mod state;
mod view;

pub(crate) use failure::StatusFailure;
pub(crate) use state::*;
