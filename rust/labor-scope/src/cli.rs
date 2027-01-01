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
    builder::styling::{AnsiColor, Styles},
};
use indicatif::{ProgressBar, ProgressStyle};
use ratatui::{
    Frame,
    crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers},
    layout::{Constraint, Layout},
    style::{Color, Stylize},
    symbols::Marker,
    text::Line,
    widgets::{Axis, Block, Chart, Dataset, GraphType},
};

use crate::{
    link::{Source, find},
    mcp,
    record::{Recorded, Taped, clipped, record, save, tape},
    settings,
    trace::{CHANNELS, COLUMNS, Input, Measured, RANGES, Setup, Trace, WIDTHS},
};

const STYLES: Styles = Styles::styled()
    .header(AnsiColor::BrightCyan.on_default().bold())
    .usage(AnsiColor::BrightCyan.on_default().bold())
    .literal(AnsiColor::BrightGreen.on_default())
    .placeholder(AnsiColor::BrightBlack.on_default());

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
    Watch,
    /// List the connected Scopes
    List,
    /// Show the settings of the Scope
    Settings {
        /// Print JSON, for scripts
        #[arg(long)]
        json: bool,
    },
    /// Change settings of the Scope, such as: set time=5 range2=500mV
    #[command(after_help = settings::HELP)]
    Set {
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
        Command::Watch => {
            let mut source = connection.open()?;
            ratatui::run(|terminal| {
                loop {
                    let trace = source.read()?;
                    terminal.draw(|frame| draw(frame, &trace, &setup.fitted(&trace)))?;
                    while event::poll(Duration::ZERO)? {
                        if let Event::Key(key) = event::read()?
                            && closes(key)
                        {
                            return Ok(());
                        }
                    }
                }
            })
        }
        Command::List => {
            let found = find()?;
            for port in &found {
                writeln!(io::stdout(), "{port}")?;
            }
            if found.is_empty() {
                eprintln!("No Labor Scope found.");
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
            for (setting, wanted) in changes {
                let (name, now) = (settings::name(setting), settings.get(setting));
                let now_text = settings::text(setting, now);
                writeln!(io::stdout(), "{name}={now_text}")?;
                if now != wanted {
                    let wanted = settings::text(setting, wanted);
                    eprintln!("{name}: the Scope cannot do {wanted} now, so it took {now_text}.");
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
                Some(s) => (ProgressBar::new((s * 1000.0) as u64), "{bar:40.cyan/black} {msg}"),
                None => (ProgressBar::no_length(), "{spinner:.cyan} {elapsed} {msg}, Ctrl+C stops"),
            };
            let bar =
                bar.with_style(ProgressStyle::with_template(template).expect("a fixed template"));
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
                warn_gaps(done);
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

fn warn_gaps(Taped { lost, gaps, .. }: Taped) {
    if lost > 0 {
        eprintln!("{lost} samples are missing, as this computer was too busy to fetch them.");
    }
    if gaps > 0 {
        eprintln!(
            "The Scope missed samples in {gaps} places, as it does when it saves its settings or a \
             state. The time after that is a little too early."
        );
    }
}

fn print_settings(settings: &settings::Settings, json: bool) -> io::Result<()> {
    if json {
        return writeln!(io::stdout(), "{}", serde_json::json!(settings::map(settings)));
    }
    let mut out = io::stdout().lock();
    settings::all(settings).try_for_each(|(name, value)| writeln!(out, "{name:<10} {value}"))
}

fn one(trace: &Trace, setup: &Setup) -> Recorded {
    Recorded { pictures: 1, torn: trace.torn as usize, clipped: clipped(trace, setup) as usize }
}

fn warn(Recorded { pictures, torn, clipped }: Recorded) {
    if torn > 0 {
        eprintln!(
            "{torn} of {pictures} changed while they were read, as the Scope can make them faster \
             than it sends them. The channels can be from different moments, and above Time 1 ms \
             or at Width x4 one channel can show parts of two pictures. For a clean one, stop the \
             Scope (Run: Stopped), and do not turn its other settings after that."
        );
    }
    if clipped > 0 {
        eprintln!(
            "{clipped} of {pictures} have a signal that is larger than the Range allows, so it is \
             cut off. Choose a larger Range on the Scope."
        );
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

/// The terminal sends Ctrl+C as a key during the live view.
fn closes(key: KeyEvent) -> bool {
    let control = key.modifiers.contains(KeyModifiers::CONTROL);
    key.kind == KeyEventKind::Press
        && match key.code {
            KeyCode::Esc | KeyCode::Char('q' | 'Q') => true,
            KeyCode::Char('c' | 'C') => control,
            _ => false,
        }
}

fn hertz(frequency: Option<f64>) -> String {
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
    let mut out = io::stdout().lock();
    writeln!(
        out,
        "{:>7} {:>9} {:>9} {:>9} {:>9} {:>9} {:>11}",
        "Channel", "Min", "Max", "Mean", "P-P", "RMS", "Frequency"
    )?;
    for (i, m) in channels.iter().enumerate() {
        let [min, max, mean, peak, rms] =
            [Some(m.min), Some(m.max), m.mean, Some(m.peak_to_peak), m.rms]
                .map(|v| volts(v, m.clipped, 3));
        let frequency = hertz(m.frequency);
        writeln!(
            out,
            "{:>7} {min:>9} {max:>9} {mean:>9} {peak:>9} {rms:>9} {frequency:>11}",
            i + 1
        )?;
    }
    Ok(())
}

/// The live view: one graph per channel, with its measurements in the title.
fn draw(frame: &mut Frame, trace: &Trace, setup: &Setup) {
    const COLORS: [Color; CHANNELS] = [Color::Yellow, Color::Cyan, Color::Magenta];
    let rows: [_; CHANNELS + 1] = Layout::vertical([
        Constraint::Fill(1),
        Constraint::Fill(1),
        Constraint::Fill(1),
        Constraint::Length(1),
    ])
    .areas(frame.area());
    let length = setup.width as f64 * setup.seconds_per_column() * 1000.0;
    for (ch, color) in COLORS.into_iter().enumerate() {
        let m = Measured::new(trace, ch, setup);
        // Both ends of each column, so that dense signals show as a band.
        let points: Vec<_> = trace
            .volts(ch, setup)
            .enumerate()
            .flat_map(|(i, (low, high))| {
                let ms = i as f64 * setup.seconds_per_column() * 1000.0;
                [(ms, low as f64), (ms, high as f64)]
            })
            .collect();
        let Input { range, offset } = setup.inputs[ch];
        let edge = |grid_lines: f32| (grid_lines * range - offset * range / RANGES[0]) as f64;
        let (bottom, top) = (edge(-2.0), edge(2.0));
        let [min, max, rms] = [Some(m.min), Some(m.max), m.rms].map(|v| volts(v, m.clipped, 2));
        let title = format!(" {}  {min} to {max}  RMS {rms}  {} ", ch + 1, hertz(m.frequency));
        let line = Dataset::default()
            .marker(Marker::Braille)
            .graph_type(GraphType::Line)
            .style(color)
            .data(&points);
        let volts = [bottom, (bottom + top) / 2.0, top].map(|v| format!("{v:.1} V"));
        let chart = Chart::new(vec![line])
            .block(Block::bordered().title(Line::from(title).fg(color)))
            .x_axis(
                Axis::default()
                    .bounds([0.0, length])
                    .labels(["0".to_owned(), format!("{length:.1} ms")]),
            )
            .y_axis(Axis::default().bounds([bottom, top]).labels(volts));
        frame.render_widget(chart, rows[ch]);
    }
    frame.render_widget(Line::from(" q  close").dark_gray(), rows[CHANNELS]);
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
    fn keys_that_close() {
        let key = |code, modifiers| closes(KeyEvent::new(code, modifiers));
        assert!(key(KeyCode::Char('q'), KeyModifiers::NONE));
        assert!(key(KeyCode::Char('Q'), KeyModifiers::SHIFT));
        assert!(key(KeyCode::Char('c'), KeyModifiers::CONTROL));
        assert!(!key(KeyCode::Char('c'), KeyModifiers::NONE));
    }

    #[test]
    fn volts_in_a_table() {
        assert_eq!(volts(Some(-0.0004), false, 3), "0.000 V");
        assert_eq!(volts(Some(-1.25), false, 2), "-1.25 V");
        assert_eq!((volts(None, false, 2), volts(Some(6.5), true, 2)), ("-".into(), "OVER".into()));
    }
}
