//! What the Scope and the computer say to each other over USB. Shared by the firmware and the
//! programs for the computer.
//!
//! The computer asks with 8 bytes, and each answer is one [`PART`]. The Scope never speaks first.
//! The original firmware only knows [`Request::FirstPart`] and [`Request::NextPart`], and does not
//! answer the others.
#![no_std]

pub const CHANNELS: usize = 3;
pub const PART: usize = 768;
/// Parts of the captured screens.
pub const PARTS: usize = 8;
/// States that the Scope can save.
pub const STATES: u8 = 8;
/// One sample of each channel in millivolts.
pub type Frame = [i16; CHANNELS];

const START: [u8; 4] = [0xee, 0xff, 0xc0, 0xa5];
/// Plus the number of a setting.
const CHANGE: u16 = 0x100;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    /// The captured screens of the scope, from their start. They can change between two parts.
    FirstPart,
    NextPart,
    /// The answer is [`Settings`].
    Settings,
    /// Sets one setting. The answer is [`Settings`] too, with what it became.
    Change(Setting, i16),
    /// Holds the captured screens as they are now, for the [`Request::NextPart`]s that follow. The
    /// answer is [`Settings`].
    Hold,
    /// Starts to keep samples, from number 0 on. The answer is [`Samples`].
    Record,
    /// The next samples. The answer is [`Samples`], without any if there are none yet.
    Samples,
    /// Stops keeping samples. No answer.
    StopRecording,
    /// As [`Request::Record`], but only to look at: the Scope may save a file meanwhile, and then
    /// misses samples.
    Watch,
    /// Takes the settings of all measuring screens from one of the [`STATES`], from 0. The answer is
    /// [`Settings`], as of the next two.
    LoadState(u8),
    /// Can take longer than the others.
    SaveState(u8),
    /// Starts the lowest and highest value of the voltmeter again.
    ResetVoltmeter,
}

impl Request {
    /// Panics for a setting with a channel above 2.
    pub fn to_bytes(self) -> [u8; 8] {
        let (command, value) = match self {
            Self::FirstPart => (1, 0),
            Self::NextPart => (2, 0),
            Self::Settings => (3, 0),
            Self::Record => (4, 0),
            Self::Samples => (5, 0),
            Self::StopRecording => (6, 0),
            Self::Hold => (7, 0),
            Self::LoadState(slot) => (8, slot as i16),
            Self::SaveState(slot) => (9, slot as i16),
            Self::ResetVoltmeter => (10, 0),
            Self::Watch => (11, 0),
            Self::Change(setting, value) => (CHANGE + setting.number() as u16, value),
        };
        let ([a, b, c, d], [e, f], [g, h]) = (START, value.to_le_bytes(), command.to_le_bytes());
        [a, b, c, d, e, f, g, h]
    }

    pub fn from_bytes(bytes: &[u8; 8]) -> Option<Self> {
        let [a, b, c, d, e, f, g, h] = *bytes;
        if [a, b, c, d] != START {
            return None;
        }
        let value = i16::from_le_bytes([e, f]);
        let slot = || u8::try_from(value).ok().filter(|slot| *slot < STATES);
        Some(match u16::from_le_bytes([g, h]) {
            1 => Self::FirstPart,
            2 => Self::NextPart,
            3 => Self::Settings,
            4 => Self::Record,
            5 => Self::Samples,
            6 => Self::StopRecording,
            7 => Self::Hold,
            8 => Self::LoadState(slot()?),
            9 => Self::SaveState(slot()?),
            10 => Self::ResetVoltmeter,
            11 => Self::Watch,
            command => {
                let number = command.checked_sub(CHANGE)? as usize;
                Self::Change(*Setting::ALL.get(number)?, value)
            }
        })
    }
}

/// A setting of the Scope. Each has one number as its value. Those without the name of a screen are
/// of the scope screen, and the coupling is of all screens. The channel in some of them is 0 to 2.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Setting {
    /// 0 is stopped.
    Run,
    /// Samples per column, which the Scope shows as milliseconds: 1 to 2000.
    Time,
    /// Columns: 128, 256 or 512.
    Width,
    /// The chosen channel, from 0.
    Channel,
    /// 0 shows the chosen channel, 1 to 3 the pairs 1+2, 1+3 and 2+3.
    Show,
    /// Of the trigger: auto, normal or single.
    Mode,
    /// Of the trigger: rising, falling or both.
    Edge,
    /// Of the trigger, in millivolts.
    Level,
    /// The channel of the trigger, from 0.
    Source,
    /// Columns before the trigger.
    Position,
    /// Columns that the shown part is moved from the middle.
    Scroll,
    /// Off, cross, dots or on.
    Grid,
    /// Vmin, Vmax, Vavg, Vpp or Vrms.
    Measure,
    /// Number of the range of a channel: 5, 4, 3, 2, 1, 0.5, 0.2 or 0.1 V.
    Range(u8),
    /// Of a channel, in millivolts.
    Offset(u8),
    /// Of a channel: 0 is DC, 1 is AC.
    Coupling(u8),
    /// What the Scope shows, by the number of [`Screen`]. 0 if the Scope has an older version 2,
    /// which does not know this and all that follow.
    Screen,
    /// 0 is stopped.
    LissajousRun,
    /// Milliseconds that it shows: 10 to 8000.
    LissajousTime,
    /// The channel that the knob changes, from 0.
    LissajousChannel,
    /// Horizontal and vertical: 1+2, 1+3 or 2+3.
    LissajousAxes,
    /// Dots or lines.
    LissajousDraw,
    /// As [`Setting::Grid`].
    LissajousGrid,
    /// As [`Setting::Range`].
    LissajousRange(u8),
    /// As [`Setting::Offset`].
    LissajousOffset(u8),
    /// 0 is stopped.
    SpectrumRun,
    /// From 0.
    SpectrumChannel,
    /// Of the height: 0 is linear, 1 is logarithmic.
    SpectrumScale,
    /// Volts at the top when that is linear: 1 to 10.
    SpectrumTop,
    /// Of the frequency: 0 is linear, 1 is logarithmic.
    SpectrumFrequency,
    /// Hertz at the right: 1500, 3000, 6000, 12000 or 24000.
    SpectrumMax,
    /// Samples per calculation: 256, 512, 1024, 2048 or 4096.
    SpectrumBlock,
    /// Off or on.
    SpectrumGrid,
    /// Its column, 0 to 127.
    SpectrumCursor,
    /// From 0.
    VoltmeterChannel,
    /// Mean or RMS.
    VoltmeterMode,
    /// From 0.
    TunerChannel,
    /// Of the display, in percent.
    Brightness,
    /// Time without a touch until the display dims, as a number of the Scope's menu: off, 10 or 30
    /// seconds, 1, 2, 5, 10, 15, 20, 25 or 30 minutes.
    Dim,
    /// The same for the screen saver.
    ScreenSaver,
    /// Whether the knob goes through all times.
    FineTime,
    /// From which time on the scope screen draws without a trigger, as a number of the Scope's menu:
    /// 100, 200 or 500 ms, 1 or 2 s, or never.
    NoTrigger,
}

impl Setting {
    pub const ALL: [Self; 52] = [
        Self::Run,
        Self::Time,
        Self::Width,
        Self::Channel,
        Self::Show,
        Self::Mode,
        Self::Edge,
        Self::Level,
        Self::Source,
        Self::Position,
        Self::Scroll,
        Self::Grid,
        Self::Measure,
        Self::Range(0),
        Self::Range(1),
        Self::Range(2),
        Self::Offset(0),
        Self::Offset(1),
        Self::Offset(2),
        Self::Coupling(0),
        Self::Coupling(1),
        Self::Coupling(2),
        Self::Screen,
        Self::LissajousRun,
        Self::LissajousTime,
        Self::LissajousChannel,
        Self::LissajousAxes,
        Self::LissajousDraw,
        Self::LissajousGrid,
        Self::LissajousRange(0),
        Self::LissajousRange(1),
        Self::LissajousRange(2),
        Self::LissajousOffset(0),
        Self::LissajousOffset(1),
        Self::LissajousOffset(2),
        Self::SpectrumRun,
        Self::SpectrumChannel,
        Self::SpectrumScale,
        Self::SpectrumTop,
        Self::SpectrumFrequency,
        Self::SpectrumMax,
        Self::SpectrumBlock,
        Self::SpectrumGrid,
        Self::SpectrumCursor,
        Self::VoltmeterChannel,
        Self::VoltmeterMode,
        Self::TunerChannel,
        Self::Brightness,
        Self::Dim,
        Self::ScreenSaver,
        Self::FineTime,
        Self::NoTrigger,
    ];

    fn number(self) -> usize {
        // INFALLIBLE: all settings are in the list, and no channel is past the last one.
        Self::ALL.iter().position(|&setting| setting == self).unwrap()
    }
}

/// The original's screens, with its numbers. The computer can open those from the scope to the menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Welcome = 1,
    Scope = 2,
    Lissajous = 3,
    Spectrum = 4,
    Voltmeter = 5,
    Tuner = 6,
    State = 7,
    Settings = 8,
    Menu = 9,
    Calibration = 10,
    ScreenSaver = 11,
    Factory = 12,
}

impl Screen {
    /// Those that the computer can open.
    pub const OPEN: [Self; 8] = [
        Self::Scope,
        Self::Lissajous,
        Self::Spectrum,
        Self::Voltmeter,
        Self::Tuner,
        Self::State,
        Self::Settings,
        Self::Menu,
    ];
}

/// What the Scope has, which cannot be changed as a setting.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Device {
    /// A bit for each of the [`STATES`] that holds something, the lowest for the first.
    pub states: u8,
    /// Version of its hardware, 0 if unknown.
    pub board: u8,
    /// Of the firmware: 5 and 0 for 5.0.
    pub version: [u8; 2],
}

/// How the captured screens were made, which [`Settings`] can be past already.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Picture {
    /// Goes up with every new one, so the computer need not fetch one that it has.
    pub count: u32,
    pub time: i16,
    pub width: i16,
    pub ranges: [i16; CHANNELS],
    pub offsets: [i16; CHANNELS],
}

/// All settings, and those of the picture that the Scope sends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    values: [i16; Setting::ALL.len()],
    pub picture: Picture,
    pub device: Device,
}

impl Settings {
    /// Start of the answer. The last byte is for its layout. The 5 is an earlier name of version 2.
    const START: [u8; 4] = *b"LS5\x01";
    /// Its end, so that it cannot be a picture of the original firmware by chance.
    const END: [u8; 4] = *b"5SL\x01";
    /// Of the [`Device`], from the end. New settings come behind the others, where an older version
    /// has zeros, so the layout can stay.
    const DEVICE: usize = PART - 12;

    pub fn new(value: impl FnMut(Setting) -> i16, picture: Picture, device: Device) -> Self {
        Self { values: Setting::ALL.map(value), picture, device }
    }

    /// Whether the Scope knows more than the settings of its scope screen.
    pub fn is_complete(&self) -> bool {
        self.get(Setting::Screen) != 0
    }

    /// Panics for a channel above 2.
    pub fn get(&self, setting: Setting) -> i16 {
        self.values[setting.number()]
    }

    /// Panics for a channel above 2.
    pub fn set(&mut self, setting: Setting, value: i16) {
        self.values[setting.number()] = value;
    }

    pub fn to_bytes(&self) -> [u8; PART] {
        let Picture { count, time, width, ranges, offsets } = self.picture;
        let mut out = [0; PART];
        out[..4].copy_from_slice(&Self::START);
        out[4..8].copy_from_slice(&count.to_le_bytes());
        out[PART - 4..].copy_from_slice(&Self::END);
        let picture = [time, width].into_iter().chain(ranges).chain(offsets);
        let values = picture.chain(self.values);
        for (to, value) in out[8..].as_chunks_mut().0.iter_mut().zip(values) {
            *to = value.to_le_bytes();
        }
        let Device { states, board, version: [major, minor] } = self.device;
        out[Self::DEVICE..][..4].copy_from_slice(&[states, board, major, minor]);
        out
    }

    /// None if this is another answer, or the Scope has a newer layout.
    pub fn from_bytes(bytes: &[u8; PART]) -> Option<Self> {
        let (&start, rest) = bytes.split_first_chunk()?;
        let (&count, rest) = rest.split_first_chunk()?;
        let mut numbers = rest.as_chunks().0.iter().map(|&two| i16::from_le_bytes(two));
        let mut next = || numbers.next().unwrap_or(0);
        (start == Self::START && rest.ends_with(&Self::END)).then(|| {
            let (time, width) = (next(), next());
            let (ranges, offsets) = ([0; CHANNELS].map(|_| next()), [0; CHANNELS].map(|_| next()));
            let count = u32::from_le_bytes(count);
            let picture = Picture { count, time, width, ranges, offsets };
            let [states, board, major, minor] = [0, 1, 2, 3].map(|i| bytes[Self::DEVICE + i]);
            let device = Device { states, board, version: [major, minor] };
            Self { values: Setting::ALL.map(|_| next()), picture, device }
        })
    }
}

/// Samples in a row, 48048 a second, as they are at the inputs: after the calibration, and before AC
/// coupling, range and offset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Samples {
    /// Number of the first one. If it is not the next one, the computer was too slow and the
    /// Scope had no room for those between.
    pub first: u32,
    /// Goes up when the Scope itself missed samples just before these, as it does while it saves a
    /// file. How many is not known.
    pub gaps: u16,
    /// Samples that wait in the Scope after these.
    pub waiting: u16,
    len: u16,
    frames: [Frame; Self::MOST],
}

impl Samples {
    const START: [u8; 2] = *b"S\x01";
    const HEAD: usize = 12;
    pub const MOST: usize = (PART - Self::HEAD) / (2 * CHANNELS);

    /// Takes at most [`Self::MOST`] of `frames`.
    pub fn new(first: u32, gaps: u16, waiting: u16, frames: impl Iterator<Item = Frame>) -> Self {
        let mut samples = Self { first, gaps, waiting, len: 0, frames: [[0; _]; _] };
        for (to, frame) in samples.frames.iter_mut().zip(frames) {
            *to = frame;
            samples.len += 1;
        }
        samples
    }

    pub fn frames(&self) -> &[Frame] {
        &self.frames[..self.len as usize]
    }

    pub fn to_bytes(&self) -> [u8; PART] {
        let mut out = [0; PART];
        out[..2].copy_from_slice(&Self::START);
        out[2..4].copy_from_slice(&self.len.to_le_bytes());
        out[4..8].copy_from_slice(&self.first.to_le_bytes());
        out[8..10].copy_from_slice(&self.gaps.to_le_bytes());
        out[10..12].copy_from_slice(&self.waiting.to_le_bytes());
        let values = out[Self::HEAD..].as_chunks_mut().0.iter_mut();
        for (to, value) in values.zip(self.frames.as_flattened()) {
            *to = value.to_le_bytes();
        }
        out
    }

    /// None if this is another answer.
    pub fn from_bytes(bytes: &[u8; PART]) -> Option<Self> {
        let [s, layout, l0, l1, a, b, c, d, g0, g1, w0, w1, values @ ..] = bytes;
        let len = u16::from_le_bytes([*l0, *l1]);
        if [*s, *layout] != Self::START || len as usize > Self::MOST {
            return None;
        }
        let mut frames = [[0; CHANNELS]; Self::MOST];
        for (to, &two) in frames.as_flattened_mut().iter_mut().zip(values.as_chunks().0) {
            *to = i16::from_le_bytes(two);
        }
        Some(Self {
            first: u32::from_le_bytes([*a, *b, *c, *d]),
            gaps: u16::from_le_bytes([*g0, *g1]),
            waiting: u16::from_le_bytes([*w0, *w1]),
            len,
            frames,
        })
    }
}

const _: () = assert!(24 + 2 * Setting::ALL.len() <= Settings::DEVICE);
