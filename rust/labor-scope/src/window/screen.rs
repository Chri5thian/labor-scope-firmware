//! The Scope's screen: white on black, with its dashed grid.

use gpui::{
    Bounds, ContentMask, Hsla, PathBuilder, Pixels, Window, canvas, point, prelude::*, px, size,
};

use super::channel_color;
use crate::trace::{CHANNELS, RANGES, Setup, Trace};

/// Columns between two dashed lines, as on the Scope: the Time setting. Dotted lines are
/// halfway.
const GRID: usize = 48;

pub struct Screen {
    pub trace: Option<Trace>,
    pub setup: Setup,
    pub shown: [bool; CHANNELS],
    pub overlay: bool,
}

pub fn paint(screen: Screen) -> impl IntoElement {
    canvas(|_, _, _| (), move |bounds, (), window, _| screen.paint(bounds, window)).size_full()
}

impl Screen {
    fn paint(&self, area: Bounds<Pixels>, window: &mut Window) {
        let channels: Vec<_> = (0..CHANNELS).filter(|ch| self.shown[*ch]).collect();
        let lanes = if self.overlay { 1 } else { channels.len().max(1) };
        let height = area.size.height / lanes as f32;
        let x_of = |column: f32| area.left() + area.size.width * (column / self.setup.width as f32);

        let middle = self.setup.width / 2;
        for k in 0..=self.setup.width / GRID {
            // Dashed lines from the middle outwards, where the Scope puts its trigger.
            for (half, dash) in [(0, [px(6.), px(6.)]), (GRID / 2, [px(2.), px(10.)])] {
                let away = k * GRID + half;
                for column in [middle.checked_sub(away), Some(middle + away)].into_iter().flatten()
                {
                    if column < self.setup.width {
                        let x = x_of(column as f32);
                        let ends = [(x, area.top()), (x, area.bottom())];
                        line(window, &ends, 1., Some(dash), gpui::white().opacity(0.26));
                    }
                }
            }
        }
        for lane in 0..lanes {
            let zero = area.top() + height * (lane as f32 + 0.5);
            for y in [zero - height / 4., zero, zero + height / 4.] {
                let ends = [(area.left(), y), (area.right(), y)];
                let dash = [px(6.), px(6.)];
                line(window, &ends, 1., Some(dash), gpui::white().opacity(0.26));
            }
            if lane > 0 {
                let y = area.top() + height * lane as f32;
                let ends = [(area.left(), y), (area.right(), y)];
                line(window, &ends, 1., None, gpui::white().opacity(0.4));
            }
        }

        let Some(trace) = &self.trace else { return };
        for (i, &channel) in channels.iter().enumerate() {
            let lane = if self.overlay { 0 } else { i };
            let top = area.top() + height * lane as f32;
            let zero = top + height / 2.;
            let input = self.setup.inputs[channel];
            // The same place as on the Scope: the offset moves the trace.
            let y_of = |volts: f32| {
                let grid_lines = volts / input.range + input.offset / RANGES[0];
                zero - height / 4. * grid_lines
            };
            let mut last = zero;
            let points: Vec<_> = trace
                .volts(channel, &self.setup)
                .enumerate()
                .flat_map(|(column, (low, high))| {
                    let x = x_of(column as f32 + 0.5);
                    let ends = [(x, y_of(low)), (x, y_of(high))];
                    // One point where both are the same, otherwise first the one nearest to the last.
                    let count = if ends[0].1 == ends[1].1 { 1 } else { 2 };
                    let turned = (last - ends[1].1).abs() < (last - ends[0].1).abs();
                    let ends = if turned { [ends[1], ends[0]] } else { ends };
                    last = ends[1].1;
                    ends.into_iter().take(count)
                })
                .collect();
            let color = channel_color(channel);
            // What is outside the screen does not show, as on the Scope.
            let lane = Bounds::new(point(area.left(), top), size(area.size.width, height));
            window.with_content_mask(Some(ContentMask { bounds: lane }), |window| {
                line(window, &points, 5., None, color.opacity(0.16));
                line(window, &points, 2., None, color);
            });
        }
    }
}

fn line(
    window: &mut Window,
    points: &[(Pixels, Pixels)],
    width: f32,
    dash: Option<[Pixels; 2]>,
    color: Hsla,
) {
    let mut path = PathBuilder::stroke(px(width));
    if let Some(dash) = dash {
        path = path.dash_array(&dash);
    }
    let Some((first, rest)) = points.split_first() else { return };
    path.move_to(point(first.0, first.1));
    for &(x, y) in rest {
        path.line_to(point(x, y));
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}
