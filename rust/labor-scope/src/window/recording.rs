//! A recording: a lane per channel below a ruler, to zoom into and move through.

use std::{cell::Cell, ops::Range, rc::Rc};

use gpui::{
    App, Bounds, ContentMask, PathBuilder, Pixels, Point, Window, canvas, fill, point, prelude::*,
    px, size,
};

use super::{
    EDGE, FAINT, INPUTS, LINES, ORANGE, PRINT, RED, channel_color,
    feed::Take,
    parts::{chip, color, line, write},
};
use crate::trace::{CHANNELS, SAMPLE_RATE};

/// The fewest samples across the window.
const LEAST: f64 = 24.;
/// How much of a new recording shows: 10 seconds.
const AT_FIRST: f64 = 480_480.;
const RULER: f32 = 28.;
/// Room for the volts, left of the lanes.
const MARGIN: f32 = 62.;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Follow {
    Nothing,
    /// The newest samples.
    End,
    All,
}

/// The part of the recording that shows, in samples.
#[derive(Clone, Copy, Debug)]
pub struct View {
    from: f64,
    len: f64,
    follow: Follow,
}

impl View {
    pub fn new() -> Self {
        Self { from: 0., len: AT_FIRST, follow: Follow::End }
    }

    /// The first sample and how many there are across, in a recording of `total` samples.
    pub fn part(&self, total: usize) -> (f64, f64) {
        let total = total as f64;
        match self.follow {
            Follow::Nothing => (self.from, self.len),
            Follow::End => ((total - self.len).max(0.), self.len),
            Follow::All => (0., total.max(LEAST)),
        }
    }

    /// The samples that show.
    pub fn range(&self, total: usize) -> Range<usize> {
        let (from, len) = self.part(total);
        (from as usize).min(total)..((from + len).ceil() as usize).min(total)
    }

    pub fn all(&mut self) {
        self.follow = Follow::All;
    }

    /// Shows `factor` times as much. The sample `at`, from 0 to 1 across the window, stays where
    /// it is, unless the view follows a recording that is `running`.
    pub fn zoom(&mut self, factor: f64, at: f64, total: usize, running: bool) {
        let (from, len) = self.part(total);
        let most = (total as f64).max(if running { AT_FIRST } else { LEAST });
        self.len = (len * factor).clamp(LEAST, most);
        if running && self.follow != Follow::Nothing {
            let all = factor > 1. && self.len == total as f64;
            self.follow = if all { Follow::All } else { Follow::End };
        } else {
            self.from = from + (len - self.len) * at;
            self.follow = Follow::Nothing;
            self.pan(0., total, false);
        }
    }

    /// Moves by so many samples. At the end of a `running` recording it follows from there on.
    pub fn pan(&mut self, by: f64, total: usize, running: bool) {
        let (from, len) = self.part(total);
        let last = (total as f64 - len).max(0.);
        (self.from, self.len) = ((from + by).clamp(0., last), len);
        let end = running && self.from >= last;
        self.follow = if end { Follow::End } else { Follow::Nothing };
    }

    /// The recording is over. A short one fills the window.
    pub fn finish(&mut self, total: usize) {
        if self.part(total).1 > total as f64 {
            self.all();
        }
    }
}

/// The next of 1, 2, 5, 10, 20...
pub fn round_step(least: f64) -> f64 {
    let ten = 10f64.powf(least.log10().floor());
    // A little room, as 0.2 is not exactly 2 * 0.1.
    let steps = [1., 2., 5., 10.].map(|step| step * ten);
    steps.into_iter().find(|step| *step >= least * 0.999_999).unwrap_or(ten * 10.)
}

/// Seconds between two marks on the ruler.
fn time_step(least: f64) -> f64 {
    if least <= 10. {
        return round_step(least);
    }
    [15., 30., 60., 120., 300., 600.].into_iter().find(|step| *step >= least).unwrap_or(1200.)
}

/// A moment in the recording, as exact as the marks are close: `1:02.5`.
pub fn moment(seconds: f64, step: f64) -> String {
    let digits = (-step.log10()).ceil().clamp(0., 6.) as usize;
    // Rounded first, so that 59.99 does not become 0:60.
    let scale = 10f64.powi(digits as i32);
    let seconds = (seconds * scale).round() / scale;
    if seconds < 60. {
        return format!("{seconds:.digits$} s");
    }
    let (minutes, rest) = ((seconds / 60.).floor(), seconds % 60.);
    let width = if digits > 0 { digits + 3 } else { 2 };
    format!("{minutes}:{rest:0width$.digits$}")
}

/// How long something takes: `12.5 ms`.
pub fn duration(seconds: f64) -> String {
    match seconds {
        s if s >= 60. => moment(s, 0.1),
        s if s >= 1. => format!("{s:.3} s"),
        s if s >= 0.001 => format!("{:.2} ms", s * 1e3),
        s => format!("{:.0} µs", s * 1e6),
    }
}

/// The volts of a lane: lowest, highest and between two lines.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Scale {
    low: f64,
    high: f64,
    step: f64,
}

impl Scale {
    /// Round values around these millivolts.
    fn around((low, high): (i16, i16)) -> Self {
        let (low, high) = (low as f64 / 1e3, high as f64 / 1e3);
        let step = round_step(((high - low) / 4.).max(0.1));
        let (low, high) = ((low / step).floor() * step, (high / step).ceil() * step);
        // A line of its own needs some room too.
        if high - low < step / 2. {
            return Self { low: low - step, high: high + step, step };
        }
        Self { low, high, step }
    }

    /// From 0 at the top of the lane to 1 at the bottom.
    fn place(&self, volts: f64) -> f32 {
        ((self.high - volts) / (self.high - self.low)) as f32
    }
}

pub struct Lanes {
    pub take: Take,
    pub view: View,
    pub running: bool,
    pub shown: [bool; CHANNELS],
    pub selection: Option<(f64, f64)>,
    /// Where the mouse is.
    pub mouse: Option<Point<Pixels>>,
    /// Tells the window where the lanes are.
    pub plot: Rc<Cell<Bounds<Pixels>>>,
}

pub fn paint(lanes: Lanes) -> impl IntoElement {
    canvas(|_, _, _| (), move |bounds, (), window, cx| lanes.paint(bounds, window, cx)).size_full()
}

/// What to draw of one channel.
struct Wave {
    channel: usize,
    scale: Scale,
    /// Per pixel: its place, and the lowest and highest value there.
    columns: Vec<(f32, i16, i16)>,
    /// In volts, below the mouse.
    read: Option<f64>,
}

impl Lanes {
    fn paint(&self, area: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        let corner = point(area.left() + px(MARGIN), area.top() + px(RULER));
        let plot = Bounds::from_corners(corner, area.bottom_right());
        self.plot.set(plot);
        let width = f32::from(plot.size.width);
        if width < 1. || plot.size.height < px(1.) {
            return;
        }

        // Only what is needed is copied, as the reader waits for this lock.
        let timeline = self.take.timeline();
        let total = timeline.len();
        let (from, len) = self.view.part(total);
        let per_pixel = len / width as f64;
        let x_of = |sample: f64| plot.left() + px(((sample - from) / per_pixel) as f32);
        let mouse = self.mouse.filter(|mouse| plot.contains(mouse));
        let below_mouse =
            mouse.map(|mouse| from + f32::from(mouse.x - plot.left()) as f64 * per_pixel);
        let waves: Vec<_> = (0..CHANNELS)
            .filter(|channel| self.shown[*channel])
            .map(|channel| {
                let scale = Scale::around(timeline.extremes(channel, 0..total).unwrap_or((0, 0)));
                let columns = if per_pixel < 1. {
                    let samples = self.view.range(total);
                    let samples = samples.start..(samples.end + 1).min(total);
                    let place = |i: usize| f32::from(x_of(i as f64) - plot.left());
                    let values = samples.clone().zip(&timeline.frames()[samples]);
                    values.map(|(i, frame)| (place(i), frame[channel], frame[channel])).collect()
                } else {
                    let first = |pixel: usize| (from + pixel as f64 * per_pixel) as usize;
                    // One sample more, so that the columns touch.
                    let column = |pixel: usize| {
                        let extremes =
                            timeline.extremes(channel, first(pixel)..first(pixel + 1) + 1);
                        extremes.map(|(low, high)| (pixel as f32, low, high))
                    };
                    (0..width.ceil() as usize).map_while(column).collect()
                };
                let sample = below_mouse.and_then(|i| timeline.frames().get(i.round() as usize));
                let read = sample.map(|frame| frame[channel] as f64 / 1e3);
                Wave { channel, scale, columns, read }
            })
            .collect();
        let gaps = timeline.gaps.iter().map(|gap| {
            let lost = gap.lost.unwrap_or(0) as f64;
            (gap.at as f64 - lost, gap.at as f64)
        });
        let gaps: Vec<_> = gaps.filter(|gap| gap.1 >= from && gap.0 <= from + len).collect();
        drop(timeline);

        // The ruler.
        let step = time_step(per_pixel / SAMPLE_RATE * 110.);
        let end = from + len;
        let mut mark = (from / SAMPLE_RATE / step).ceil();
        while mark * step * SAMPLE_RATE <= end {
            let x = x_of(mark * step * SAMPLE_RATE);
            line(window, &[(x, plot.top() - px(5.)), (x, plot.bottom())], 1., color(LINES));
            if x < plot.right() - px(64.) {
                let at = point(x + px(6.), area.top() + px(6.));
                write(window, cx, moment(mark * step, step), at, 0., 12., color(FAINT));
            }
            mark += 1.;
        }

        let count = waves.len().max(1);
        let height = plot.size.height / count as f32;
        for (i, wave) in waves.iter().enumerate() {
            let top = plot.top() + height * i as f32;
            let edge = [(area.left(), top), (area.right(), top)];
            line(window, &edge, 1., color(EDGE));
            let (head, foot) = (px(18.), px(12.));
            let y_of = |volts: f64| top + head + (height - head - foot) * wave.scale.place(volts);
            let Scale { low, high, step } = wave.scale;
            let lines = ((high - low) / step).round() as usize;
            // Not every line has room for its volts.
            let room = f32::from(height - head - foot) / lines as f32;
            let every = (16. / room).ceil().max(1.) as usize;
            for k in 0..=lines {
                let volts = low + k as f64 * step;
                let y = y_of(volts);
                line(window, &[(plot.left(), y), (plot.right(), y)], 1., color(LINES));
                if k % every == 0 && height > px(60.) {
                    let digits = (step < 1.) as usize;
                    let text = format!("{:.digits$} V", volts + 0.);
                    let at = point(plot.left() - px(8.), y - px(8.));
                    write(window, cx, text, at, 1., 11.5, color(FAINT));
                }
            }
            self.wave(wave, plot, y_of, per_pixel, window);
            let at = point(plot.left() + px(8.), top + px(1.));
            let ink = channel_color(wave.channel);
            write(window, cx, INPUTS[wave.channel].into(), at, 0., 12., ink);
        }

        for (start, end) in gaps {
            let (start, end) = (x_of(start).max(plot.left()), x_of(end).min(plot.right()));
            let lost = Bounds::from_corners(
                point(start, plot.top()),
                point(end.max(start + px(1.5)), plot.bottom()),
            );
            window.paint_quad(fill(lost, color(RED).opacity(0.3)));
            let flag = Bounds::new(point(start, plot.top() - px(5.)), size(px(5.), px(5.)));
            window.paint_quad(fill(flag, color(RED)));
        }
        if self.running {
            let x = x_of(total as f64);
            if x <= plot.right() {
                line(window, &[(x, plot.top() - px(5.)), (x, plot.bottom())], 1., color(RED));
            }
        }
        if let Some((a, b)) = self.selection {
            let (a, b) = (x_of(a.min(b)), x_of(a.max(b)));
            let (left, right) = (a.max(plot.left()), b.min(plot.right()));
            if left < right {
                let part =
                    Bounds::from_corners(point(left, plot.top()), point(right, plot.bottom()));
                window.paint_quad(fill(part, color(PRINT).opacity(0.08)));
            }
            for x in [a, b] {
                if x >= plot.left() && x <= plot.right() {
                    let ends = [(x, plot.top() - px(5.)), (x, plot.bottom())];
                    line(window, &ends, 1., color(ORANGE));
                }
            }
        }
        if let (Some(mouse), Some(sample)) = (mouse, below_mouse) {
            let time = moment(sample / SAMPLE_RATE, per_pixel / SAMPLE_RATE);
            self.readout(mouse, time, &waves, plot, window, cx);
        }
    }

    fn wave(
        &self,
        wave: &Wave,
        plot: Bounds<Pixels>,
        y_of: impl Fn(f64) -> Pixels,
        per_pixel: f64,
        window: &mut Window,
    ) {
        let ink = channel_color(wave.channel);
        let at = |x: f32, mv: i16| point(plot.left() + px(x), y_of(mv as f64 / 1e3));
        window.with_content_mask(Some(ContentMask { bounds: plot }), |window| {
            if per_pixel < 1. {
                // Each sample is a step, as nothing is known in between.
                let half = (0.5 / per_pixel) as f32;
                let samples = wave.columns.iter();
                let steps = samples.flat_map(|&(x, mv, _)| [at(x - half, mv), at(x + half, mv)]);
                let steps: Vec<_> = steps.map(|p| (p.x, p.y)).collect();
                line(window, &steps, 1.5, ink);
                // The samples themselves, once there is room for them.
                if per_pixel < 1. / 8. {
                    for &(x, mv, _) in &wave.columns {
                        let dot = Bounds::centered_at(at(x, mv), size(px(5.), px(5.)));
                        window.paint_quad(fill(dot, ink).corner_radii(px(2.5)));
                    }
                }
                return;
            }
            let edge = |high: bool| {
                wave.columns.iter().map(move |&(x, l, h)| (x + 0.5, if high { h } else { l }))
            };
            let edges = [true, false].map(|high| {
                edge(high).map(|(x, mv)| at(x, mv)).map(|p| (p.x, p.y)).collect::<Vec<_>>()
            });
            let [over, under] = &edges;
            let mut shape = PathBuilder::fill();
            let points = over.iter().chain(under.iter().rev()).map(|&(x, y)| point(x, y));
            shape.add_polygon(&points.collect::<Vec<_>>(), true);
            if let Ok(shape) = shape.build() {
                // Much darker than a line, as it can fill the whole lane.
                window.paint_path(shape, ink.opacity(0.25));
            }
            edges.iter().for_each(|edge| line(window, edge, 1., ink.opacity(0.75)));
        });
    }

    /// The time and the volts below the mouse.
    fn readout(
        &self,
        mouse: Point<Pixels>,
        time: String,
        waves: &[Wave],
        plot: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let ends = [(mouse.x, plot.top() - px(5.)), (mouse.x, plot.bottom())];
        line(window, &ends, 1., color(PRINT).opacity(0.5));
        chip(window, cx, time, point(mouse.x, plot.top() - px(25.)), plot, color(PRINT));
        let height = plot.size.height / waves.len().max(1) as f32;
        for (i, wave) in waves.iter().enumerate() {
            let Some(volts) = wave.read else { continue };
            let text = format!("{:.2} V", volts + 0.);
            let at = point(mouse.x, plot.top() + height * i as f32 + px(4.));
            chip(window, cx, text, at, plot, channel_color(wave.channel));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECOND: usize = SAMPLE_RATE as usize;

    #[test]
    fn zooms_around_the_mouse() {
        let mut view = View::new();
        view.finish(5 * SECOND);
        assert_eq!(view.range(5 * SECOND), 0..5 * SECOND, "a short recording fills the window");

        let total = 100 * SECOND;
        view.all();
        // A quarter of the width, with the sample at 25% still there.
        view.zoom(0.25, 0.25, total, false);
        let (from, len) = view.part(total);
        assert_eq!((from + len * 0.25, len), (total as f64 * 0.25, total as f64 * 0.25));
        view.zoom(4., 0.25, total, false);
        assert_eq!(view.range(total), 0..total);
        view.zoom(1e-9, 0.5, total, false);
        assert_eq!(view.part(total).1, LEAST);
        view.zoom(1e12, 0., total, false);
        assert_eq!(view.range(total), 0..total, "no more than there is");
        // At the edge the view stays inside the recording.
        view.zoom(0.1, 1., total, false);
        view.zoom(2., 0., total, false);
        assert_eq!(view.range(total).end, total);
    }

    #[test]
    fn moves_and_follows_the_end() {
        let mut view = View::new();
        assert_eq!(view.range(SECOND), 0..SECOND);
        assert_eq!(view.range(30 * SECOND), 20 * SECOND..30 * SECOND, "follows");
        view.zoom(0.5, 0., 30 * SECOND, true);
        assert_eq!(view.range(40 * SECOND), 35 * SECOND..40 * SECOND, "still follows");
        view.pan(-2. * SECOND as f64, 40 * SECOND, true);
        assert_eq!(view.range(60 * SECOND), 33 * SECOND..38 * SECOND, "stays there");
        view.pan(1e12, 60 * SECOND, true);
        assert_eq!(view.range(70 * SECOND), 65 * SECOND..70 * SECOND, "follows again");
        view.pan(-1e12, 70 * SECOND, false);
        assert_eq!(view.range(70 * SECOND).start, 0);
        view.pan(1e12, 70 * SECOND, false);
        assert_eq!(view.range(70 * SECOND).end, 70 * SECOND);
        view.all();
        assert_eq!(view.range(90 * SECOND), 0..90 * SECOND);
        // Zooming out until all shows keeps showing all.
        let mut view = View::new();
        view.zoom(1e6, 0., 30 * SECOND, true);
        assert_eq!(view.range(50 * SECOND), 0..50 * SECOND);
        assert_eq!(View::new().range(0), 0..0);
    }

    #[test]
    fn round_times_and_volts() {
        assert_eq!([0.011, 0.02, 3., 10.].map(round_step), [0.02, 0.02, 5., 10.]);
        assert_eq!([7., 12., 100., 9000.].map(time_step), [10., 15., 120., 1200.]);
        let texts = [(0., 1.), (1.25, 0.05), (0.00125, 0.00005), (59.99, 0.1), (62.5, 0.5)];
        let texts = texts.map(|(seconds, step)| moment(seconds, step));
        assert_eq!(texts, ["0 s", "1.25 s", "0.00125 s", "1:00.0", "1:02.5"]);
        assert_eq!(moment(605., 5.), "10:05");
        let long = [75.25, 1.5, 0.0125, 0.000021].map(duration);
        assert_eq!(long, ["1:15.3", "1.500 s", "12.50 ms", "21 µs"]);

        let scale = |low, high| {
            let scale = Scale::around((low, high));
            (scale.low, scale.high, scale.step)
        };
        assert_eq!(scale(-4000, 3990), (-4., 4., 2.));
        assert_eq!(scale(1000, 3000), (1., 3., 0.5));
        assert_eq!(scale(0, 0), (-0.1, 0.1, 0.1));
        let noise = Scale::around((2980, 3040));
        assert!(noise.low <= 2.98 && noise.high >= 3.04 && noise.step == 0.1, "{noise:?}");
    }
}
