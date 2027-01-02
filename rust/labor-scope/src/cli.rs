//! The command line. Without a command it opens the window.

use std::{
    fs::File,
    io::{self, BufWriter, Write},
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use clap::{
    Args, CommandFactory, Parser, Subcommand,
    builder::styling::{Ansi256Color, Style, Styles},
};
use indicatif::{ProgressBar, ProgressStyle};
use rmcp::schemars::{self, JsonSchema};
use scope_meters::lissajous::{AXES, points_for};
use serde::Serialize;

use crate::{
    link::{Source, find},
    mcp,
    meters::{Amplitudes, Level, Meters, Note, decibel},
    record::{Recorded, Taped, clipped, record, save, tape},
    settings::{self, STATES, Setting},
    trace::{CHANNELS, COLUMNS, Input, Measured, RANGES, SAMPLE_RATE, Setup, Trace, WIDTHS},
    tui,
};

// The colours of the live view, out of the 256 that every terminal has. All output goes through
// `anstream`, which leaves them out of files and pipes.
const ORANGE: Style = Ansi256Color(214).on_default();
pub const RED: Style = Ansi256Color(203).on_default();
const FAINT: Style = Ansi256Color(248).on_default();
/// Channel 1 is as all other text, since white does not show in a light terminal.
const COLORS: [Style; CHANNELS] = [Style::new(), ORANGE, RED];

const STYLES: Styles = Styles::styled()
    .header(ORANGE.bold())
    .usage(ORANGE.bold())
    .literal(Style::new().bold())
    .placeholder(FAINT)
    .error(RED.bold())
    .valid(ORANGE)
    .invalid(RED);

/// Of the help, in columns. Longer lines are hard to read.
const WIDTH: usize = 100;

const EXAMPLES: &str = "\
Examples:
  labor-scope watch                         See the channels live
  labor-scope measure                       Measure every channel
  labor-scope set time=5 range2=500mV       Change the Scope
  labor-scope record take.wav --seconds 10  Record every sample
  labor-scope record --help                 All about one command
  labor-scope man                           All about every command";

/// Shows and records the three channels of a Labor Scope.
///
#[cfg_attr(feature = "window", doc = "Without a command this opens the window.")]
/// Everything works on every screen of the Scope. Only the original firmware needs its scope screen
/// open to make a new picture.
#[derive(Debug, Parser)]
#[command(name = "labor-scope", version, styles = STYLES, max_term_width = WIDTH, after_help = EXAMPLES)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
    #[command(flatten)]
    connection: Connection,
    #[command(flatten)]
    settings: Settings,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Open the window
    #[cfg(feature = "window")]
    Window {
        /// Where the window saves pictures and recordings [default: Documents/Labor Scope]
        #[arg(long)]
        folder: Option<PathBuf>,
    },
    /// Show the channels live in the terminal
    Watch {
        /// Where the key r saves recordings [default: the current folder]
        #[arg(long)]
        folder: Option<PathBuf>,
    },
    /// List the connected Scopes
    List,
    /// Show all settings of the Scope, its firmware and its saved states
    Settings {
        /// Print only the settings, as JSON, for scripts
        #[arg(long)]
        json: bool,
    },
    /// Change settings of the Scope, such as: set time=5 range2=500mV
    #[command(after_help = names_and_values())]
    Set {
        /// One or more of those below
        #[arg(required = true, value_name = "NAME=VALUE", value_parser = settings::parse)]
        changes: Vec<Change>,
    },
    /// Show which screen the Scope has open, or open another one
    Screen {
        /// scope, lissajous, spectrum, voltmeter, tuner, state, settings or menu
        #[arg(value_parser = screen)]
        name: Option<Change>,
    },
    /// Save the settings of the measuring screens in one of the 8 states, or load them
    #[command(subcommand)]
    State(State),
    /// Measure the current picture
    Measure {
        /// Print JSON, for scripts
        #[arg(long)]
        json: bool,
    },
    /// Show the strongest frequencies of each channel
    ///
    /// A larger spectrum-block keeps frequencies apart that are close to each other. For the exact
    /// pitch of one tone use tuner.
    Spectrum {
        /// Print JSON, for scripts, with all amplitudes
        #[arg(long)]
        json: bool,
    },
    /// Show the mean and RMS voltage of each channel, with the lowest and highest
    Voltmeter {
        /// How long to look for the lowest and highest. Ctrl+C stops earlier
        #[arg(short, long, default_value = "1", value_parser = seconds)]
        seconds: f64,
        /// Print JSON, for scripts
        #[arg(long)]
        json: bool,
    },
    /// Show the note of each channel
    ///
    /// A wave must go below -1 V and above 0 V. If it does not, try: set coupling=ac
    Tuner {
        /// Print JSON, for scripts
        #[arg(long)]
        json: bool,
    },
    /// Save the points of the Lissajous figure as .csv, from old to new
    ///
    /// In volts at the inputs: first the channel that goes right, then the one that goes up. The
    /// settings lissajous-axes and lissajous-time say which channels and how long.
    Lissajous {
        /// Where to save it, such as figure.csv
        file: PathBuf,
        /// Replace the file if it exists
        #[arg(long)]
        overwrite: bool,
    },
    /// Save the current picture as .csv or .wav
    Save {
        /// Where to save it. The end of the name says how: .csv or .wav
        file: PathBuf,
        /// Replace the file if it exists
        #[arg(long)]
        overwrite: bool,
    },
    /// Record all channels to a .wav or .csv file, until Ctrl+C
    ///
    /// Every sample, 48048 a second. With the original firmware: every new picture, to .csv only.
    Record {
        /// Where to save it. The end of the name says how: .wav or .csv
        file: PathBuf,
        /// Stop after this time
        #[arg(short, long, value_parser = seconds)]
        seconds: Option<f64>,
        /// Replace the file if it exists
        #[arg(long)]
        overwrite: bool,
    },
    /// Run as an MCP server on standard input and output, for an AI assistant
    Mcp,
    /// Show the manual: the help of every command
    Man {
        /// As a page for the man command of Linux and macOS
        #[arg(long)]
        roff: bool,
    },
}

#[derive(Debug, Subcommand)]
enum State {
    /// Show which states are filled
    List,
    /// Take the settings from a state
    Load {
        /// 1 to 8
        number: u8,
    },
    /// Save the settings in a state
    Save {
        /// 1 to 8
        number: u8,
        /// Replace what is in it
        #[arg(long)]
        overwrite: bool,
    },
}

/// One argument can change all three channels.
type Change = Vec<(Setting, i16)>;

#[derive(Clone, Debug, Args)]
#[command(next_help_heading = "Connection")]
pub struct Connection {
    /// Serial port of the Scope, if more than one is connected
    #[arg(long, global = true, conflicts_with = "demo")]
    port: Option<String>,
    /// Use made-up signals instead of a Scope
    #[arg(long, global = true)]
    demo: bool,
}

impl Connection {
    #[cfg(all(test, feature = "window"))]
    pub fn demo() -> Self {
        Self { port: None, demo: true }
    }

    /// For as long as the program likes: others can use the Scope through it.
    pub fn open(&self) -> io::Result<Source> {
        if self.demo { Ok(Source::demo()) } else { Source::open(self.port.as_deref()) }
    }

    /// For so many seconds: a short time keeps the others waiting, but not a long one.
    pub fn open_for(&self, seconds: f64) -> io::Result<Source> {
        if seconds > 1.0 { self.open() } else { self.open_briefly() }
    }

    /// For one answer. Others wait for it, as they would lose the Scope right after.
    pub fn open_briefly(&self) -> io::Result<Source> {
        if self.demo { Ok(Source::demo()) } else { Source::open_briefly(self.port.as_deref()) }
    }
}

/// The original firmware does not send these. If it is stopped: as they were when it stopped.
#[derive(Clone, Debug, Args)]
#[command(next_help_heading = "What the original firmware is set to. Version 2 says it itself")]
struct Settings {
    /// Range: 5V, 4V, 3V, 2V, 1V, 500mV, 200mV or 100mV. One, or one per channel: 5V,1V,1V
    #[arg(long, global = true, value_delimiter = ',', default_value = "5V", value_parser = range)]
    range: Vec<f32>,
    /// Offset in volts. One, or one per channel
    #[arg(long, global = true, value_delimiter = ',', default_value = "0", allow_hyphen_values = true, value_parser = offset)]
    offset: Vec<f32>,
    /// Time in milliseconds
    #[arg(long, global = true, default_value_t = 1, value_parser = clap::value_parser!(u16).range(1..=2000))]
    time: u16,
    /// Scope width in columns: 128, 256 or 512. Set by itself if the Scope uses fewer
    #[arg(long, global = true, default_value_t = COLUMNS, value_parser = width)]
    width: usize,
}

impl Settings {
    fn setup(&self) -> io::Result<Setup> {
        let (range, offset) = (per_channel(&self.range)?, per_channel(&self.offset)?);
        Ok(Setup {
            inputs: std::array::from_fn(|ch| Input { range: range[ch], offset: offset[ch] }),
            time_ms: self.time,
            width: self.width,
        })
    }
}

/// One value counts for all channels.
pub fn per_channel(values: &[f32]) -> io::Result<[f32; CHANNELS]> {
    match *values {
        [one] => Ok([one; CHANNELS]),
        [a, b, c] => Ok([a, b, c]),
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Give one value, or three: one for each channel.",
        )),
    }
}

/// "5V", "500mV" or a plain number of volts.
pub fn range(text: &str) -> Result<f32, String> {
    let text = text.trim().to_ascii_lowercase();
    let (number, scale) = match text.strip_suffix("mv") {
        Some(number) => (number, 1000.0),
        None => (text.strip_suffix('v').unwrap_or(&text), 1.0),
    };
    let volts = number.trim().parse::<f32>().map_err(|_| "not a voltage".to_owned())? / scale;
    let known = RANGES.into_iter().find(|r| (r - volts).abs() < 1e-4);
    known.ok_or_else(|| "the Scope has 5V, 4V, 3V, 2V, 1V, 500mV, 200mV and 100mV".to_owned())
}

pub fn offset(text: &str) -> Result<f32, String> {
    let volts = text.trim().parse::<f32>().map_err(|_| "not a number".to_owned())?;
    let fits = (-20.0..=20.0).contains(&volts);
    fits.then_some(volts).ok_or_else(|| "the Scope goes from -20 to 20".to_owned())
}

pub fn width(text: &str) -> Result<usize, String> {
    let columns = text.parse().map_err(|_| "not a number".to_owned())?;
    let fits = WIDTHS.contains(&columns);
    fits.then_some(columns).ok_or_else(|| "the Scope has 128, 256 and 512".to_owned())
}

fn screen(name: &str) -> Result<Change, String> {
    settings::parse(&format!("screen={name}"))
}

fn seconds(text: &str) -> Result<f64, String> {
    let seconds = text.parse::<f64>().map_err(|_| "not a number".to_owned())?;
    let fits = seconds > 0.0 && seconds <= 86_400.0;
    fits.then_some(seconds).ok_or_else(|| "more than 0 and at most 86400 (a day)".to_owned())
}

pub fn run() -> io::Result<()> {
    let Cli { command, connection, settings } = Cli::parse();
    let setup = settings.setup()?;
    let Some(command) = command else {
        #[cfg(feature = "window")]
        return crate::window::run(connection, setup, None);
        #[cfg(not(feature = "window"))]
        return Err(io::Error::other(
            "This version has no window. See the commands with: labor-scope --help",
        ));
    };
    match command {
        #[cfg(feature = "window")]
        Command::Window { folder } => crate::window::run(connection, setup, folder),
        Command::Watch { folder } => tui::run(connection, setup, folder.unwrap_or_default()),
        Command::List => {
            let found = find()?;
            for port in &found {
                writeln!(io::stdout(), "{port}")?;
            }
            if found.is_empty() {
                anstream::eprintln!("{ORANGE}No Labor Scope found.{ORANGE:#}");
            }
            Ok(())
        }
        Command::Man { roff } => writeln!(io::stdout(), "{}", manual(roff).trim_end()),
        Command::Settings { json } => {
            let settings = connection.open_briefly()?.settings()?.ok_or_else(original)?;
            print_settings(&settings, json)
        }
        Command::Set { changes } => set(&connection, &changes.concat()),
        Command::Screen { name: Some(change) } => set(&connection, &change),
        Command::Screen { name: None } => {
            let now = complete(&mut connection.open_briefly()?)?.get(Setting::Screen);
            writeln!(io::stdout(), "{}", settings::text(Setting::Screen, now))
        }
        Command::State(State::List) => {
            let filled = filled(&complete(&mut connection.open_briefly()?)?);
            let mut out = anstream::stdout().lock();
            (1..=STATES).try_for_each(|number| {
                let is = if filled.contains(&number) { "filled" } else { "empty" };
                writeln!(out, "{FAINT}{number}{FAINT:#} {is}")
            })
        }
        Command::State(State::Load { number }) => {
            load_state(&mut connection.open_briefly()?, number)?;
            eprintln!("Loaded state {number}");
            Ok(())
        }
        Command::State(State::Save { number, overwrite }) => {
            save_state(&mut connection.open_briefly()?, number, overwrite)?;
            eprintln!("Saved state {number}");
            Ok(())
        }
        Command::Measure { json } => {
            let trace = connection.open_briefly()?.read()?;
            let setup = setup.fitted(&trace);
            let channels: [_; CHANNELS] =
                std::array::from_fn(|ch| Measured::new(&trace, ch, &setup));
            if json {
                let json = serde_json::json!({ "torn": trace.torn, "channels": channels });
                writeln!(io::stdout(), "{json}")?;
            } else {
                print_measured(&channels)?;
                warn(one(&trace, &setup));
            }
            Ok(())
        }
        Command::Spectrum { json } => {
            let found = spectrum(&mut connection.open_briefly()?)?;
            print_found(&found, json, &["Strongest", "Second", "Third", "Fourth"], 17, |tones| {
                let tone = |i| tones.strongest.get(i);
                let text = |Tone { hertz, volts, .. }: &Tone| format!("{hertz:.1} Hz {volts:.2} V");
                (0..4).map(|i| tone(i).map_or("-".into(), text)).collect()
            })
        }
        Command::Voltmeter { seconds, json } => {
            let interrupted = interrupted();
            let stop = || interrupted.load(Ordering::Relaxed);
            let found = voltmeter(&mut connection.open_for(seconds)?, seconds, stop)?;
            let header = ["Mean", "Lowest", "Highest", "RMS", "Lowest", "Highest"];
            print_found(&found, json, &header, 10, |Levels { mean, rms }| {
                let values = [mean, rms].into_iter().flat_map(|l| [l.now, l.min, l.max]);
                values.map(|v| volts(Some(v), false, 3)).collect()
            })
        }
        Command::Tuner { json } => {
            let found = tuner(&mut connection.open_briefly()?)?;
            print_found(&found, json, &["Note", "Cents", "Frequency"], 11, |note| match note {
                Some(Note { hertz, name, cents }) => {
                    vec![name.clone(), format!("{cents:+}"), format!("{hertz:.2} Hz")]
                }
                None => vec!["-".into(); 3],
            })?;
            if !json && found.channels.iter().all(Option::is_none) {
                warning(
                    "No note. A wave must go below -1 V and above 0 V. If it does not, try: \
                     labor-scope set coupling=ac",
                );
            }
            Ok(())
        }
        Command::Lissajous { file, overwrite } => {
            let Figure { right, up, seconds, points, missing } =
                lissajous(&mut connection.open_briefly()?)?;
            let mut options = File::options();
            options.write(true).create_new(!overwrite).create(overwrite).truncate(overwrite);
            let out = options.open(&file).map_err(|e| {
                let why = match e.kind() {
                    io::ErrorKind::AlreadyExists => "it already exists".into(),
                    _ => e.to_string(),
                };
                io::Error::new(e.kind(), format!("Cannot write {}: {why}.", file.display()))
            })?;
            let mut out = BufWriter::new(out);
            writeln!(out, "right_ch{right}_v,up_ch{up}_v")?;
            points.iter().try_for_each(|[right, up]| writeln!(out, "{right},{up}"))?;
            out.flush()?;
            let count = points.len();
            eprintln!("Saved {count} points of {seconds:.3} seconds to {}", file.display());
            if missing {
                warning(MISSING);
            }
            Ok(())
        }
        Command::Save { file, overwrite } => {
            let trace = connection.open_briefly()?.read()?;
            let setup = setup.fitted(&trace);
            save(&file, &trace, &setup, overwrite)?;
            eprintln!("Saved {}", file.display());
            warn(one(&trace, &setup));
            Ok(())
        }
        Command::Record { file, seconds, overwrite } => {
            let (bar, template) = match seconds {
                Some(s) => (ProgressBar::new((s * 1000.0) as u64), "{bar:40.203/238} {msg}"),
                None => (ProgressBar::no_length(), "{spinner:.203} {elapsed} {msg}, Ctrl+C stops"),
            };
            let style = ProgressStyle::with_template(template).expect("a fixed template");
            let bar = bar.with_style(style.progress_chars("━━").tick_chars("●●"));
            let length = seconds.map_or(Duration::MAX, Duration::from_secs_f64);
            let interrupted = interrupted();
            let mut source = connection.open()?;
            if source.records()? {
                let progress = |so_far: Taped| {
                    bar.set_position(bar.elapsed().as_millis() as u64);
                    bar.set_message(format!("{:.1} s", so_far.seconds()));
                    interrupted.load(Ordering::Relaxed)
                };
                let done = tape(&file, &mut source, length, overwrite, progress);
                bar.finish_and_clear();
                let done = done?;
                eprintln!("Saved {:.1} seconds to {}", done.seconds(), file.display());
                missing(done).iter().for_each(|text| warning(text));
                return Ok(());
            }
            let progress = |so_far: Recorded| {
                bar.set_position(bar.elapsed().as_millis() as u64);
                bar.set_message(format!("{} pictures", so_far.pictures));
                interrupted.load(Ordering::Relaxed)
            };
            let done = record(&file, || source.read(), &setup, length, overwrite, progress);
            bar.finish_and_clear();
            let done = done?;
            eprintln!("Saved {} pictures to {}", done.pictures, file.display());
            warn(done);
            Ok(())
        }
        Command::Mcp => mcp::serve(connection, setup),
    }
}

fn set(connection: &Connection, changes: &[(Setting, i16)]) -> io::Result<()> {
    let settings = connection.open_briefly()?.change(changes)?;
    for (i, &(setting, wanted)) in changes.iter().enumerate() {
        // As in `range=1V range2=2V`: only the last change of a setting counts.
        if changes[i + 1..].iter().any(|(later, _)| *later == setting) {
            continue;
        }
        let (name, now) = (settings::name(setting), settings.get(setting));
        let now_text = settings::text(setting, now);
        writeln!(anstream::stdout(), "{FAINT}{name}={FAINT:#}{now_text}")?;
        if now != wanted {
            let wanted = settings::text(setting, wanted);
            warning(&format!("{name}: the Scope cannot do {wanted} now, so it took {now_text}."));
        }
    }
    Ok(())
}

fn original() -> io::Error {
    let why = "This Scope has its original firmware, which does not send its settings. Version 2 \
               does.";
    io::Error::new(io::ErrorKind::Unsupported, why)
}

/// The settings of a Scope that has those of all screens.
fn complete(source: &mut Source) -> io::Result<settings::Settings> {
    only_complete(source.settings()?)
}

fn only_complete(settings: Option<settings::Settings>) -> io::Result<settings::Settings> {
    let settings = settings.ok_or_else(original)?;
    settings.is_complete().then_some(settings).ok_or_else(|| {
        let why = "This Scope has an early version 2, which calls itself v5.0. The computer can only use \
                   its scope screen. Install the newest firmware.";
        io::Error::new(io::ErrorKind::Unsupported, why)
    })
}

/// The numbers of the states that hold something, from 1.
pub fn filled(settings: &settings::Settings) -> Vec<u8> {
    (1..=STATES).filter(|number| settings.device.states >> (number - 1) & 1 == 1).collect()
}

/// From the number of a state to its place.
fn slot(number: u8) -> io::Result<u8> {
    let slot = number.checked_sub(1).filter(|slot| *slot < STATES);
    slot.ok_or_else(|| {
        let why = format!("The Scope has states 1 to {STATES}.");
        io::Error::new(io::ErrorKind::InvalidInput, why)
    })
}

pub fn load_state(source: &mut Source, number: u8) -> io::Result<settings::Settings> {
    source.load_state(slot(number)?)
}

/// Does not replace a filled state unless `overwrite` is set.
pub fn save_state(
    source: &mut Source,
    number: u8,
    overwrite: bool,
) -> io::Result<settings::Settings> {
    let slot = slot(number)?;
    if !overwrite && filled(&complete(source)?).contains(&number) {
        let why = format!("State {number} is filled already. Choose another one, or overwrite it.");
        return Err(io::Error::new(io::ErrorKind::AlreadyExists, why));
    }
    source.save_state(slot)
}

/// What [`Meters`] found in the channels.
#[derive(Debug, Serialize, JsonSchema)]
pub struct Found<T> {
    /// One for each of the three channels.
    pub channels: Vec<T>,
    /// Some samples did not come through, so this can be less precise.
    missing: bool,
}

const MISSING: &str = "Some samples did not come through, so this can be less precise.";

/// One of the frequencies in a channel.
#[derive(Debug, Serialize, JsonSchema)]
pub struct Tone {
    hertz: f64,
    /// Height of its wave, from the middle to the top.
    volts: f64,
    /// The same as the Scope shows it: 0 dB is 1 V.
    decibel: f64,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Tones {
    /// At most 8, the strongest first. Empty if there is only noise.
    strongest: Vec<Tone>,
    /// From one of the amplitudes to the next.
    hertz_per_step: f64,
    /// Volts of every frequency, from 0 Hz on.
    // Thousands of numbers: the MCP server leaves them out.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[schemars(skip)]
    pub amplitudes: Vec<f64>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Levels {
    /// In volts: now, and the lowest and highest in this time.
    mean: Level,
    rms: Level,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Figure {
    /// The channel that goes right, 1 to 3.
    right: usize,
    /// The channel that goes up, 1 to 3.
    up: usize,
    /// How long it took to draw.
    seconds: f64,
    /// Right and up in volts at the inputs, from old to new.
    pub points: Vec<[f64; 2]>,
    /// Some samples did not come through, so the figure can have a jump.
    missing: bool,
}

/// To a tenth of a millivolt.
fn short(volts: f32) -> f64 {
    (volts as f64 * 10_000.0).round() / 10_000.0 + 0.0
}

/// Watches the samples until `enough` says so, which gets how many there are. Also says whether
/// some were missing.
fn watch(
    source: &mut Source,
    settings: &settings::Settings,
    mut enough: impl FnMut(&Meters, u64) -> bool,
) -> io::Result<(Meters, bool)> {
    let (mut meters, mut seen, mut missing) = (Meters::new(settings), 0, false);
    source.start_watching()?;
    let mut work = || {
        while !enough(&meters, seen) {
            let batch = source.samples()?;
            meters.add(&batch.frames);
            seen += batch.frames.len() as u64;
            missing |= batch.lost > 0 || batch.gap;
        }
        Ok(())
    };
    let result: io::Result<()> = work();
    source.stop_recording().ok();
    result.map(|()| (meters, missing))
}

fn found<T>((meters, missing): (Meters, bool), of: impl Fn(&Meters, usize) -> T) -> Found<T> {
    Found { channels: (0..CHANNELS).map(|ch| of(&meters, ch)).collect(), missing }
}

/// The spectrum of this moment, also if that of the Scope is stopped.
pub fn spectrum(source: &mut Source) -> io::Result<Found<Tones>> {
    let mut settings = complete(source)?;
    settings.set(Setting::SpectrumRun, 1);
    let watched = watch(source, &settings, |meters, _| meters.ready())?;
    Ok(found(watched, |meters, ch| {
        let all = meters.amplitudes(ch);
        Tones {
            strongest: strongest(all),
            hertz_per_step: all.hertz,
            amplitudes: all.volts.iter().copied().map(short).collect(),
        }
    }))
}

/// The tops that are higher than both sides of them, as [`Amplitudes::peak`] finds the highest.
fn strongest(all: &Amplitudes) -> Vec<Tone> {
    let at = |i: usize| all.volts.get(i).copied().unwrap_or(0.0);
    let higher = |&i: &usize| (i == 2 || at(i) > at(i - 1)) && at(i) >= at(i + 1);
    let mut tops: Vec<_> = (2..all.volts.len()).filter(higher).collect();
    tops.sort_by(|a, b| at(*b).total_cmp(&at(*a)));
    let tone = |top: usize| {
        let near = |i: usize| if i.abs_diff(top) < 2 { at(i) } else { 0.0 };
        let alone = Amplitudes { volts: (0..all.volts.len()).map(near).collect(), ..*all };
        let (hertz, volts) = alone.peak()?;
        Some(Tone { hertz, volts: short(volts), decibel: short(decibel(volts)) })
    };
    tops.into_iter().filter_map(tone).take(8).collect()
}

/// For so many seconds, or until `stop` says so. The Scope's voltmeter needs 0.1 for one reading.
pub fn voltmeter(
    source: &mut Source,
    seconds: f64,
    stop: impl Fn() -> bool,
) -> io::Result<Found<Levels>> {
    let settings = complete(source)?;
    let watched = watch(source, &settings, |_, seen| {
        let now = seen as f64 / SAMPLE_RATE;
        now >= 0.1 && (now >= seconds || stop())
    })?;
    Ok(found(watched, |meters, ch| Levels { mean: meters.mean(ch), rms: meters.rms(ch) }))
}

pub fn tuner(source: &mut Source) -> io::Result<Found<Option<Note>>> {
    let settings = complete(source)?;
    let watched = watch(source, &settings, |meters, seen| {
        let now = seen as f64 / SAMPLE_RATE;
        // The frequency is an average that starts at 0, and a low one needs longer.
        let steady = |ch| meters.note(ch).is_none_or(|note| now * note.hertz >= 16.0);
        now >= 1.0 && (now >= 10.0 || (0..CHANNELS).all(steady))
    })?;
    Ok(found(watched, Meters::note))
}

/// The figure of this moment, also if that of the Scope is stopped. Range and offset only matter for
/// how large the Scope draws it, so here they stay at 5 V and 0, which gives the volts themselves.
pub fn lissajous(source: &mut Source) -> io::Result<Figure> {
    let mut settings = complete(source)?;
    settings.set(Setting::LissajousRun, 1);
    for ch in 0..CHANNELS as u8 {
        settings.set(Setting::LissajousRange(ch), 0);
        settings.set(Setting::LissajousOffset(ch), 0);
    }
    let (count, span) = points_for(settings.get(Setting::LissajousTime));
    let samples = count as u64 * (span as u64 + 1);
    // AC coupling needs a moment before the average is gone.
    let settled = samples + SAMPLE_RATE as u64 / 2;
    let (meters, missing) = watch(source, &settings, |_, seen| seen >= settled)?;
    let axes = AXES[settings.get(Setting::LissajousAxes).clamp(0, 2) as usize];
    let [right, up] = axes.map(|ch| ch as usize + 1);
    let points = meters.lissajous().map(|point| point.map(short)).collect();
    Ok(Figure { right, up, seconds: samples as f64 / SAMPLE_RATE, points, missing })
}

/// What a recording does not have, in words.
pub fn missing(Taped { lost, gaps, .. }: Taped) -> Vec<String> {
    let mut missing = Vec::new();
    if lost > 0 {
        missing.push(format!(
            "{lost} samples are missing, as this computer was too busy to fetch them."
        ));
    }
    if gaps > 0 {
        missing.push(format!(
            "The Scope missed samples in {gaps} places, as it does when it saves its settings or a \
             state. The time after that is a little too early."
        ));
    }
    missing
}

fn warning(text: &str) {
    anstream::eprintln!("{ORANGE}{text}{ORANGE:#}");
}

/// The help of all commands below each other, as text or as a page for man.
fn manual(roff: bool) -> String {
    let mut all = Cli::command().term_width(78);
    all.build();
    let mut parts = vec![("labor-scope".to_owned(), all.render_long_help().to_string())];
    let mut commands: Vec<_> = all.get_subcommands().cloned().collect();
    commands.retain(|command| command.get_name() != "help");
    while !commands.is_empty() {
        // The options of every command are in the first part.
        let mut command = commands.remove(0).mut_args(|arg| {
            let hide =
                arg.is_hide_set() || arg.get_help_heading().is_some() || arg.get_id() == "help";
            arg.hide(hide)
        });
        let name = command.get_bin_name().unwrap_or_default().to_owned();
        parts.push((name, command.render_long_help().to_string()));
        let below =
            command.get_subcommands().filter(|command| command.get_name() != "help").cloned();
        commands.splice(0..0, below.collect::<Vec<_>>());
    }
    if !roff {
        let parts =
            parts.into_iter().map(|(name, text)| format!("{}\n\n{text}", name.to_uppercase()));
        return parts.collect::<Vec<_>>().join("\n\n");
    }
    let escaped = |text: &str| {
        let text = text.replace('\\', "\\e").replace('-', "\\-");
        // A point at the start of a line would be a command.
        text.lines().map(|line| format!("\\&{line}\n")).collect::<String>()
    };
    let about = all.get_about().map(ToString::to_string).unwrap_or_default();
    let mut page = format!(
        ".TH LABOR\\-SCOPE 1 \"\" \"Labor Scope {}\"\n.SH NAME\nlabor\\-scope \\- {about}\n",
        env!("CARGO_PKG_VERSION"),
    );
    for (name, text) in parts {
        page += &format!(".SH {}\n.nf\n{}.fi\n", name.to_uppercase(), escaped(&text));
    }
    page
}

/// [`settings::HELP`] with each setting on its own line.
fn names_and_values() -> String {
    let group =
        |(title, names): (&str, &str)| format!("{title}:\n  {}", names.replace(", ", "\n  "));
    let groups = settings::HELP.map(group).join("\n\n");
    format!(
        "{groups}\n\nThose with a 1 also exist with 2 and 3, and without a number for all channels."
    )
}

fn print_settings(settings: &settings::Settings, json: bool) -> io::Result<()> {
    if json {
        return writeln!(io::stdout(), "{}", serde_json::json!(settings::map(settings)));
    }
    let line = |name: &str, value: &str| {
        writeln!(anstream::stdout(), "  {FAINT}{name:<18}{FAINT:#} {value}")
    };
    let values = settings::map(settings);
    for (title, names) in settings::HELP {
        let names = names.split(", ").filter_map(|name| name.split('=').next());
        let all = names.flat_map(|name| match name.strip_suffix('1') {
            Some(name) => (1..=CHANNELS).map(|ch| format!("{name}{ch}")).collect(),
            None => vec![name.to_owned()],
        });
        let known: Vec<_> = all.filter_map(|name| values.get_key_value(&name)).collect();
        // An older version 2 only has those of its scope screen.
        if !known.is_empty() {
            writeln!(io::stdout(), "{title}")?;
            known.into_iter().try_for_each(|(name, value)| line(name, value))?;
            writeln!(io::stdout())?;
        }
    }
    writeln!(io::stdout(), "This Scope")?;
    line("firmware", &firmware(settings))?;
    if settings.device.board > 0 {
        line("hardware", &settings.device.board.to_string())?;
    }
    if settings.is_complete() {
        let filled: Vec<_> = filled(settings).iter().map(u8::to_string).collect();
        let filled = filled.join(", ");
        line("filled states", if filled.is_empty() { "none" } else { &filled })?;
    }
    Ok(())
}

pub fn firmware(settings: &settings::Settings) -> String {
    let [major, minor] = settings.device.version;
    if major == 0 {
        "an early version 2, which calls itself v5.0".into()
    } else {
        format!("{major}.{minor}")
    }
}

fn one(trace: &Trace, setup: &Setup) -> Recorded {
    Recorded { pictures: 1, torn: trace.torn as usize, clipped: clipped(trace, setup) as usize }
}

fn warn(Recorded { pictures, torn, clipped }: Recorded) {
    if torn > 0 {
        warning(&format!(
            "{torn} of {pictures} changed while they were read, as the Scope can make them faster \
             than it sends them. The channels can be from different moments, and above Time 1 ms \
             or at Width x4 one channel can show parts of two pictures. For a clean one, stop the \
             Scope (Run: Stopped), and do not turn its other settings after that."
        ));
    }
    if clipped > 0 {
        warning(&format!(
            "{clipped} of {pictures} have a signal that is larger than the Range allows, so it is \
             cut off. Choose a larger Range on the Scope."
        ));
    }
}

/// Becomes true at Ctrl+C, which then no longer ends the program.
fn interrupted() -> Arc<AtomicBool> {
    let flag = Arc::new(AtomicBool::new(false));
    let set = flag.clone();
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build();
        // Without a handler Ctrl+C still ends the program, and only the last picture is lost.
        if runtime.is_ok_and(|runtime| runtime.block_on(tokio::signal::ctrl_c()).is_ok()) {
            set.store(true, Ordering::Relaxed);
        }
    });
    flag
}

pub fn hertz(frequency: Option<f64>) -> String {
    frequency.map_or("-".into(), |f| format!("{f:.1} Hz"))
}

/// Volts for a table. Nothing certain is known about a value that is cut off.
pub fn volts(value: Option<f32>, clipped: bool, digits: usize) -> String {
    match value {
        _ if clipped => "OVER".into(),
        None => "-".into(),
        // Adding zero turns -0 into 0.
        Some(v) => {
            let scale = 10f32.powi(digits as i32);
            format!("{:.digits$} V", (v * scale).round() / scale + 0.0)
        }
    }
}

/// One line per channel, with a width for each column.
fn print_table(
    columns: &[(&str, usize)],
    rows: impl Iterator<Item = Vec<String>>,
) -> io::Result<()> {
    let line = |cells: &[String]| -> String {
        cells.iter().zip(columns).map(|(cell, (_, width))| format!(" {cell:>width$}")).collect()
    };
    let titles: Vec<_> = columns.iter().map(|(title, _)| (*title).to_owned()).collect();
    let mut out = anstream::stdout().lock();
    writeln!(out, "{FAINT}{:>7}{}{FAINT:#}", "Channel", line(&titles))?;
    for ((i, row), color) in rows.enumerate().zip(COLORS) {
        writeln!(out, "{color}{:>7}{}{color:#}", i + 1, line(&row))?;
    }
    Ok(())
}

fn print_measured(channels: &[Measured]) -> io::Result<()> {
    let columns = [("Min", 9), ("Max", 9), ("Mean", 9), ("P-P", 9), ("RMS", 9), ("Frequency", 11)];
    let row = |m: &Measured| {
        let values = [Some(m.min), Some(m.max), m.mean, Some(m.peak_to_peak), m.rms];
        let volts = values.into_iter().map(|v| volts(v, m.clipped, 3));
        volts.chain([hertz(m.frequency)]).collect()
    };
    print_table(&columns, channels.iter().map(row))
}

/// As JSON, or as a table with columns of one width.
fn print_found<T: Serialize>(
    found: &Found<T>,
    json: bool,
    titles: &[&str],
    width: usize,
    row: impl Fn(&T) -> Vec<String>,
) -> io::Result<()> {
    if json {
        return writeln!(io::stdout(), "{}", serde_json::to_string(found)?);
    }
    let columns: Vec<_> = titles.iter().map(|title| (*title, width)).collect();
    print_table(&columns, found.channels.iter().map(row))?;
    if found.missing {
        warning(MISSING);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arguments() {
        use clap::CommandFactory;
        Cli::command().debug_assert();
        let parse = |args: &[&str]| {
            let cli = Cli::try_parse_from([&["labor-scope"], args].concat()).ok()?;
            cli.settings.setup().ok()
        };
        assert_eq!(parse(&[]), Some(Setup::default()));
        let setup = parse(&[
            "measure",
            "--range",
            "5V,500mV,0.2",
            "--offset",
            "-1.5,0,2",
            "--time",
            "10",
            "--width",
            "128",
        ])
        .unwrap();
        assert_eq!(setup.inputs.map(|i| i.range), [5.0, 0.5, 0.2]);
        assert_eq!(setup.inputs.map(|i| i.offset), [-1.5, 0.0, 2.0]);
        assert_eq!((setup.time_ms, setup.width), (10, 128));
        for wrong in [
            &["--range", "6V"][..],
            &["--range", "5V,1V"],
            &["--offset", "21"],
            &["--offset", "NaN"],
            &["--time", "0"],
            &["--width", "100"],
            &["record", "a.csv", "--seconds", "-1"],
            &["record", "a.csv", "--seconds", "inf"],
            &["record", "a.csv", "--seconds", "NaN"],
            &["--demo", "--port", "COM3"],
        ] {
            assert_eq!(parse(wrong), None, "{wrong:?}");
        }
    }

    #[test]
    fn volts_in_a_table() {
        assert_eq!(volts(Some(-0.0004), false, 3), "0.000 V");
        assert_eq!(volts(Some(-1.25), false, 2), "-1.25 V");
        assert_eq!((volts(None, false, 2), volts(Some(6.5), true, 2)), ("-".into(), "OVER".into()));
    }

    /// The demo has 5 V of 440 Hz, a sawtooth from -4 to 4 V and 1 to 3 V. What stands still on the
    /// Scope, or is scaled there, does not matter here.
    #[test]
    fn measures_by_itself() {
        let mut source = Source::demo();
        let changes = [
            "spectrum-run=stopped",
            "spectrum-scale=log",
            "spectrum-block=4096",
            "lissajous-run=stopped",
            "lissajous-axes=2+3",
            "lissajous-time=500",
            "lissajous-range=100mV",
            "lissajous-offset=3",
        ];
        let changes = changes.map(|change| settings::parse(change).unwrap()).concat();
        source.change(&changes).unwrap();

        let found = spectrum(&mut source).unwrap();
        let [sine, saw, slow] = &found.channels[..] else { panic!("{found:?}") };
        assert!((sine.strongest[0].hertz - 440.0).abs() < 2.0, "{:?}", sine.strongest);
        assert!((3.5..5.2).contains(&sine.strongest[0].volts), "{:?}", sine.strongest);
        let tones: Vec<_> = saw.strongest.iter().map(|tone| tone.hertz).collect();
        assert!((tones[0] - 220.0).abs() < 2.0 && (tones[2] - 660.0).abs() < 2.0, "{tones:?}");
        assert!(slow.strongest.iter().all(|tone| tone.hertz < 50.0), "{:?}", slow.strongest);

        let figure = lissajous(&mut source).unwrap();
        assert_eq!((figure.right, figure.up, figure.missing), (2, 3, false));
        assert!((figure.seconds - 0.5).abs() < 0.01, "{}", figure.seconds);
        let span = |axis: usize| {
            let values = figure.points.iter().map(|point| point[axis]);
            values.fold((f64::MAX, f64::MIN), |(low, high), v| (low.min(v), high.max(v)))
        };
        let ((left, right), (low, high)) = (span(0), span(1));
        assert!((left + 4.0).abs() < 0.1 && (right - 4.0).abs() < 0.1, "{left} {right}");
        assert!(low > 0.9 && high < 3.1, "{low} {high}");

        // Also a short figure is without the average when the coupling is AC.
        let changes = ["coupling3=ac", "lissajous-time=10"];
        source.change(&changes.map(|change| settings::parse(change).unwrap()).concat()).unwrap();
        let figure = lissajous(&mut source).unwrap();
        assert!(figure.points.iter().all(|[_, up]| up.abs() < 0.9), "{:?}", figure.points);
    }

    #[test]
    fn states() {
        let mut source = Source::demo();
        assert!(load_state(&mut source, 3).unwrap_err().to_string().contains("State 3"));
        assert_eq!(filled(&save_state(&mut source, 3, false).unwrap()), [3]);
        source.change(&settings::parse("time=5").unwrap()).unwrap();
        let again = save_state(&mut source, 3, false).unwrap_err();
        assert!(again.to_string().contains("filled already"), "{again}");
        assert_eq!(
            load_state(&mut source, 3).unwrap().get(Setting::Time),
            1,
            "it was not replaced"
        );
        source.change(&settings::parse("time=5").unwrap()).unwrap();
        save_state(&mut source, 3, true).unwrap();
        assert_eq!(load_state(&mut source, 3).unwrap().get(Setting::Time), 5);
        for number in [0, 9] {
            assert!(save_state(&mut source, number, true).is_err(), "{number}");
        }
    }

    #[test]
    fn other_firmware() {
        let why = |settings| only_complete(settings).unwrap_err().to_string();
        assert!(why(None).contains("original firmware"));
        let mut older = Source::demo().settings().unwrap().unwrap();
        older.set(Setting::Screen, 0);
        assert!(why(Some(older)).contains("early version 2"));
    }
}
