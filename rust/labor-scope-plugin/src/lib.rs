//! Labor Scope In: the channels of the Scope as sound on a track of a music program.

use std::{
    ffi::CStr,
    fmt::{self, Write as _},
    io::{Read, Write as _},
    sync::{
        Arc,
        atomic::{AtomicU8, Ordering::Relaxed},
    },
};

use clack_extensions::{
    audio_ports::{
        AudioPortFlags, AudioPortInfo, AudioPortInfoWriter, AudioPortType, PluginAudioPorts,
        PluginAudioPortsImpl,
    },
    params::{
        HostParams, ParamDisplayWriter, ParamInfo, ParamInfoFlags, ParamInfoWriter,
        ParamRescanFlags, PluginAudioProcessorParams, PluginMainThreadParams, PluginParams,
    },
    render::{PluginRender, PluginRenderImpl, RenderMode},
    state::{PluginState, PluginStateImpl},
};
use clack_plugin::{
    events::{Pckn, event_types::ParamValueEvent, spaces::CoreEventSpace},
    prelude::*,
    stream::{InputStream, OutputStream},
};

mod feed;
mod stream;

use feed::{Feed, State};
use stream::Stream;

/// What the knob can choose, with the channels for left and right.
const CHOICES: [(&str, [usize; 2]); 4] =
    [("1", [0, 0]), ("2", [1, 1]), ("3", [2, 2]), ("1 + 2 stereo", [0, 1])];

/// The music program saves these numbers in its projects, so they never change.
const CHANNELS: ClapId = ClapId::new(1);
const STATUS: ClapId = ClapId::new(2);

pub struct LaborScopeIn;

#[derive(Default)]
pub struct Shared {
    choice: AtomicU8,
    /// A [`State`].
    status: AtomicU8,
}

impl PluginShared<'_> for Shared {}

impl Shared {
    fn choose(&self, value: f64) {
        self.choice.store(value.round().clamp(0.0, CHOICES.len() as f64 - 1.0) as u8, Relaxed);
    }

    fn handle(&self, events: &InputEvents) {
        for event in events {
            if let Some(CoreEventSpace::ParamValue(event)) = event.as_core_event()
                && event.param_id() == CHANNELS
            {
                self.choose(event.value());
            }
        }
    }
}

pub struct MainThread<'a> {
    host: HostMainThreadHandle<'a>,
    shared: &'a Shared,
}

impl<'a> PluginMainThread<'a, Shared> for MainThread<'a> {}

pub struct Processor<'a> {
    shared: &'a Shared,
    feed: Arc<Feed>,
    stream: Stream,
}

impl Plugin for LaborScopeIn {
    type AudioProcessor<'a> = Processor<'a>;
    type Shared<'a> = Shared;
    type MainThread<'a> = MainThread<'a>;

    fn declare_extensions(builder: &mut PluginExtensions<Self>, _: Option<&Shared>) {
        builder
            .register::<PluginAudioPorts>()
            .register::<PluginParams>()
            .register::<PluginRender>()
            .register::<PluginState>();
    }
}

impl DefaultPluginFactory for LaborScopeIn {
    fn get_descriptor() -> PluginDescriptor {
        use clack_plugin::plugin::features::{AUDIO_EFFECT, STEREO, UTILITY};
        PluginDescriptor::new("io.github.chri5thian.labor-scope-in", "Labor Scope In")
            .with_vendor("Chri5thian")
            .with_version(env!("CARGO_PKG_VERSION"))
            .with_url(env!("CARGO_PKG_REPOSITORY"))
            .with_description("The channels of a Labor Scope on a track, over its USB cable")
            .with_features([AUDIO_EFFECT, UTILITY, STEREO])
    }

    fn new_shared(_: HostSharedHandle<'_>) -> Result<Shared, PluginError> {
        Ok(Shared::default())
    }

    fn new_main_thread<'a>(
        host: HostMainThreadHandle<'a>,
        shared: &'a Shared,
    ) -> Result<MainThread<'a>, PluginError> {
        Ok(MainThread { host, shared })
    }
}

impl<'a> PluginAudioProcessor<'a, Shared, MainThread<'a>> for Processor<'a> {
    /// The Scope is only in use from here until the plugin is switched off or removed.
    fn activate(
        _: HostAudioProcessorHandle<'a>,
        _: &MainThread<'a>,
        shared: &'a Shared,
        audio: PluginAudioConfiguration,
    ) -> Result<Self, PluginError> {
        let feed = Feed::get()?;
        let stream = Stream::new(feed.listen(), audio.sample_rate);
        Ok(Self { shared, feed, stream })
    }

    fn process(
        &mut self,
        _: Process,
        mut audio: Audio,
        events: Events,
    ) -> Result<ProcessStatus, PluginError> {
        self.shared.handle(events.input);
        let status = self.feed.state() as u8;
        if self.shared.status.swap(status, Relaxed) != status {
            let event = ParamValueEvent::new(0, STATUS, Pckn::match_all(), status as f64);
            events.output.try_push(event).ok();
        }

        let mut port = audio.output_port(0).ok_or(PluginError::Message("No output"))?;
        let mut channels =
            port.channels()?.into_f32().ok_or(PluginError::Message("No 32 bit output"))?;
        let (mut left, mut right) = channels.split_at_mut(1);
        let (Some(left), Some(right)) = (left.channel_mut(0), right.channel_mut(0)) else {
            return Err(PluginError::Message("The output is not stereo"));
        };
        let [l, r] = CHOICES[self.shared.choice.load(Relaxed) as usize].1;
        self.stream.fill(left, right, |frame| [frame[l], frame[r]]);
        Ok(ProcessStatus::Continue)
    }
}

impl PluginAudioPortsImpl for MainThread<'_> {
    /// What comes in is not used, but without an input a music program could take it for an instrument.
    fn count(&self, _is_input: bool) -> u32 {
        1
    }

    fn get(&self, index: u32, _is_input: bool, writer: &mut AudioPortInfoWriter) {
        if index == 0 {
            writer.set(&AudioPortInfo {
                id: ClapId::new(0),
                name: b"Main",
                channel_count: 2,
                flags: AudioPortFlags::IS_MAIN,
                port_type: Some(AudioPortType::STEREO),
                in_place_pair: None,
            });
        }
    }
}

impl PluginMainThreadParams for MainThread<'_> {
    fn count(&self) -> u32 {
        2
    }

    fn get_info(&self, index: u32, info: &mut ParamInfoWriter) {
        let list = ParamInfoFlags::IS_STEPPED | ParamInfoFlags::IS_ENUM;
        let (id, name, flags, count): (_, &[u8], _, _) = match index {
            0 => (CHANNELS, b"Channel", list | ParamInfoFlags::IS_AUTOMATABLE, CHOICES.len()),
            1 => (STATUS, b"Scope", list | ParamInfoFlags::IS_READONLY, State::ALL.len()),
            _ => return,
        };
        info.set(&ParamInfo {
            id,
            flags,
            cookie: Default::default(),
            name,
            module: b"",
            min_value: 0.0,
            max_value: count as f64 - 1.0,
            default_value: 0.0,
        });
    }

    fn get_value(&self, id: ClapId) -> Option<f64> {
        let value = match id {
            CHANNELS => &self.shared.choice,
            STATUS => &self.shared.status,
            _ => return None,
        };
        Some(value.load(Relaxed) as f64)
    }

    fn value_to_text(&self, id: ClapId, value: f64, out: &mut ParamDisplayWriter) -> fmt::Result {
        let text = texts(id).nth(value.round() as usize).ok_or(fmt::Error)?;
        out.write_str(text)
    }

    fn text_to_value(&self, id: ClapId, text: &CStr) -> Option<f64> {
        let text = text.to_str().ok()?.trim();
        texts(id).position(|other| other.eq_ignore_ascii_case(text)).map(|i| i as f64)
    }

    fn flush(&self, events: &InputEvents, _: &mut OutputEvents) {
        self.shared.handle(events);
    }
}

impl PluginAudioProcessorParams for Processor<'_> {
    fn flush(&mut self, events: &InputEvents, _: &mut OutputEvents) {
        self.shared.handle(events);
    }
}

fn texts(id: ClapId) -> impl Iterator<Item = &'static str> {
    let choices = CHOICES.iter().filter(move |_| id == CHANNELS).map(|(text, _)| *text);
    choices.chain(State::ALL.into_iter().filter(move |_| id == STATUS).map(State::text))
}

/// The Scope cannot play faster for an export.
impl PluginRenderImpl for MainThread<'_> {
    fn has_hard_realtime_requirement(&self) -> bool {
        true
    }

    fn set(&self, mode: RenderMode) -> Result<(), PluginError> {
        match mode {
            RenderMode::Realtime => Ok(()),
            RenderMode::Offline => Err(PluginError::Message("Only in real time")),
        }
    }
}

/// One byte: the choice.
impl PluginStateImpl for MainThread<'_> {
    fn save(&self, output: &mut OutputStream) -> Result<(), PluginError> {
        Ok(output.write_all(&[self.shared.choice.load(Relaxed)])?)
    }

    fn load(&self, input: &mut InputStream) -> Result<(), PluginError> {
        let mut choice = [0];
        input.read_exact(&mut choice)?;
        if choice[0] as usize >= CHOICES.len() {
            return Err(PluginError::Message("Not a state of this plugin"));
        }
        self.shared.choose(choice[0] as f64);
        // So that the music program shows it.
        if let Some(params) = self.host.get_extension::<HostParams>() {
            params.rescan(&self.host, ParamRescanFlags::VALUES);
        }
        Ok(())
    }
}

clack_export_entry!(SinglePluginEntry<LaborScopeIn>);
