//! User-selected Coolors palette. Connection states retain semantic colors.
use gpui::rgb;
use gpui_component::Theme;

pub(crate) const BACKGROUND: u32 = 0xfff9fb;
pub(crate) const SURFACE: u32 = 0xffffff;
pub(crate) const GROUP: u32 = 0xf0eef1;
pub(crate) const BORDER: u32 = 0xd3d4d9;
pub(crate) const BORDER_SOFT: u32 = 0xe7e5e9;
pub(crate) const TEXT: u32 = 0x252627;
pub(crate) const MUTED: u32 = 0x62646b;
pub(crate) const NAV_INACTIVE: u32 = 0x747477;
pub(crate) const NAV_ACTIVE: u32 = 0x000000;
pub(crate) const DANGER: u32 = 0xbb0a21;
pub(crate) const CHART: u32 = 0x4b88a2;
const HOVER: u32 = 0x3a3b3d;
const ACTIVE: u32 = 0x161718;
const SELECTED: u32 = 0xe2edf2;

pub(crate) fn apply(theme: &mut Theme) {
    let colors = &mut theme.colors;
    colors.background = rgb(SURFACE).into();
    colors.foreground = rgb(TEXT).into();
    colors.border = rgb(BORDER).into();
    colors.input = rgb(BORDER).into();
    colors.muted = rgb(GROUP).into();
    colors.muted_foreground = rgb(MUTED).into();
    colors.primary = rgb(TEXT).into();
    colors.primary_hover = rgb(HOVER).into();
    colors.primary_active = rgb(ACTIVE).into();
    colors.primary_foreground = rgb(SURFACE).into();
    colors.danger = rgb(DANGER).into();
    colors.danger_hover = rgb(0xa1091c).into();
    colors.danger_active = rgb(0x850717).into();
    colors.danger_foreground = rgb(SURFACE).into();
    colors.accent = rgb(SELECTED).into();
    colors.accent_foreground = rgb(TEXT).into();
    colors.secondary = rgb(GROUP).into();
    colors.secondary_hover = rgb(SELECTED).into();
    colors.secondary_active = rgb(BORDER).into();
    colors.secondary_foreground = rgb(TEXT).into();
    colors.ring = rgb(CHART).into();
    colors.list = rgb(SURFACE).into();
    colors.list_hover = rgb(GROUP).into();
    colors.list_active = rgb(SELECTED).into();
    colors.list_active_border = rgb(CHART).into();
}
