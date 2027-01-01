//! The names and values of the Scope's settings, as people write them: `time=5`, `range2=500mV`.

pub use scope_protocol::{Picture, Setting, Settings};

use std::collections::BTreeMap;

use crate::trace::{CHANNELS, Input, RANGES, Setup};

enum Values {
    /// One of these, by number.
    Words(&'static [&'static str]),
    /// A whole number, which counts from 1 for channels.
    Number {
        from: i16,
        unit: &'static str,
    },
    Volts,
}

/// All settings by name. Those of a channel have its number behind it.
const NAMES: [(&str, Setting, Values); 16] = [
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
    (
        "range",
        Setting::Range(0),
        Values::Words(&["5V", "4V", "3V", "2V", "1V", "500mV", "200mV", "100mV"]),
    ),
    ("offset", Setting::Offset(0), Values::Volts),
    ("coupling", Setting::Coupling(0), Values::Words(&["dc", "ac"])),
];

/// For the help of the command line and the MCP server.
pub const HELP: &str = "run=running|stopped, time=1..2000 (ms), width=128|256|512, channel=1|2|3, \
    show=one|1+2|1+3|2+3, mode=auto|normal|single, edge=rising|falling|both, level=-20..20 (V), \
    source=1|2|3, position=0..512 (columns before the trigger), scroll=-256..256 (columns), \
    grid=off|cross|dots|on, measure=vmin|vmax|vavg|vpp|vrms, and per channel, as in range2, or \
    without a number for all three: range=5V|4V|3V|2V|1V|500mV|200mV|100mV, offset=-20..20 (V), \
    coupling=dc|ac";

/// The entry of a setting, and its channel if it has one.
fn entry(setting: Setting) -> (&'static (&'static str, Setting, Values), Option<u8>) {
    let (first, channel) = match setting {
        Setting::Range(ch) => (Setting::Range(0), Some(ch)),
        Setting::Offset(ch) => (Setting::Offset(0), Some(ch)),
        Setting::Coupling(ch) => (Setting::Coupling(0), Some(ch)),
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
            word.map_or_else(|| value.to_string(), |word| (*word).to_owned())
        }
        Values::Number { unit, .. } => format!("{value}{unit}"),
        Values::Volts => format!("{}V", value as f32 / 1000.0),
    }
}

/// All settings with their name and value.
pub fn all(settings: &Settings) -> impl Iterator<Item = (String, String)> {
    Setting::ALL.into_iter().map(|setting| (name(setting), text(setting, settings.get(setting))))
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
        return Err(format!("{name}: unknown. The settings: {HELP}"));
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
        Values::Number { from, unit } => {
            let lower = text.to_ascii_lowercase();
            let (plain, scale) = match lower.strip_suffix(unit).unwrap_or(&lower) {
                // Only the time has a unit.
                plain if !unit.is_empty() && plain.ends_with('s') => {
                    (&plain[..plain.len() - 1], 1000)
                }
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
/// channel can move the source, and a new mode can start a Scope that is stopped.
pub fn sorted(changes: &[(Setting, i16)]) -> Vec<(Setting, i16)> {
    let mut changes = changes.to_vec();
    changes.sort_by_key(|(setting, _)| match setting {
        Setting::Width => 0,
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
            "=5",
        ] {
            assert!(parse(wrong).is_err(), "{wrong}");
        }
    }

    /// What is shown can be given back, for every setting.
    #[test]
    fn what_is_shown_can_be_set() {
        for setting in Setting::ALL {
            for value in [0, 1, 2] {
                let change = format!("{}={}", name(setting), text(setting, value));
                let known = !text(setting, value).is_empty()
                    && !(matches!(setting, Setting::Run | Setting::Coupling(_)) && value == 2);
                if known {
                    assert_eq!(parse(&change), Ok(vec![(setting, value)]), "{change}");
                }
            }
        }
    }
}
