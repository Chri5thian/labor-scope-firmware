//! The live picture, on the grid of the Scope.

use gpui::{App, Bounds, ContentMask, Pixels, Window, canvas, fill, point, prelude::*, px, size};

use super::{
    EDGE, FAINT, INPUTS, LINES, PRINT, channel_color,
    parts::{color, line, trail, write},
    range_text,
};
use crate::trace::{CHANNELS, RANGES, Setup, Trace};

/// Columns between two lines, as on the Scope: the Time setting.
const LINE: usize = 48;
/// How high a column is at least. Whole, as the edges of a bar are rounded to pixels.
const THIN: f32 = 2.;

/// Where the trigger is.
#[derive(Clone, Copy)]
pub struct Trigger {
    pub channel: usize,
    pub volts: f32,
    pub column: f32,
}

pub struct Screen {
    pub trace: Option<Trace>,
    /// How the picture was made.
    pub setup: Setup,
    pub shown: [bool; CHANNELS],
    pub overlay: bool,
    pub trigger: Option<Trigger>,
}

pub fn paint(screen: Screen) -> impl IntoElement {
    canvas(|_, _, _| (), move |bounds, (), window, cx| screen.paint(bounds, window, cx)).size_full()
}

/// The columns as the Scope draws them: upright bars, each made longer until it touches the one before
/// it, so that steep signals have no gaps.
fn joined(columns: impl Iterator<Item = (f32, f32)>) -> impl Iterator<Item = (f32, f32)> {
    columns.scan(None, |last, (low, high)| {
        let (last_low, last_high) = last.unwrap_or((low, high));
        *last = Some((low.min(last_high), high.max(last_low)));
        *last
    })
}

impl Screen {
    fn paint(&self, area: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        let channels: Vec<_> = (0..CHANNELS).filter(|ch| self.shown[*ch]).collect();
        let lanes = if self.overlay { 1 } else { channels.len().max(1) };
        let height = area.size.height / lanes as f32;
        let x_of = |column: f32| area.left() + area.size.width * (column / self.setup.width as f32);

        let middle = self.setup.width / 2;
        for k in 0..=middle / LINE {
            // From the middle outwards, where the Scope puts its trigger.
            for column in [middle - k * LINE, middle + k * LINE] {
                let x = x_of(column as f32);
                let ink = if k == 0 { EDGE } else { LINES };
                line(window, &[(x, area.top()), (x, area.bottom())], 1., color(ink));
            }
        }
        for lane in 0..lanes {
            let top = area.top() + height * lane as f32;
            let zero = top + height / 2.;
            for (y, ink) in [(zero - height / 4., LINES), (zero, EDGE), (zero + height / 4., LINES)]
            {
                line(window, &[(area.left(), y), (area.right(), y)], 1., color(ink));
            }
            if lane > 0 {
                line(window, &[(area.left(), top), (area.right(), top)], 1., color(0x3a444d));
            }
        }

        // The same place as on the Scope: the offset moves the trace.
        let zero_of = |i: usize| {
            let lane = if self.overlay { 0 } else { i };
            area.top() + height * (lane as f32 + 0.5)
        };
        let y_of = |i: usize, volts: f32| {
            let input = self.setup.inputs[channels[i]];
            zero_of(i) - height / 4. * (volts / input.range + input.offset / RANGES[0])
        };
        if let Some(trace) = &self.trace {
            for (i, &channel) in channels.iter().enumerate() {
                let ink = channel_color(channel);
                // What is outside the screen does not show, as on the Scope.
                let lane = point(area.left(), zero_of(i) - height / 2.);
                let bounds = Bounds::new(lane, size(area.size.width, height));
                window.with_content_mask(Some(ContentMask { bounds }), |window| {
                    for (column, (low, high)) in
                        joined(trace.volts(channel, &self.setup)).enumerate()
                    {
                        let (left, right) = (x_of(column as f32), x_of(column as f32 + 1.));
                        let (top, bottom) = (y_of(i, high), y_of(i, low));
                        let thin = (px(THIN) - (bottom - top)).max(px(0.)) / 2.;
                        let bar = Bounds::from_corners(
                            point(left, top - thin),
                            point(right, bottom + thin),
                        );
                        window.paint_quad(fill(bar, ink));
                    }
                });
            }
        }

        if let Some(trigger) = self.trigger {
            self.trigger(trigger, area, x_of(trigger.column), window, |volts| {
                let lane = channels.iter().position(|ch| *ch == trigger.channel)?;
                let (top, y) = (zero_of(lane) - height / 2., y_of(lane, volts));
                (y > top && y < top + height).then_some(y)
            });
        }

        // What one square is.
        for (i, &channel) in channels.iter().enumerate() {
            let text = format!(
                "{}   {}/div",
                INPUTS[channel],
                range_text(self.setup.inputs[channel].range)
            );
            let at = if self.overlay {
                point(area.left() + px(12. + 126. * i as f32), area.top() + px(8.))
            } else {
                point(area.left() + px(12.), zero_of(i) - height / 2. + px(8.))
            };
            write(window, cx, text, at, 0., 12., channel_color(channel));
        }
        let at = point(area.right() - px(12.), area.bottom() - px(24.));
        write(window, cx, format!("{} ms/div", self.setup.time_ms), at, 1., 12., color(FAINT));
    }

    /// A small mark at the edge for the level, and one at the top for the moment.
    fn trigger(
        &self,
        trigger: Trigger,
        area: Bounds<Pixels>,
        x: Pixels,
        window: &mut Window,
        y_of: impl Fn(f32) -> Option<Pixels>,
    ) {
        let mark = [(-5., 0.), (5., 0.), (0., 7.)];
        let moment = mark.map(|(across, down)| point(x + px(across), area.top() + px(down)));
        trail(window, moment.into_iter().chain([moment[0]]), 1.5, color(PRINT));
        if let Some(y) = y_of(trigger.volts) {
            let ink = channel_color(trigger.channel);
            let level = mark.map(|(across, down)| point(area.left() + px(down), y + px(across)));
            trail(window, level.into_iter().chain([level[0]]), 1.5, ink);
            line(window, &[(area.left() + px(7.), y), (area.right(), y)], 1., ink.opacity(0.28));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_touch_as_on_the_scope() {
        let joined = |columns: &[(f32, f32)]| joined(columns.iter().copied()).collect::<Vec<_>>();
        assert_eq!(
            joined(&[(0., 0.), (5., 6.), (1., 2.), (1., 2.)]),
            [(0., 0.), (0., 6.), (1., 2.), (1., 2.)]
        );
        assert_eq!(joined(&[(3., 4.), (0., 1.)]), [(3., 4.), (0., 3.)]);
    }
}
