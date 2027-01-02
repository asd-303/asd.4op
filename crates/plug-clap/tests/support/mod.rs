//! A host for tests, and the plugin that it loads.

// Each test file uses a part of it.
#![allow(dead_code)]

pub mod probe;

use clack_extensions::params::{
    HostParams, HostParamsImplMainThread, HostParamsImplShared, ParamClearFlags, ParamRescanFlags,
};
use clack_extensions::state::{HostState, HostStateImpl, PluginState};
use clack_host::events::Match;
use clack_host::events::UnknownEvent;
use clack_host::events::event_types::{NoteOffEvent, NoteOnEvent, ParamValueEvent, TransportEvent};
use clack_host::events::io::{OutputEventBuffer, TryPushError};
use clack_host::prelude::*;
use clack_plugin::entry::SinglePluginEntry;
use plug_clap::Clap;
use probe::{Inside, Probe};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// What the probe asks of its host.
#[derive(Default)]
pub struct Asked {
    callbacks: AtomicUsize,
    dirty: AtomicUsize,
    rescans: Mutex<Vec<ParamRescanFlags>>,
}

impl Asked {
    /// How often it asked to be called on the main thread, since the last time.
    pub fn callbacks(&self) -> usize {
        self.callbacks.swap(0, Ordering::Relaxed)
    }

    /// How often it said that its state has changed, since the last time.
    pub fn dirty(&self) -> usize {
        self.dirty.swap(0, Ordering::Relaxed)
    }

    /// What the host was to read again, since the last time.
    pub fn rescans(&self) -> Vec<ParamRescanFlags> {
        std::mem::take(&mut self.rescans.lock().unwrap())
    }
}

pub struct Shared(Arc<Asked>);
pub struct Main(Arc<Asked>);
pub struct Handlers;

impl HostHandlers for Handlers {
    type Shared<'a> = Shared;
    type MainThread<'a> = Main;
    type AudioProcessor<'a> = ();

    fn declare_extensions(builder: &mut HostExtensions<Self>, _shared: &Shared) {
        builder.register::<HostParams>().register::<HostState>();
    }
}

impl SharedHandler<'_> for Shared {
    fn request_restart(&self) {}
    fn request_process(&self) {}
    fn request_callback(&self) {
        self.0.callbacks.fetch_add(1, Ordering::Relaxed);
    }
}

impl HostParamsImplShared for Shared {
    fn request_flush(&self) {}
}

impl MainThreadHandler<'_> for Main {}

impl HostParamsImplMainThread for Main {
    fn rescan(&self, flags: ParamRescanFlags) {
        self.0.rescans.lock().unwrap().push(flags);
    }

    fn clear(&self, _param_id: ClapId, _flags: ParamClearFlags) {}
}

impl HostStateImpl for Main {
    fn mark_dirty(&self) {
        self.0.dirty.fetch_add(1, Ordering::Relaxed);
    }
}

/// A list of events that takes no more than so many.
pub struct ShortList {
    pub events: EventBuffer,
    pub room: u32,
}

impl ShortList {
    pub fn new(room: u32) -> Self {
        let events = EventBuffer::new();
        Self { events, room }
    }
}

impl OutputEventBuffer for ShortList {
    fn try_push(&mut self, event: &UnknownEvent) -> Result<(), TryPushError> {
        if self.events.len() >= self.room {
            return Err(TryPushError::new());
        }
        self.events.push(event);
        Ok(())
    }
}

pub struct Rig {
    pub plugin: PluginInstance<Handlers>,
    pub inside: Arc<Inside>,
    pub asked: Arc<Asked>,
    pub processor: Option<StartedPluginAudioProcessor<Handlers>>,
}

/// What a channel holds before the plugin writes to it.
pub const LEFT_OVER: f32 = 9.0;

impl Rig {
    /// Not yet activated.
    pub fn idle() -> Self {
        let info = HostInfo::new("probe-test", "", "", "").unwrap();
        let entry = PluginEntry::load_from_clack::<SinglePluginEntry<Clap<Probe>>>(c"").unwrap();
        let asked = Arc::<Asked>::default();
        let plugin = PluginInstance::<Handlers>::new(
            |_| Shared(Arc::clone(&asked)),
            |shared| Main(Arc::clone(&shared.0)),
            &entry,
            c"test.probe",
            &info,
        );
        Self {
            plugin: plugin.unwrap(),
            inside: probe::last_made(),
            asked,
            processor: None,
        }
    }

    /// It plays, in blocks that are said to have no more than `max_frames`.
    pub fn playing(max_frames: u32) -> Self {
        let mut rig = Self::idle();
        rig.play(max_frames);
        rig.inside.calls();
        rig
    }

    pub fn play(&mut self, max_frames: u32) {
        let config = PluginAudioConfiguration {
            sample_rate: 48_000.0,
            min_frames_count: 1,
            max_frames_count: max_frames,
        };
        let stopped = self.plugin.activate(|_, _| (), config).unwrap();
        self.processor = Some(stopped.start_processing().unwrap());
    }

    pub fn stop(&mut self) {
        let stopped = self.processor.take().unwrap().stop_processing();
        self.plugin.deactivate(stopped);
    }

    /// One block into as many channels as `out` has, which may have any length.
    pub fn process(
        &mut self,
        out: &mut [Vec<f32>],
        events: &EventBuffer,
        sent: &mut OutputEvents,
        transport: Option<&TransportEvent>,
    ) -> ProcessStatus {
        let mut ports = AudioPorts::with_capacity(out.len(), 1);
        let mut outputs = ports.with_output_buffers([AudioPortBuffer {
            channels: AudioPortBufferType::f32_output_only(
                out.iter_mut().map(|side| side.as_mut_slice()),
            ),
            latency: 0,
        }]);
        let inputs = InputAudioBuffers::empty();
        let processor = self.processor.as_mut().unwrap();
        let input = events.as_input();
        let status = processor.process(&inputs, &mut outputs, &input, sent, None, transport);
        status.unwrap()
    }

    /// One stereo block.
    pub fn block(&mut self, frames: usize, events: &EventBuffer) -> [Vec<f32>; 2] {
        let mut out = [vec![LEFT_OVER; frames], vec![LEFT_OVER; frames]];
        self.process(&mut out, events, &mut OutputEvents::void(), None);
        out
    }

    pub fn state(&mut self) -> PluginState {
        self.plugin.plugin_handle().get_extension().unwrap()
    }
}

pub fn events<E: AsRef<UnknownEvent>>(events: impl IntoIterator<Item = E>) -> EventBuffer {
    let mut list = EventBuffer::new();
    for event in events {
        list.push(event.as_ref());
    }
    list
}

pub fn key(key: u16) -> Pckn {
    Pckn::new(0u16, 0u16, key, Match::All)
}

pub fn note_on(time: u32) -> NoteOnEvent {
    NoteOnEvent::new(time, key(60), 0.5)
}

pub fn note_off(time: u32) -> NoteOffEvent {
    NoteOffEvent::new(time, key(60), 0.0)
}

pub fn value(time: u32, id: u32, value: f64) -> ParamValueEvent {
    ParamValueEvent::new(time, ClapId::new(id), Pckn::match_all(), value)
}
