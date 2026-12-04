use gpui::{prelude::*, *};

use gpui_component::{
    button::{Button, ButtonVariants},
    date_picker::{DatePicker, DatePickerState},
    input::InputState,
    select::SelectState,
    *,
};

use vgc_core::BattleSummary;

use crate::workspace::{Choices, Workspace};
use gpui_component::{input::Input, select::Select};

mod pagination;
pub(crate) mod palette;
pub(crate) use pagination::{PageJump, page_range, pagination, section_pager};
pub(crate) const CONTROL_HEIGHT: f32 = 44.;
pub(crate) const MATCHUP_CARD_WIDTH: f32 = 864.;
pub(crate) const NOTE_ROWS: (usize, usize) = (3, 10);

pub(crate) fn button(id: impl Into<ElementId>) -> Button {
    // gpui-component 0.5 keeps even Large buttons at 32 px. Set the actual
    // height explicitly to match Large inputs, selects and date pickers.
    Button::new(id)
        .large()
        .h(px(CONTROL_HEIGHT))
        .min_h(px(CONTROL_HEIGHT))
}

pub(crate) fn input(
    placeholder: &str,
    max: usize,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) -> Entity<InputState> {
    cx.new(|cx| {
        InputState::new(window, cx)
            .placeholder(placeholder.to_string())
            .validate(move |value, _| value.len() <= max && !value.chars().any(char::is_control))
    })
}

pub(crate) fn notes_input(
    placeholder: &str,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) -> Entity<InputState> {
    // gpui-component's validate callback is restricted to single-line mode.
    // Typed service/persistence boundaries independently validate multiline notes.
    cx.new(|cx| {
        InputState::new(window, cx)
            .placeholder(placeholder.to_string())
            .auto_grow(NOTE_ROWS.0, NOTE_ROWS.1)
    })
}

pub(crate) fn choices(
    items: Vec<String>,
    selected: Option<usize>,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) -> Choices {
    cx.new(|cx| SelectState::new(items, selected.map(IndexPath::new), window, cx))
}

pub(crate) fn text(input: &Entity<InputState>, cx: &App) -> String {
    input.read(cx).value().trim().to_string()
}

pub(crate) fn optional(input: &Entity<InputState>, cx: &App) -> Option<String> {
    let value = text(input, cx);
    (!value.is_empty()).then_some(value)
}

pub(crate) fn selected(input: &Choices, cx: &App) -> String {
    input.read(cx).selected_value().cloned().unwrap_or_default()
}

pub(crate) fn field(label: &str, input: &Entity<InputState>) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .min_w(px(145.))
        .flex_1()
        .child(muted(label.to_string()))
        .child(Input::new(input).large())
}

pub(crate) fn select(label: &str, input: &Choices, placeholder: &str) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .min_w(px(160.))
        .flex_1()
        .child(muted(label.to_string()))
        .child(
            Select::new(input)
                .large()
                .placeholder(placeholder.to_string()),
        )
}

pub(crate) fn muted(value: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(15.))
        .text_color(rgb(palette::MUTED))
        .child(value.into())
}

pub(crate) fn quantity(count: usize, singular: &str, plural: &str) -> String {
    format!("{count} {}", if count == 1 { singular } else { plural })
}

pub(crate) fn heading(value: impl Into<SharedString>) -> Div {
    div().text_size(px(26.)).font_semibold().child(value.into())
}

pub(crate) fn section(value: impl Into<SharedString>) -> Div {
    div().text_size(px(20.)).font_semibold().child(value.into())
}

pub(crate) fn panel() -> Div {
    div().flex().flex_col().items_start().gap_5().w_full()
}

pub(crate) fn content_width(window: &Window) -> Pixels {
    // Native scroll containers measure children intrinsically. Anchor the
    // content to the shared 24 px gutters before percentage-width cards layout.
    px((f32::from(window.viewport_size().width) - 48.).max(1.))
}

pub(crate) fn row() -> Div {
    div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_end()
        .gap_3()
        .w_full()
}

pub(crate) fn preview_pair() -> Div {
    div().flex().w_full().min_w_0().items_start().gap_3()
}

/// An explicit series has its own frame; individual games remain nested white
/// cards. A centered score belongs to the same two participant columns.
pub(crate) fn record_card(series: bool) -> Div {
    panel()
        .p_4()
        .gap_4()
        .border_1()
        .border_color(rgb(palette::BORDER))
        .rounded_lg()
        .bg(rgb(if series {
            palette::GROUP
        } else {
            palette::SURFACE
        }))
}

pub(crate) fn record_kind(label: impl Into<SharedString>) -> Div {
    div()
        .w_full()
        .min_w_0()
        .font_semibold()
        .text_size(px(15.))
        .text_color(rgb(palette::TEXT))
        .child(label.into())
}

pub(crate) fn matchup_list_item(card: Div) -> Div {
    div().w_full().flex().justify_center().pb_3().child(
        card.flex_1()
            .min_w_0()
            .max_w(px(MATCHUP_CARD_WIDTH))
            .p_3()
            .gap_2(),
    )
}

pub(crate) fn game_card_header(number: u32, outcome: String) -> Div {
    row()
        .items_center()
        .gap_2()
        .child(section(format!("Game {number}")))
        .child(div().flex_1().min_w(px(120.)).child(muted(outcome)))
}

pub(crate) fn matchup_score(
    left: Div,
    right: Div,
    score: Option<String>,
    caption: Option<&'static str>,
) -> Div {
    let caption = caption.filter(|_| score.is_some());
    div()
        .flex()
        .gap_2()
        .w_full()
        .max_w(px(800.))
        .mx_auto()
        .min_w_0()
        .child(div().flex_1().min_w_0().child(left))
        .child(
            div()
                .flex_none()
                .w(px(84.))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_1()
                .child(
                    div()
                        .text_size(px(32.))
                        .font_bold()
                        .child(score.unwrap_or_else(|| "—".into())),
                )
                .when_some(caption, |view, label| {
                    view.child(muted(label).text_center())
                }),
        )
        .child(div().flex_1().min_w_0().child(right))
}

pub(crate) fn glyph(name: &'static str) -> Icon {
    Icon::default().path(SharedString::from(format!("icons/{name}.svg")))
}

pub(crate) fn action(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Button {
    button(id)
        .label(label)
        .outline()
        .border_color(rgb(palette::BORDER))
}

pub(crate) fn back(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Button {
    button(id)
        .label(label)
        .icon(Icon::default().path("icons/arrow-left.svg"))
        .ghost()
}

pub(crate) fn disclosure(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    expanded: bool,
) -> Button {
    action(id, label)
        .icon(if expanded {
            IconName::ChevronDown
        } else {
            IconName::ChevronRight
        })
        .selected(expanded)
}

pub(crate) fn error(value: impl Into<SharedString>) -> Div {
    div().text_color(rgb(palette::DANGER)).child(value.into())
}

pub(crate) fn saved_at(value: &str) -> String {
    saved_at_in(value, &chrono::Local)
}

fn saved_at_in<T: chrono::TimeZone>(value: &str, zone: &T) -> String
where
    T::Offset: std::fmt::Display,
{
    chrono::DateTime::parse_from_rfc3339(value)
        .ok()
        .map(|date| {
            date.with_timezone(zone)
                .format("%-d %b %Y, %H:%M")
                .to_string()
        })
        .unwrap_or_else(|| "Date unavailable".into())
}

pub(crate) fn outcome(value: &vgc_core::Outcome, battle: &BattleSummary) -> String {
    match value {
        vgc_core::Outcome::P1Win => format!("{} won", battle.p1.as_deref().unwrap_or("Player 1")),
        vgc_core::Outcome::P2Win => format!("{} won", battle.p2.as_deref().unwrap_or("Player 2")),
        vgc_core::Outcome::Draw => "Draw".into(),
        vgc_core::Outcome::Unknown => "Result unknown".into(),
    }
}

pub(crate) fn filter_field(label: &'static str, control: impl IntoElement) -> Div {
    div()
        .min_w_0()
        .flex()
        .flex_col()
        .gap_2()
        .child(muted(label).whitespace_nowrap())
        .child(div().w_full().h_11().child(control))
}

/// Selection never changes the toolbar layout. Full labels remain available
/// in the wider dropdown; the closed native select truncates long values.
pub(crate) fn filter_date(label: &'static str, date: &Entity<DatePickerState>) -> Div {
    filter_field(
        label,
        DatePicker::new(date)
            .large()
            .w_full()
            .placeholder("Any date")
            .number_of_months(1)
            .cleanable(true),
    )
    .w(px(152.))
    .flex_none()
}

pub(crate) fn filter_choice(
    label: &'static str,
    choice: &Choices,
    minimum: f32,
    window: &Window,
) -> Div {
    let available = (f32::from(window.viewport_size().width) - 48.).max(160.);
    let width = minimum.min(available);
    filter_field(
        label,
        Select::new(choice)
            .large()
            .w_full()
            .h_11()
            .menu_width(px(width.max(420.).min(available))),
    )
    .w(px(width))
    .flex_none()
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
