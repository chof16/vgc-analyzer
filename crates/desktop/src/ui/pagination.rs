use super::*;
use gpui_component::input::InputEvent;

const MAX_OFFSET: u32 = 1_000_000;

/// Bound already-loaded report/detail sections without truncating their data.
pub(crate) fn page_range(page: usize, count: usize) -> std::ops::Range<usize> {
    let start = page.min(count.saturating_sub(1) / 10) * 10;
    start..start.saturating_add(10).min(count)
}

pub(crate) fn section_pager(
    id: impl Into<SharedString>,
    page: usize,
    count: usize,
    cx: &Context<Workspace>,
    change: impl Fn(&mut Workspace, usize) + Clone + 'static,
) -> Div {
    if count <= 10 {
        return div().hidden();
    }
    let id = id.into();
    let range = page_range(page, count);
    let page = range.start / 10;
    let previous = change.clone();
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_2()
        .child(
            action(SharedString::from(format!("{id}-previous")), "Previous")
                .disabled(page == 0)
                .on_click(cx.listener(move |view, _, _, cx| {
                    previous(view, page.saturating_sub(1));
                    cx.notify();
                })),
        )
        .child(muted(format!(
            "{}–{} of {count}",
            range.start + 1,
            range.end
        )))
        .child(
            action(SharedString::from(format!("{id}-next")), "Next")
                .disabled(range.end == count)
                .on_click(cx.listener(move |view, _, _, cx| {
                    change(view, page + 1);
                    cx.notify();
                })),
        )
}

fn page_offset(value: &str, size: u32) -> Option<u32> {
    let value = value.trim();
    if value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) || !(1..=50).contains(&size) {
        return None;
    }
    value
        .parse::<u32>()
        .ok()?
        .checked_sub(1)?
        .checked_mul(size)
        .filter(|offset| *offset <= MAX_OFFSET)
}

/// The displayed list remains committed while a requested page is being read.
/// An empty destination silently restores the current input and list.
pub(crate) struct PageJump {
    pub(crate) input: Entity<InputState>,
    pending: Option<u32>,
    shown_page: u32,
    _submit: Subscription,
}

impl PageJump {
    pub(crate) fn new(
        window: &mut Window,
        cx: &mut Context<Workspace>,
        submit: fn(&mut Workspace, &mut Window, &mut Context<Workspace>),
    ) -> Self {
        let input = input("", 32, window, cx);
        input.update(cx, |s, cx| s.set_value("1", window, cx));
        let subscription = cx.subscribe_in(
            &input,
            window,
            move |view, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    submit(view, window, cx);
                }
            },
        );
        Self {
            input,
            pending: None,
            shown_page: 1,
            _submit: subscription,
        }
    }

    pub(crate) fn offset(&self, current: u32) -> u32 {
        self.pending.unwrap_or(current)
    }

    pub(crate) fn cancel(&mut self) {
        self.pending = None;
        self.shown_page = 0;
    }

    pub(crate) fn restore(
        &mut self,
        current: u32,
        size: u32,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        self.pending = None;
        self.shown_page = current / size + 1;
        self.input.update(cx, |s, cx| {
            s.set_value(self.shown_page.to_string(), window, cx)
        });
        cx.notify();
    }

    pub(crate) fn request(
        &mut self,
        current: u32,
        size: u32,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) -> bool {
        let target = page_offset(&self.input.read(cx).value(), size);
        if let Some(target) = target.filter(|target| *target != current) {
            self.pending = Some(target);
            true
        } else {
            self.restore(current, size, window, cx);
            false
        }
    }

    pub(crate) fn step(
        &mut self,
        current: u32,
        size: u32,
        next: bool,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) -> bool {
        let target = if next {
            current.checked_add(size)
        } else {
            current.checked_sub(size)
        };
        if let Some(target) = target.filter(|target| *target <= MAX_OFFSET) {
            self.input.update(cx, |s, cx| {
                s.set_value((target / size + 1).to_string(), window, cx)
            });
            self.pending = Some(target);
            true
        } else {
            self.restore(current, size, window, cx);
            false
        }
    }

    pub(crate) fn complete(
        &mut self,
        empty: bool,
        current: &mut u32,
        size: u32,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) -> bool {
        let pending = self.pending.take();
        if let Some(target) = pending {
            if empty && target > 0 {
                self.restore(*current, size, window, cx);
                return false;
            }
            *current = target;
        }
        if pending.is_some() || self.shown_page != *current / size + 1 {
            self.restore(*current, size, window, cx);
        }
        true
    }

    pub(crate) fn failed(
        &mut self,
        current: u32,
        size: u32,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        if self.pending.is_some() {
            self.restore(current, size, window, cx);
        }
    }

    pub(crate) fn control(&self, go: Button, disabled: bool) -> Div {
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(muted("Page"))
            .child(
                div()
                    .w(px(58.))
                    .flex_none()
                    .child(Input::new(&self.input).large().disabled(disabled)),
            )
            .child(go.disabled(disabled))
    }
}

/// Shared footer. Its groups wrap together, with enough room for numeric values.
pub(crate) fn pagination(
    label: &'static str,
    sizes: &Choices,
    previous: Button,
    page: Div,
    next: Button,
    count: String,
) -> Div {
    div()
        .flex_shrink_0()
        .border_t_1()
        .border_color(rgb(palette::BORDER_SOFT))
        .pt_3()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_center()
        .gap_2()
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(muted(label))
                .child(
                    div()
                        .w(px(82.))
                        .h(px(CONTROL_HEIGHT))
                        .flex_none()
                        .child(Select::new(sizes).large().w_full().menu_width(px(100.))),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(previous)
                .child(page)
                .child(next),
        )
        .child(muted(count))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[::core::prelude::v1::test]
    fn section_pages_remain_bounded_after_population_changes() {
        assert_eq!(page_range(0, 0), 0..0);
        assert_eq!(page_range(1, 25), 10..20);
        assert_eq!(page_range(2, 25), 20..25);
        assert_eq!(page_range(usize::MAX, 25), 20..25);
        assert_eq!(page_range(4, 3), 0..3);
    }
    #[::core::prelude::v1::test]
    fn page_numbers_reject_invalid_input_and_bound_database_offsets() {
        for value in [
            "",
            " ",
            "0",
            "-1",
            "+2",
            "1.5",
            "1e2",
            "abc",
            "１",
            "4294967296",
            "9999999999999999999999999999999999",
            "100002",
        ] {
            assert_eq!(page_offset(value, 10), None, "{value}");
        }
        assert_eq!(page_offset("1", 50), Some(0));
        assert_eq!(page_offset(" 02 ", 25), Some(25));
        assert_eq!(page_offset("100001", 10), Some(MAX_OFFSET));
        assert_eq!(page_offset("20002", 50), None);
        assert_eq!(page_offset("4294967295", 50), None);
        assert_eq!(page_offset("1", 0), None);
    }
}
