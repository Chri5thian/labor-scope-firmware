//! The whole program without the hardware: what the original's main loop and its sample
//! interrupt do.
//!
//! On the chip the interrupt only puts samples in a queue. The main loop takes them out for
//! [`App::sample`], so that everything here can be `&mut self`. The queue must hold what comes in
//! during the longest [`App::frame`], 48 samples per ms, or the signal gets gaps that the
//! original does not have.
//!
//! One pass of the original's main loop: [`App::usb_request`] if 8 bytes came in,
//! [`App::usb_part`] if the write buffer is empty, [`App::update`], [`App::event`] for each knob
//! event (all with the same time), [`App::frame`] if the last one is more than 10 ms ago, and
//! [`App::serial`] for the bytes that came in, at most 255.

use scope_protocol::{
    Device, Picture, Request as UsbRequest, STATES, Setting, Settings as UsbSettings,
};

use crate::{
    CHANNELS, SAMPLE_RATE,
    calibration_view::CalibrationView,
    canvas::Canvas,
    fma,
    input::{Averager, Calibration, Input, Point},
    lissajous::Lissajous,
    lissajous_view::LissajousView,
    main_menu::MainMenu,
    menu::{Event, Screen, Ui},
    overlay::{Change, Overlay, Request, Route},
    scope::Scope,
    scope_view::{Columns, PART, PARTS, ScopeView, part},
    screen_saver::ScreenSaver,
    screens::{StateView, after_welcome, factory, welcome},
    settings::{Settings, SettingsView, VERSION},
    spectrum::Spectrum,
    spectrum_view::SpectrumView,
    stream::Stream,
    tuner::Tuner,
    tuner_view::TunerView,
    voltmeter::Voltmeter,
    voltmeter_view::VoltmeterView,
};

const SETTINGS: &str = "settings";
const CALIBRATION: [&str; CHANNELS] = ["calib_0", "calib_1", "calib_2"];
const FACTORY: [&str; CHANNELS] = ["factory_0", "factory_1", "factory_2"];
const STATE: [&str; STATES as usize] =
    ["state_0", "state_1", "state_2", "state_3", "state_4", "state_5", "state_6", "state_7"];

/// The file system. The original stops sampling during each of these once it runs, except for the
/// factory reset, so samples are missing then.
pub trait Files {
    /// Fills the start of `bytes` with the file, as far as it goes. False if it cannot be opened.
    fn read(&mut self, name: &str, bytes: &mut [u8]) -> bool;
    /// Writes from the start of the file, and makes it if needed. False if it cannot be opened.
    fn write(&mut self, name: &str, bytes: &[u8]) -> bool;
    fn remove(&mut self, name: &str);
    /// Removes all files. The original goes on when this fails.
    fn format(&mut self);
    /// Starts the device again. The original does that 10 ms later and goes on until then.
    fn restart(&mut self);
}

/// A calibration file: 21 [`Point`]s of 8 bytes, the offset and the two gains. Two bytes after
/// each voltage and after the offset have no meaning. The scope only uses what follows the
/// points, but keeps the points that it loaded and saves them again.
type CalibrationFile = [u8; 180];
const POINTS: usize = 21;
const RESULT: usize = 8 * POINTS;

fn put_calibration(file: &mut CalibrationFile, calibration: &Calibration) {
    file[RESULT..][..2].copy_from_slice(&calibration.offset.to_le_bytes());
    file[RESULT + 4..][..4].copy_from_slice(&calibration.gain_below.to_le_bytes());
    file[RESULT + 8..].copy_from_slice(&calibration.gain_above.to_le_bytes());
}

fn get_calibration(file: &CalibrationFile) -> Calibration {
    // INFALLIBLE: 12 bytes follow the points.
    let [o0, o1, _, _, b0, b1, b2, b3, a0, a1, a2, a3] = *file[RESULT..].as_array().unwrap();
    Calibration {
        offset: i16::from_le_bytes([o0, o1]),
        gain_below: f32::from_le_bytes([b0, b1, b2, b3]),
        gain_above: f32::from_le_bytes([a0, a1, a2, a3]),
    }
}

/// First number of a state file, for its layout.
const STATE_LAYOUT: u32 = 5;
const MEASURING: [Screen; 5] =
    [Screen::Scope, Screen::Lissajous, Screen::Spectrum, Screen::Voltmeter, Screen::Tuner];

/// Where a command from the factory's test computer is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Serial {
    Start,
    Command,
    Argument(u8),
}

/// What a frame changes besides [`App::canvas`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Outputs {
    /// PWM compare values for the two LED pins. `None` leaves them as they are.
    pub leds: Option<(u8, u8)>,
    /// New contrast of the display: the byte after command 0x81. It comes only once, so wait if
    /// the display is busy.
    pub contrast: Option<u8>,
}

#[derive(Debug)]
pub struct App {
    /// The picture of the last frame.
    pub canvas: Canvas,
    pub overlay: Overlay,
    ui: Ui,
    settings: Settings,
    pub settings_view: SettingsView,
    /// Board version, 0 if unknown.
    board: u8,
    menu: MainMenu,
    state: StateView,
    saver: ScreenSaver,
    /// When the welcome screen opened.
    opened: u32,

    input: Input,
    averager: Averager,
    /// The last ADC values on the two screens that average.
    raw: [u16; CHANNELS],
    pub calibration_view: CalibrationView,
    calibration_files: [CalibrationFile; CHANNELS],

    pub scope: Scope,
    /// As the original: the scope only gets samples while its own screen is open, and the voltmeter
    /// stops the AC coupling. The picture then has parts of different moments next to each other.
    /// Only to compare with the recordings of the original.
    pub scope_waits: bool,
    scope_view: ScopeView,
    lissajous: Lissajous,
    pub lissajous_view: LissajousView,
    pub spectrum: Spectrum,
    spectrum_view: SpectrumView,
    voltmeter: Voltmeter,
    voltmeter_view: VoltmeterView,
    tuner: Tuner,
    tuner_view: TunerView,

    /// The computer asked for a part of the captured screens. A flag, so a second request before
    /// the answer is lost.
    asked: bool,
    /// The part that goes next, or [`PARTS`] when all of them are sent.
    part: usize,
    /// The captured screens as the computer asked to hold them, if it did.
    held: Columns,
    held_picture: Option<Picture>,
    holds: bool,
    /// The computer asked for the settings, or for samples.
    asked_settings: bool,
    asked_samples: bool,
    /// The recording of the computer.
    pub stream: Stream,
    /// The computer only looks at the samples, so some may be missing.
    watched: bool,
    /// The screen that the computer wants to see.
    to_open: Option<Screen>,
    /// When the computer last changed the settings that are in a file, if they are not saved yet.
    unsaved: Option<u32>,
    /// See [`Device::states`].
    states: u8,

    serial: Serial,
    /// Measured by the factory's test computer.
    points: [[Point; POINTS]; CHANNELS],
}

impl App {
    /// Only for a `static`: this is 149 KB, too much for the stack of the chip.
    pub const fn new() -> Self {
        Self {
            canvas: Canvas::new(),
            overlay: Overlay::new(),
            ui: Ui::new(),
            settings: Settings::new(),
            settings_view: SettingsView::new(),
            board: 0,
            menu: MainMenu::new(),
            state: StateView::new(),
            saver: ScreenSaver::new(),
            opened: 0,
            input: Input::new(),
            averager: Averager::new(),
            raw: [0; CHANNELS],
            calibration_view: CalibrationView::new(),
            calibration_files: [[0; _]; CHANNELS],
            scope: Scope::new(),
            scope_waits: false,
            scope_view: ScopeView::new(),
            lissajous: Lissajous::new(),
            lissajous_view: LissajousView::new(),
            spectrum: Spectrum::new(),
            spectrum_view: SpectrumView::new(),
            voltmeter: Voltmeter::new(),
            voltmeter_view: VoltmeterView::new(),
            tuner: Tuner::new(),
            tuner_view: TunerView::new(),
            asked: false,
            part: PARTS,
            held: [[0; _]; _],
            held_picture: None,
            holds: false,
            asked_settings: false,
            asked_samples: false,
            stream: Stream::new(),
            watched: false,
            to_open: None,
            unsaved: None,
            states: 0,
            serial: Serial::Start,
            points: [[Point { adc: 0.0, mv: 0 }; POINTS]; CHANNELS],
        }
    }

    /// Call once, before the first sample. `board` is the board version, 0 if unknown.
    pub fn start(&mut self, files: &mut impl Files, board: u8, time: u32) {
        self.board = board;
        self.input.inverted = board == 3;
        self.change_screens(files, time);

        // Without a file the original does not set up the scope: it then starts with a width of
        // 512, although the settings say 128. That is kept.
        let mut bytes = [0; 12];
        if files.read(SETTINGS, &mut bytes) {
            self.settings = Settings::from_bytes(&bytes).unwrap_or(self.settings);
            self.settings.apply(&mut self.scope);
        }
        self.scope.start();
        self.scope.keep_all();

        for ch in 0..CHANNELS {
            let file = &mut self.calibration_files[ch];
            // A short file leaves the rest as it was.
            put_calibration(file, &self.input.calibration[ch]);
            let _ = files.read(CALIBRATION[ch], file) || files.read(FACTORY[ch], file);
            self.input.calibration[ch] = get_calibration(file);
        }
        self.averager.window = (SAMPLE_RATE / 2) as u16;
    }

    /// Looks which states hold something, for the computer. The original does not do this.
    pub fn find_states(&mut self, files: &mut impl Files) {
        for (slot, name) in STATE.iter().enumerate() {
            let mut start = [0; 4];
            let found = files.read(name, &mut start) && start == STATE_LAYOUT.to_le_bytes();
            self.states |= (found as u8) << slot;
        }
    }

    /// Takes one ADC value per channel, 48000 times a second.
    pub fn sample(&mut self, raw: [u16; CHANNELS]) {
        let screen = self.overlay.current();
        let volts = self.input.volts(raw);
        self.stream.push(volts);
        let frame = self.input.couple(volts, !self.scope_waits || screen != Screen::Voltmeter);
        if !self.scope_waits || screen == Screen::Scope {
            self.scope.push(frame);
        }
        match screen {
            Screen::Lissajous => self.lissajous.push(frame),
            Screen::Spectrum => self.spectrum.push(frame),
            // Always the real DC level.
            Screen::Voltmeter => self.voltmeter.push(volts),
            Screen::Tuner => self.tuner.push(frame),
            Screen::Calibration | Screen::Factory => {
                self.raw = self.input.upright(raw);
                self.averager.push(self.raw);
            }
            _ => {}
        }
    }

    /// Fetches a finished scope screen. Call this in every pass of the main loop.
    pub fn update(&mut self) {
        self.scope_view.update(&mut self.scope);
    }

    /// `None` is the button going down or up.
    pub fn event(&mut self, event: Option<Event>, files: &mut impl Files, time: u32) {
        let event = match self.overlay.event(event, time) {
            Route::Screen(event) => event,
            Route::FactoryReset => {
                self.unsaved = None;
                return factory_reset(files);
            }
            Route::Done => return,
        };
        let (ui, ac) = (&mut self.ui, &mut self.input.ac);
        let request = match self.overlay.current() {
            Screen::Welcome | Screen::ScreenSaver | Screen::Factory => None,
            Screen::Scope => {
                self.scope_view.event(event, ui, &mut self.scope, ac, time).map(Request::Go)
            }
            Screen::Lissajous => {
                self.lissajous_view.event(event, ui, &mut self.lissajous, ac, time).map(Request::Go)
            }
            Screen::Spectrum => {
                self.spectrum_view.event(event, ui, &mut self.spectrum, ac, time).map(Request::Go)
            }
            Screen::Voltmeter => {
                self.voltmeter_view.event(event, ui, &mut self.voltmeter, time).map(Request::Go)
            }
            Screen::Tuner => self.tuner_view.event(event, ui, time).map(Request::Go),
            Screen::State => self.state.event(event),
            Screen::Settings => {
                let width = self.scope.width;
                let request = self.settings_view.event(event, &mut self.settings, &mut self.scope);
                // The original can keep a place past the end of a narrower screen, and then the
                // picture stands still.
                if self.scope.width != width && !self.scope_waits {
                    self.scope.set_width(self.scope.width);
                    self.scope_view.follow_width(&self.scope);
                }
                request
            }
            Screen::Menu => self.menu.event(event).map(Request::Go),
            Screen::Calibration => {
                self.calibration_view.event(event, &self.averager.mean, &mut self.input.calibration)
            }
        };
        match request {
            None => {}
            Some(Request::Go(screen)) => self.overlay.go(screen),
            Some(Request::Ask(question)) => self.overlay.ask(question),
            Some(Request::SaveCalibration(ch)) => {
                let ch = ch as usize;
                let file = &mut self.calibration_files[ch];
                put_calibration(file, &self.input.calibration[ch]);
                files.write(CALIBRATION[ch], file);
            }
            Some(Request::LoadState(slot)) => {
                if let Some(screen) = self.load_state(STATE[slot as usize], files) {
                    self.open_measuring(screen);
                    self.overlay.show("Loaded", 1000, time);
                }
            }
            Some(Request::SaveState(slot)) => {
                if self.save_state(slot, files) {
                    self.open_measuring(self.menu.last);
                }
                // The original says so even if it did not work.
                self.overlay.show("Saved", 1000, time);
            }
        }
    }

    /// Draws the next picture on [`Self::canvas`].
    pub fn frame(&mut self, files: &mut impl Files, time: u32) -> Outputs {
        self.ui.update(time);
        self.menu.update(time);
        self.settings_view.update(time);
        let opened = self.to_open.is_some_and(|screen| self.overlay.open(screen, time));
        let mut leds = self.change_screens(files, time);
        if opened {
            self.to_open = None;
            // Some screens count on the main menu for this.
            leds = Some((0, 0));
        }
        // Not for every step of a knob.
        if self.may_save() && self.unsaved.is_some_and(|since| time.wrapping_sub(since) > 2000) {
            self.unsaved = None;
            save_settings(&self.settings, files);
        }

        let (c, ui, ac) = (&mut self.canvas, &mut self.ui, &self.input.ac);
        c.clear();
        match self.overlay.current() {
            Screen::Welcome => {
                welcome(c);
                if let Some(next) = after_welcome(self.opened, time) {
                    self.overlay.go(next);
                }
            }
            Screen::Scope => {
                leds = Some(ScopeView::leds(&self.scope));
                self.scope_view.draw(c, ui, &self.scope, ac, time);
            }
            Screen::Lissajous => {
                leds = Some(LissajousView::leds(&self.lissajous));
                self.lissajous_view.draw(c, ui, &self.lissajous, ac, time);
            }
            Screen::Spectrum => {
                let (running, stopped) = SpectrumView::leds(&self.spectrum);
                // As the other screens have it, the pin of the LED that is on gets 0.
                leds = Some((if running { 0 } else { 255 }, if stopped { 0 } else { 255 }));
                self.spectrum_view.draw(c, ui, &mut self.spectrum, ac, time);
            }
            Screen::Voltmeter => self.voltmeter_view.draw(c, ui, &self.voltmeter, time),
            Screen::Tuner => {
                leds = Some(self.tuner_view.leds(&self.tuner));
                self.tuner_view.draw(c, ui, &self.tuner, time);
            }
            Screen::State => self.state.draw(c),
            Screen::Settings => self.settings_view.draw(c, &self.settings, self.board),
            Screen::Menu => self.menu.draw(c),
            Screen::Calibration => self.calibration_view.draw(c, self.raw),
            Screen::ScreenSaver => self.saver.draw(c),
            Screen::Factory => {
                factory(c, self.raw, self.averager.mean, &self.input.calibration);
            }
        }
        self.overlay.draw(c, time);
        Outputs { leds, contrast: self.overlay.rest(&self.settings, time) }
    }

    /// A recording must not miss samples because of a file, unless it already does.
    fn may_save(&self) -> bool {
        !self.stream.is_on() || self.watched || self.stream.is_full()
    }

    /// Opens and closes screens. Returns the LEDs if that changes them.
    fn change_screens(&mut self, files: &mut impl Files, time: u32) -> Option<(u8, u8)> {
        let mut leds = None;
        let may_save = self.may_save();
        self.overlay.update(|change| match change {
            Change::Enter(Screen::Welcome) => self.opened = time,
            Change::Enter(Screen::Scope) => {
                ScopeView::enter(&mut self.ui);
                if !self.scope_waits {
                    self.scope.measure_again();
                }
            }
            Change::Enter(Screen::Lissajous) => LissajousView::enter(&mut self.ui),
            Change::Enter(Screen::Spectrum) => SpectrumView::enter(&mut self.ui),
            Change::Enter(Screen::Voltmeter) => {
                VoltmeterView::enter(&mut self.ui, &mut self.voltmeter);
            }
            Change::Enter(Screen::Tuner) => TunerView::enter(&mut self.ui),
            Change::Enter(Screen::State) => self.state.enter(),
            Change::Enter(Screen::Menu) => {
                self.menu.enter();
                leds = Some((0, 0));
            }
            Change::Enter(Screen::Calibration) => self.calibration_view.enter(&mut self.averager),
            Change::Leave(Screen::Settings) if !may_save => self.unsaved = Some(time),
            Change::Leave(Screen::Settings) => {
                self.unsaved = None;
                save_settings(&self.settings, files);
            }
            Change::Enter(Screen::Settings | Screen::ScreenSaver | Screen::Factory)
            | Change::Leave(_) => {}
        });
        leds
    }

    /// Also from the state menu, where the main menu does not know about it yet.
    fn open_measuring(&mut self, screen: Screen) {
        self.menu.open(screen);
        self.overlay.go(screen);
    }

    /// The settings of all measuring screens. The original writes what happens to be on its stack
    /// to the unused bytes, here they are 0: 5 to 7, 13, 19, 25 to 27, 49, 55, 61 to 63, 73 to 75,
    /// 79, 93 to 95 and 99.
    fn state_file(&self) -> [u8; 100] {
        let ac = &self.input.ac;
        let mut file = [0; 100];
        file[..4].copy_from_slice(&STATE_LAYOUT.to_le_bytes());
        file[4] = self.menu.last as u8;
        file[8..44].copy_from_slice(&self.scope_view.save(&self.scope, ac));
        file[44..76].copy_from_slice(&self.lissajous_view.save(&self.lissajous, ac));
        file[76..93].copy_from_slice(&self.spectrum_view.save(&self.spectrum, ac));
        file[96..98].copy_from_slice(&self.voltmeter_view.save());
        file[98..99].copy_from_slice(&self.tuner_view.save());
        file
    }

    fn save_state(&mut self, slot: u8, files: &mut impl Files) -> bool {
        let saved = files.write(STATE[slot as usize], &self.state_file());
        self.states = self.states & !(1 << slot) | (saved as u8) << slot;
        saved
    }

    /// Takes the settings, and gives the screen that goes with them.
    fn load_state(&mut self, name: &str, files: &mut impl Files) -> Option<Screen> {
        // The original does not check the length and reads past the end of a short file.
        let mut file = [0; 100];
        if !files.read(name, &mut file) || file[..4] != STATE_LAYOUT.to_le_bytes() {
            return None;
        }
        let ac = &mut self.input.ac;
        // INFALLIBLE: the ranges have the lengths of the parts.
        self.scope_view.restore(file[8..44].as_array().unwrap(), &mut self.scope, ac);
        if !self.scope_waits {
            // The state can be of a wider screen.
            self.scope_view.follow_width(&self.scope);
        }
        self.lissajous_view.restore(file[44..76].as_array().unwrap(), &mut self.lissajous, ac);
        self.spectrum_view.restore(file[76..93].as_array().unwrap(), &mut self.spectrum, ac);
        self.voltmeter_view.restore([file[96], file[97]]);
        self.tuner_view.restore([file[98]]);
        // The original jumps to a random address if this is not the number of a screen.
        Some(MEASURING[file[4].clamp(2, 6) as usize - 2])
    }

    /// A setting for the computer.
    fn setting(&self, setting: Setting) -> i16 {
        use Setting::*;
        match setting {
            Screen => self.to_open.unwrap_or(self.overlay.current()) as i16,
            LissajousRun | LissajousTime | LissajousChannel | LissajousAxes | LissajousDraw
            | LissajousGrid | LissajousRange(_) | LissajousOffset(_) => {
                self.lissajous_view.setting(setting, &self.lissajous)
            }
            SpectrumRun | SpectrumChannel | SpectrumScale | SpectrumTop | SpectrumFrequency
            | SpectrumMax | SpectrumBlock | SpectrumGrid | SpectrumCursor => {
                self.spectrum_view.setting(setting, &self.spectrum)
            }
            VoltmeterChannel => self.voltmeter_view.channel as i16,
            VoltmeterMode => self.voltmeter_view.rms as i16,
            TunerChannel => self.tuner_view.channel as i16,
            _ => self
                .settings
                .setting(setting)
                .unwrap_or_else(|| self.scope_view.setting(setting, &self.scope, &self.input.ac)),
        }
    }

    /// Opens a screen for the computer, in the next frames.
    fn open(&mut self, screen: Screen) {
        self.menu.point_at(screen);
        self.to_open = Some(screen);
    }

    /// Does what turning the knob until `value` would do, on any screen.
    fn change(&mut self, setting: Setting, value: i16, time: u32) {
        use Setting::*;
        let channel = value.clamp(0, CHANNELS as i16 - 1) as u8;
        match setting {
            Screen => {
                let known = scope_protocol::Screen::OPEN.into_iter().find(|s| *s as i16 == value);
                if let Some(screen) = known {
                    self.open(screen);
                }
            }
            LissajousRun | LissajousTime | LissajousChannel | LissajousAxes | LissajousDraw
            | LissajousGrid | LissajousRange(_) | LissajousOffset(_) => {
                self.lissajous_view.set(setting, value, &mut self.lissajous);
            }
            SpectrumRun | SpectrumChannel | SpectrumScale | SpectrumTop | SpectrumFrequency
            | SpectrumMax | SpectrumBlock | SpectrumGrid | SpectrumCursor => {
                self.spectrum_view.set(setting, value, &mut self.spectrum);
            }
            VoltmeterChannel => self.voltmeter_view.channel = channel,
            VoltmeterMode => self.voltmeter_view.rms = value != 0,
            TunerChannel => self.tuner_view.channel = channel,
            Width | Brightness | Dim | ScreenSaver | FineTime | NoTrigger => {
                let before = self.settings;
                if setting == Width {
                    self.settings.set_width(value, &mut self.scope);
                    self.scope_view.follow_width(&self.scope);
                } else {
                    self.settings.set(setting, value, &mut self.scope);
                    self.overlay.touch(time);
                }
                if self.settings != before {
                    self.unsaved = Some(time);
                }
            }
            _ => self.scope_view.set(setting, value, &mut self.scope, &mut self.input.ac),
        }
    }

    /// Takes a request of the computer. The original only knows the first two.
    pub fn usb_request(&mut self, request: &[u8; 8], files: &mut impl Files, time: u32) {
        match UsbRequest::from_bytes(request) {
            Some(UsbRequest::FirstPart) => {
                (self.asked, self.part, self.holds) = (true, 0, false);
            }
            Some(UsbRequest::NextPart) => self.asked = true,
            Some(UsbRequest::Settings) => self.asked_settings = true,
            Some(UsbRequest::Hold) => {
                self.held = *self.scope_view.columns();
                self.held_picture = Some(self.scope_view.picture());
                (self.asked_settings, self.asked) = (true, false);
                (self.part, self.holds) = (0, true);
            }
            Some(UsbRequest::Change(setting, value)) => {
                // A finished screen still belongs to the old settings.
                self.update();
                self.change(setting, value, time);
                if setting == Setting::SpectrumBlock {
                    // Otherwise only the Spectrum screen does this, and a saved state misses it.
                    self.spectrum.use_size();
                }
                self.asked_settings = true;
            }
            Some(UsbRequest::LoadState(slot)) => {
                self.update();
                if let Some(screen) = self.load_state(STATE[slot as usize], files) {
                    self.spectrum.use_size();
                    self.open(screen);
                    self.overlay.show("Loaded", 1000, time);
                }
                self.asked_settings = true;
            }
            Some(UsbRequest::SaveState(slot)) => {
                // As above, for a state that was loaded with the knob.
                self.spectrum.use_size();
                let saved = self.save_state(slot, files);
                self.overlay.show(if saved { "Saved" } else { "Not saved" }, 1000, time);
                self.asked_settings = true;
            }
            Some(UsbRequest::ResetVoltmeter) => {
                self.voltmeter.reset = true;
                self.asked_settings = true;
            }
            Some(record @ (UsbRequest::Record | UsbRequest::Watch)) => {
                self.watched = record == UsbRequest::Watch;
                self.stream.begin();
                self.asked_samples = true;
            }
            Some(UsbRequest::Samples) => self.asked_samples = true,
            Some(UsbRequest::StopRecording) => self.stream.stop(),
            None => {}
        }
    }

    /// The next part to send. Call this only if the write buffer is completely empty.
    ///
    /// As in the original, a new scope screen can arrive between two parts, and a request after
    /// the last part gets no answer.
    pub fn usb_part(&mut self) -> Option<[u8; PART]> {
        if core::mem::take(&mut self.asked_settings) {
            // A new picture can have come in since it was held.
            let picture = self.held_picture.take().unwrap_or(self.scope_view.picture());
            let device = Device { states: self.states, board: self.board, version: VERSION };
            return Some(UsbSettings::new(|s| self.setting(s), picture, device).to_bytes());
        }
        if core::mem::take(&mut self.asked_samples) {
            return Some(self.stream.take().to_bytes());
        }
        if !self.asked || self.part >= PARTS {
            return None;
        }
        self.asked = false;
        self.part += 1;
        let columns = if self.holds { &self.held } else { self.scope_view.columns() };
        Some(part(columns, self.part - 1))
    }

    /// Takes a byte from the factory's test computer, which calibrates with 21 known voltages.
    /// `reply` gets the bytes to send back, before the slow writing of files starts.
    pub fn serial(&mut self, byte: u8, files: &mut impl Files, mut reply: impl FnMut(&[u8])) {
        let command = match self.serial {
            Serial::Start => {
                if byte == 0xa5 {
                    self.serial = Serial::Command;
                }
                return;
            }
            Serial::Command => {
                self.serial = Serial::Argument(byte);
                return;
            }
            Serial::Argument(command) => command,
        };
        self.serial = Serial::Start;
        match command {
            0 => {
                let known = byte == 0x5a;
                if known {
                    self.overlay.go(Screen::Factory);
                }
                reply(&[0xa5, 1, known as u8]);
            }
            1 => {
                let mut out = [0xa5, 6, 0, 0, 0, 0, 0, 0];
                for (ch, &adc) in self.averager.mean.iter().enumerate() {
                    if let Some(point) = self.points[ch].get_mut(byte as usize) {
                        *point = Point { adc, mv: (byte as i16 - 10) * 1000 };
                    }
                    out[2 + 2 * ch..][..2].copy_from_slice(&(adc as u32 as u16).to_le_bytes());
                }
                reply(&out);
            }
            2 => {
                let mut out = [0; 26];
                out[..2].copy_from_slice(&[0xa5, 24]);
                for (ch, points) in self.points.iter().enumerate() {
                    let calibration = fit(points);
                    let out = &mut out[2 + 8 * ch..];
                    out[..4].copy_from_slice(&calibration.gain_above.to_le_bytes());
                    out[4..6].copy_from_slice(&calibration.offset.to_le_bytes());
                    self.input.calibration[ch] = calibration;
                }
                reply(&out);
                for (ch, points) in self.points.iter().enumerate() {
                    let mut file = [0; _];
                    for (bytes, point) in file.as_chunks_mut::<8>().0.iter_mut().zip(points) {
                        bytes[..4].copy_from_slice(&point.adc.to_le_bytes());
                        bytes[4..6].copy_from_slice(&point.mv.to_le_bytes());
                    }
                    put_calibration(&mut file, &self.input.calibration[ch]);
                    files.write(FACTORY[ch], &file);
                }
                self.overlay.go(Screen::Menu);
            }
            _ => {}
        }
    }
}

impl Default for App {
    fn default() -> Self {
        Self::new()
    }
}

/// Writes the settings if the file has others.
fn save_settings(settings: &Settings, files: &mut impl Files) {
    let mut old = [0; 12];
    let new = settings.to_bytes();
    if !files.read(SETTINGS, &mut old) || old != new {
        files.write(SETTINGS, &new);
    }
}

/// The straight line through the points with the smallest squared errors.
fn fit(points: &[Point; POINTS]) -> Calibration {
    const N: f32 = POINTS as f32;
    let (mut x, mut y, mut xx, mut xy) = (0.0, 0.0, 0.0, 0.0);
    for point in points {
        let mv = point.mv as f32;
        x += point.adc;
        xx = fma(point.adc, point.adc, xx);
        y += mv;
        xy = fma(point.adc, mv, xy);
    }
    let gain = fma(xy, N, -(y * x)) / fma(xx, N, -(x * x));
    let at_zero = (fma(-x, gain, y) / N) as i32 as i16;
    let offset = -(at_zero as f32 / gain) as i32 as i16;
    Calibration { offset, gain_below: gain, gain_above: gain }
}

/// Removes everything but the factory's calibration. The original erases that too and writes it
/// again, so it is lost if the power goes off in between.
fn factory_reset(files: &mut impl Files) {
    let found = FACTORY.map(|name| files.read(name, &mut [0; size_of::<CalibrationFile>()]));
    if found.contains(&true) {
        [SETTINGS].iter().chain(&CALIBRATION).chain(&STATE).for_each(|name| files.remove(name));
    } else {
        files.format();
    }
    files.restart();
}
