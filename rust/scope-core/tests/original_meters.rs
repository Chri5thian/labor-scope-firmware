//! Plays the same knob turns and measurements on the original's X/Y, voltmeter and tuner
//! screens and on the Rust versions. Compares the settings after each event, and all pixels
//! and the LED values of each picture. Also walks through these and the scope screen.

use scope_core::{
    canvas::{Canvas, HEIGHT, WIDTH},
    lissajous::{LENGTH, Lissajous},
    lissajous_view::LissajousView,
    menu::{Event, Screen, Ui},
    scope::Scope,
    scope_view::ScopeView,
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
    fn event(&mut self) -> Event {
        let (kind, steps) = (self.u8(), self.u32() as i32);
        match kind {
            3 => Event::Click,
            4 => Event::LongPress,
            _ => Event::Turn(steps),
        }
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

/// What the screens share.
#[derive(Default)]
struct Shared {
    ui: Ui,
    ac: [bool; 3],
}

/// What the replay needs from a screen with its engine.
trait View {
    fn load(&mut self, t: &mut Tape);
    fn enter(&mut self, s: &mut Shared);
    fn event(&mut self, event: Event, s: &mut Shared, time: u32) -> Option<Screen>;
    fn draw(&self, c: &mut Canvas, s: &mut Shared, time: u32);
    /// As recorded: the arguments of the original's LED function, 0xffff if it was not called.
    fn leds(&self) -> (u16, u16);
    fn restore(&mut self, t: &mut Tape, s: &mut Shared);
    /// Saved settings, then one more byte of the engine's state.
    fn state(&self, s: &Shared) -> Vec<u8>;
}

struct Xy(LissajousView, Box<Lissajous>);

impl View for Xy {
    fn load(&mut self, t: &mut Tape) {
        self.1.pos = t.u32() as usize;
        for points in &mut self.1.points {
            for p in points.iter_mut().take(LENGTH) {
                *p = t.u16() as i16;
            }
        }
    }
    fn enter(&mut self, s: &mut Shared) {
        LissajousView::enter(&mut s.ui);
    }
    fn event(&mut self, event: Event, s: &mut Shared, time: u32) -> Option<Screen> {
        self.0.event(event, &mut s.ui, &mut self.1, &mut s.ac, time)
    }
    fn draw(&self, c: &mut Canvas, s: &mut Shared, time: u32) {
        self.0.draw(c, &mut s.ui, &self.1, &s.ac, time);
    }
    fn leds(&self) -> (u16, u16) {
        let (a, b) = LissajousView::leds(&self.1);
        (a.into(), b.into())
    }
    fn restore(&mut self, t: &mut Tape, s: &mut Shared) {
        self.0.restore(&t.bytes(), &mut self.1, &mut s.ac);
    }
    fn state(&self, s: &Shared) -> Vec<u8> {
        [&self.0.save(&self.1, &s.ac)[..], &[self.1.running as u8]].concat()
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
    fn enter(&mut self, s: &mut Shared) {
        VoltmeterView::enter(&mut s.ui, &mut self.1);
    }
    fn event(&mut self, event: Event, s: &mut Shared, time: u32) -> Option<Screen> {
        self.0.event(event, &mut s.ui, &mut self.1, time)
    }
    fn draw(&self, c: &mut Canvas, s: &mut Shared, time: u32) {
        self.0.draw(c, &mut s.ui, &self.1, time);
    }
    fn leds(&self) -> (u16, u16) {
        (0xffff, 0xffff)
    }
    fn restore(&mut self, t: &mut Tape, _: &mut Shared) {
        self.0.restore(t.bytes());
    }
    fn state(&self, _: &Shared) -> Vec<u8> {
        [&self.0.save()[..], &[self.1.reset as u8]].concat()
    }
}

impl View for (TunerView, Tuner) {
    fn load(&mut self, t: &mut Tape) {
        for channel in &mut self.1.channels {
            channel.frequency = t.f32();
        }
    }
    fn enter(&mut self, s: &mut Shared) {
        TunerView::enter(&mut s.ui);
    }
    fn event(&mut self, event: Event, s: &mut Shared, time: u32) -> Option<Screen> {
        self.0.event(event, &mut s.ui, time)
    }
    fn draw(&self, c: &mut Canvas, s: &mut Shared, time: u32) {
        self.0.draw(c, &mut s.ui, &self.1, time);
    }
    fn leds(&self) -> (u16, u16) {
        let (a, b) = self.0.leds(&self.1);
        (a.into(), b.into())
    }
    fn restore(&mut self, t: &mut Tape, _: &mut Shared) {
        self.0.restore(t.bytes());
    }
    fn state(&self, _: &Shared) -> Vec<u8> {
        [&self.0.save()[..], &[0]].concat()
    }
}

impl View for (ScopeView, Box<Scope>) {
    fn load(&mut self, t: &mut Tape) {
        for _ in 0..t.u16() {
            self.1.push(std::array::from_fn(|_| t.u16() as i16));
        }
    }
    fn enter(&mut self, s: &mut Shared) {
        ScopeView::enter(&mut s.ui);
    }
    fn event(&mut self, event: Event, s: &mut Shared, time: u32) -> Option<Screen> {
        self.0.event(event, &mut s.ui, &mut self.1, &mut s.ac, time)
    }
    fn draw(&self, c: &mut Canvas, s: &mut Shared, time: u32) {
        self.0.draw(c, &mut s.ui, &self.1, &s.ac, time);
    }
    fn leds(&self) -> (u16, u16) {
        let (a, b) = ScopeView::leds(&self.1);
        (a.into(), b.into())
    }
    fn restore(&mut self, _: &mut Tape, _: &mut Shared) {
        unreachable!("not in a recording");
    }
    fn state(&self, _: &Shared) -> Vec<u8> {
        let [low, high] = self.0.scroll.to_le_bytes();
        vec![self.1.running as u8, self.0.channel, self.0.show, low, high]
    }
}

/// Draws a picture and compares it, with the LEDs, to the next one in the recording.
fn compare(view: &dyn View, s: &mut Shared, t: &mut Tape, time: u32, at: &str) {
    let leds = (t.u16(), t.u16());
    let mut c = Canvas::new();
    view.draw(&mut c, s, time);
    let want: [u8; 1024] = t.bytes();
    assert_eq!(view.leds(), leds, "LEDs: {at}");
    assert!(c.pixels[..] == want[..], "{at}\n{}", picture(&c.pixels, &want));
}

fn replay<V: View>(name: &str, screen: Screen, new: impl Fn() -> V) {
    let mut t = Tape::open(name);
    let mut pictures = 0;
    for scenario in 0..t.u32() {
        let mut view = new();
        let mut s = Shared::default();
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
                    let event = t.event();
                    log.push(format!("{event:?}"));
                    next = view.event(event, &mut s, t.u32());
                }
                3 => {
                    let time = t.u32();
                    s.ui.update(time);
                    compare(&view, &mut s, &mut t, time, &at(&log));
                    pictures += 1;
                    continue;
                }
                4 => {
                    log.push("enter".into());
                    s.ui.update(t.u32());
                    view.enter(&mut s);
                }
                5 => {
                    log.push("restore".into());
                    view.restore(&mut t, &mut s);
                }
                _ => break,
            }
            let state = view.state(&s);
            let want: Vec<u8> = state.iter().map(|_| t.u8()).collect();
            assert_eq!(state, want, "state: {}", at(&log));
            assert_eq!(next.unwrap_or(screen) as u8, t.u8(), "next screen: {}", at(&log));
        }
    }
    assert_eq!(t.0.next(), None, "recording not fully used");
    println!("{name}: {pictures} pictures");
}

/// All screens of [`View`], each with its engine.
struct App {
    scope: (ScopeView, Box<Scope>),
    xy: Xy,
    voltmeter: (VoltmeterView, Voltmeter),
    tuner: (TunerView, Tuner),
}

impl App {
    /// None for the welcome screen and the main menu.
    fn view(&mut self, screen: u8) -> Option<&mut dyn View> {
        Some(match screen {
            2 => &mut self.scope,
            3 => &mut self.xy,
            5 => &mut self.voltmeter,
            6 => &mut self.tuner,
            _ => return None,
        })
    }
}

/// Walks through the screens by the main menu. That menu is not in this crate: which screen it
/// opens comes from the recording.
fn walk(name: &str) {
    const MENU: u8 = Screen::Menu as u8;
    let mut t = Tape::open(name);
    let mut pictures = 0;
    for scenario in 0..t.u32() {
        let mut s = Shared::default();
        let mut app = App {
            scope: Default::default(),
            xy: Xy(LissajousView { late: 8, ..LissajousView::new() }, Box::default()),
            voltmeter: Default::default(),
            tuner: Default::default(),
        };
        app.scope.1.width = 128 << t.u8();
        app.scope.1.pretrigger = (app.scope.1.width / 2) as i16;
        let mut screen = Screen::Welcome as u8;
        let mut asked = None;
        let mut log = Vec::new();
        loop {
            let step = t.u8();
            let at = |log: &[String]| {
                let log = log[log.len().saturating_sub(16)..].join(" ");
                format!("{name}, scenario {scenario}, picture {pictures}, after {log}")
            };
            match step {
                0 => app.scope.load(&mut t),
                1 => app.scope.0.update(&mut app.scope.1),
                6 => {
                    let view = app.view(t.u8()).expect("a screen with data");
                    assert_eq!(t.u8(), 1);
                    view.load(&mut t);
                }
                2 => {
                    let event = t.event();
                    let time = t.u32();
                    log.push(format!("{event:?}@{time}"));
                    let mut next = None;
                    if let Some(view) = app.view(screen) {
                        next = view.event(event, &mut s, time);
                        let state = view.state(&s);
                        let want: Vec<u8> = state.iter().map(|_| t.u8()).collect();
                        assert_eq!(state, want, "state: {}", at(&log));
                    }
                    let want = t.u8();
                    if screen != MENU {
                        assert_eq!(next.map_or(screen, |n| n as u8), want, "next: {}", at(&log));
                    }
                    asked = Some(want);
                    let ui = (s.ui.menu.selected, s.ui.menu.is_open(), s.ui.changed);
                    assert_eq!(ui, (t.u8(), t.u8() != 0, t.u32()), "menu: {}", at(&log));
                }
                // A frame, in the order of the original: moves, another screen, picture.
                3 => {
                    let time = t.u32();
                    s.ui.update(time);
                    let now = t.u8();
                    assert_eq!(now, asked.unwrap_or(now), "screen: {}", at(&log));
                    let opened = now != screen;
                    screen = now;
                    if opened {
                        log.push(format!("screen {now}@{time}"));
                    }
                    if let Some(view) = app.view(now) {
                        if opened {
                            view.enter(&mut s);
                        }
                        compare(view, &mut s, &mut t, time, &at(&log));
                        pictures += 1;
                    }
                }
                9 => break,
                step => panic!("unknown step {step}"),
            }
        }
    }
    assert_eq!(t.0.next(), None, "recording not fully used");
    println!("{name}: {pictures} pictures");
}

fn lissajous(name: &str) {
    replay(name, Screen::Lissajous, || {
        Xy(LissajousView { late: 8, ..LissajousView::new() }, Box::default())
    });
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
    walk: ui_switch0 ui_switch1 ui_switch2 ui_switch3;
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
