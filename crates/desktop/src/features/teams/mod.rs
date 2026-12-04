use gpui::{prelude::*, *};

use gpui_component::{
    button::{Button, ButtonVariants},
    input::{InputEvent, InputState},
    select::{SelectEvent, SelectState},
    *,
};

use std::{collections::HashMap, future::Future, sync::Arc};

use vgc_application::Application as Services;

use vgc_core::AppError;

use crate::ui;
use crate::workspace::{Choices, Page, Workspace};
use vgc_application::{TeamCancellation, TeamDraft};

use vgc_core::{TeamPage, TeamPreview, TeamRuleset, TeamSummary, TeamVersion, TeamVersionSummary};

mod dialogs;
mod handlers;
mod rows;
mod state;
mod view;

pub(crate) use state::*;
use view::*;
