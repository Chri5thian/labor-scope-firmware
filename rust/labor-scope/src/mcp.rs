//! The MCP server: lets an AI program measure, record and change settings, and gives it the guide.
//! It opens the Scope for each call only, so that other programs can use it in between.

use std::{
    collections::{BTreeMap, HashMap},
    io,
    path::PathBuf,
    time::Duration,
};

use rmcp::{
    ErrorData, Json, RoleServer, ServiceExt,
    handler::server::wrapper::Parameters,
    model::{
        Implementation, ListResourceTemplatesResult, ListResourcesResult, PaginatedRequestParams,
        PromptMessage, ReadResourceRequestParams, ReadResourceResponse, ReadResourceResult,
        Resource, ResourceContents, ResourceTemplate, Role, ServerCapabilities, ServerConfig,
    },
    prompt, prompt_handler, prompt_router,
    schemars::{self, JsonSchema},
    service::RequestContext,
    tool, tool_handler, tool_router,
    transport::stdio,
};
use serde::{Deserialize, Serialize};

use crate::{
    cli::{self, Connection, offset, per_channel, range, width},
    guide,
    link::{Source, find},
    meters::Note,
    record, settings,
    trace::{CHANNELS, Measured, Setup},
};

const LONGEST: f64 = 3600.0;
const GUIDE: &str = "labor-scope://guide";

struct Server {
    connection: Connection,
    /// For what a call leaves out.
    setup: Setup,
}

/// Only for a Scope with the original firmware, which does not send its settings: copy them from its
/// screen. Version 2 says them itself, and then these do nothing. What is left out is as given on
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
    /// The numbers of the states that hold something, of 1 to 8.
    filled_states: Vec<u8>,
    /// Version of the firmware.
    firmware: String,
    /// Version of the hardware. 0 if the Scope does not say it.
    hardware: u8,
}

impl Current {
    fn of(settings: settings::Settings) -> Json<Self> {
        Json(Self {
            settings: settings::map(&settings),
            filled_states: cli::filled(&settings),
            firmware: cli::firmware(&settings),
            hardware: settings.device.board,
        })
    }
}

#[derive(Deserialize, JsonSchema)]
struct Changes {
    /// Names and new values, such as {"time": 5, "range2": "500mV", "screen": "tuner"}. The
    /// instructions of this server name them all, and so does the error for an unknown name.
    settings: BTreeMap<String, serde_json::Value>,
}

#[derive(Deserialize, JsonSchema)]
struct Load {
    /// 1 to 8.
    number: u8,
}

#[derive(Deserialize, JsonSchema)]
struct Save {
    /// 1 to 8.
    number: u8,
    /// Replace what is in this state. Ask the user first: it cannot be undone.
    #[serde(default)]
    overwrite: bool,
}

#[derive(Deserialize, JsonSchema)]
struct Watching {
    /// How long to look for the lowest and highest, at most 3600 seconds.
    #[serde(default = "one")]
    seconds: f64,
}

fn one() -> f64 {
    1.0
}

#[derive(Deserialize, JsonSchema)]
struct Drawing {
    /// Give at most this many points, 2 to 2000.
    #[serde(default = "some_points")]
    points: usize,
}

fn some_points() -> usize {
    200
}

#[derive(Deserialize, JsonSchema)]
struct Chapter {
    /// Key of a topic. Leave it out for the overview and the list of topics.
    topic: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
struct Wish {
    /// What the user wants to do, such as: build a filter, or find out why there is no sound.
    goal: Option<String>,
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

fn check_seconds(seconds: f64) -> Result<(), String> {
    let right = seconds > 0.0 && seconds <= LONGEST;
    right.then_some(()).ok_or_else(|| format!("seconds: more than 0 and at most {LONGEST}"))
}

/// What every client gets at the start. Some cut it off after about 2000 characters, so the list of
/// settings, which change_settings gives too, comes last.
fn instructions() -> String {
    format!(
        "Measures and records the three channels of a Labor Scope, an oscilloscope for ±10 V \
         synthesizer signals on the Erica Synths x Moritz Klein EDU DIY Labor, and changes \
         everything in its menu but the calibration and the factory reset.\n\n\
         Before you help someone with a circuit, with wiring or with the board of the Labor, read \
         the guide with the tool guide: what you know from elsewhere can be wrong for this board. \
         Its topics: {}.\n\n\
         The tools that measure work on every screen of the Scope and do not change what it shows. \
         measure and save_picture need run=running for a new picture. Channel 3 is the audio \
         output of the Labor. The states keep the settings of \
         the measuring screens: save one before you change much, if the user wants them back.\n\n\
         With the original firmware only measure, save_picture, record and list_scopes work, and it \
         only makes new pictures while its own scope screen is open. Then \
         ask the user for Range, Offset, Time and Scope Width if they changed them, or the volts \
         and hertz are wrong. If such a Scope is stopped, they are the ones from when it \
         stopped.\n\n\
         The settings for change_settings. {}.",
        guide::keys(),
        settings::help()
    )
}

/// Runs `work` with the Scope on a thread of its own, because reading blocks.
async fn with_scope<T: Send + 'static>(
    connection: &Connection,
    work: impl FnOnce(&mut Source) -> io::Result<T> + Send + 'static,
) -> Result<T, String> {
    with_scope_for(connection, 0.0, work).await
}

/// As [`with_scope`], for work that takes so many seconds.
async fn with_scope_for<T: Send + 'static>(
    connection: &Connection,
    seconds: f64,
    work: impl FnOnce(&mut Source) -> io::Result<T> + Send + 'static,
) -> Result<T, String> {
    let connection = connection.clone();
    tokio::task::spawn_blocking(move || work(&mut connection.open_for(seconds)?))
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

    /// Gives all settings of the Scope, which of its 8 states are filled, and its versions.
    #[tool(annotations(read_only_hint = true))]
    async fn get_settings(&self) -> Result<Json<Current>, String> {
        let settings = with_scope(&self.connection, Source::settings).await?;
        let settings = settings.ok_or(
            "This Scope has its original firmware, which does not send its settings. Ask the user.",
        )?;
        Ok(Current::of(settings))
    }

    /// Changes settings of any screen of the Scope, also which screen it shows, and gives all as
    /// they are then. The Scope shows them at once. It takes the nearest value that it has.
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
        Ok(Current::of(settings))
    }

    /// Takes the settings of the measuring screens from one of the 8 states, and gives all as they
    /// are then.
    #[tool]
    async fn load_state(
        &self,
        Parameters(Load { number }): Parameters<Load>,
    ) -> Result<Json<Current>, String> {
        let load = move |source: &mut Source| cli::load_state(source, number);
        with_scope(&self.connection, load).await.map(Current::of)
    }

    /// Saves the settings of the measuring screens in one of the 8 states. They stay there when the
    /// Scope is off. Refuses a filled one unless `overwrite` is true.
    #[tool]
    async fn save_state(
        &self,
        Parameters(Save { number, overwrite }): Parameters<Save>,
    ) -> Result<Json<Current>, String> {
        let save = move |source: &mut Source| cli::save_state(source, number, overwrite);
        with_scope(&self.connection, save).await.map(Current::of)
    }

    /// Gives the strongest frequencies of each channel, at most 8. A larger spectrum-block keeps
    /// frequencies apart that are close to each other. For the exact pitch of one tone use tuner.
    #[tool(annotations(read_only_hint = true))]
    async fn spectrum(&self) -> Result<Json<cli::Found<cli::Tones>>, String> {
        let mut found = with_scope(&self.connection, cli::spectrum).await?;
        found.channels.iter_mut().for_each(|channel| channel.amplitudes.clear());
        Ok(Json(found))
    }

    /// Gives the mean and RMS voltage of each channel, with the lowest and highest of both while it
    /// looked. These are readings of a tenth of a second: for the lowest and highest voltage of a
    /// wave itself use measure.
    #[tool(annotations(read_only_hint = true))]
    async fn voltmeter(
        &self,
        Parameters(Watching { seconds }): Parameters<Watching>,
        context: RequestContext<RoleServer>,
    ) -> Result<Json<cli::Found<cli::Levels>>, String> {
        check_seconds(seconds)?;
        let stop = move || context.ct.is_cancelled();
        with_scope_for(&self.connection, seconds, move |source| {
            cli::voltmeter(source, seconds, stop)
        })
        .await
        .map(Json)
    }

    /// Gives the note of each channel, how many cents it is off, and its frequency. A wave must go
    /// below -1 V and above 0 V, or there is null: then coupling=ac can help.
    #[tool(annotations(read_only_hint = true))]
    async fn tuner(&self) -> Result<Json<cli::Found<Option<Note>>>, String> {
        with_scope(&self.connection, cli::tuner).await.map(Json)
    }

    /// Gives points of the Lissajous figure, one channel against another, in volts at the inputs. The
    /// settings lissajous-axes and lissajous-time say which channels and how long. The Scope draws
    /// up to 12000 points: this gives only some of them, evenly spread.
    #[tool(annotations(read_only_hint = true))]
    async fn lissajous(
        &self,
        Parameters(Drawing { points }): Parameters<Drawing>,
    ) -> Result<Json<cli::Figure>, String> {
        if !(2..=2000).contains(&points) {
            return Err("points: 2 to 2000".into());
        }
        let mut figure = with_scope(&self.connection, cli::lissajous).await?;
        let step = figure.points.len().div_ceil(points);
        figure.points = figure.points.into_iter().step_by(step).collect();
        Ok(Json(figure))
    }

    /// The guide to the Labor and its Scope: the board, its parts and wiring, and how to help
    /// someone with them. Read it before you answer questions about a circuit or the board.
    #[tool(annotations(read_only_hint = true))]
    async fn guide(
        &self,
        Parameters(Chapter { topic }): Parameters<Chapter>,
    ) -> Result<String, String> {
        guide::read(topic.as_deref())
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
        check_seconds(seconds)?;
        let File { path, overwrite, settings } = file;
        let (path, setup) = (full(path)?, settings.setup(self.setup)?);
        let length = Duration::from_secs_f64(seconds);
        with_scope_for(&self.connection, seconds, move |source| {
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

#[prompt_router]
impl Server {
    /// Helps you to build, connect or measure something on the Labor.
    #[prompt(name = "help-me-with-the-labor", title = "Help me with the Labor")]
    async fn help(&self, Parameters(Wish { goal }): Parameters<Wish>) -> Vec<PromptMessage> {
        let goal = goal.unwrap_or_else(|| "Ask me first what I want to do.".into());
        let text = format!(
            "Help me with my Erica Synths x Moritz Klein EDU DIY Labor and its Scope. {goal}\n\n\
             First read the topics of this guide that fit, with the tool guide. Then guide me step \
             by step in plain words, and check with the Scope whether each step works.\n\n{}",
            guide::contents()
        );
        vec![PromptMessage::new_text(Role::User, text)]
    }
}

#[tool_handler]
#[prompt_handler]
impl rmcp::ServerHandler for Server {
    fn get_info(&self) -> ServerConfig {
        let can = ServerCapabilities::builder()
            .enable_tools()
            .enable_prompts()
            .enable_resources()
            .build();
        ServerConfig::new(can)
            .with_server_info(Implementation::new("labor-scope", env!("CARGO_PKG_VERSION")))
            .with_instructions(instructions())
    }

    async fn list_resources(
        &self,
        _: Option<PaginatedRequestParams>,
        _: RequestContext<RoleServer>,
    ) -> Result<ListResourcesResult, ErrorData> {
        let overview = ("guide".to_owned(), "Guide to the Labor and its Scope", GUIDE.to_owned());
        let topics = guide::topics()
            .map(|topic| (topic.key.to_owned(), topic.title, format!("{GUIDE}/{}", topic.key)));
        let resource = |(name, title, uri): (String, &str, String)| {
            Resource::new(uri, name).with_title(title).with_mime_type("text/markdown")
        };
        let all = std::iter::once(overview).chain(topics).map(resource).collect();
        Ok(ListResourcesResult::with_all_items(all))
    }

    async fn list_resource_templates(
        &self,
        _: Option<PaginatedRequestParams>,
        _: RequestContext<RoleServer>,
    ) -> Result<ListResourceTemplatesResult, ErrorData> {
        let topic = ResourceTemplate::new(format!("{GUIDE}/{{topic}}"), "guide-topic")
            .with_title("One topic of the guide")
            .with_mime_type("text/markdown");
        Ok(ListResourceTemplatesResult::with_all_items(vec![topic]))
    }

    async fn read_resource(
        &self,
        request: ReadResourceRequestParams,
        _: RequestContext<RoleServer>,
    ) -> Result<ReadResourceResponse, ErrorData> {
        let uri = request.uri;
        let text = match uri.strip_prefix(GUIDE) {
            Some("") => guide::read(None),
            Some(topic) if topic.starts_with('/') => guide::read(Some(&topic[1..])),
            _ => Err(format!("{uri}: unknown. There is only {GUIDE}")),
        };
        let text = text.map_err(|e| ErrorData::resource_not_found(e, None))?;
        let contents = ResourceContents::text(text, uri).with_mime_type("text/markdown");
        Ok(ReadResourceResult::new(vec![contents]).into())
    }
}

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
