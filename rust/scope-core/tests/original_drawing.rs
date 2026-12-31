//! Repeats drawings of the original firmware and compares all 8192 pixels after each one.

use scope_core::{
    assets::{ARROW, DIGITS, Font, Image, LOGO, MARKER, PARTS, SAVE_LOAD, SMALL, TINY, TITLE},
    canvas::{Align, Canvas, HEIGHT, Rect, Rotation, WIDTH},
};

fn take<const N: usize>(tape: &mut &[u8]) -> [i16; N] {
    let (head, rest) = tape.split_at(2 * N);
    *tape = rest;
    std::array::from_fn(|i| i16::from_le_bytes([head[2 * i], head[2 * i + 1]]))
}

fn bytes<'a>(tape: &mut &'a [u8], n: usize) -> &'a [u8] {
    let (head, rest) = tape.split_at(n);
    *tape = rest;
    head
}

fn picture(pixels: &[u8], other: &[u8]) -> String {
    let lit = |p: &[u8], x, y| p[y / 8 * WIDTH + x] >> (y % 8) & 1;
    let mut out = String::from("'#' both, '+' only Rust, '-' only original\n");
    for y in 0..HEIGHT {
        out.extend((0..WIDTH).map(|x| match (lit(pixels, x, y), lit(other, x, y)) {
            (0, 0) => '.',
            (1, 1) => '#',
            (1, _) => '+',
            _ => '-',
        }));
        out.push('\n');
    }
    out
}

fn replay(name: &str) {
    let path = format!("{}/tests/vectors/{name}.bin", env!("CARGO_MANIFEST_DIR"));
    let file = std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let tape = &mut &file[..];
    let images: [&Image; 8] =
        [&LOGO, &SAVE_LOAD, &MARKER, &ARROW, &PARTS[0], &PARTS[1], &PARTS[2], &PARTS[3]];
    let fonts: [&Font; 4] = [&TITLE, &SMALL, &TINY, &DIGITS];
    let mut canvas = Canvas::new();
    let [count, _] = take(tape);
    for n in 0..count {
        let op = bytes(tape, 1)[0];
        let what = match op {
            0 => {
                canvas.pixels.copy_from_slice(bytes(tape, 1024));
                continue;
            }
            1 => {
                let [x, y, x1, y1, on] = take(tape);
                canvas.line(x, y, x1, y1, on != 0);
                format!("line {x},{y} to {x1},{y1} on {on}")
            }
            2 | 3 => {
                let [x, y, x1, y1, on, period] = take(tape);
                assert!(on < 2);
                let lit = if on == 0 {
                    0
                } else if op == 2 {
                    period / 2
                } else {
                    1
                };
                canvas.dashed(x, y, x1, y1, lit as u8, period as u8);
                format!("dashed {x},{y} to {x1},{y1} on {lit} of {period}")
            }
            4 => {
                let [x, y, w, h, on] = take(tape);
                canvas.fill_rect(Rect::new(x, y, w, h), on != 0);
                format!("fill_rect {x},{y} {w}x{h} on {on}")
            }
            5 => {
                let [x, y, w, h] = take(tape);
                canvas.invert_rect(Rect::new(x, y, w, h));
                format!("invert_rect {x},{y} {w}x{h}")
            }
            6 => {
                let [x, y, w, h, on] = take(tape);
                canvas.rect(Rect::new(x, y, w, h), on != 0);
                format!("rect {x},{y} {w}x{h} on {on}")
            }
            7 | 8 => {
                let [x, y, w, h, radius, on] = take(tape);
                let r = Rect::new(x, y, w, h);
                if op == 7 {
                    canvas.round_rect(r, radius, on != 0)
                } else {
                    canvas.fill_round_rect(r, radius, on != 0)
                }
                format!("round rect (op {op}) {x},{y} {w}x{h} radius {radius} on {on}")
            }
            9 => {
                let [x, y, radius, on] = take(tape);
                canvas.circle(x, y, radius, on != 0);
                format!("circle {x},{y} radius {radius} on {on}")
            }
            10 => {
                let [image, x, y, frame, on, rotation] = take(tape);
                let turn =
                    [Rotation::None, Rotation::Quarter, Rotation::Half, Rotation::ThreeQuarter]
                        [rotation as usize];
                canvas.image(x, y, images[image as usize], frame as usize, on != 0, turn);
                format!("image {image} at {x},{y} frame {frame} on {on} {turn:?}")
            }
            11 | 12 => {
                let [font, x, y, on, align, scale, length] = take(tape);
                let text = bytes(tape, length as usize);
                let align = [Align::Left, Align::Center, Align::Right][align as usize];
                let f = fonts[font as usize];
                if op == 11 {
                    canvas.text(x, y, text, f, on != 0, align)
                } else {
                    canvas.big_text(x, y, text, f, on != 0, align, scale)
                }
                format!(
                    "text {:?} font {font} at {x},{y} on {on} {align:?} x{scale}",
                    text.escape_ascii()
                )
            }
            13 => {
                let [set] = take(tape);
                canvas.clip = (set != 0).then(|| {
                    let [x, y, w, h] = take(tape);
                    Rect::new(x, y, w, h)
                });
                format!("clip {:?}", canvas.clip)
            }
            _ => {
                let [x, y, length, dash, gap] = take(tape);
                if op == 14 || op == 16 {
                    canvas.horizontal_dashes(x, y, length, dash as u8, gap as u8)
                } else {
                    canvas.vertical_dashes(x, y, length, dash as u8, gap as u8)
                }
                format!("dashes (op {op}) {x},{y} length {length} {dash}/{gap}")
            }
        };
        let want = bytes(tape, 1024);
        assert!(
            canvas.pixels[..] == *want,
            "{name}, drawing {n}: {what}, clip {:?}\n{}",
            canvas.clip,
            picture(&canvas.pixels, want)
        );
    }
    assert!(tape.is_empty(), "recording not fully used");
}

#[test]
fn draw_0() {
    replay("draw0");
}

#[test]
fn draw_1() {
    replay("draw1");
}

#[test]
fn draw_2() {
    replay("draw2");
}

#[test]
fn draw_3() {
    replay("draw3");
}

/// Line breaks in the title font.
#[test]
fn draw_4() {
    replay("draw4");
}

#[test]
fn whole_screens() {
    use scope_core::screens::{StateAction, state_action, state_slot, welcome};
    type Draw = Box<dyn Fn(&mut Canvas)>;
    let mut draw: Vec<Draw> = vec![
        Box::new(welcome),
        Box::new(|c| state_action(c, StateAction::Load)),
        Box::new(|c| state_action(c, StateAction::Save)),
    ];
    draw.extend((0..8).map(|n| Box::new(move |c: &mut Canvas| state_slot(c, n)) as _));
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/vectors/screens.bin");
    let recorded = std::fs::read(path).unwrap();
    assert_eq!(recorded.len(), draw.len() * 1024);
    for (n, (draw, want)) in draw.iter().zip(recorded.chunks(1024)).enumerate() {
        let mut canvas = Canvas::new();
        draw(&mut canvas);
        assert!(want.iter().any(|b| *b != 0), "screen {n} was recorded empty");
        assert!(canvas.pixels[..] == *want, "screen {n}\n{}", picture(&canvas.pixels, want));
    }
}
