//! The command line. Without a command it opens the window.

use std::{
    io::{self, Write},
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use clap::{
    Args, Parser, Subcommand,
    builder::styling::{Ansi256Color, Style, Styles},
};
use indicatif::{ProgressBar, ProgressStyle};

use crate::{
    link::{Source, find},
    mcp,
    record::{Recorded, Taped, clipped, record, save, tape},
    settings,
    trace::{CHANNELS, COLUMNS, Input, Measured, RANGES, Setup, Trace, WIDTHS},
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

/// Shows and records the three channels of a Labor Scope.
///
/// Without a command this opens the window. The Scope only sends a new picture while its
/// own scope screen is open.
#[derive(Debug, Parser)]
#[command(name = "labor-scope", version, styles = STYLES)]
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
    /// Show the settings of the Scope
    Settings {
        /// Print JSON, for scripts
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
    /// Measure the current picture
    Measure {
        /// Print JSON, for scripts
        #[arg(long)]
        json: bool,
    },
    /// Save the current picture as .csv or .wav
    Save {
        file: PathBuf,
        /// Replace the file if it exists
        #[arg(long)]
        overwrite: bool,
    },
    /// Record all channels to a .wav or .csv file, until Ctrl+C
    ///
    /// Every sample, 48048 a second. With the original firmware: every new picture, to .csv only.
    Record {
        file: PathBuf,
        /// Stop after this time
        #[arg(short, long, value_parser = seconds)]
        seconds: Option<f64>,
        /// Replace the file if it exists
        #[arg(long)]
        overwrite: bool,
    },
    /// Run as an MCP server on standard input and output
    Mcp,
}

/// One argument can change all three channels.
type Change = Vec<(settings::Setting, i16)>;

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

    pub fn open(&self) -> io::Result<Source> {
        if self.demo { Ok(Source::demo()) } else { Source::open(self.port.as_deref()) }
    }
}

/// The original firmware does not send these. If it is stopped: as they were when it stopped.
#[derive(Clone, Debug, Args)]
#[command(next_help_heading = "What the original firmware is set to. Version 5 says it itself")]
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
        Command::Settings { json } => {
            let Some(settings) = connection.open()?.settings()? else {
                return Err(io::Error::other(
                    "This Scope has its original firmware, which does not send its settings.",
                ));
            };
            print_settings(&settings, json)
        }
        Command::Set { changes } => {
            let changes = changes.concat();
            let settings = connection.open()?.change(&changes)?;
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
                    warning(&format!(
                        "{name}: the Scope cannot do {wanted} now, so it took {now_text}."
                    ));
                }
            }
            Ok(())
        }
        Command::Measure { json } => {
            let trace = connection.open()?.read()?;
            let setup = setup.fitted(&trace);
            let channels: [_; CHANNELS] =
                std::array::from_fn(|ch| Measured::new(&trace, ch, &setup));
            if json {
                let json = serde_json::json!({ "torn": trace.torn, "channels": channels });
                writeln!(io::stdout(), "{json}")?;
            } else {
                print_table(&channels)?;
                warn(one(&trace, &setup));
            }
            Ok(())
        }
        Command::Save { file, overwrite } => {
            let trace = connection.open()?.read()?;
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

/// [`settings::HELP`] with each setting on its own line.
fn names_and_values() -> String {
    let lines = |text: &str| text.replace(", ", "\n  ");
    let (all, channel) = settings::HELP.split_once(", and ").unwrap_or((settings::HELP, ""));
    let (how, channel) = channel.split_once(": ").unwrap_or(("", channel));
    format!("Names and values:\n  {}\n\nAnd {how}:\n  {}", lines(all), lines(channel))
}

fn print_settings(settings: &settings::Settings, json: bool) -> io::Result<()> {
    if json {
        return writeln!(io::stdout(), "{}", serde_json::json!(settings::map(settings)));
    }
    let mut out = anstream::stdout().lock();
    settings::all(settings)
        .try_for_each(|(name, value)| writeln!(out, "{FAINT}{name:<10}{FAINT:#} {value}"))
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

fn print_table(channels: &[Measured]) -> io::Result<()> {
    let mut out = anstream::stdout().lock();
    writeln!(
        out,
        "{FAINT}{:>7} {:>9} {:>9} {:>9} {:>9} {:>9} {:>11}{FAINT:#}",
        "Channel", "Min", "Max", "Mean", "P-P", "RMS", "Frequency"
    )?;
    for ((i, m), color) in channels.iter().enumerate().zip(COLORS) {
        let [min, max, mean, peak, rms] =
            [Some(m.min), Some(m.max), m.mean, Some(m.peak_to_peak), m.rms]
                .map(|v| volts(v, m.clipped, 3));
        let frequency = hertz(m.frequency);
        writeln!(
            out,
            "{color}{:>7} {min:>9} {max:>9} {mean:>9} {peak:>9} {rms:>9} {frequency:>11}{color:#}",
            i + 1
        )?;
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
}
