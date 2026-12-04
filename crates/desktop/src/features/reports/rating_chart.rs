use super::*;
use vgc_analytics::RecordedRating;

const CHART_HEIGHT: f32 = 216.;
const CHART_INSET: f32 = 12.;
const LABEL_HEIGHT: f32 = 20.;

fn range(samples: &[RecordedRating]) -> Option<(f64, f64)> {
    let low = samples.iter().filter_map(|s| s.rating).min()? as f64;
    let high = samples.iter().filter_map(|s| s.rating).max()? as f64;
    let lower = ((low - 25.).max(0.) / 50.).floor() * 50.;
    let upper = ((high + 25.) / 50.).ceil() * 50.;
    Some((lower, upper.max(lower + 50.)))
}

/// Native paint only: no chart dependency, webview, fabricated samples or
/// smoothing. Missing samples break the line and retain their x-axis position.
pub(super) fn chart(samples: &[RecordedRating]) -> Div {
    let Some((lower, upper)) = range(samples) else {
        return ui::muted("No recorded ratings for these games.");
    };
    let values: Vec<_> = samples.iter().map(|s| s.rating).collect();
    let first = samples.first().map(|s| ui::saved_at(&s.saved_at));
    let last = samples.last().map(|s| ui::saved_at(&s.saved_at));
    div()
        .w_full()
        .min_w_0()
        .flex_shrink_0()
        .flex()
        .flex_col()
        .gap_2()
        .child(
            div()
                .flex()
                .w_full()
                .gap_3()
                .child(
                    div()
                        .w(px(54.))
                        .h(px(CHART_HEIGHT))
                        .flex_shrink_0()
                        .relative()
                        .text_right()
                        .text_size(px(14.))
                        .text_color(rgb(crate::ui::palette::MUTED))
                        .children(
                            [upper, (upper + lower) / 2., lower]
                                .into_iter()
                                .enumerate()
                                .map(|(index, rating)| {
                                    div()
                                        .absolute()
                                        .right_0()
                                        .top(px(CHART_INSET
                                            + (CHART_HEIGHT - 2. * CHART_INSET) * index as f32
                                                / 2.
                                            - LABEL_HEIGHT / 2.))
                                        .h(px(LABEL_HEIGHT))
                                        .line_height(px(LABEL_HEIGHT))
                                        .child(format!("{rating:.0}"))
                                }),
                        ),
                )
                .child(
                    canvas(
                        |_, _, _| {},
                        move |bounds, _, window, _| {
                            let left = bounds.left() + px(4.);
                            let top = bounds.top() + px(CHART_INSET);
                            let width = (bounds.size.width - px(8.)).max(px(1.));
                            let height = bounds.size.height - px(2. * CHART_INSET);
                            for fraction in [0., 0.5, 1.] {
                                window.paint_quad(fill(
                                    Bounds::new(
                                        point(left, top + height * fraction),
                                        size(width, px(1.)),
                                    ),
                                    rgb(crate::ui::palette::BORDER_SOFT),
                                ));
                            }
                            let mut previous = None;
                            for (index, rating) in values.iter().enumerate() {
                                let Some(rating) = rating else {
                                    previous = None;
                                    continue;
                                };
                                let x = if values.len() == 1 {
                                    0.5
                                } else {
                                    index as f32 / (values.len() - 1) as f32
                                };
                                let y = ((f64::from(*rating) - lower) / (upper - lower)) as f32;
                                let position = point(left + width * x, top + height * (1. - y));
                                if let Some(previous) = previous {
                                    let mut path = PathBuilder::stroke(px(2.));
                                    path.move_to(previous);
                                    path.line_to(position);
                                    if let Ok(path) = path.build() {
                                        window.paint_path(path, rgb(ui::palette::CHART));
                                    }
                                }
                                let radius = if values.len() > 50 { 1.5 } else { 3. };
                                window.paint_quad(
                                    fill(
                                        Bounds::new(
                                            position - point(px(radius), px(radius)),
                                            size(px(radius * 2.), px(radius * 2.)),
                                        ),
                                        rgb(ui::palette::CHART),
                                    )
                                    .corner_radii(px(radius)),
                                );
                                previous = Some(position);
                            }
                        },
                    )
                    .flex_1()
                    .h(px(CHART_HEIGHT)),
                ),
        )
        .child(
            div()
                .w_full()
                .pl(px(70.))
                .pr(px(4.))
                .flex()
                .flex_wrap()
                .justify_between()
                .gap_3()
                .text_size(px(14.))
                .text_color(rgb(crate::ui::palette::MUTED))
                .child(format!("Saved {}", first.unwrap_or_default()))
                .when(samples.len() > 1, |v| v.child(last.unwrap_or_default())),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn missing_zero_constant_and_extreme_ratings_keep_honest_bounds() {
        let sample = |rating| RecordedRating {
            game_id: "synthetic".into(),
            saved_at: "2026-11-10T00:00:00Z".into(),
            rating,
            location: None,
        };
        assert_eq!(range(&[]), None);
        assert_eq!(range(&[sample(None)]), None);
        assert_eq!(range(&[sample(Some(0))]), Some((0., 50.)));
        assert_eq!(range(&[sample(Some(1500))]), Some((1450., 1550.)));
        let (low, high) = range(&[sample(Some(u32::MAX))]).unwrap();
        assert!(low <= f64::from(u32::MAX) && high > f64::from(u32::MAX));
    }
}
