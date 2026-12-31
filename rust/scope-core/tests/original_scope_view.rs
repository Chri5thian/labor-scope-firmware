//! Plays the same knob turns and signals on the original's scope screen and on the Rust
//! version, and compares all pixels and LEDs after each step.

use scope_core::{
    canvas::{Canvas, HEIGHT, WIDTH},
    menu::{Event, Screen},
    scope::{Scope, TimeBase},
    scope_view::ScopeView,
};

struct Tape(std::vec::IntoIter<u8>);

impl Tape {
    fn u8(&mut self) -> u8 {
        self.0.next().expect("recording ended early")
    }
    fn u16(&mut self) -> u16 {
        u16::from_le_bytes([self.u8(), self.u8()])
    }
    fn u32(&mut self) -> u32 {
        self.u16() as u32 | (self.u16() as u32) << 16
    }
}

fn picture(rust: &[u8], original: &[u8]) -> String {
    let lit = |p: &[u8], x, y| p[y / 8 * WIDTH + x] >> (y % 8) & 1;
    let mut out = String::from("'#' both, '+' only Rust, '-' only original\n");
    for y in 0..HEIGHT {
        out.extend((0..WIDTH).map(|x| match (lit(rust, x, y), lit(original, x, y)) {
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
    let mut t = Tape(file.into_iter());
    let mut pictures = 0;
    for scenario in 0..t.u32() {
        let mut scope = Scope::new();
        let mut view = ScopeView::new();
        let mut ac = [false; 3];
        scope.width = 128 << t.u8();
        scope.pretrigger = scope.width / 2;
        let preset = t.u8() != 0;
        let time = t.u8();
        scope.time = if preset { TimeBase::Preset(time) } else { TimeBase::Fine(time as u16) };
        view.enter();
        let mut log = Vec::new();
        loop {
            match t.u8() {
                0 => {
                    for _ in 0..t.u16() {
                        scope.push(std::array::from_fn(|_| t.u16() as i16));
                    }
                }
                1 => view.update(&mut scope),
                2 => {
                    let (kind, steps) = (t.u8(), t.u32() as i32);
                    let event = match kind {
                        3 => Event::Click,
                        4 => Event::LongPress,
                        _ => Event::Turn(steps),
                    };
                    log.push(format!("{event:?}"));
                    let next = view.event(event, &mut scope, &mut ac, t.u32());
                    assert_eq!(next, (kind == 4).then_some(Screen::Menu));
                }
                3 => {
                    let time = t.u32();
                    let leds = (t.u16(), t.u16());
                    let trigger = t.u8();
                    let mut c = Canvas::new();
                    view.draw(&mut c, &scope, &ac, time);
                    let want: Vec<u8> = (0..1024).map(|_| t.u8()).collect();
                    let at = format!(
                        "{name}, scenario {scenario}, picture {pictures}, {:?} {:?}, events {}",
                        scope.time,
                        scope.mode,
                        log[log.len().saturating_sub(12)..].join(" ")
                    );
                    let (triggered, held) = ScopeView::leds(&scope);
                    assert_eq!(
                        (triggered, held),
                        (leds.0 == 0, leds.1 == 0),
                        "LEDs {leds:x?}: {at}"
                    );
                    assert_eq!(scope.trigger() as u8, trigger, "trigger state: {at}");
                    assert!(c.pixels[..] == want[..], "{at}\n{}", picture(&c.pixels, &want));
                    pictures += 1;
                }
                _ => break,
            }
        }
    }
    assert_eq!(t.0.next(), None, "recording not fully used");
    println!("{name}: {pictures} pictures");
}

#[test]
fn view_0() {
    replay("view0");
}

#[test]
fn view_1() {
    replay("view1");
}

#[test]
fn view_2() {
    replay("view2");
}

#[test]
fn view_3() {
    replay("view3");
}

#[test]
fn view_4() {
    replay("view4");
}

#[test]
fn view_5() {
    replay("view5");
}

#[test]
fn view_6() {
    replay("view6");
}

#[test]
fn view_7() {
    replay("view7");
}

#[test]
fn view_8() {
    replay("view8");
}

#[test]
fn view_9() {
    replay("view9");
}
