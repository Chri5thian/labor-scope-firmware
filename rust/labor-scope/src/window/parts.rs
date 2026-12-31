//! The hardware: knobs, jacks, printed lines, lights and the big key, drawn without images.

use std::f32::consts::TAU;

use gpui::{
    BorderStyle, Bounds, Hsla, PathBuilder, Pixels, Point, Window, canvas, div, linear_color_stop,
    linear_gradient, point, prelude::*, px, quad, rgb, size,
};

use super::{FAINT, GROOVE, PANEL, PRINT, RED, SHADE};
use crate::trace::CHANNELS;

fn color(hex: u32) -> Hsla {
    rgb(hex).into()
}

fn disc(window: &mut Window, center: Point<Pixels>, radius: f32, fill: Hsla, edge: Hsla) {
    let corner = point(center.x - px(radius), center.y - px(radius));
    let bounds = Bounds::new(corner, size(px(2. * radius), px(2. * radius)));
    window.paint_quad(quad(bounds, px(radius), fill, px(1.), edge, BorderStyle::Solid));
}

fn at(center: Point<Pixels>, turn: f32, radius: f32) -> Point<Pixels> {
    let (sin, cos) = (turn * TAU).sin_cos();
    point(center.x + px(radius * sin), center.y - px(radius * cos))
}

fn trail(
    window: &mut Window,
    points: impl IntoIterator<Item = Point<Pixels>>,
    width: f32,
    ink: Hsla,
) {
    let mut points = points.into_iter();
    let Some(first) = points.next() else { return };
    let mut path = PathBuilder::stroke(px(width));
    path.move_to(first);
    points.for_each(|to| path.line_to(to));
    if let Ok(path) = path.build() {
        window.paint_path(path, ink);
    }
}

/// A matte knob with a white pointer. `turned` goes from 0 to 1, over 300 degrees. The arc around
/// it is lit from `zero` to there. `detents` marks that many positions.
pub fn knob(turned: f32, zero: f32, across: f32, detents: usize, lit: Hsla) -> impl IntoElement {
    let marked = if detents > 0 { 9. } else { 0. };
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let (center, radius) = (bounds.center(), across / 2.);
            let angle = |part: f32| (part - 0.5) * 300. / 360.;
            // Hides the printed line behind it.
            disc(window, center, radius + 7., color(PANEL), color(PANEL));
            let arc = |window: &mut Window, from: f32, to: f32, ink| {
                let steps = ((to - from).abs() * 60.).ceil();
                let part = |i| from + (to - from) * i as f32 / steps;
                let points = (0..=steps as usize).map(|i| at(center, angle(part(i)), radius + 5.));
                trail(window, points, 2.5, ink);
            };
            arc(window, 0., 1., color(GROOVE));
            if turned != zero {
                arc(window, zero, turned, lit);
            }
            for i in 0..detents {
                let part = i as f32 / (detents - 1) as f32;
                let ink = if part <= turned { color(PRINT) } else { color(FAINT).opacity(0.5) };
                let ends = [10., 14.].map(|out| at(center, angle(part), radius + out));
                trail(window, ends, 1.5, ink);
            }
            disc(window, center + point(px(0.), px(2.)), radius, color(SHADE), color(SHADE));
            disc(window, center, radius, color(0x2c353e), color(0x3d4852));
            disc(window, center, radius * 0.8, color(0x252d35), color(0x252d35));
            let ends = [0.3, 0.95].map(|part| at(center, angle(turned), radius * part));
            trail(window, ends, if across > 50. { 4. } else { 3. }, gpui::white());
        },
    )
    .size(px(across + 14. + 2. * marked))
}

/// A jack socket, with a plug in the colour of the channel when it is in use.
pub fn jack(plug: Option<Hsla>) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let center = bounds.center();
            disc(window, center + point(px(0.), px(1.5)), 16., color(SHADE), color(SHADE));
            disc(window, center, 16., color(0xc6ccd1), color(0xe4e8ea));
            disc(window, center, 10.5, color(0x0a0d10), color(0x7d868d));
            if let Some(plug) = plug {
                disc(window, center, 6.5, plug, plug);
            }
        },
    )
    .size(px(36.))
}

/// The printed lines of the inputs: from each jack down through its knobs, and on to the screen at
/// the left. `columns` has the place and the colour of each.
pub fn signal_lines(columns: [(Pixels, Hsla); CHANNELS], from: Pixels) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            const ROUND: f32 = 7.;
            for (i, (x, ink)) in columns.into_iter().enumerate() {
                let x = bounds.left() + x;
                // The first turns first, so that no line crosses another.
                let y = bounds.bottom() - px(4. + 9. * (CHANNELS - 1 - i) as f32);
                let tip = bounds.left() + px(5.);
                let mut path = PathBuilder::stroke(px(1.5));
                path.move_to(point(x, bounds.top() + from));
                path.line_to(point(x, y - px(ROUND)));
                path.curve_to(point(x - px(ROUND), y), point(x, y));
                path.line_to(point(tip, y));
                if let Ok(path) = path.build() {
                    window.paint_path(path, ink);
                }
                let head = [-3.5, 0., 3.5].map(|up: f32| point(tip + px(up.abs()), y + px(up)));
                trail(window, head, 1.5, ink);
            }
        },
    )
    .absolute()
    .inset_0()
}

pub fn led(lit: Option<u32>) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let center = bounds.center();
            if let Some(lit) = lit {
                disc(window, center, 8., color(lit).opacity(0.22), gpui::transparent_black());
            }
            let glass = lit.map_or(color(GROOVE), color);
            disc(window, center, 4., glass, glass);
        },
    )
    .size(px(18.))
}

/// The big white key, like Manual Gate on the Labor, with a light in it.
pub fn key(on: bool) -> impl IntoElement {
    let down = px(if on { 3. } else { 0. });
    div().size(px(70.)).rounded(px(12.)).bg(rgb(SHADE)).pt(down).child(
        div()
            .w_full()
            .h(px(66.))
            .rounded(px(12.))
            .bg(linear_gradient(
                180.,
                linear_color_stop(rgb(0xffffff), 0.),
                linear_color_stop(rgb(0xe3e5e4), 1.),
            ))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(8.))
            .text_color(rgb(PANEL))
            .text_size(px(13.))
            .child(div().size(px(10.)).rounded_full().bg(rgb(if on { RED } else { 0xb4babd })))
            .child(if on { "Stop" } else { "Rec" }),
    )
}
