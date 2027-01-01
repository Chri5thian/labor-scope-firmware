//! The screens next to the scope: Lissajous, Spectrum, Voltmeter, Tuner, State and Settings.

use ratatui::{
    Frame,
    buffer::Buffer,
    layout::{Constraint, Layout, Margin, Rect},
    style::{Color, Style, Stylize},
    symbols::Marker,
    text::{Line, Span},
    widgets::{
        Block, Paragraph, Wrap,
        canvas::{Canvas, Line as Stroke, Points},
    },
};
use scope_meters::lissajous::AXES;

use super::{
    BACK, CHOSEN, COLORS, FAINT, GRID, INK, ORANGE, SCALE, TEXT, draw_rows, name, per_line,
    rounded, tick, value,
};
use crate::{
    cli::{hertz, volts},
    meters::{Amplitudes, Level, Meters, Note, decibel},
    settings::{Setting, Settings},
    trace::{CHANNELS, RANGES},
};

/// The colour of something behind the signal itself.
fn faded(color: Color) -> Color {
    let (Color::Rgb(r, g, b), Color::Rgb(br, bg, bb)) = (color, INK) else { return color };
    let mix = |v: u8, back: u8| ((v as u16 + 2 * back as u16) / 3) as u8;
    Color::Rgb(mix(r, br), mix(g, bg), mix(b, bb))
}

fn coupling(settings: &Settings, channel: usize) -> String {
    value(settings, Setting::Coupling(channel as u8))
}

/// A value that is the number of a channel.
fn channel(settings: &Settings, setting: Setting) -> usize {
    settings.get(setting).clamp(0, CHANNELS as i16 - 1) as usize
}

/// The bar above a plot, with something at its right end if there is room.
fn draw_title(frame: &mut Frame, area: Rect, left: Vec<Span>, right: String, back: Color) {
    let (left, right) = (Line::from(left), Line::from(right + " ").fg(FAINT));
    let (used, width) = (left.width() as u16, right.width() as u16);
    frame.render_widget(left.style(Style::new().bg(back)), area);
    if used + width < area.width {
        frame.render_widget(right, Rect { x: area.right() - width, width, ..area });
    }
}

/// One row of an area, if it has that.
fn row(area: Rect, y: u16) -> Rect {
    Rect { y: area.y.saturating_add(y), height: 1, ..area }.intersection(area)
}

/// A title, the labels at the left, the plot, and a ruler below it.
fn split(area: Rect) -> [Rect; 4] {
    let [title, area, ruler] =
        Layout::vertical([Constraint::Length(1), Constraint::Fill(1), Constraint::Length(1)])
            .areas(area);
    let [scale, plot] =
        Layout::horizontal([Constraint::Length(SCALE), Constraint::Fill(1)]).areas(area);
    [title, scale, plot, Rect { x: plot.x, width: plot.width, ..ruler }]
}

/// Labels at places from 0 to 1, as far as they fit next to each other.
fn draw_ruler(frame: &mut Frame, area: Rect, labels: impl Iterator<Item = (f64, String)>) {
    let mut free = 0;
    for (place, label) in labels {
        let x = (place * area.width as f64) as u16;
        let width = label.chars().count() as u16;
        if x >= free && x + width <= area.width {
            frame.render_widget(Line::from(label).fg(FAINT), Rect { x: area.x + x, width, ..area });
            free = x + width + 1;
        }
    }
}

pub fn lissajous(frame: &mut Frame, area: Rect, settings: &Settings, meters: Option<&Meters>) {
    let axes = AXES[channel(settings, Setting::LissajousAxes)].map(usize::from);
    let [title, scale, plot, ruler] = split(area);
    let range = |ch: usize| Setting::LissajousRange(ch as u8);
    let mut words = Vec::new();
    let input =
        |ch: usize| RANGES[settings.get(range(ch)).clamp(0, RANGES.len() as i16 - 1) as usize];
    for (ch, axis) in axes.into_iter().zip([" X", " Y"]) {
        words.extend([
            axis.fg(COLORS[ch]),
            name(ch),
            format!("   {}", per_line(input(ch))).fg(COLORS[ch]),
            format!("   {}   ", coupling(settings, ch)).fg(FAINT),
        ]);
    }
    draw_title(frame, title, words, value(settings, Setting::LissajousTime), BACK);

    // A dot is as wide as it is high. Two lines fit up and down, as on the scope screen.
    let dots = [plot.width as usize * 2, plot.height as usize * 4].map(|count| count.max(2) - 1);
    let dot = dots.map(|count| 4.0 * LINE / count as f64).into_iter().fold(0.0, f64::max);
    let [right, up] = dots.map(|count| count as f64 * dot / 2.0);
    let lines = |end: f64| {
        let last = (end / LINE + 1e-6) as i32;
        -last..=last
    };
    // The offset comes before the range here.
    let volts = |ch: usize, line: i32| {
        let offset = settings.get(Setting::LissajousOffset(ch as u8)) as f64 / 1000.0;
        format!("{} V", rounded(line as f64 * input(ch) as f64 - offset))
    };
    let (wide, high) = (plot.width as f64, plot.height as f64);
    // Each label needs 8 columns.
    let every = (8.0 * 2.0 * right / LINE / wide.max(1.0)).ceil().max(1.0) as i32;
    draw_ruler(
        frame,
        ruler,
        lines(right)
            .filter(|line| line % every == 0)
            .map(|line| ((line as f64 * LINE / right + 1.0) / 2.0, volts(axes[0], line)))
            .map(|(place, label)| {
                // Below the middle of the label, so far as the edges allow.
                let half = label.len() as f64 / 2.0 / wide.max(1.0);
                let last = (1.0 - 2.0 * half).max(0.0);
                ((place - half).clamp(0.0, last), label)
            }),
    );
    // Only those at the edges and the middle if there is no room for all.
    for line in lines(up).filter(|line| plot.height >= 5 || line % 2 == 0) {
        let y = ((1.0 - line as f64 * LINE / up) / 2.0 * high).min(high - 1.0) as u16;
        let label = Line::from(format!("{} ", volts(axes[1], line))).fg(FAINT);
        frame.render_widget(label.right_aligned(), row(scale, y));
    }

    let grid = match settings.get(Setting::LissajousGrid) {
        0 => 0,
        1 => 1,
        _ => i32::MAX,
    };
    let canvas = Canvas::default()
        .marker(Marker::Braille)
        .background_color(INK)
        .x_bounds([-right, right])
        .y_bounds([-up, up])
        .paint(|ctx| {
            let along = |count: usize, end: f64, by: usize| {
                (0..=count).step_by(by).map(move |i| i as f64 * dot - end)
            };
            // The middle has more dots.
            let by = |line: i32| if line == 0 { 2 } else { 4 };
            let across = lines(up)
                .filter(|line| line.abs() < grid)
                .flat_map(|line| along(dots[0], right, by(line)).map(move |x| (x, line)))
                .map(|(x, line)| (x, line as f64 * LINE));
            let down = lines(right)
                .filter(|line| line.abs() < grid)
                .flat_map(|line| along(dots[1], up, by(line)).map(move |y| (line, y)))
                .map(|(line, y)| (line as f64 * LINE, y));
            let coords: Vec<_> = across.chain(down).collect();
            ctx.draw(&Points { coords: &coords, color: GRID });
            ctx.layer();
            let Some(meters) = meters else { return };
            // It belongs to both channels. At the start there are no points yet.
            let color = TEXT;
            let points = meters.lissajous().skip_while(|point| *point == [0.0, 0.0]);
            let coords: Vec<_> = points.map(|[x, y]| (x as f64, y as f64)).collect();
            if settings.get(Setting::LissajousDraw) == 0 {
                ctx.draw(&Points { coords: &coords, color });
            } else {
                for pair in coords.windows(2) {
                    ctx.draw(&Stroke::new(pair[0].0, pair[0].1, pair[1].0, pair[1].1, color));
                }
            }
        });
    frame.render_widget(canvas, plot);
}

/// Between two grid lines, see [`Meters::lissajous`].
const LINE: f64 = 5.0;

/// The amplitude in each of `count` columns from the left to the right, as the Scope draws them. None of
/// the bins is missing.
fn outline(
    amplitudes: &Amplitudes,
    count: usize,
    decibel: bool,
    hertz_at: impl Fn(f64) -> f64,
) -> Vec<f32> {
    let edge = |i: usize| hertz_at(i as f64 / (count.max(2) - 1) as f64);
    let column = |i| amplitudes.in_column(edge(i), edge(i + 1), false, decibel);
    (0..count).map_while(column).collect()
}

fn frequency(hertz: f64) -> String {
    if hertz < 1000.0 { format!("{hertz} Hz") } else { format!("{} kHz", rounded(hertz / 1000.0)) }
}

pub fn spectrum(
    frame: &mut Frame,
    area: Rect,
    table: Rect,
    settings: &Settings,
    meters: Option<&Meters>,
    shown: [bool; CHANNELS],
) {
    /// The left edge if the frequency is logarithmic.
    const LOW: f64 = 10.0;
    let chosen = channel(settings, Setting::SpectrumChannel);
    let log = settings.get(Setting::SpectrumFrequency) != 0;
    let in_decibel = settings.get(Setting::SpectrumScale) != 0;
    let max = settings.get(Setting::SpectrumMax).max(1500) as f64;
    // From 0 at the left to 1 at the right, and back.
    let place =
        |hertz: f64| if log { (hertz / LOW).log10() / (max / LOW).log10() } else { hertz / max };
    let hertz_at = |x: f64| if log { LOW * (max / LOW).powf(x) } else { x * max };
    let cursor = settings.get(Setting::SpectrumCursor) as f64;
    // At the left edge it is out of the way.
    let cursor = (cursor > 0.0).then(|| (cursor + if log { 0.5 } else { 0.0 }) / 128.0);
    let (bottom, top, unit) = if in_decibel {
        (-60.0, 20.0, "dB")
    } else {
        (0.0, settings.get(Setting::SpectrumTop).max(1) as f64, "V")
    };
    let height = |volts: f32| {
        let value = if in_decibel { decibel(volts) } else { volts };
        (value as f64).clamp(bottom, top)
    };

    let [title, scale, plot, ruler] = split(area);
    let block = settings.get(Setting::SpectrumBlock).max(1);
    let fine = crate::trace::SAMPLE_RATE / block as f64;
    let words = vec![
        name(chosen),
        format!("   {}   {block} samples, a value every {fine:.0} Hz", coupling(settings, chosen))
            .fg(FAINT),
    ];
    let note = if in_decibel { "0 dB is 1 V" } else { "" };
    draw_title(frame, title, words, note.into(), BACK);

    let parts = if plot.height < 9 { 2 } else { 4 };
    for part in (0..=parts).filter(|part| plot.height >= 3 || part % 2 == 0) {
        let value = top - (top - bottom) * part as f64 / parts as f64;
        let y = part * plot.height.saturating_sub(1) / parts;
        let label = Line::from(format!("{} {unit} ", rounded(value))).fg(FAINT);
        frame.render_widget(label.right_aligned(), row(scale, y));
    }
    let ticks: Vec<f64> = if log {
        let between: &[f64] = if plot.width < 60 { &[1.0] } else { &[1.0, 2.0, 5.0] };
        let decades = [10.0, 100.0, 1000.0, 10_000.0].into_iter();
        decades.flat_map(|ten| between.iter().map(move |by| ten * by)).collect()
    } else {
        let step = tick(max, plot.width);
        (0..).map(|i| i as f64 * step).take_while(|hertz| *hertz < max).collect()
    };
    let ticks = || ticks.iter().copied().filter(|hertz| *hertz < max);
    draw_ruler(frame, ruler, ticks().map(|hertz| (place(hertz), frequency(hertz))));

    let dots = [plot.width as usize * 2, plot.height as usize * 4];
    let last = (dots[0].max(2) - 1) as f64;
    let outline = |ch: usize| {
        meters.map_or(Vec::new(), |meters| {
            outline(meters.amplitudes(ch), dots[0], in_decibel, hertz_at)
        })
    };
    let canvas = Canvas::default()
        .marker(Marker::Braille)
        .background_color(INK)
        .x_bounds([0.0, last])
        .y_bounds([bottom, top])
        .paint(|ctx| {
            let spot = |y: usize| bottom + (top - bottom) * y as f64 / (dots[1].max(2) - 1) as f64;
            if settings.get(Setting::SpectrumGrid) != 0 {
                let across = (0..=parts)
                    .map(|part| bottom + (top - bottom) * part as f64 / parts as f64)
                    .flat_map(|y| (0..dots[0]).step_by(4).map(move |x| (x as f64, y)));
                let down = ticks()
                    .map(|hertz| (place(hertz) * last).round())
                    .flat_map(|x| (0..dots[1]).step_by(4).map(move |y| (x, spot(y))));
                let coords: Vec<_> = across.chain(down).collect();
                ctx.draw(&Points { coords: &coords, color: GRID });
                ctx.layer();
            }
            let floor = spot(1);
            // The chosen one in front.
            let others = (0..CHANNELS).filter(|&ch| ch != chosen);
            for ch in others.chain([chosen]).filter(|&ch| shown[ch]) {
                let heights = outline(ch);
                let tops = heights.iter().enumerate().map(|(x, v)| (x as f64, height(*v)));
                let color = if ch == chosen { COLORS[ch] } else { faded(COLORS[ch]) };
                if ch == chosen {
                    for (x, y) in tops.clone().filter(|(_, y)| *y > floor) {
                        ctx.draw(&Stroke::new(x, bottom, x, y, faded(color)));
                    }
                    ctx.layer();
                }
                for ((x1, y1), (x2, y2)) in tops.clone().zip(tops.skip(1)) {
                    // Without a line where there is nothing.
                    if y1 > floor || y2 > floor {
                        ctx.draw(&Stroke::new(x1, y1, x2, y2, color));
                    }
                }
                ctx.layer();
            }
            if let Some(x) = cursor {
                let x = (x * last).round();
                let coords: Vec<_> = (0..dots[1]).step_by(2).map(|y| (x, spot(y))).collect();
                ctx.draw(&Points { coords: &coords, color: FAINT });
            }
        });
    frame.render_widget(canvas, plot);

    let peak = |ch: usize| meters.and_then(|meters| meters.amplitudes(ch).peak());
    if let Some((hertz, volts)) = peak(chosen).filter(|(hertz, _)| shown[chosen] && *hertz < max) {
        // Next to it, at the side that has room.
        let label = format!(" {hertz:.0} Hz ");
        let (x, width) = ((place(hertz).max(0.0) * plot.width as f64) as u16, label.len() as u16);
        let left = if x + 1 + width > plot.width { x.checked_sub(width) } else { Some(x + 1) };
        let down = (top - height(volts)) / (top - bottom) * plot.height as f64;
        let line = row(plot, (down as u16).min(plot.height.saturating_sub(1)));
        if let Some(left) = left.filter(|_| width < plot.width) {
            let spot = Rect { x: line.x + left, width, ..line };
            frame.render_widget(Line::from(label).fg(COLORS[chosen]).bold(), spot);
        }
    }

    let head = cursor.map(|x| format!("At {}", frequency(rounded(hertz_at(x)).round())));
    let head = ["Peak".into(), "Height".into(), "Level".into(), head.unwrap_or_default()];
    let cells = |ch: usize| {
        let peak = peak(ch);
        let at_cursor = cursor.zip(meters).map(|(x, meters)| {
            // The edges of the column of the Scope that it is in.
            let [left, right] = [0.0, 1.0].map(|i| hertz_at(((x * 128.0).floor() + i) / 128.0));
            volts(meters.amplitudes(ch).in_column(left, right, log, in_decibel), false, 2)
        });
        [
            hertz(peak.map(|(hertz, _)| hertz)),
            volts(peak.map(|(_, volts)| volts), false, 2),
            peak.map_or("-".into(), |(_, volts)| format!("{:.1} dB", decibel(volts))),
            at_cursor.unwrap_or_default(),
        ]
    };
    draw_rows(frame, table, head, cells, shown);
}

/// The dots of a large character, five in a row with the left one in the highest bit.
fn glyph(character: char) -> [u8; 7] {
    match character {
        '0' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        '1' => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        '2' => [0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111],
        '3' => [0b01110, 0b10001, 0b00001, 0b00110, 0b00001, 0b10001, 0b01110],
        '4' => [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
        '5' => [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
        '6' => [0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110],
        '7' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
        '8' => [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
        '9' => [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100],
        'A' => [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'B' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110],
        'C' => [0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110],
        'D' => [0b11110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11110],
        'E' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111],
        'F' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000],
        'G' => [0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01111],
        '#' => [0b01010, 0b01010, 0b11111, 0b01010, 0b11111, 0b01010, 0b01010],
        '-' => [0, 0, 0, 0b11111, 0, 0, 0],
        '.' => [0, 0, 0, 0, 0, 0b11000, 0b11000],
        _ => [0; 7],
    }
}

/// Columns of dots that it takes, with the one behind it.
fn advance(character: char) -> u16 {
    if character == '.' { 3 } else { 6 }
}

/// The size of a large text, if a dot is `size` columns wide. A row has two dots above each other.
fn large(text: &str, size: u16) -> (u16, u16) {
    (text.chars().map(advance).sum::<u16>().saturating_sub(1) * size, (7 * size).div_ceil(2))
}

fn draw_large(buffer: &mut Buffer, area: Rect, text: &str, size: u16, color: Color) {
    let mut left = area.x;
    for character in text.chars() {
        let dots = glyph(character);
        let dot = |x: u16, y: u16| dots.get(y as usize).is_some_and(|row| row << x & 0b10000 != 0);
        for y in 0..large("", size).1 {
            for x in 0..5 * size {
                let halves = [2 * y, 2 * y + 1].map(|half| dot(x / size, half / size));
                let symbol = match halves {
                    [true, true] => "█",
                    [true, false] => "▀",
                    [false, true] => "▄",
                    _ => continue,
                };
                let spot = (left.saturating_add(x), area.y.saturating_add(y));
                if area.contains(spot.into()) {
                    buffer[spot].set_symbol(symbol).set_fg(color);
                }
            }
        }
        left = left.saturating_add(advance(character) * size);
    }
}

pub fn voltmeter(
    frame: &mut Frame,
    area: Rect,
    settings: &Settings,
    meters: Option<&Meters>,
    shown: [bool; CHANNELS],
) {
    let lanes: Vec<_> = (0..CHANNELS).filter(|&ch| shown[ch]).collect();
    let rows = Layout::vertical(lanes.iter().map(|_| Constraint::Fill(1))).split(area);
    // Until the first reading both are exactly 0.
    let meters = meters.filter(|meters| (0..CHANNELS).any(|ch| meters.rms(ch).now != 0.0));
    let rms = settings.get(Setting::VoltmeterMode) != 0;
    // One row can be left over, but all get the same size. One more goes to the title.
    let room = rows.iter().map(|row| row.height).min().unwrap_or(0).saturating_sub(1);
    for (&ch, &lane) in lanes.iter().zip(rows.iter()) {
        let levels = meters.map(|meters| [meters.mean(ch), meters.rms(ch)]);
        let (level, other) =
            levels.map_or((None, None), |all| (Some(all[rms as usize]), Some(all[!rms as usize])));
        let [title, body] =
            Layout::vertical([Constraint::Length(1), Constraint::Length(room)]).areas(lane);
        let words = ["Mean", "RMS"];
        let (word, other_word) = (words[rms as usize], words[!rms as usize]);
        let on_scope = ch == channel(settings, Setting::VoltmeterChannel);
        let (right, back) = if on_scope { ("On the Scope", CHOSEN) } else { ("", BACK) };
        let words = vec![name(ch), format!("   {word}").fg(FAINT)];
        draw_title(frame, title, words, right.into(), back);
        frame.render_widget(Block::new().bg(INK), body);
        draw_level(
            frame,
            body.inner(Margin::new(1, 0)),
            ch,
            level,
            [
                ("Max", level.map(|level| level.max)),
                ("Min", level.map(|level| level.min)),
                (other_word, other.map(|other| other.now)),
            ],
        );
    }
}

/// One channel of the voltmeter.
fn draw_level(
    frame: &mut Frame,
    area: Rect,
    ch: usize,
    level: Option<Level>,
    others: [(&str, Option<f32>); 3],
) {
    /// As wide as it gets, so that nothing moves with the value.
    const WIDEST: &str = "-00.00";
    /// Columns next to the large digits.
    const BESIDE: u16 = 18;
    let now = volts(level.map(|level| level.now), false, 2);
    let line = |(word, value): (&str, Option<f32>)| {
        Line::from(vec![
            format!("{word:<5}").fg(FAINT),
            format!("{:>8}", volts(value, false, 2)).into(),
        ])
    };
    let size = (1..=3).rev().find(|&size| {
        let (width, height) = large(WIDEST, size);
        width + BESIDE <= area.width && height <= area.height
    });
    let Some(size) = size else {
        let mut words = Line::from(format!("{now:>8}   ").fg(COLORS[ch]).bold());
        for other in others.map(line) {
            if words.width() + other.width() <= area.width as usize {
                words.spans.extend(other.spans.into_iter().chain(["   ".into()]));
            }
        }
        frame.render_widget(words, row(area, 0));
        return;
    };
    let (width, height) = large(WIDEST, size);
    // The scale below it, if there is room for that, and all in the middle.
    let all = height + if area.height >= height + 2 { 2 } else { 0 };
    let area = Rect { y: area.y + (area.height - all).div_ceil(2), height: all, ..area };
    let digits = now.strip_suffix(" V").unwrap_or("-");
    let used = large(digits, size).0;
    let spot = Rect { x: area.x + width.saturating_sub(used), ..area }.intersection(area);
    draw_large(frame.buffer_mut(), spot, digits, size, TEXT);
    let unit = Rect { x: area.x + width + 1, ..area }.intersection(area);
    frame.render_widget(Line::from("V").fg(FAINT), row(unit, height - 1));
    let beside = Rect { x: area.right().saturating_sub(13).max(area.x), width: 13, ..area };
    for (y, other) in (0..).zip(others) {
        frame.render_widget(line(other), row(beside, y + (height - 3) / 2));
    }
    if all > height {
        draw_span(frame, row(area, height + 1), ch, level);
    }
}

/// Where a level is between the supply voltages of the Labor, and where it has been.
fn draw_span(frame: &mut Frame, area: Rect, ch: usize, level: Option<Level>) {
    const SUPPLY: f32 = 12.0;
    let [low, line, high] =
        Layout::horizontal([Constraint::Length(6), Constraint::Fill(1), Constraint::Length(5)])
            .areas(area);
    frame.render_widget(Line::from("-12 V").fg(FAINT), low);
    frame.render_widget(Line::from("12 V").fg(FAINT).right_aligned(), high);
    // An odd number has a middle.
    let last = line.width.saturating_sub(1) / 2 * 2;
    let at = |volts: f32| {
        let part = (volts.clamp(-SUPPLY, SUPPLY) / SUPPLY + 1.0) / 2.0;
        (part * last as f32).round() as u16
    };
    let mut put = |x: u16, symbol: &str, color: Color| {
        frame.buffer_mut()[(line.x + x, line.y)].set_symbol(symbol).set_fg(color);
    };
    for x in 0..=last {
        put(x, "─", GRID);
    }
    for (volts, color) in [(-12.0, FAINT), (-6.0, FAINT), (0.0, TEXT), (6.0, FAINT), (12.0, FAINT)]
    {
        put(at(volts), "┼", color);
    }
    if let Some(Level { now, min, max }) = level {
        for x in at(min)..=at(max) {
            put(x, "━", faded(COLORS[ch]));
        }
        put(at(now), "█", COLORS[ch]);
    }
}

pub fn tuner(
    frame: &mut Frame,
    area: Rect,
    table: Rect,
    settings: &Settings,
    meters: Option<&Meters>,
) {
    let chosen = channel(settings, Setting::TunerChannel);
    let note = |ch: usize| meters.and_then(|meters| meters.note(ch));
    let [title, body] = Layout::vertical([Constraint::Length(1), Constraint::Fill(1)]).areas(area);
    let words = vec![name(chosen), format!("   {}", coupling(settings, chosen)).fg(FAINT)];
    draw_title(frame, title, words, "A4 is 440 Hz".into(), BACK);
    frame.render_widget(Block::new().bg(INK), body);
    draw_note(frame, body.inner(Margin::new(1, 0)), note(chosen));

    let cells = |ch: usize| {
        note(ch).map_or_else(
            || ["-"; 3].map(String::from),
            |note| [note.name, hertz(Some(note.hertz)), cents_text(note.cents)],
        )
    };
    draw_rows(frame, table, ["Note", "Freq", "Cents"].map(String::from), cells, [true; CHANNELS]);
}

/// With its sign, but not for 0.
fn cents_text(cents: i32) -> String {
    if cents == 0 { "0".into() } else { format!("{cents:+}") }
}

/// The note in large characters, and how far off it is.
fn draw_note(frame: &mut Frame, area: Rect, note: Option<Note>) {
    /// Rows below the characters.
    const BELOW: u16 = 6;
    let Some(Note { hertz: at, name, cents }) = note else {
        let help = "No note. The signal must go below -1 V and above 0 V. If it never goes below 0 V, \
                    set its coupling to AC.";
        let text = Paragraph::new(help).fg(FAINT).centered().wrap(Wrap { trim: true });
        let [text_area] = Layout::vertical([Constraint::Length(3)])
            .flex(ratatui::layout::Flex::Center)
            .areas(area);
        frame.render_widget(text, text_area);
        return;
    };
    let words = match cents {
        -5..=5 => "In tune".to_owned(),
        6.. => format!("Too high, {cents:+} cents"),
        _ => format!("Too low, {cents} cents"),
    };
    let color = if cents.abs() <= 5 { TEXT } else { ORANGE };
    let size = (1..=4).rev().find(|&size| {
        let (width, height) = large("C#-1", size);
        width <= area.width && height + BELOW < area.height
    });
    let Some(size) = size else {
        let all = vec![
            format!("{name}  ").fg(color).bold(),
            format!("{}  ", hertz(Some(at))).into(),
            words.fg(color),
        ];
        frame.render_widget(Line::from(all).centered(), row(area, area.height / 2));
        return;
    };
    let (width, height) = large(&name, size);
    let area = Rect {
        y: area.y + (area.height - height - BELOW).div_ceil(2),
        height: height + BELOW,
        ..area
    };
    let spot = Rect { x: area.x + area.width.saturating_sub(width) / 2, ..area }.intersection(area);
    draw_large(frame.buffer_mut(), spot, &name, size, color);
    let hertz = Line::from(hertz(Some(at))).fg(TEXT).centered();
    frame.render_widget(hertz, row(area, height + 1));
    frame.render_widget(Line::from(words).fg(color).centered(), row(area, height + 5));

    // 50 cents to both sides, with one column per cent if it fits.
    let half = (area.width.saturating_sub(1) / 2).min(50);
    let middle = area.x + area.width / 2;
    let place =
        |cents: i32| (middle as i32 + (cents as f32 * half as f32 / 50.0).round() as i32) as u16;
    let y = area.y + height + 4;
    let mut put = |x: u16, symbol: &str, color: Color| {
        if area.contains((x, y).into()) {
            frame.buffer_mut()[(x, y)].set_symbol(symbol).set_fg(color);
        }
    };
    for x in place(-50)..=place(50) {
        put(x, "─", GRID);
    }
    for tens in -5..=5 {
        put(place(10 * tens), "┼", FAINT);
    }
    let marker = place(cents.clamp(-50, 50));
    for x in marker.min(middle)..=marker.max(middle) {
        put(x, "━", faded(color));
    }
    put(middle, "┃", TEXT);
    put(marker, "█", color);
    for cents in [-50, 0, 50] {
        let label = cents_text(cents);
        let width = label.len() as u16;
        let x = place(cents).saturating_sub(width / 2).clamp(area.x, area.right() - width);
        let spot = Rect { x, width, ..row(area, height + 3) }.intersection(area);
        frame.render_widget(Line::from(label).fg(FAINT), spot);
    }
}
