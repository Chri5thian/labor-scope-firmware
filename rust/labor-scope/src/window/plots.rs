//! The drawings of the other screens: the Lissajous figure, the spectrum and the dial of the tuner.

use std::{cell::Cell, f32::consts::TAU, rc::Rc, sync::Arc};

use gpui::{
    App, Bounds, ContentMask, Hsla, Pixels, Point, Window, canvas, fill, point, prelude::*, px,
    size,
};

use super::{
    EDGE, FAINT, GROOVE, LINES, ORANGE, PRINT, channel_color,
    feed::Readings,
    parts::{chip, color, line, trail, write},
    recording::round_step,
};
use scope_meters::spectrum::COLUMNS;

use crate::{
    meters::{Amplitudes, decibel},
    trace::CHANNELS,
};

/// Volts of the figure between two lines of its grid, and from the middle to the top, as on the
/// Scope.
const SQUARE: f32 = 5.;
const UP: f32 = 20. / 3.;
/// The lowest frequency of the logarithmic scale, in hertz.
const LOWEST: f32 = 10.;
/// What the height covers in decibels: the Scope shows from -60 to 20 dB.
const DECIBELS: (f32, f32) = (-60., 80.);

pub struct Figure {
    pub readings: Arc<Readings>,
    pub lines: bool,
    /// Off, cross, dots or on.
    pub grid: i16,
    /// For right and up: the channel, and what one square is.
    pub axes: [(usize, String); 2],
    /// How much time it shows.
    pub time: String,
}

/// Without the points that no one can tell from the one before.
fn thinned(points: impl Iterator<Item = Point<Pixels>>) -> Vec<Point<Pixels>> {
    let mut kept: Vec<Point<Pixels>> = Vec::new();
    for at in points {
        let near = |last: &Point<Pixels>| {
            (at.x - last.x).abs() < px(0.7) && (at.y - last.y).abs() < px(0.7)
        };
        if !kept.last().is_some_and(near) {
            kept.push(at);
        }
    }
    kept
}

impl Figure {
    /// Pixels per volt: the same both ways, so that a circle is round.
    fn scale(area: Bounds<Pixels>) -> Pixels {
        area.size.width.min(area.size.height) / (2. * UP)
    }

    fn grid(&self, area: Bounds<Pixels>, window: &mut Window) {
        if self.grid == 0 {
            return;
        }
        let (center, square) = (area.center(), Self::scale(area) * SQUARE);
        let squares = if self.grid == 1 { 0 } else { (area.size.width / square) as i32 };
        for i in -squares..=squares {
            let (x, y) = (center.x + square * i as f32, center.y + square * i as f32);
            let ink = color(if i == 0 { EDGE } else { LINES });
            if self.grid == 2 && i != 0 {
                let ink = color(GROOVE);
                for k in -10 * squares..=10 * squares {
                    let along = square * (k as f32 / 10.);
                    for at in [point(x, center.y + along), point(center.x + along, y)] {
                        window.paint_quad(fill(Bounds::centered_at(at, size(px(1.), px(1.))), ink));
                    }
                }
            } else {
                line(window, &[(x, area.top()), (x, area.bottom())], 1., ink);
                line(window, &[(area.left(), y), (area.right(), y)], 1., ink);
            }
        }
    }

    fn paint(&self, area: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        window.with_content_mask(Some(ContentMask { bounds: area }), |window| {
            self.grid(area, window);
            let (center, scale) = (area.center(), Self::scale(area));
            let places = self.readings.figure.iter();
            let places =
                thinned(places.map(|[x, y]| point(center.x + scale * *x, center.y - scale * *y)));
            // The newest part is the brightest.
            const PARTS: usize = 8;
            let length = places.len().div_ceil(PARTS).max(1);
            for (i, part) in places.chunks(length).enumerate() {
                let ink = color(0xffffff).opacity(0.3 + 0.7 * (i + 1) as f32 / PARTS as f32);
                if self.lines {
                    let next = places.get((i + 1) * length);
                    let part = || part.iter().chain(next).copied();
                    // The glow of a long one is a lot of work, and there is no black left for it.
                    if places.len() < 3000 {
                        trail(window, part(), 5., ink.opacity(0.1));
                    }
                    trail(window, part(), 1.75, ink);
                } else {
                    for &at in part {
                        let dot = Bounds::centered_at(at, size(px(3.), px(3.)));
                        window.paint_quad(fill(dot, ink).corner_radii(px(1.5)));
                    }
                }
            }
        });
        let center = area.center();
        let [(x, across), (y, up)] = &self.axes;
        let right = point(area.right() - px(12.), center.y + px(6.));
        write(window, cx, across.clone(), right, 1., 12., channel_color(*x));
        let top = point(center.x + px(10.), area.top() + px(8.));
        write(window, cx, up.clone(), top, 0., 12., channel_color(*y));
        let corner = point(area.right() - px(12.), area.bottom() - px(24.));
        write(window, cx, self.time.clone(), corner, 1., 12., color(FAINT));
    }
}

pub fn figure(figure: Figure) -> impl IntoElement {
    canvas(|_, _, _| (), move |bounds, (), window, cx| figure.paint(bounds, window, cx)).size_full()
}

/// What the two directions of the spectrum are.
#[derive(Clone, Copy, Debug)]
pub struct Scales {
    pub log: bool,
    /// Hertz at the right.
    pub max: f32,
    pub decibel: bool,
    /// Volts at the top, when that is linear.
    pub top: f32,
}

impl Scales {
    /// From 0 at the left to 1 at the right.
    fn across(&self, hertz: f32) -> f32 {
        if self.log {
            (hertz.max(LOWEST) / LOWEST).log10() / (self.max / LOWEST).log10()
        } else {
            hertz / self.max
        }
    }

    pub fn hertz(&self, across: f32) -> f32 {
        if self.log { LOWEST * (self.max / LOWEST).powf(across) } else { across * self.max }
    }

    /// Where the Scope has a column, from 0 to 1.
    pub fn place(&self, column: u8) -> f32 {
        (column as f32 + if self.log { 0.5 } else { 0. }) / COLUMNS as f32
    }

    /// What the Scope shows in a column.
    pub fn in_column(&self, amplitudes: &Amplitudes, column: u8) -> Option<f32> {
        let edge = |column: f32| self.hertz(column / COLUMNS as f32) as f64;
        let (left, right) = (edge(column as f32), edge(column as f32 + 1.));
        amplitudes.in_column(left, right, self.log, self.decibel)
    }

    /// The same for a column of `width` ones, from 0. These are narrow, and none of the bins is missing.
    fn in_pixel(&self, amplitudes: &Amplitudes, pixel: f32, width: f32) -> Option<f32> {
        let edge = |pixel: f32| self.hertz(pixel / width) as f64;
        amplitudes.in_column(edge(pixel), edge(pixel + 1.), false, self.decibel)
    }

    /// From 0 at the bottom to 1 at the top.
    fn up(&self, volts: f32) -> f32 {
        let part = if self.decibel {
            (decibel(volts) - DECIBELS.0) / DECIBELS.1
        } else {
            volts / self.top
        };
        part.clamp(0., 1.)
    }

    /// Volts or decibels, as the height is.
    pub fn level(&self, volts: f32) -> String {
        if self.decibel { format!("{:.1} dB", decibel(volts)) } else { format!("{volts:.2} V") }
    }

    /// The lines of the grid upwards, with their names.
    fn heights(&self) -> Vec<(f32, String)> {
        if self.decibel {
            let all = (0..=4).map(|i| DECIBELS.0 + 20. * i as f32);
            return all.map(|db| ((db - DECIBELS.0) / DECIBELS.1, format!("{db:.0} dB"))).collect();
        }
        let step = round_step(self.top as f64 / 5.) as f32;
        let digits = (step < 1.) as usize;
        let all = (0..).map(|i| i as f32 * step).take_while(|volts| *volts <= self.top * 1.001);
        all.map(|volts| (volts / self.top, format!("{volts:.digits$} V"))).collect()
    }

    /// The lines of the grid to the right, those without a name in between.
    fn frequencies(&self) -> Vec<(f32, Option<String>)> {
        let name = |hertz: f32| match hertz {
            ..1000. => format!("{hertz:.0} Hz"),
            _ => format!("{} kHz", hertz / 1000.),
        };
        if self.log {
            let all = [10., 100., 1000., 10_000.].into_iter();
            let all = all.flat_map(|ten| (1..10).map(move |i| (ten * i as f32, i == 1)));
            let all = all.take_while(|(hertz, _)| *hertz <= self.max);
            return all
                .map(|(hertz, named)| (self.across(hertz), named.then(|| name(hertz))))
                .collect();
        }
        // The Scope has four squares.
        (0..=4).map(|i| i as f32 / 4.).map(|part| (part, Some(name(part * self.max)))).collect()
    }
}

pub struct Spectrum {
    pub readings: Arc<Readings>,
    pub scales: Scales,
    pub shown: [bool; CHANNELS],
    pub chosen: usize,
    pub grid: bool,
    /// The column of the Scope's own. None at the left edge, where it starts.
    pub cursor: Option<u8>,
    pub mouse: Option<Point<Pixels>>,
    /// Where the curves were drawn.
    pub plot: Rc<Cell<Bounds<Pixels>>>,
}

impl Spectrum {
    /// The curve of a channel, drawn as the Scope does, but with a column for each pixel.
    fn curve(&self, channel: usize, plot: Bounds<Pixels>) -> Vec<(Pixels, Pixels)> {
        let (amplitudes, width) = (&self.readings.amplitudes[channel], plot.size.width / px(1.));
        let y = |volts| plot.bottom() - plot.size.height * self.scales.up(volts);
        let columns = (0..=width as usize).map(|x| x as f32);
        let volts = columns.map(|x| Some((x, self.scales.in_pixel(amplitudes, x, width)?)));
        volts.map_while(|at| at.map(|(x, volts)| (plot.left() + px(x), y(volts)))).collect()
    }

    fn paint(&self, area: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        let plot = Bounds::from_corners(
            point(area.left() + px(58.), area.top() + px(18.)),
            point(area.right() - px(22.), area.bottom() - px(30.)),
        );
        self.plot.set(plot);
        let (left, top, right, bottom) = (plot.left(), plot.top(), plot.right(), plot.bottom());
        let (wide, high) = (plot.size.width, plot.size.height);
        for (up, name) in self.scales.heights() {
            let y = bottom - high * up;
            if self.grid || up == 0. {
                let ink = color(if up == 0. { EDGE } else { LINES });
                line(window, &[(left, y), (right, y)], 1., ink);
            }
            write(window, cx, name, point(left - px(10.), y - px(8.)), 1., 12., color(FAINT));
        }
        for (across, name) in self.scales.frequencies() {
            let x = left + wide * across;
            if self.grid {
                let ink = color(LINES).opacity(if name.is_some() { 1. } else { 0.55 });
                line(window, &[(x, top), (x, bottom)], 1., ink);
            }
            if let Some(name) = name {
                write(window, cx, name, point(x, bottom + px(8.)), across, 12., color(FAINT));
            }
        }

        // The chosen one is over the others.
        let others = (0..CHANNELS).filter(|ch| self.shown[*ch] && *ch != self.chosen);
        let chosen = self.shown[self.chosen].then_some(self.chosen);
        window.with_content_mask(Some(ContentMask { bounds: plot }), |window| {
            for channel in others {
                let ink = channel_color(channel).opacity(0.45);
                line(window, &self.curve(channel, plot), 1.25, ink);
            }
            if let Some(channel) = chosen {
                let (curve, ink) = (self.curve(channel, plot), channel_color(channel));
                under(window, &curve, bottom, ink.opacity(0.1));
                line(window, &curve, 1.75, ink);
            }
        });

        let amplitudes = &self.readings.amplitudes[self.chosen];
        if let Some(column) = self.cursor {
            let level = self.scales.in_column(amplitudes, column);
            // Low and under the peak, so that the words of both can be read.
            let down = high - px(28.);
            self.mark(self.scales.place(column), level, color(ORANGE), down, plot, window, cx);
        }
        let peak = amplitudes.peak().filter(|(hertz, _)| *hertz as f32 <= self.scales.max);
        if let Some((hertz, volts)) = peak.filter(|_| chosen.is_some()) {
            let x = left + wide * self.scales.across(hertz as f32);
            let y = bottom - high * self.scales.up(volts);
            let ring = Bounds::centered_at(point(x, y), size(px(11.), px(11.)));
            let edge = gpui::BorderStyle::Solid;
            let none = gpui::transparent_black();
            window.paint_quad(gpui::quad(ring, px(5.5), none, px(1.5), color(ORANGE), edge));
            let text = format!("{hertz:.1} Hz   {}", self.scales.level(volts));
            let at = point(x + px(4.), (y - px(10.)).max(top));
            chip(window, cx, text, at, plot, color(PRINT));
        }
        let over = self.mouse.filter(|mouse| plot.contains(mouse));
        let across = over.map(|mouse| (mouse, (mouse.x - left) / wide));
        // Not twice at the same place.
        let apart = |at: f32| {
            self.cursor.is_none_or(|column| (at - self.scales.place(column)).abs() > 0.01)
        };
        if let Some((mouse, across)) = across.filter(|(_, across)| apart(*across)) {
            let width = wide / px(1.);
            let level = self.scales.in_pixel(amplitudes, (across * width).floor(), width);
            self.mark(across, level, color(FAINT), mouse.y - top - px(28.), plot, window, cx);
        }
    }

    /// A line at a frequency, and what the chosen channel has there.
    #[expect(clippy::too_many_arguments, reason = "where, what and how, and GPUI's own two")]
    fn mark(
        &self,
        across: f32,
        level: Option<f32>,
        ink: Hsla,
        down: Pixels,
        plot: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let x = plot.left() + plot.size.width * across;
        line(window, &[(x, plot.top()), (x, plot.bottom())], 1., ink.opacity(0.6));
        let hertz = self.scales.hertz(across);
        let level = level.map(|volts| format!("   {}", self.scales.level(volts)));
        let text = format!("{hertz:.0} Hz{}", level.unwrap_or_default());
        chip(window, cx, text, point(x, plot.top() + down.max(px(0.))), plot, color(PRINT));
    }
}

/// Fills from a curve down to `bottom`.
fn under(window: &mut Window, curve: &[(Pixels, Pixels)], bottom: Pixels, ink: Hsla) {
    let (Some(&(first, _)), Some(&(last, _))) = (curve.first(), curve.last()) else { return };
    let mut path = gpui::PathBuilder::fill();
    path.move_to(point(first, bottom));
    curve.iter().for_each(|&(x, y)| path.line_to(point(x, y)));
    path.line_to(point(last, bottom));
    path.close();
    if let Ok(path) = path.build() {
        window.paint_path(path, ink);
    }
}

pub fn spectrum(spectrum: Spectrum) -> impl IntoElement {
    canvas(|_, _, _| (), move |bounds, (), window, cx| spectrum.paint(bounds, window, cx))
        .size_full()
}

/// How far the note is off, on an arc from -50 to 50 cents.
pub fn dial(cents: Option<i32>, scale: f32) -> impl IntoElement {
    let radius = 300. * scale;
    canvas(
        |_, _, _| (),
        move |area, (), window, cx| {
            let center = point(area.center().x, area.top() + px(radius + 40. * scale));
            let at = |cents: f32, out: f32| {
                let radius = radius + out * scale;
                let (sin, cos) = (cents / 50. * TAU / 8.).sin_cos();
                point(center.x + px(radius * sin), center.y - px(radius * cos))
            };
            trail(window, (-50..=50).map(|i| at(i as f32, 0.)), 2. * scale, color(GROOVE));
            for i in (-50..=50).step_by(5) {
                let long = if i % 50 == 0 { 14. } else { 6. + 3. * (i % 10 == 0) as u8 as f32 };
                let ink = color(if i % 50 == 0 { PRINT } else { FAINT });
                let ends = [4., 4. + long].map(|out| at(i as f32, out));
                trail(window, ends, 1.5 * scale, ink);
                if i % 50 == 0 {
                    let text = if i == 0 { "0".into() } else { format!("{i:+}") };
                    let place = at(i as f32, 31.) - point(px(0.), px(8. * scale));
                    write(window, cx, text, place, 0.5, 12. * scale, color(FAINT));
                }
            }
            if let Some(cents) = cents {
                let ink = color(tuned(cents));
                let ends = || [-46., -5.].map(|out| at(cents as f32, out));
                trail(window, ends(), 12. * scale, ink.opacity(0.15));
                trail(window, ends(), 4. * scale, ink);
            }
        },
    )
    .w(px(480. * scale))
    .h(px(134. * scale))
}

/// The colour of a note: white is in tune.
pub fn tuned(cents: i32) -> u32 {
    if cents.abs() <= 5 { 0xffffff } else { ORANGE }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINEAR: Scales = Scales { log: false, max: 6000., decibel: false, top: 10. };
    const LOG: Scales = Scales { log: true, max: 12_000., decibel: true, top: 10. };

    #[test]
    fn a_frequency_has_one_place() {
        for scales in [LINEAR, LOG] {
            for hertz in [10., 440., 5999.] {
                let back = scales.hertz(scales.across(hertz));
                assert!((back - hertz).abs() < hertz * 1e-3, "{scales:?} {hertz} {back}");
            }
            assert!((scales.across(scales.max) - 1.).abs() < 1e-6);
        }
        assert_eq!(LINEAR.across(1500.), 0.25);
        assert_eq!(LOG.across(0.), 0., "the average is at the left edge");
        // As on the Scope: 20 dB is its top, and 0 dB is 1 V.
        assert!((LOG.up(10.) - 1.).abs() < 1e-6 && (LOG.up(1.) - 0.75).abs() < 1e-6);
        assert_eq!((LOG.up(0.), LINEAR.up(5.), LINEAR.up(99.)), (0., 0.5, 1.));
    }

    #[test]
    fn the_grid_has_names() {
        let names = |scales: Scales| -> Vec<_> {
            scales.heights().into_iter().map(|(_, name)| name).collect()
        };
        assert_eq!(names(LINEAR), ["0 V", "2 V", "4 V", "6 V", "8 V", "10 V"]);
        assert_eq!(names(Scales { top: 1., ..LINEAR }).last().unwrap(), "1.0 V");
        assert_eq!(names(LOG), ["-60 dB", "-40 dB", "-20 dB", "0 dB", "20 dB"]);
        let across = |scales: Scales| -> Vec<_> {
            scales.frequencies().into_iter().filter_map(|(_, name)| name).collect()
        };
        assert_eq!(across(LINEAR), ["0 Hz", "1.5 kHz", "3 kHz", "4.5 kHz", "6 kHz"]);
        assert_eq!(across(LOG), ["10 Hz", "100 Hz", "1 kHz", "10 kHz"]);
        assert!(LOG.frequencies().iter().all(|(at, _)| (0. ..=1.).contains(at)));
    }

    #[test]
    fn the_curve_misses_no_bin() {
        let mut volts = vec![0.001; 512];
        volts[300] = 5.;
        let amplitudes = Amplitudes { volts, hertz: 46.9 };
        for scales in [Scales { max: 24_000., ..LINEAR }, Scales { max: 24_000., ..LOG }] {
            for width in [200., 800.5, 3000.] {
                let all = (0..=width as usize)
                    .map(|x| scales.in_pixel(&amplitudes, x as f32, width).unwrap());
                let most = all.fold(0., f32::max);
                // Between two columns at worst, when a pixel is narrower than a bin.
                assert!(most > 4., "{scales:?} {width} {most}");
            }
        }
    }

    #[test]
    fn puts_the_cursor_where_the_scope_has_it() {
        let wide = Scales { max: 24_000., ..LINEAR };
        assert_eq!(wide.hertz(wide.place(2)), 375.);
        let log = Scales { max: 24_000., ..LOG };
        let mut of_the_scope = Box::<scope_meters::spectrum::Spectrum>::default();
        of_the_scope.log_frequency = true;
        for column in [1, 60, 127] {
            let (here, there) = (log.hertz(log.place(column)), of_the_scope.frequency(column));
            assert!((here / there - 1.).abs() < 0.01, "{here} {there}");
        }
        assert_eq!((LINEAR.level(2.5), LOG.level(1.)), ("2.50 V".into(), "0.0 dB".into()));
    }

    #[test]
    fn a_circle_stays_round_and_close_points_go() {
        let area = |w, h| Bounds::new(point(px(0.), px(0.)), size(px(w), px(h)));
        assert_eq!(Figure::scale(area(900., 400.)), px(30.));
        assert_eq!(Figure::scale(area(400., 900.)), px(30.));
        let points = [(0., 0.), (0.5, 0.5), (1., 0.), (1., 9.)].map(|(x, y)| point(px(x), px(y)));
        assert_eq!(thinned(points.into_iter()).len(), 3);
    }
}
