//! Plays the same knob turns and signals on the original's scope screen and on the Rust
//! version, and compares all pixels and LEDs after each step.

use scope_core::{
    canvas::{Canvas, HEIGHT, WIDTH},
    menu::{Event, Screen, Ui},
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
        let mut ui = Ui::new();
        let mut ac = [false; 3];
        let width = |scope: &mut Scope, setting: u8| {
            scope.width = 128 << setting;
            scope.pretrigger = (scope.width / 2) as i16;
        };
        width(&mut scope, t.u8());
        let preset = t.u8() != 0;
        let time = t.u8();
        scope.time = if preset { TimeBase::Preset(time) } else { TimeBase::Fine(time as u16) };
        ScopeView::enter(&mut ui);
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
                    let next = view.event(event, &mut ui, &mut scope, &mut ac, t.u32());
                    assert_eq!(next, (kind == 4).then_some(Screen::Menu));
                }
                // A frame. In the second kind the screen opens.
                op @ (3 | 5) => {
                    let time = t.u32();
                    ui.update(time);
                    if op == 5 {
                        log.push("enter".into());
                        ScopeView::enter(&mut ui);
                    }
                    let leds = (t.u16(), t.u16());
                    let trigger = t.u8();
                    let mut c = Canvas::new();
                    view.draw(&mut c, &mut ui, &scope, &ac, time);
                    let want: Vec<u8> = (0..1024).map(|_| t.u8()).collect();
                    let at = format!(
                        "{name}, scenario {scenario}, picture {pictures}, {:?} {:?}, events {}",
                        scope.time,
                        scope.mode,
                        log[log.len().saturating_sub(12)..].join(" ")
                    );
                    let (a, b) = ScopeView::leds(&scope);
                    assert_eq!((a.into(), b.into()), leds, "LEDs {leds:x?}: {at}");
                    assert_eq!(scope.trigger() as u8, trigger, "trigger state: {at}");
                    assert!(c.pixels[..] == want[..], "{at}\n{}", picture(&c.pixels, &want));
                    pictures += 1;
                }
                // Changes on the settings screen.
                4 => {
                    width(&mut scope, t.u8());
                    log.push(format!("width {}", scope.width));
                }
                7 => {
                    scope.time = if t.u8() != 0 { TimeBase::Fine(0) } else { TimeBase::Preset(0) };
                    log.push(format!("{:?}", scope.time));
                }
                6 => ui.changed = t.u32(),
                9 => break,
                op => panic!("unknown step {op}"),
            }
        }
    }
    assert_eq!(t.0.next(), None, "recording not fully used");
    println!("{name}: {pictures} pictures");
}

/// One test per recording, named after it.
macro_rules! recordings {
    ($($name:ident)*) => {$(
        #[test]
        fn $name() {
            replay(stringify!($name));
        }
    )*};
}

recordings! { view0 view1 view2 view3 view4 view5 view6 view7 view8 view9 }

// The first two are chosen situations: other widths, opened again, turned on another screen, a
// clock that runs over. Then the fine time setting, and random use with all of these.
recordings! { ui_rare0 ui_rare1 ui_fine0 ui_random0 ui_random1 ui_random2 ui_random3 }

/// There the original reads past its table, so there is nothing to compare with.
#[test]
fn fine_time_past_the_presets() {
    let mut scope = Scope::new();
    scope.time = TimeBase::Fine(1000);
    for _ in 0..600 * 1001 {
        scope.push([0; 3]);
    }
    assert_eq!(scope.captured_span(), 1000);
    scope.time = TimeBase::Preset(0);
    assert_eq!(scope.captured_span(), 1999);
}
