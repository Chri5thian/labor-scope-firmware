//! The MCP server: lets an AI program measure and record. It opens the Scope for each call
//! only, so that other programs can use it in between.

use std::{
    collections::{BTreeMap, HashMap},
    io,
    path::PathBuf,
    time::Duration,
};

use rmcp::{
    Json, RoleServer, ServiceExt,
    handler::server::wrapper::Parameters,
    schemars::{self, JsonSchema},
    service::RequestContext,
    tool, tool_handler, tool_router,
    transport::stdio,
};
use serde::{Deserialize, Serialize};

use crate::{
    cli::{Connection, offset, per_channel, range, width},
    link::{Source, find},
    record, settings,
    trace::{CHANNELS, Measured, Setup},
};

const LONGEST: f64 = 3600.0;

struct Server {
    connection: Connection,
    /// For what a call leaves out.
    setup: Setup,
}

/// Only for a Scope with the original firmware, which does not send its settings: copy them from its
/// screen. Version 5 says them itself, and then these do nothing. What is left out is as given on
/// the command line of this server, or else the Scope's start setting.
#[derive(Deserialize, JsonSchema)]
struct Settings {
    /// Volts per grid line: 5, 4, 3, 2, 1, 0.5, 0.2 or 0.1. One value, or one per channel.
    range: Option<Vec<f32>>,
    /// Offset in volts, -20 to 20. One value, or one per channel.
    offset: Option<Vec<f32>>,
    /// The Time setting in milliseconds, 1 to 2000.
    time_ms: Option<u16>,
    /// The Scope Width setting in columns: 128, 256 or 512. Set by itself if the Scope uses fewer.
    width: Option<usize>,
    /// Everything else, to refuse it: a misspelled setting would give wrong volts.
    #[serde(flatten)]
    #[schemars(skip)]
    unknown: HashMap<String, serde_json::Value>,
}

impl Settings {
    fn setup(self, mut setup: Setup) -> Result<Setup, String> {
        if let Some(name) = self.unknown.keys().next() {
            return Err(format!("{name}: unknown. The settings: range, offset, time_ms, width"));
        }
        let check = |values: &[f32], check: fn(&str) -> Result<f32, String>| {
            let checked: Result<Vec<_>, _> = values.iter().map(|v| check(&v.to_string())).collect();
            per_channel(&checked?).map_err(|e| e.to_string())
        };
        if let Some(values) = self.range {
            let values = check(&values, range).map_err(|e| format!("range: {e}"))?;
            setup.inputs.iter_mut().zip(values).for_each(|(input, range)| input.range = range);
        }
        if let Some(values) = self.offset {
            let values = check(&values, offset).map_err(|e| format!("offset: {e}"))?;
            setup.inputs.iter_mut().zip(values).for_each(|(input, offset)| input.offset = offset);
        }
        if let Some(time_ms) = self.time_ms {
            if !(1..=2000).contains(&time_ms) {
                return Err("time_ms: the Scope goes from 1 to 2000".into());
            }
            setup.time_ms = time_ms;
        }
        if let Some(columns) = self.width {
            setup.width = width(&columns.to_string()).map_err(|e| format!("width: {e}"))?;
        }
        Ok(setup)
    }
}

/// The working directory is a matter of the client, so a relative path would get lost.
fn full(path: PathBuf) -> Result<PathBuf, String> {
    let message = || format!("path: give the full path instead of {}", path.display());
    if path.is_absolute() { Ok(path) } else { Err(message()) }
}

#[derive(Deserialize, JsonSchema)]
struct File {
    /// Full path of the new file.
    path: PathBuf,
    /// Replace the file if it exists.
    #[serde(default)]
    overwrite: bool,
    #[serde(flatten)]
    settings: Settings,
}

#[derive(Deserialize, JsonSchema)]
struct Recording {
    /// How long to record, at most 3600 seconds.
    seconds: f64,
    #[serde(flatten)]
    file: File,
}

#[derive(Serialize, JsonSchema)]
struct Ports {
    /// Serial ports of the connected Scopes.
    ports: Vec<String>,
}

#[derive(Serialize, JsonSchema)]
struct Channel {
    #[serde(flatten)]
    measured: Measured,
    /// Lowest volts per column. Empty unless asked for.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    low: Vec<f32>,
    /// Highest volts per column. Empty unless asked for.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    high: Vec<f32>,
}

#[derive(Serialize, JsonSchema)]
struct Picture {
    channels: Vec<Channel>,
    seconds_per_column: f64,
    /// The picture changed while it was read and can show parts of two pictures.
    torn: bool,
}

#[derive(Deserialize, JsonSchema)]
struct Reading {
    /// Also return the waveform, not only the measurements.
    #[serde(default)]
    waveform: bool,
    #[serde(flatten)]
    settings: Settings,
}

#[derive(Serialize, JsonSchema)]
struct Current {
    /// Name and value of each setting. A number behind a name is the channel.
    settings: BTreeMap<String, String>,
}

#[derive(Deserialize, JsonSchema)]
struct Changes {
    /// Names and new values, such as {"time": 5, "range2": "500mV"}. The instructions of this server
    /// name them all.
    settings: BTreeMap<String, serde_json::Value>,
}

#[derive(Serialize, JsonSchema)]
struct Recorded {
    path: PathBuf,
    /// Length of a recording of all samples.
    #[serde(skip_serializing_if = "Option::is_none")]
    seconds: Option<f64>,
    /// Samples that are missing, as the computer was too slow. Their time still counts.
    lost: u64,
    /// Places where the Scope itself missed samples, as it does when it saves a file.
    gaps: usize,
    /// Instead of `seconds`, with the original firmware: it only gives separate pictures.
    #[serde(skip_serializing_if = "Option::is_none")]
    pictures: Option<Saved>,
}

#[derive(Serialize, JsonSchema)]
struct Saved {
    path: PathBuf,
    pictures: usize,
    /// Pictures that changed while they were read.
    torn: usize,
    /// Pictures with a signal larger than the Range setting allows: choose a larger one.
    clipped: usize,
}

/// Runs `work` with the Scope on a thread of its own, because reading blocks.
async fn with_scope<T: Send + 'static>(
    connection: &Connection,
    work: impl FnOnce(&mut Source) -> io::Result<T> + Send + 'static,
) -> Result<T, String> {
    let connection = connection.clone();
    tokio::task::spawn_blocking(move || work(&mut connection.open()?))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

#[tool_router]
impl Server {
    /// Lists the Labor Scopes that are connected to this computer.
    #[tool(annotations(read_only_hint = true))]
    async fn list_scopes(&self) -> Result<Json<Ports>, String> {
        find().map(|ports| Json(Ports { ports })).map_err(|e| e.to_string())
    }

    /// Gives the settings of the Scope's own scope screen.
    #[tool(annotations(read_only_hint = true))]
    async fn get_settings(&self) -> Result<Json<Current>, String> {
        let settings = with_scope(&self.connection, Source::settings).await?;
        let settings = settings.ok_or(
            "This Scope has its original firmware, which does not send its settings. Ask the user.",
        )?;
        Ok(Json(Current { settings: settings::map(&settings) }))
    }

    /// Changes settings of the Scope's own scope screen, and gives all as they are then. The Scope
    /// takes the nearest value that it has.
    #[tool]
    async fn change_settings(
        &self,
        Parameters(Changes { settings }): Parameters<Changes>,
    ) -> Result<Json<Current>, String> {
        let change = |(name, value): (String, serde_json::Value)| {
            let value = value.as_str().map_or_else(|| value.to_string(), str::to_owned);
            settings::parse(&format!("{name}={value}"))
        };
        let changes = settings.into_iter().map(change).collect::<Result<Vec<_>, _>>()?.concat();
        let settings = with_scope(&self.connection, move |source| source.change(&changes)).await?;
        Ok(Json(Current { settings: settings::map(&settings) }))
    }

    /// Reads the picture on the Scope's screen: per channel the lowest, highest and mean
    /// voltage, RMS and frequency, and the waveform if asked for. From a Time setting of about
    /// 500 ms on, the Scope draws column by column over the last picture: there can be a jump in
    /// the middle, which also makes the frequency less certain.
    #[tool(annotations(read_only_hint = true))]
    async fn measure(
        &self,
        Parameters(Reading { waveform, settings }): Parameters<Reading>,
    ) -> Result<Json<Picture>, String> {
        let setup = settings.setup(self.setup)?;
        let trace = with_scope(&self.connection, Source::read).await?;
        let setup = setup.fitted(&trace);
        let channel = |ch| {
            let points = trace.volts(ch, &setup).take(if waveform { setup.width } else { 0 });
            let (low, high) = points.unzip();
            Channel { measured: Measured::new(&trace, ch, &setup), low, high }
        };
        Ok(Json(Picture {
            channels: (0..CHANNELS).map(channel).collect(),
            seconds_per_column: setup.seconds_per_column(),
            torn: trace.torn,
        }))
    }

    /// Saves the picture on the Scope's screen to a .csv or .wav file.
    #[tool]
    async fn save_picture(
        &self,
        Parameters(File { path, overwrite, settings }): Parameters<File>,
    ) -> Result<Json<Saved>, String> {
        let (path, setup) = (full(path)?, settings.setup(self.setup)?);
        with_scope(&self.connection, move |source| {
            let trace = source.read()?;
            let setup = setup.fitted(&trace);
            record::save(&path, &trace, &setup, overwrite)?;
            let clipped = record::clipped(&trace, &setup) as usize;
            Ok(Json(Saved { path, pictures: 1, torn: trace.torn as usize, clipped }))
        })
        .await
    }

    /// Records all three channels to a .wav or .csv file for some seconds, 48048 samples a second
    /// without gaps. Answers when it is done. With the original firmware it saves every new picture
    /// instead, to .csv only, with gaps between them.
    #[tool]
    async fn record(
        &self,
        Parameters(Recording { seconds, file }): Parameters<Recording>,
        context: RequestContext<RoleServer>,
    ) -> Result<Json<Recorded>, String> {
        if !(seconds > 0.0 && seconds <= LONGEST) {
            return Err(format!("seconds: more than 0 and at most {LONGEST}"));
        }
        let File { path, overwrite, settings } = file;
        let (path, setup) = (full(path)?, settings.setup(self.setup)?);
        let length = Duration::from_secs_f64(seconds);
        with_scope(&self.connection, move |source| {
            if source.records()? {
                let stop = |_| context.ct.is_cancelled();
                let done = record::tape(&path, source, length, overwrite, stop)?;
                let record::Taped { lost, gaps, .. } = done;
                let seconds = Some(done.seconds());
                return Ok(Json(Recorded { path, seconds, lost, gaps, pictures: None }));
            }
            let stop = |_| context.ct.is_cancelled();
            let done = record::record(&path, || source.read(), &setup, length, overwrite, stop)?;
            let record::Recorded { pictures, torn, clipped } = done;
            let saved = Saved { path: path.clone(), pictures, torn, clipped };
            Ok(Json(Recorded { path, seconds: None, lost: 0, gaps: 0, pictures: Some(saved) }))
        })
        .await
    }
}

#[tool_handler(
    name = "labor-scope",
    instructions = "Measures and records the three channels of a Labor Scope, an oscilloscope \
        for ±10 V synthesizer signals, and changes its settings. The Scope only makes new pictures \
        while its own scope screen is open and it runs. A recording works on every screen. The \
        settings: run=running|stopped, time=1..2000 (ms per grid line), width=128|256|512 \
        (columns), channel=1|2|3, show=one|1+2|1+3|2+3, mode=auto|normal|single, \
        edge=rising|falling|both, level=-20..20 (V), source=1|2|3 (of the trigger), \
        position=0..512 (columns before the trigger), scroll=-256..256 (columns), \
        grid=off|cross|dots|on, measure=vmin|vmax|vavg|vpp|vrms, and per channel, as in range2, or \
        without a number for all three: range=5V|4V|3V|2V|1V|500mV|200mV|100mV, \
        offset=-20..20 (V), coupling=dc|ac. With the original firmware get_settings fails: then \
        ask the user for Range, Offset, Time and Scope Width if they changed them, or the volts and \
        hertz are wrong. If such a Scope is stopped, they are the ones from when it stopped."
)]
impl rmcp::ServerHandler for Server {}

/// Serves until the client closes standard input.
pub fn serve(connection: Connection, setup: Setup) -> io::Result<()> {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
    runtime.block_on(async {
        let service =
            Server { connection, setup }.serve(stdio()).await.map_err(io::Error::other)?;
        service.waiting().await.map_err(io::Error::other)?;
        Ok(())
    })
}
