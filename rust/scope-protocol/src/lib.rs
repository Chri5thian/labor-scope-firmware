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
}

impl Request {
    pub fn to_bytes(self) -> [u8; 8] {
        let (command, value) = match self {
            Self::FirstPart => (1, 0),
            Self::NextPart => (2, 0),
            Self::Settings => (3, 0),
            Self::Record => (4, 0),
            Self::Samples => (5, 0),
            Self::StopRecording => (6, 0),
            Self::Hold => (7, 0),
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
        Some(match u16::from_le_bytes([g, h]) {
            1 => Self::FirstPart,
            2 => Self::NextPart,
            3 => Self::Settings,
            4 => Self::Record,
            5 => Self::Samples,
            6 => Self::StopRecording,
            7 => Self::Hold,
            command => {
                let number = command.checked_sub(CHANGE)? as usize;
                Self::Change(*Setting::ALL.get(number)?, i16::from_le_bytes([e, f]))
            }
        })
    }
}

/// A setting of the scope screen. Each has one number as its value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
}

impl Setting {
    pub const ALL: [Self; 22] = [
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
    ];

    fn number(self) -> usize {
        // INFALLIBLE: all settings are in the list, and no channel is past the last one.
        Self::ALL.iter().position(|&setting| setting == self).unwrap()
    }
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
}

impl Settings {
    /// Start of the answer. The last byte is for its layout.
    const START: [u8; 4] = *b"LS5\x01";
    /// Its end, so that it cannot be a picture of the original firmware by chance.
    const END: [u8; 4] = *b"5SL\x01";

    pub fn new(value: impl FnMut(Setting) -> i16, picture: Picture) -> Self {
        Self { values: Setting::ALL.map(value), picture }
    }

    pub fn get(&self, setting: Setting) -> i16 {
        self.values[setting.number()]
    }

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
            Self { values: Setting::ALL.map(|_| next()), picture }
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
