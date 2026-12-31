//! Plays the same knob turns and measurements on the original's X/Y, voltmeter and tuner
//! screens and on the Rust versions. Compares the settings after each event, and all pixels
//! and the LED values of each picture.

use scope_core::{
    canvas::{Canvas, HEIGHT, WIDTH},
    lissajous::{LENGTH, Lissajous},
    lissajous_view::LissajousView,
    menu::{Event, Screen},
    tuner::Tuner,
    tuner_view::{TunerView, ln, note},
    voltmeter::Voltmeter,
    voltmeter_view::VoltmeterView,
};

struct Tape(std::vec::IntoIter<u8>);

impl Tape {
    fn open(name: &str) -> Self {
        let path = format!("{}/tests/vectors/{name}.bin", env!("CARGO_MANIFEST_DIR"));
        Self(std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}")).into_iter())
    }
    fn u8(&mut self) -> u8 {
        self.0.next().expect("recording ended early")
    }
    fn bytes<const N: usize>(&mut self) -> [u8; N] {
        std::array::from_fn(|_| self.u8())
    }
    fn u16(&mut self) -> u16 {
        u16::from_le_bytes(self.bytes())
    }
    fn u32(&mut self) -> u32 {
        u32::from_le_bytes(self.bytes())
    }
    fn f32(&mut self) -> f32 {
        f32::from_bits(self.u32())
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

/// What the replay needs from a screen with its engine.
trait View {
    fn load(&mut self, t: &mut Tape);
    fn enter(&mut self);
    fn event(&mut self, event: Event, time: u32) -> Option<Screen>;
    fn draw(&mut self, c: &mut Canvas, time: u32);
    /// As recorded: the arguments of the original's LED function, 0xffff if it was not called.
    fn leds(&self) -> (u16, u16);
    fn restore(&mut self, t: &mut Tape);
    /// Saved settings, then one more byte of the engine's state.
    fn state(&self) -> Vec<u8>;
}

struct Xy(LissajousView, Box<Lissajous>, [bool; 3]);

impl View for Xy {
    fn load(&mut self, t: &mut Tape) {
        self.1.pos = t.u32() as usize;
        for points in &mut self.1.points {
            for p in points.iter_mut().take(LENGTH) {
                *p = t.u16() as i16;
            }
        }
    }
    fn enter(&mut self) {
        self.0.enter();
    }
    fn event(&mut self, event: Event, time: u32) -> Option<Screen> {
        self.0.event(event, &mut self.1, &mut self.2, time)
    }
    fn draw(&mut self, c: &mut Canvas, time: u32) {
        self.0.draw(c, &self.1, &self.2, time);
    }
    fn leds(&self) -> (u16, u16) {
        let (a, b) = LissajousView::leds(&self.1);
        (a.into(), b.into())
    }
    fn restore(&mut self, t: &mut Tape) {
        self.0.restore(&t.bytes(), &mut self.1, &mut self.2);
    }
    fn state(&self) -> Vec<u8> {
        [&self.0.save(&self.1, &self.2)[..], &[self.1.running as u8]].concat()
    }
}

impl View for (VoltmeterView, Voltmeter) {
    fn load(&mut self, t: &mut Tape) {
        for (mean, rms) in self.1.mean.iter_mut().zip(&mut self.1.rms) {
            for held in [mean, rms] {
                (held.min, held.max, held.now) = (t.f32(), t.f32(), t.f32());
            }
        }
        self.1.reset = false;
    }
    fn enter(&mut self) {
        self.0.enter(&mut self.1);
    }
    fn event(&mut self, event: Event, time: u32) -> Option<Screen> {
        self.0.event(event, &mut self.1, time)
    }
    fn draw(&mut self, c: &mut Canvas, time: u32) {
        self.0.draw(c, &self.1, time);
    }
    fn leds(&self) -> (u16, u16) {
        (0xffff, 0xffff)
    }
    fn restore(&mut self, t: &mut Tape) {
        self.0.restore(t.bytes());
    }
    fn state(&self) -> Vec<u8> {
        [&self.0.save()[..], &[self.1.reset as u8]].concat()
    }
}

impl View for (TunerView, Tuner) {
    fn load(&mut self, t: &mut Tape) {
        for channel in &mut self.1.channels {
            channel.frequency = t.f32();
        }
    }
    fn enter(&mut self) {
        self.0.enter();
    }
    fn event(&mut self, event: Event, time: u32) -> Option<Screen> {
        self.0.event(event, time)
    }
    fn draw(&mut self, c: &mut Canvas, time: u32) {
        self.0.draw(c, &self.1, time);
    }
    fn leds(&self) -> (u16, u16) {
        let (a, b) = self.0.leds(&self.1);
        (a.into(), b.into())
    }
    fn restore(&mut self, t: &mut Tape) {
        self.0.restore(t.bytes());
    }
    fn state(&self) -> Vec<u8> {
        [&self.0.save()[..], &[0]].concat()
    }
}

fn replay<V: View>(name: &str, screen: Screen, new: impl Fn() -> V) {
    let mut t = Tape::open(name);
    let mut pictures = 0;
    for scenario in 0..t.u32() {
        let mut view = new();
        let mut log = Vec::new();
        loop {
            let mut next = None;
            let step = t.u8();
            let at = |log: &[String]| {
                let log = log[log.len().saturating_sub(12)..].join(" ");
                format!("{name}, scenario {scenario}, picture {pictures}, after {log}")
            };
            match step {
                1 => {
                    view.load(&mut t);
                    continue;
                }
                2 => {
                    let (kind, steps) = (t.u8(), t.u32() as i32);
                    let event = match kind {
                        3 => Event::Click,
                        4 => Event::LongPress,
                        _ => Event::Turn(steps),
                    };
                    log.push(format!("{event:?}"));
                    next = view.event(event, t.u32());
                }
                3 => {
                    let time = t.u32();
                    let leds = (t.u16(), t.u16());
                    let mut c = Canvas::new();
                    view.draw(&mut c, time);
                    let want: [u8; 1024] = t.bytes();
                    assert_eq!(view.leds(), leds, "LEDs: {}", at(&log));
                    assert!(
                        c.pixels[..] == want[..],
                        "{}\n{}",
                        at(&log),
                        picture(&c.pixels, &want)
                    );
                    pictures += 1;
                    continue;
                }
                4 => {
                    log.push("enter".into());
                    view.enter();
                    t.u32();
                }
                5 => {
                    log.push("restore".into());
                    view.restore(&mut t);
                }
                _ => break,
            }
            let state = view.state();
            let want: Vec<u8> = state.iter().map(|_| t.u8()).collect();
            assert_eq!(state, want, "state: {}", at(&log));
            assert_eq!(next.unwrap_or(screen) as u8, t.u8(), "next screen: {}", at(&log));
        }
    }
    assert_eq!(t.0.next(), None, "recording not fully used");
    println!("{name}: {pictures} pictures");
}

fn lissajous(name: &str) {
    replay(name, Screen::Lissajous, || Xy(LissajousView::new(), Box::default(), [false; 3]));
}

fn voltmeter(name: &str) {
    replay(name, Screen::Voltmeter, || (VoltmeterView::new(), Voltmeter::default()));
}

fn tuner(name: &str) {
    replay(name, Screen::Tuner, || (TunerView::new(), Tuner::default()));
}

/// One test per recording, named after it.
macro_rules! recordings {
    ($($screen:ident: $($name:ident)*;)*) => {$($(
        #[test]
        fn $name() {
            $screen(stringify!($name));
        }
    )*)*};
}

// `view` is random use, `sweep` is settings without pictures, `tour` is every menu entry.
recordings! {
    lissajous: lissajous_view0 lissajous_view1 lissajous_view2 lissajous_view3 lissajous_view4
        lissajous_view5 lissajous_view6 lissajous_view7 lissajous_sweep0 lissajous_tour0;
    voltmeter: voltmeter_view0 voltmeter_view1 voltmeter_view2 voltmeter_view3 voltmeter_sweep0
        voltmeter_tour0;
    tuner: tuner_view0 tuner_view1 tuner_view2 tuner_view3 tuner_sweep0 tuner_tour0 tuner_tones0;
}

#[test]
fn note_numbers() {
    let mut t = Tape::open("note");
    for i in 0..t.u32() {
        let (x, want_ln, want_note) = (t.f32(), t.f32(), t.f32());
        let same = |got: f32, want: f32| got.to_bits() == want.to_bits();
        if x > 0.0 {
            assert!(same(ln(x), want_ln), "{i}: ln({x:e}) = {}, not {want_ln}", ln(x));
        }
        assert!(same(note(x), want_note), "{i}: note({x:e}) = {}, not {want_note}", note(x));
    }
    assert_eq!(t.0.next(), None, "recording not fully used");
}
