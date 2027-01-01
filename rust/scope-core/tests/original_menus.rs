//! Plays the same events on the original's menus, settings, calibration and frame and on the
//! Rust version, and compares all pixels and results after each step.

use scope_core::{
    assets::PARTS,
    calibration_view::CalibrationView,
    canvas::{Canvas, HEIGHT, Rotation, WIDTH},
    input::{Averager, Calibration},
    main_menu::MainMenu,
    menu::{Event, Screen},
    overlay::{Change, Overlay, Question, Request, Route},
    scope::{Scope, TimeBase},
    screen_saver::ScreenSaver,
    screens::{StateView, after_welcome, factory, welcome},
    settings::{Settings, SettingsView},
    trig,
};

struct Tape {
    name: String,
    bytes: std::vec::IntoIter<u8>,
    log: Vec<String>,
}

impl Tape {
    fn open(name: &str) -> Self {
        let path = format!("{}/tests/vectors/{name}.bin", env!("CARGO_MANIFEST_DIR"));
        let file = std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
        Self { name: name.into(), bytes: file.into_iter(), log: Vec::new() }
    }
    fn array<const N: usize>(&mut self) -> [u8; N] {
        std::array::from_fn(|_| self.bytes.next().expect("recording ended early"))
    }
    fn u8(&mut self) -> u8 {
        self.array::<1>()[0]
    }
    fn u16(&mut self) -> u16 {
        u16::from_le_bytes(self.array())
    }
    fn u32(&mut self) -> u32 {
        u32::from_le_bytes(self.array())
    }
    fn f32(&mut self) -> f32 {
        f32::from_bits(self.u32())
    }
    /// None is the button going down or up.
    fn event(&mut self) -> Option<Event> {
        let (kind, steps) = (self.u8(), self.u32() as i32);
        let event = match kind {
            3 => Some(Event::Click),
            4 => Some(Event::LongPress),
            5 => Some(Event::Turn(steps)),
            _ => None,
        };
        self.log.push(format!("{event:?}"));
        event
    }
    /// The screen or question that the original asked for after an event.
    fn request(&mut self) -> Option<Request> {
        let (screen, question) = (self.u8(), self.u8());
        match question {
            0 => (screen != 0).then(|| Request::Go(SCREENS[screen as usize - 1])),
            1 => Some(Request::Ask(Question::FactoryReset)),
            _ => Some(Request::Ask(Question::CancelCalibration)),
        }
    }
    fn picture(&mut self, c: &Canvas) {
        let want = self.array::<1024>();
        assert!(c.pixels == want, "{}\n{}", self.at(), picture(&c.pixels, &want));
    }
    fn at(&self) -> String {
        let last = self.log.len().saturating_sub(12);
        format!("{}, step {}: {}", self.name, self.log.len(), self.log[last..].join(" "))
    }
    fn finish(mut self) {
        assert_eq!(self.bytes.next(), None, "recording not fully used");
    }
}

const SCREENS: [Screen; 12] = [
    Screen::Welcome,
    Screen::Scope,
    Screen::Lissajous,
    Screen::Spectrum,
    Screen::Voltmeter,
    Screen::Tuner,
    Screen::State,
    Screen::Settings,
    Screen::Menu,
    Screen::Calibration,
    Screen::ScreenSaver,
    Screen::Factory,
];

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

#[test]
fn sine_and_cosine() {
    let mut t = Tape::open("trig0");
    for _ in 0..t.u32() {
        let x = t.f32();
        let want = [t.u32(), t.u32()];
        assert_eq!([trig::sin(x), trig::cos(x)].map(f32::to_bits), want, "{x:e}");
    }
    t.finish();
}

fn main_menu(name: &str) {
    let mut t = Tape::open(name);
    for _ in 0..t.u32() {
        let mut menu = MainMenu::new();
        loop {
            match t.u8() {
                0 => break,
                1 => {
                    let next = t.event().and_then(|event| menu.event(event));
                    assert_eq!(next.map(Request::Go), t.request(), "{}", t.at());
                }
                2 => {
                    let mut c = Canvas::new();
                    menu.update(t.u32());
                    menu.draw(&mut c);
                    t.picture(&c);
                }
                3 => menu.open(SCREENS[t.u8() as usize - 1]),
                4 => menu.enter(),
                5 => {
                    t.u8();
                    assert_eq!(menu.last as u8, t.u8(), "{}", t.at());
                }
                _ => menu.update(t.u32()),
            }
        }
    }
    t.finish();
}

fn settings(name: &str) {
    let mut t = Tape::open(name);
    for _ in 0..t.u32() {
        let board = t.u8();
        let mut settings = Settings::from_bytes(&t.array()).unwrap();
        let mut view = original_settings_view();
        let mut scope = Scope::new();
        settings.apply(&mut scope);
        loop {
            match t.u8() {
                0 => break,
                1 => {
                    let event = t.event();
                    let next = event.and_then(|e| view.event(e, &mut settings, &mut scope));
                    assert_eq!(next, t.request(), "{}", t.at());
                }
                2 => {
                    let mut c = Canvas::new();
                    view.update(t.u32());
                    view.draw(&mut c, &settings, board);
                    t.picture(&c);
                }
                3 => {
                    assert_eq!(settings.to_bytes(), t.array(), "{}", t.at());
                    let time = match (t.u32(), t.u8()) {
                        (n, 0) => TimeBase::Fine(n as u16),
                        (n, _) => TimeBase::Preset(n as u8),
                    };
                    assert_eq!(scope.time, time, "{}", t.at());
                    let numbers = [scope.width, scope.roll_from, scope.pretrigger as u16];
                    assert_eq!(numbers, [t.u16(), t.u16(), t.u16()], "{}", t.at());
                }
                _ => view.update(t.u32()),
            }
        }
    }
    t.finish();
}

fn calibration(name: &str) {
    let mut t = Tape::open(name);
    for _ in 0..t.u32() {
        let mut view = CalibrationView::new();
        view.accepts_all = true;
        let mut averager = Averager::default();
        let mut raw = [0; 3];
        let zero = Calibration { offset: 0, gain_below: 0.0, gain_above: 0.0 };
        let mut calibration = [zero; 3];
        loop {
            match t.u8() {
                0 => break,
                1 => {
                    let event = t.event();
                    let next = event.and_then(|e| view.event(e, &averager.mean, &mut calibration));
                    let mut want = t.request();
                    if let saved @ 1.. = t.u8() {
                        assert_eq!(want, None);
                        want = Some(Request::SaveCalibration(saved - 1));
                    }
                    assert_eq!(next, want, "{}", t.at());
                    for c in &calibration {
                        let got = (c.offset as u16, c.gain_below.to_bits(), c.gain_above.to_bits());
                        assert_eq!(got, (t.u16(), t.u32(), t.u32()), "{}", t.at());
                    }
                }
                2 => {
                    t.u32();
                    let mut c = Canvas::new();
                    view.draw(&mut c, raw);
                    t.picture(&c);
                }
                3 => {
                    view.enter(&mut averager);
                    assert_eq!(averager.window, t.u16());
                }
                4 => {
                    for i in 0..3 {
                        averager.mean[i] = t.f32();
                        raw[i] = t.u16();
                    }
                }
                _ => {
                    t.u32();
                }
            }
        }
    }
    t.finish();
}

fn screen_saver(name: &str) {
    let mut t = Tape::open(name);
    let mut saver = ScreenSaver::new();
    for step in 0..t.u32() {
        if t.u8() == 1 {
            saver.y = 1e6;
        }
        let mut c = Canvas::new();
        saver.draw(&mut c);
        assert_eq!([saver.x, saver.y].map(f32::to_bits), [t.u32(), t.u32()], "step {step}");
        if t.u8() == 1 {
            t.picture(&c);
            continue;
        }
        // Only where the original draws which picture; its drawing is compared elsewhere.
        let (x, y, image, frame) = (t.u16() as i16, t.u16() as i16, t.u32(), t.u8());
        let parts = [0x1001_c12c, 0x1002_1270, 0x1002_462c, 0x1002_6f00];
        let part = &PARTS[parts.iter().position(|p| *p == image).unwrap()];
        let mut want = Canvas::new();
        want.image(x, y, part, frame as usize, true, Rotation::None);
        assert!(c.pixels == want.pixels, "step {step}\n{}", picture(&c.pixels, &want.pixels));
    }
    t.finish();
}

#[test]
fn factory_screen() {
    let mut t = Tape::open("other0");
    for _ in 0..t.u32() {
        let (mut calibration, mut mean, mut raw) = ([Calibration::default(); 3], [0.0; 3], [0; 3]);
        for i in 0..3 {
            calibration[i] =
                Calibration { offset: t.u16() as i16, gain_below: t.f32(), gain_above: t.f32() };
            (mean[i], raw[i]) = (t.f32(), t.u16());
        }
        let mut c = Canvas::new();
        factory(&mut c, raw, mean, &calibration);
        t.picture(&c);
    }
    t.finish();
}

#[test]
fn ends_of_welcome_and_message() {
    let mut t = Tape::open("edges");
    for _ in 0..6 {
        let time = t.u32();
        let next = after_welcome(0, time).unwrap_or(Screen::Welcome);
        assert_eq!(next as u8, t.u8(), "after {time} ms");
        let mut c = Canvas::new();
        welcome(&mut c);
        let mut overlay = Overlay::new();
        overlay.show("Saved", 1000, 0);
        overlay.draw(&mut c, time);
        t.picture(&c);
    }
    t.finish();
}

fn original_settings_view() -> SettingsView {
    let mut view = SettingsView::default();
    view.version = "v1.0";
    view
}

/// All screens together, as the main loop of a firmware would run them. The measuring screens
/// are empty here.
struct Device {
    overlay: Overlay,
    menu: MainMenu,
    settings: Settings,
    settings_view: SettingsView,
    scope: Scope,
    state: StateView,
    calibration_view: CalibrationView,
    calibration: [Calibration; 3],
    averager: Averager,
    saver: ScreenSaver,
    opened: u32,
    /// Whether loading a state succeeds. It then opens the spectrum.
    loads: bool,
    log: Vec<[u8; 2]>,
}

impl Device {
    fn request(&mut self, request: Request, time: u32) {
        match request {
            Request::Go(screen) => self.overlay.go(screen),
            Request::Ask(question) => self.overlay.ask(question),
            Request::SaveCalibration(channel) => self.log.push([3, channel]),
            Request::LoadState(slot) => {
                self.log.push([5, slot]);
                if self.loads {
                    self.menu.open(Screen::Spectrum);
                    self.overlay.go(Screen::Spectrum);
                    self.overlay.show("Loaded", 1000, time);
                }
            }
            Request::SaveState(slot) => {
                self.log.push([6, slot]);
                self.menu.open(self.menu.last);
                self.overlay.go(self.menu.last);
                self.overlay.show("Saved", 1000, time);
            }
        }
    }

    fn event(&mut self, event: Option<Event>, time: u32) {
        let event = match self.overlay.event(event, time) {
            Route::Screen(event) => event,
            Route::FactoryReset => return self.log.push([4, 0]),
            Route::Done => return,
        };
        let request = match self.overlay.current() {
            Screen::Welcome | Screen::ScreenSaver | Screen::Factory => None,
            Screen::State => self.state.event(event),
            Screen::Settings => {
                self.settings_view.event(event, &mut self.settings, &mut self.scope)
            }
            Screen::Menu => self.menu.event(event).map(Request::Go),
            Screen::Calibration => {
                self.calibration_view.event(event, &self.averager.mean, &mut self.calibration)
            }
            _ => (event == Event::LongPress).then_some(Request::Go(Screen::Menu)),
        };
        if let Some(request) = request {
            self.request(request, time);
        }
    }

    fn update(&mut self, time: u32) {
        let mut changes = Vec::new();
        self.overlay.update(|change| changes.push(change));
        for change in changes {
            match change {
                Change::Enter(Screen::Welcome) => self.opened = time,
                Change::Enter(Screen::State) => self.state.enter(),
                Change::Enter(Screen::Menu) => self.menu.enter(),
                Change::Enter(Screen::Calibration) => {
                    self.calibration_view.enter(&mut self.averager);
                }
                Change::Enter(screen) if (screen as u8) < 7 => self.log.push([7, screen as u8]),
                Change::Leave(Screen::Settings) => self.log.push([2, 0]),
                _ => {}
            }
        }
    }

    fn frame(&mut self, time: u32) -> Canvas {
        self.menu.update(time);
        self.settings_view.update(time);
        self.update(time);
        let mut c = Canvas::new();
        match self.overlay.current() {
            Screen::Welcome => {
                welcome(&mut c);
                if let Some(next) = after_welcome(self.opened, time) {
                    self.overlay.go(next);
                }
            }
            Screen::State => self.state.draw(&mut c),
            Screen::Settings => self.settings_view.draw(&mut c, &self.settings, 4),
            Screen::Menu => self.menu.draw(&mut c),
            Screen::Calibration => self.calibration_view.draw(&mut c, [1000, 1900, 2800]),
            Screen::ScreenSaver => self.saver.draw(&mut c),
            _ => {}
        }
        self.overlay.draw(&mut c, time);
        if let Some(brightness) = self.overlay.rest(&self.settings, time) {
            self.log.push([1, brightness]);
        }
        c
    }
}

fn frames(name: &str) {
    let mut t = Tape::open(name);
    for _ in 0..t.u32() {
        let mut device = Device {
            loads: t.u8() == 1,
            opened: 0,
            overlay: Overlay::new(),
            menu: MainMenu::new(),
            settings: Settings::default(),
            settings_view: original_settings_view(),
            scope: Scope::new(),
            state: StateView::new(),
            calibration_view: CalibrationView::new(),
            calibration: [Calibration::default(); 3],
            averager: Averager { mean: [1000.0, 1900.0, 2800.0], ..Averager::default() },
            saver: ScreenSaver::new(),
            log: Vec::new(),
        };
        device.calibration_view.accepts_all = true;
        let start = t.u32();
        device.settings = Settings::from_bytes(&t.array()).unwrap();
        device.overlay.event(None, start);
        device.update(start);
        while t.u8() == 1 {
            let time = t.u32();
            t.log.push(format!("t={time}"));
            for _ in 0..t.u8() {
                let event = t.event();
                device.event(event, time);
            }
            let c = device.frame(time);
            let log: Vec<[u8; 2]> = (0..t.u8()).map(|_| t.array()).collect();
            assert_eq!(std::mem::take(&mut device.log), log, "{}", t.at());
            assert_eq!(device.overlay.current() as u8, t.u8(), "{}", t.at());
            t.u8();
            if t.u8() == 1 {
                t.picture(&c);
            }
        }
    }
    t.finish();
}

macro_rules! replays {
    ($($play:ident: $($test:ident)*;)*) => {
        $($(#[test] fn $test() { $play(stringify!($test)); })*)*
    };
}

replays! {
    main_menu: menu0 menu1 menu2 menu3;
    settings: settings0 settings1 settings2 settings3;
    calibration: calibration0 calibration1 calibration2 calibration3;
    screen_saver: saver0 saver1;
    frames: frames0 frames1 frames2 frames3 frames4 frames5 frames8 frames9;
}
