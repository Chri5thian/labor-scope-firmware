//! What is drawn without images: knobs, jacks, lights, signs and text inside a drawing.

use std::f32::consts::TAU;

use gpui::{
    App, BorderStyle, Bounds, Hsla, PathBuilder, Pixels, Point, ShapedLine, TextAlign, TextRun,
    Window, canvas, fill, point, prelude::*, px, quad, rgb, size,
};

use super::{FAINT, GROOVE, PRINT, SHADE};

pub fn color(hex: u32) -> Hsla {
    rgb(hex).into()
}

fn disc(window: &mut Window, center: Point<Pixels>, radius: f32, ink: Hsla, edge: Hsla) {
    let bounds = Bounds::centered_at(center, size(px(2. * radius), px(2. * radius)));
    window.paint_quad(quad(bounds, px(radius), ink, px(1.), edge, BorderStyle::Solid));
}

fn at(center: Point<Pixels>, turn: f32, radius: f32) -> Point<Pixels> {
    let (sin, cos) = (turn * TAU).sin_cos();
    point(center.x + px(radius * sin), center.y - px(radius * cos))
}

pub fn trail(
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

pub fn line(window: &mut Window, points: &[(Pixels, Pixels)], width: f32, ink: Hsla) {
    if let &[(x0, y0), (x1, y1)] = points
        && (x0 == x1 || y0 == y1)
    {
        // Sharp, and much less work than a path.
        let (w, h) = ((x1 - x0).max(px(width)), (y1 - y0).max(px(width)));
        return window.paint_quad(fill(Bounds::new(point(x0, y0), size(w, h)), ink));
    }
    trail(window, points.iter().map(|&(x, y)| point(x, y)), width, ink);
}

fn shape(window: &Window, text: String, points: f32, ink: Hsla) -> ShapedLine {
    let run = TextRun {
        len: text.len(),
        font: window.text_style().font(),
        color: ink,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    window.text_system().shape_line(text.into(), px(points), &[run], None)
}

/// Text in a drawing, below `at`. `before` is the part of it left of there: 0 to 1.
pub fn write(
    window: &mut Window,
    cx: &mut App,
    text: String,
    at: Point<Pixels>,
    before: f32,
    points: f32,
    ink: Hsla,
) {
    let text = shape(window, text, points, ink);
    let from = point(at.x - text.width * before, at.y);
    // Without the text the drawing is still right.
    text.paint(from, px(16.), TextAlign::Left, None, window, cx).ok();
}

/// Text on a ground of its own, right of `at`, or left of it near the end of `area`.
pub fn chip(
    window: &mut Window,
    cx: &mut App,
    text: String,
    at: Point<Pixels>,
    area: Bounds<Pixels>,
    ink: Hsla,
) {
    let text = shape(window, text, 12., ink);
    let wide = text.width + px(12.);
    let left =
        if at.x + wide + px(6.) > area.right() { at.x - wide - px(6.) } else { at.x + px(6.) };
    let ground = Bounds::new(point(left, at.y), size(wide, px(20.)));
    window.paint_quad(fill(ground, color(GROOVE)).corner_radii(px(4.)));
    let from = point(left + px(6.), at.y + px(2.));
    text.paint(from, px(16.), TextAlign::Left, None, window, cx).ok();
}

/// A matte knob with a white pointer. `turned` goes from 0 to 1, over 300 degrees. The arc around
/// it is lit from `zero` to there. `detents` marks that many positions.
pub fn knob(turned: f32, zero: f32, across: f32, detents: usize, lit: Hsla) -> impl IntoElement {
    let marked = if detents > 0 { 7. } else { 0. };
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let (center, radius) = (bounds.center(), across / 2.);
            let angle = |part: f32| (part - 0.5) * 300. / 360.;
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
                let ends = [9., 12.].map(|out| at(center, angle(part), radius + out));
                trail(window, ends, 1.5, ink);
            }
            disc(window, center + point(px(0.), px(2.)), radius, color(SHADE), color(SHADE));
            disc(window, center, radius, color(0x2c353e), color(0x424e59));
            disc(window, center, radius * 0.8, color(0x252d35), color(0x252d35));
            let ends = [0.3, 0.95].map(|part| at(center, angle(turned), radius * part));
            trail(window, ends, if across > 40. { 3.5 } else { 2.5 }, gpui::white());
        },
    )
    .size(px(across + 14. + 2. * marked))
}

/// A jack socket, with a plug in the colour of the channel when it shows.
pub fn jack(plug: Option<Hsla>) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let center = bounds.center();
            let ring = plug.unwrap_or(color(0x56626d));
            disc(window, center, 8., color(SHADE), ring);
            if let Some(plug) = plug {
                disc(window, center, 4., plug, plug);
            }
        },
    )
    .size(px(18.))
}

pub fn led(lit: Option<u32>) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let center = bounds.center();
            if let Some(lit) = lit {
                disc(window, center, 7., color(lit).opacity(0.22), gpui::transparent_black());
            }
            let glass = lit.map_or(color(0x56626d), color);
            disc(window, center, 3.5, glass, glass);
        },
    )
    .size(px(16.))
}

/// What a button of the window does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sign {
    Minimize,
    Maximize,
    Restore,
    Close,
}

/// The sign on a button of the window, drawn because not every system has a font with them.
pub fn sign(sign: Sign) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let c = bounds.center();
            let ink = color(PRINT);
            let corner = |x: f32, y: f32| point(c.x + px(x), c.y + px(y));
            let mut strokes = |lines: &[&[(f32, f32)]]| {
                for points in lines {
                    trail(window, points.iter().map(|&(x, y)| corner(x, y)), 1., ink);
                }
            };
            match sign {
                Sign::Minimize => strokes(&[&[(-5., 0.5), (5., 0.5)]]),
                Sign::Maximize => {
                    strokes(&[&[(-4.5, -4.5), (4.5, -4.5), (4.5, 4.5), (-4.5, 4.5), (-4.5, -5.)]]);
                }
                Sign::Restore => strokes(&[
                    &[(-4.5, -2.5), (2.5, -2.5), (2.5, 4.5), (-4.5, 4.5), (-4.5, -3.)],
                    &[(-2.5, -2.5), (-2.5, -4.5), (4.5, -4.5), (4.5, 2.5), (2.5, 2.5)],
                ]),
                Sign::Close => strokes(&[&[(-5., -5.), (5., 5.)], &[(5., -5.), (-5., 5.)]]),
            }
        },
    )
    .size(px(12.))
}
