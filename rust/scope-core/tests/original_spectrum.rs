//! Plays the same samples, settings and knob turns on the original's spectrum and on the Rust
//! version. Numbers must have the same bits, and pictures the same pixels.

use scope_core::{
    canvas::{Canvas, HEIGHT, WIDTH},
    menu::{Event, Screen, Ui},
    spectrum::{COLUMNS, Spectrum},
    spectrum_view::SpectrumView,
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
    fn u16(&mut self) -> u16 {
        u16::from_le_bytes([self.u8(), self.u8()])
    }
    fn u32(&mut self) -> u32 {
        self.u16() as u32 | (self.u16() as u32) << 16
    }
    fn end(mut self) {
        assert_eq!(self.0.next(), None, "recording not fully used");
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

/// Equal bits, except that the payload of a NaN does not count.
fn same(rust: f32, original: u32) -> bool {
    rust.to_bits() == original || rust.is_nan() && f32::from_bits(original).is_nan()
}

fn numbers(name: &str) {
    let mut t = Tape::open(name);
    for case in 0..t.u32() {
        let size = t.u16() as usize;
        let mut s = Spectrum::new();
        s.resizes_stopped = true;
        s.set_size(size);
        let mut columns = [0; COLUMNS];
        (0..1024).for_each(|_| s.push([0; 3]));
        s.calculate(0, &mut columns);
        assert!(s.size() == size && !s.ready());

        s.log_frequency = t.u8() == 1;
        s.decibel = t.u8() == 1;
        s.max_frequency = t.u32();
        let channel = t.u8() as usize;
        let at = format!(
            "{name}, case {case}: log {}, dB {}, {} Hz",
            s.log_frequency, s.decibel, s.max_frequency
        );
        for _ in 0..size {
            let v = t.u16() as i16;
            let mut frame = [!v; 3];
            frame[channel] = v;
            assert!(!s.ready());
            s.push(frame);
        }
        assert!(s.ready());
        s.push([1000; 3]);
        s.calculate(channel, &mut columns);
        for (i, v) in s.bins()[..size / 2].iter().enumerate() {
            let want = t.u32();
            assert!(same(*v, want), "{at}, bin {i}: {v} instead of {}", f32::from_bits(want));
        }
        let want: [i16; COLUMNS] = std::array::from_fn(|_| t.u16() as i16);
        assert_eq!(columns, want, "{at}");
        let (want, bin) = (t.u32(), t.u16());
        assert!(same(s.peak.value, want) && s.peak.bin == bin, "{at}: {:?}, bin {bin}", s.peak);
        for col in (0..COLUMNS).step_by(if s.decibel { 9 } else { 1 }) {
            let (f, want) = (s.frequency(col as u8), t.u32());
            assert!(same(f, want), "{at}, column {col}: {f} Hz, not {}", f32::from_bits(want));
        }
        for _ in 0..12 {
            let f = f32::from_bits(t.u32());
            assert_eq!(s.column(f), t.u16() as i16, "{at}, {f} Hz");
        }
    }
    t.end();
}

#[test]
fn numbers_256() {
    numbers("spectrum_256");
}

#[test]
fn numbers_512() {
    numbers("spectrum_512");
}

#[test]
fn numbers_1024() {
    numbers("spectrum_1024");
}

#[test]
fn numbers_2048() {
    numbers("spectrum_2048");
}

#[test]
fn numbers_4096() {
    numbers("spectrum_4096");
}

fn view(name: &str) {
    let mut t = Tape::open(name);
    let mut pictures = 0;
    for scenario in 0..t.u32() {
        let mut spectrum = Spectrum::new();
        spectrum.resizes_stopped = true;
        let mut view = SpectrumView::new();
        let mut ui = Ui::new();
        SpectrumView::enter(&mut ui);
        let mut ac = [false; 3];
        let mut log = Vec::new();
        loop {
            match t.u8() {
                0 => {
                    for _ in 0..t.u16() {
                        let v = t.u16() as i16;
                        spectrum.push([v, -(v / 3), v ^ 0x155]);
                    }
                }
                2 => {
                    let (kind, steps) = (t.u8(), t.u32() as i32);
                    let event = match kind {
                        3 => Event::Click,
                        4 => Event::LongPress,
                        _ => Event::Turn(steps),
                    };
                    log.push(format!("{event:?}"));
                    let next = view.event(event, &mut ui, &mut spectrum, &mut ac, t.u32());
                    assert_eq!(next, (kind == 4).then_some(Screen::Menu));
                }
                3 => {
                    let time = t.u32();
                    let leds = (t.u16() == 0, t.u16() == 0);
                    let mut c = Canvas::new();
                    ui.update(time);
                    view.draw(&mut c, &mut ui, &mut spectrum, &ac, time);
                    let want: Vec<u8> = (0..1024).map(|_| t.u8()).collect();
                    let at = format!(
                        "{name}, scenario {scenario}, picture {pictures}, size {}, events {}",
                        spectrum.size(),
                        log[log.len().saturating_sub(12)..].join(" ")
                    );
                    assert_eq!(SpectrumView::leds(&spectrum), leds, "LEDs: {at}");
                    assert!(c.pixels[..] == want[..], "{at}\n{}", picture(&c.pixels, &want));
                    pictures += 1;
                }
                4 => {
                    let settings = std::array::from_fn(|_| t.u8());
                    log.push(format!("{settings:?}"));
                    view.restore(&settings, &mut spectrum, &mut ac);
                }
                5 => {
                    let want: [u8; 17] = std::array::from_fn(|_| t.u8());
                    assert_eq!(view.save(&spectrum, &ac), want, "{name}, scenario {scenario}");
                }
                6 => SpectrumView::enter(&mut ui),
                _ => break,
            }
        }
    }
    t.end();
    println!("{name}: {pictures} pictures");
}

#[test]
fn view_0() {
    view("spectrum_view0");
}

#[test]
fn view_1() {
    view("spectrum_view1");
}

#[test]
fn view_2() {
    view("spectrum_view2");
}

#[test]
fn view_3() {
    view("spectrum_view3");
}

/// Recorded with the original's own line and rectangle functions. The other recordings use
/// faster ones that draw the same.
#[test]
fn view_4() {
    view("spectrum_view4");
}

// All settings up to their limits, for each combination of scales.

#[test]
fn limits_linear() {
    view("spectrum_view5");
}

#[test]
fn limits_decibel() {
    view("spectrum_view6");
}

#[test]
fn limits_log_frequency() {
    view("spectrum_view7");
}

#[test]
fn limits_log_decibel() {
    view("spectrum_view8");
}
