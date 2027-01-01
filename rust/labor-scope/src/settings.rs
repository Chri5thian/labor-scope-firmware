//! The names and values of the Scope's settings, as people write them: `time=5`, `range2=500mV`.

pub use scope_protocol::{Device, Picture, STATES, Screen, Setting, Settings};

use std::collections::BTreeMap;

use crate::trace::{CHANNELS, Input, RANGES, Setup};

enum Values {
    /// One of these, by number.
    Words(&'static [&'static str]),
    /// One of these, with the number that the Scope has for it.
    Choices(&'static [(&'static str, i16)]),
    /// A whole number, which counts from 1 for channels.
    Number {
        from: i16,
        unit: &'static str,
    },
    Volts,
}

const RANGE: Values = Values::Words(&["5V", "4V", "3V", "2V", "1V", "500mV", "200mV", "100mV"]);
const RUN: Values = Values::Words(&["stopped", "running"]);
const CHANNEL: Values = Values::Words(&["1", "2", "3"]);
const GRID: Values = Values::Words(&["off", "cross", "dots", "on"]);
const SCALE: Values = Values::Words(&["linear", "log"]);
const IDLE: Values =
    Values::Words(&["off", "10s", "30s", "1m", "2m", "5m", "10m", "15m", "20m", "25m", "30m"]);
const SCREENS: &[(&str, i16)] = &[
    ("scope", Screen::Scope as i16),
    ("lissajous", Screen::Lissajous as i16),
    ("spectrum", Screen::Spectrum as i16),
    ("voltmeter", Screen::Voltmeter as i16),
    ("tuner", Screen::Tuner as i16),
    ("state", Screen::State as i16),
    ("settings", Screen::Settings as i16),
    ("menu", Screen::Menu as i16),
];
/// The computer cannot open these.
const OTHER_SCREENS: [(&str, i16); 4] = [
    ("welcome", Screen::Welcome as i16),
    ("calibration", Screen::Calibration as i16),
    ("screensaver", Screen::ScreenSaver as i16),
    ("factory", Screen::Factory as i16),
];

/// All settings by name. Those of a channel have its number behind it.
const NAMES: [(&str, Setting, Values); 42] = [
    ("run", Setting::Run, Values::Words(&["stopped", "running"])),
    ("time", Setting::Time, Values::Number { from: 0, unit: "ms" }),
    ("width", Setting::Width, Values::Number { from: 0, unit: "" }),
    ("channel", Setting::Channel, Values::Words(&["1", "2", "3"])),
    ("show", Setting::Show, Values::Words(&["one", "1+2", "1+3", "2+3"])),
    ("mode", Setting::Mode, Values::Words(&["auto", "normal", "single"])),
    ("edge", Setting::Edge, Values::Words(&["rising", "falling", "both"])),
    ("level", Setting::Level, Values::Volts),
    ("source", Setting::Source, Values::Words(&["1", "2", "3"])),
    ("position", Setting::Position, Values::Number { from: 0, unit: "" }),
    ("scroll", Setting::Scroll, Values::Number { from: -256, unit: "" }),
    ("grid", Setting::Grid, Values::Words(&["off", "cross", "dots", "on"])),
    ("measure", Setting::Measure, Values::Words(&["vmin", "vmax", "vavg", "vpp", "vrms"])),
    ("range", Setting::Range(0), RANGE),
    ("offset", Setting::Offset(0), Values::Volts),
    ("coupling", Setting::Coupling(0), Values::Words(&["dc", "ac"])),
    ("screen", Setting::Screen, Values::Choices(SCREENS)),
    ("lissajous-run", Setting::LissajousRun, RUN),
    ("lissajous-time", Setting::LissajousTime, Values::Number { from: 0, unit: "ms" }),
    ("lissajous-channel", Setting::LissajousChannel, CHANNEL),
    ("lissajous-axes", Setting::LissajousAxes, Values::Words(&["1+2", "1+3", "2+3"])),
    ("lissajous-draw", Setting::LissajousDraw, Values::Words(&["dots", "lines"])),
    ("lissajous-grid", Setting::LissajousGrid, GRID),
    ("lissajous-range", Setting::LissajousRange(0), RANGE),
    ("lissajous-offset", Setting::LissajousOffset(0), Values::Volts),
    ("spectrum-run", Setting::SpectrumRun, RUN),
    ("spectrum-channel", Setting::SpectrumChannel, CHANNEL),
    ("spectrum-scale", Setting::SpectrumScale, SCALE),
    ("spectrum-top", Setting::SpectrumTop, Values::Number { from: 1, unit: "v" }),
    ("spectrum-frequency", Setting::SpectrumFrequency, SCALE),
    (
        "spectrum-max",
        Setting::SpectrumMax,
        Values::Choices(&[
            ("1500Hz", 1500),
            ("3000Hz", 3000),
            ("6000Hz", 6000),
            ("12000Hz", 12_000),
            ("24000Hz", 24_000),
        ]),
    ),
    (
        "spectrum-block",
        Setting::SpectrumBlock,
        Values::Choices(&[
            ("256", 256),
            ("512", 512),
            ("1024", 1024),
            ("2048", 2048),
            ("4096", 4096),
        ]),
    ),
    ("spectrum-grid", Setting::SpectrumGrid, Values::Words(&["off", "on"])),
    ("spectrum-cursor", Setting::SpectrumCursor, Values::Number { from: 0, unit: "" }),
    ("voltmeter-channel", Setting::VoltmeterChannel, CHANNEL),
    ("voltmeter-mode", Setting::VoltmeterMode, Values::Words(&["mean", "rms"])),
    ("tuner-channel", Setting::TunerChannel, CHANNEL),
    ("brightness", Setting::Brightness, Values::Number { from: 0, unit: "%" }),
    ("dim", Setting::Dim, IDLE),
    ("screensaver", Setting::ScreenSaver, IDLE),
    ("fine-time", Setting::FineTime, Values::Words(&["off", "on"])),
    (
        "trigger-off",
        Setting::NoTrigger,
        Values::Words(&["100ms", "200ms", "500ms", "1s", "2s", "never"]),
    ),
];

/// Names and values for people, by screen. Those that end in 1, 2 or 3 also work without that
/// number, for all three channels.
pub const HELP: [(&str, &str); 7] = [
    (
        "Scope screen",
        "run=running|stopped, time=1..2000 (ms), width=128|256|512, channel=1|2|3, \
         show=one|1+2|1+3|2+3, mode=auto|normal|single, edge=rising|falling|both, level=-20..20 (V), \
         source=1|2|3, position=0..512 (columns before the trigger), scroll=-192..192 (columns), \
         grid=off|cross|dots|on, measure=vmin|vmax|vavg|vpp|vrms, \
         range1=5V|4V|3V|2V|1V|500mV|200mV|100mV, offset1=-20..20 (V)",
    ),
    ("All screens but the voltmeter", "coupling1=dc|ac"),
    ("What the Scope shows", "screen=scope|lissajous|spectrum|voltmeter|tuner|state|settings|menu"),
    (
        "Lissajous",
        "lissajous-run=running|stopped, lissajous-time=10..8000 (ms), lissajous-channel=1|2|3, \
         lissajous-axes=1+2|1+3|2+3, lissajous-draw=dots|lines, lissajous-grid=off|cross|dots|on, \
         lissajous-range1=5V|4V|3V|2V|1V|500mV|200mV|100mV, lissajous-offset1=-20..20 (V)",
    ),
    (
        "Spectrum",
        "spectrum-run=running|stopped, spectrum-channel=1|2|3, spectrum-scale=linear|log, \
         spectrum-top=1..10 (V), spectrum-frequency=linear|log, \
         spectrum-max=1500Hz|3000Hz|6000Hz|12000Hz|24000Hz, spectrum-block=256|512|1024|2048|4096, \
         spectrum-grid=off|on, spectrum-cursor=0..127 (columns)",
    ),
    (
        "Voltmeter and tuner",
        "voltmeter-channel=1|2|3, voltmeter-mode=mean|rms, tuner-channel=1|2|3",
    ),
    (
        "Settings",
        "brightness=0..100 (%), dim=off|10s|30s|1m|2m|5m|10m|15m|20m|25m|30m, \
         screensaver=off|10s|30s|1m|2m|5m|10m|15m|20m|25m|30m, fine-time=off|on, \
         trigger-off=100ms|200ms|500ms|1s|2s|never",
    ),
];

/// [`HELP`] in one text.
pub fn help() -> String {
    let parts: Vec<_> = HELP.iter().map(|(title, names)| format!("{title}: {names}")).collect();
    format!(
        "{}. Names that end in 1 also exist with 2 and 3, and without a number for all three \
        channels",
        parts.join(". ")
    )
}

/// The entry of a setting, and its channel if it has one.
fn entry(setting: Setting) -> (&'static (&'static str, Setting, Values), Option<u8>) {
    let (first, channel) = match setting {
        Setting::Range(ch) => (Setting::Range(0), Some(ch)),
        Setting::Offset(ch) => (Setting::Offset(0), Some(ch)),
        Setting::Coupling(ch) => (Setting::Coupling(0), Some(ch)),
        Setting::LissajousRange(ch) => (Setting::LissajousRange(0), Some(ch)),
        Setting::LissajousOffset(ch) => (Setting::LissajousOffset(0), Some(ch)),
        other => (other, None),
    };
    let entry = NAMES.iter().find(|(_, setting, _)| *setting == first);
    (entry.expect("all settings have a name"), channel)
}

pub fn name(setting: Setting) -> String {
    let ((name, ..), channel) = entry(setting);
    channel.map_or_else(|| (*name).to_owned(), |ch| format!("{name}{}", ch + 1))
}

/// The value as [`parse`] takes it.
pub fn text(setting: Setting, value: i16) -> String {
    match &entry(setting).0.2 {
        Values::Words(words) => {
            let word = usize::try_from(value).ok().and_then(|i| words.get(i));
            word.map_or_else(|| format!("? ({value})"), |word| (*word).to_owned())
        }
        Values::Choices(choices) => {
            let all =
                choices.iter().chain(OTHER_SCREENS.iter().filter(|_| setting == Setting::Screen));
            let found = all.into_iter().find(|(_, number)| *number == value);
            found.map_or_else(|| format!("? ({value})"), |(name, _)| (*name).to_owned())
        }
        Values::Number { unit: "v", .. } => format!("{value}V"),
        Values::Number { unit, .. } => format!("{value}{unit}"),
        Values::Volts => format!("{}V", value as f32 / 1000.0),
    }
}

/// All settings with their name and value, as far as the Scope knows them.
pub fn all(settings: &Settings) -> impl Iterator<Item = (String, String)> {
    let known = |setting: &Setting| settings.is_complete() || !needs_complete(*setting);
    Setting::ALL
        .into_iter()
        .filter(known)
        .map(|setting| (name(setting), text(setting, settings.get(setting))))
}

/// Whether the first version 2 does not have this setting, see [`Settings::is_complete`].
pub fn needs_complete(setting: Setting) -> bool {
    let first = Setting::ALL.iter().position(|&s| s == Setting::Screen);
    Setting::ALL.iter().position(|&s| s == setting) >= first
}

/// The same for JSON.
pub fn map(settings: &Settings) -> BTreeMap<String, String> {
    all(settings).collect()
}

/// A change such as `time=5`. One without the number of a channel is for all three.
pub fn parse(change: &str) -> Result<Vec<(Setting, i16)>, String> {
    let (name, value) =
        change.split_once('=').ok_or_else(|| format!("{change}: write it as name=value"))?;
    let (name, value) = (name.trim().to_ascii_lowercase(), value.trim());
    let wanted: Vec<_> = Setting::ALL
        .into_iter()
        .filter(|&setting| {
            let ((plain, ..), channel) = entry(setting);
            self::name(setting) == name || channel.is_some() && *plain == name
        })
        .collect();
    let Some(&first) = wanted.first() else {
        return Err(format!("{name}: unknown. The settings: {}", help()));
    };
    let number = number(&entry(first).0.2, value).map_err(|e| format!("{name}: {e}"))?;
    Ok(wanted.into_iter().map(|setting| (setting, number)).collect())
}

fn number(values: &Values, text: &str) -> Result<i16, String> {
    match values {
        Values::Words(words) => {
            let same = |word: &&str| {
                // "0.5" is the same as "500mV".
                let volts = volts(word).filter(|_| word.ends_with('V'));
                word.eq_ignore_ascii_case(text) || volts.is_some() && volts == self::volts(text)
            };
            let found = words.iter().position(same);
            found.map(|i| i as i16).ok_or_else(|| format!("choose from {}", words.join(", ")))
        }
        Values::Choices(choices) => {
            // "1500" is the same as "1500Hz".
            let same = |name: &str| {
                name.eq_ignore_ascii_case(text)
                    || name.strip_suffix("Hz").is_some_and(|number| number == text)
            };
            let found = choices.iter().find(|(name, _)| same(name)).map(|(_, number)| *number);
            found.ok_or_else(|| {
                let names: Vec<_> = choices.iter().map(|(name, _)| *name).collect();
                format!("choose from {}", names.join(", "))
            })
        }
        Values::Number { from, unit } => {
            let lower = text.to_ascii_lowercase();
            let (plain, scale) = match lower.strip_suffix(unit).unwrap_or(&lower) {
                plain if *unit == "ms" && plain.ends_with('s') => (&plain[..plain.len() - 1], 1000),
                plain => (plain, 1),
            };
            let value = plain.trim().parse::<i32>().ok().and_then(|v| v.checked_mul(scale));
            let value = value.ok_or_else(|| format!("{text} is not a whole number"))?;
            i16::try_from(value)
                .ok()
                .filter(|value| value >= from)
                .ok_or_else(|| format!("{text} is out of range"))
        }
        Values::Volts => volts(text)
            .filter(|mv| mv.abs() <= 20_000.0)
            .map(|mv| mv as i16)
            .ok_or_else(|| "give volts from -20 to 20".to_owned()),
    }
}

/// Whole millivolts of "5V", "500mV" or a plain number of volts.
fn volts(text: &str) -> Option<f32> {
    let text = text.trim().to_ascii_lowercase();
    let (number, scale) = match text.strip_suffix("mv") {
        Some(number) => (number, 1.0),
        None => (text.strip_suffix('v').unwrap_or(&text), 1000.0),
    };
    number.trim().parse::<f32>().ok().map(|v| (v * scale).round())
}

/// Puts changes in an order in which none undoes another: a new width moves the position, a new
/// channel can move the source, a new mode can start a Scope that is stopped, and fine time changes
/// the time.
pub fn sorted(changes: &[(Setting, i16)]) -> Vec<(Setting, i16)> {
    let mut changes = changes.to_vec();
    changes.sort_by_key(|(setting, _)| match setting {
        Setting::Width | Setting::FineTime => 0,
        Setting::Show => 1,
        Setting::Channel => 2,
        Setting::Run => 4,
        _ => 3,
    });
    changes
}

fn input(range: i16, offset: i16) -> Input {
    let range = usize::try_from(range).ok().and_then(|i| RANGES.get(i));
    Input { range: *range.unwrap_or(&RANGES[0]), offset: offset as f32 / 1000.0 }
}

impl From<&Picture> for Setup {
    fn from(picture: &Picture) -> Self {
        Self {
            inputs: std::array::from_fn(|ch| input(picture.ranges[ch], picture.offsets[ch])),
            time_ms: picture.time.max(1) as u16,
            width: (picture.width.max(1) as usize).min(crate::trace::COLUMNS),
        }
    }
}

/// How the next picture will be.
impl From<&Settings> for Setup {
    fn from(settings: &Settings) -> Self {
        let per_channel = |setting: fn(u8) -> Setting| {
            std::array::from_fn::<_, CHANNELS, _>(|ch| settings.get(setting(ch as u8)))
        };
        Self::from(&Picture {
            count: 0,
            time: settings.get(Setting::Time),
            width: settings.get(Setting::Width),
            ranges: per_channel(Setting::Range),
            offsets: per_channel(Setting::Offset),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_values() {
        let one = |change: &str| {
            let parsed = parse(change).unwrap();
            assert_eq!(parsed.len(), 1, "{change}");
            parsed[0]
        };
        assert_eq!(one("time=5"), (Setting::Time, 5));
        assert_eq!(one(" Time = 50 ms"), (Setting::Time, 50));
        assert_eq!(one("time=2s"), (Setting::Time, 2000));
        assert_eq!(one("range2=500mV"), (Setting::Range(1), 5));
        assert_eq!(one("range3=0.2"), (Setting::Range(2), 6));
        assert_eq!(one("offset1=-1.2"), (Setting::Offset(0), -1200));
        assert_eq!(one("level=300mV"), (Setting::Level, 300));
        assert_eq!(one("show=1+3"), (Setting::Show, 2));
        assert_eq!(one("source=3"), (Setting::Source, 2));
        assert_eq!(one("scroll=-20"), (Setting::Scroll, -20));
        assert_eq!(one("run=STOPPED"), (Setting::Run, 0));
        assert_eq!(one("screen=Tuner"), (Setting::Screen, 6));
        assert_eq!(one("lissajous-time=1s"), (Setting::LissajousTime, 1000));
        assert_eq!(one("lissajous-range2=0.5"), (Setting::LissajousRange(1), 5));
        assert_eq!(one("spectrum-max=1500"), (Setting::SpectrumMax, 1500));
        assert_eq!(one("spectrum-top=3V"), (Setting::SpectrumTop, 3));
        assert_eq!(one("brightness=70 %"), (Setting::Brightness, 70));
        assert_eq!(one("trigger-off=never"), (Setting::NoTrigger, 5));
        let all = [0, 1, 2].map(|ch| (Setting::Coupling(ch), 1));
        assert_eq!(parse("coupling=ac").unwrap(), all);
        for wrong in [
            "time",
            "time=",
            "time=x",
            "time=-1",
            "time=99s",
            "time=999999999s",
            "range=7V",
            "range4=5V",
            "level=21",
            "level=NaN",
            "level=inf",
            "channel=0",
            "nothing=1",
            "screen=calibration",
            "spectrum-max=5000",
            "spectrum-top=0",
            "dim=7s",
            "=5",
        ] {
            assert!(parse(wrong).is_err(), "{wrong}");
        }
    }

    /// What is shown can be given back, for every setting, and the help names it.
    #[test]
    fn what_is_shown_can_be_set() {
        let help = help();
        for setting in Setting::ALL {
            let values = (-300..=24_000).filter(|&value| {
                let change = format!("{}={}", name(setting), text(setting, value));
                let parsed = parse(&change);
                assert!(parsed.as_ref().map_or(true, |p| *p == [(setting, value)]), "{change}");
                parsed.is_ok()
            });
            assert!(values.count() > 1, "{setting:?}");
            let (entry, channel) = entry(setting);
            let named = format!("{}{}=", entry.0, if channel.is_some() { "1" } else { "" });
            assert!(help.contains(&format!(" {named}")), "{named}");
        }
        assert_eq!(text(Setting::Screen, Screen::ScreenSaver as i16), "screensaver");
    }
}
