//! A host with one asd.4op, and the user in front of its screen.

use asd4op_clap::Synth;
use asd4op_clap::entry::SynthFactory;
use asd4op_clap::live_screen::LiveScreen;
use asd4op_clap::params::{PARAMS, ParamDef, Params};
use asd4op_clap::preset_folder::PresetFolder;
use asd4op_clap::preset_library::PresetLibrary;
use asd4op_clap::settings::SettingsFile;
use asd4op_ui::{Accent, Button, Controls, Input, Key, Modifiers, Point};
use clack_extensions::gui::{GuiApiType, GuiConfiguration, GuiSize, PluginGui};
use clack_extensions::state::PluginState;
use clack_host::events::Match;
use clack_host::events::UnknownEvent;
use clack_host::events::event_types::ParamValueEvent;
use clack_host::events::io::{OutputEventBuffer, TryPushError};
use clack_host::events::spaces::CoreEventSpace;
use clack_host::prelude::*;
use clack_plugin::entry::prelude::{Entry, EntryFactories, EntryLoadError, PluginFactoryWrapper};
use std::ffi::{CStr, CString};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Instant;

pub const FRAMES: usize = 64;

/// Places on the screen of a new asd.4op. `AMBER` is there once the logo was clicked.
pub const OPERATOR_A: Point = Point::new(146.0, 278.0);
pub const OPERATOR_B: Point = Point::new(76.0, 190.0);
pub const LOGO: Point = Point::new(39.0, 29.0);
pub const AMBER: Point = Point::new(82.0, 24.0);
pub const ALGORITHM_NAME: Point = Point::new(146.0, 470.0);

pub struct Handlers;

impl HostHandlers for Handlers {
    type Shared<'a> = ();
    type MainThread<'a> = ();
    type AudioProcessor<'a> = ();
}

/// A settings file for one test, in a place no one else uses.
pub struct TestSettings(PathBuf);

impl TestSettings {
    pub fn new() -> Self {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let number = COUNT.fetch_add(1, Ordering::Relaxed);
        let name = format!("asd4op-screen-{}-{number}.conf", std::process::id());
        Self(std::env::temp_dir().join(name))
    }

    pub fn file(&self) -> SettingsFile {
        SettingsFile::at(&self.0)
    }
}

impl Drop for TestSettings {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// asd.4op as hosts get it, but the path the host loads it from is that of the settings file.
struct TestEntry(PluginFactoryWrapper<SynthFactory>);

impl Entry for TestEntry {
    fn new(path: Option<&CStr>) -> Result<Self, EntryLoadError> {
        let settings = SettingsFile::at(path.unwrap().to_str().unwrap());
        Ok(Self(PluginFactoryWrapper::new(SynthFactory::new(
            settings,
            PresetFolder::none(),
        ))))
    }

    fn declare_factories<'a>(&'a self, builder: &mut EntryFactories<'a>) {
        builder.register_factory(&self.0);
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sent {
    Begin(usize),
    Value(usize, f64),
    End(usize),
}

#[derive(Default)]
struct Outbox(Vec<Sent>);

impl OutputEventBuffer for Outbox {
    fn try_push(&mut self, event: &UnknownEvent) -> Result<(), TryPushError> {
        let index = |id: Option<ClapId>| u32::from(id.unwrap()) as usize;
        self.0.push(match event.as_core_event().unwrap() {
            CoreEventSpace::ParamGestureBegin(e) => Sent::Begin(index(e.param_id())),
            CoreEventSpace::ParamValue(e) => Sent::Value(index(e.param_id()), e.value()),
            CoreEventSpace::ParamGestureEnd(e) => Sent::End(index(e.param_id())),
            other => panic!("unexpected event {other:?}"),
        });
        Ok(())
    }
}

pub struct Host {
    plugin: PluginInstance<Handlers>,
    processor: PluginAudioProcessor<Handlers>,
}

impl Host {
    /// One block with the given events: the sound, and what the plugin sent.
    pub fn block(&mut self, events: &EventBuffer) -> (Vec<f32>, Vec<Sent>) {
        let mut out = [vec![0f32; FRAMES], vec![0f32; FRAMES]];
        let mut ports = AudioPorts::with_capacity(2, 1);
        let mut outputs = ports.with_output_buffers([AudioPortBuffer {
            channels: AudioPortBufferType::f32_output_only(
                out.iter_mut().map(|b| b.as_mut_slice()),
            ),
            latency: 0,
        }]);
        let mut outbox = Outbox::default();
        self.processor
            .as_started_mut()
            .unwrap()
            .process(
                &InputAudioBuffers::empty(),
                &mut outputs,
                &events.as_input(),
                &mut OutputEvents::from_buffer(&mut outbox),
                None,
                None,
            )
            .unwrap();
        let [left, _] = out;
        (left, outbox.0)
    }

    /// The host stops playing for a while.
    pub fn pause(&mut self) {
        self.processor.ensure_processing_stopped();
    }

    pub fn resume(&mut self) {
        self.processor.ensure_processing_started().unwrap();
    }

    /// The host closes the window, also one whose screen is a test's own.
    pub fn close_window(&mut self) {
        let handle = self.plugin.plugin_handle();
        let gui: PluginGui = handle.get_extension().unwrap();
        gui.destroy(&handle);
    }

    pub fn handle(&mut self) -> PluginMainThreadHandle<'_> {
        self.plugin.plugin_handle()
    }

    pub fn save(&mut self) -> Vec<u8> {
        let handle = self.plugin.plugin_handle();
        let state: PluginState = handle.get_extension().unwrap();
        let mut blob = Vec::new();
        state.save(&handle, &mut blob).unwrap();
        blob
    }

    pub fn load(&mut self, blob: &[u8]) {
        let handle = self.plugin.plugin_handle();
        let state: PluginState = handle.get_extension().unwrap();
        state.load(&handle, &mut &blob[..]).unwrap();
    }
}

/// An asd.4op that is playing, and its parameters as the window gets them.
pub fn playing() -> (Host, Arc<Params>) {
    playing_with(PARAMS)
}

/// The same with a table of other parameters.
pub fn playing_with(table: &'static [ParamDef]) -> (Host, Arc<Params>) {
    let (mut plugin, params) = crate::support::load::<Handlers>(table, |_| (), |_| ());
    let config = PluginAudioConfiguration {
        sample_rate: 48_000.0,
        min_frames_count: 1,
        max_frames_count: FRAMES as u32,
    };
    let stopped = plugin.activate(|_, _| (), config).unwrap();
    let processor = stopped.start_processing().unwrap().into();
    (Host { plugin, processor }, params)
}

/// The plugin's window as its host sees it.
pub struct HostWindow {
    plugin: PluginInstance<Handlers>,
    gui: PluginGui,
}

impl HostWindow {
    /// Opened by a host that says how the screen is scaled.
    pub fn open(settings: &TestSettings, scale: f64) -> Self {
        let info = HostInfo::new("asd4op-test", "", "", "").unwrap();
        let path = CString::new(settings.0.to_str().unwrap()).unwrap();
        let entry = PluginEntry::load_from_clack::<TestEntry>(&path).unwrap();
        let descriptor = <Synth as clack_plugin::entry::DefaultPluginFactory>::get_descriptor();
        let id = descriptor.id().unwrap();
        let mut plugin =
            PluginInstance::<Handlers>::new(|_| (), |_| (), &entry, id, &info).unwrap();
        let gui: PluginGui = plugin.plugin_handle().get_extension().unwrap();
        let mut window = Self { plugin, gui };
        window.create();
        window.set_scale(scale);
        window
    }

    pub fn create(&mut self) {
        let configuration = GuiConfiguration {
            api_type: GuiApiType::default_for_current_platform().unwrap(),
            is_floating: false,
        };
        let handle = self.plugin.plugin_handle();
        self.gui.create(&handle, configuration).unwrap();
    }

    pub fn set_scale(&mut self, scale: f64) {
        let handle = self.plugin.plugin_handle();
        self.gui.set_scale(&handle, scale).unwrap();
    }

    pub fn size(&mut self) -> (u32, u32) {
        let size = self.gui.get_size(&self.plugin.plugin_handle()).unwrap();
        (size.width, size.height)
    }

    pub fn set_size(&mut self, (width, height): (u32, u32)) {
        let size = GuiSize { width, height };
        let handle = self.plugin.plugin_handle();
        self.gui.set_size(&handle, size).unwrap();
    }

    pub fn close(&mut self) {
        self.gui.destroy(&self.plugin.plugin_handle());
    }
}

/// A window's screen and the pixels it has been given, kept up to date as the window does.
pub struct TestScreen {
    pub live: LiveScreen,
    width: u16,
    height: u16,
    pub pixels: Vec<u32>,
}

impl TestScreen {
    pub fn new(params: &Arc<Params>, settings: SettingsFile, size: (u16, u16)) -> Self {
        Self::with_presets(params, settings, PresetFolder::none(), size)
    }

    pub fn with_presets(
        params: &Arc<Params>,
        settings: SettingsFile,
        presets: impl Into<PresetLibrary>,
        (width, height): (u16, u16),
    ) -> Self {
        let mut live = LiveScreen::new(Arc::clone(params), settings, presets);
        live.resize(width, height);
        let mut screen = Self {
            live,
            width,
            height,
            pixels: vec![0; usize::from(width) * usize::from(height)],
        };
        assert!(screen.update(), "the first picture");
        screen
    }

    /// Shows what changed. Returns whether anything did.
    pub fn update(&mut self) -> bool {
        let changed = self.live.update();
        for area in &changed {
            assert!(area.width > 0 && area.height > 0);
            assert!(area.x + area.width <= self.width && area.y + area.height <= self.height);
            self.live.copy(*area, &mut self.pixels);
        }
        !changed.is_empty()
    }

    pub fn move_to(&mut self, at: Point) {
        self.live.handle(Input::Move {
            at,
            modifiers: Modifiers::default(),
        });
    }

    pub fn press(&mut self, at: Point) {
        self.live.handle(Input::Press {
            at,
            button: Button::Left,
            modifiers: Modifiers::default(),
            time: Instant::now(),
        });
    }

    pub fn release(&mut self) {
        self.live.handle(Input::Release {
            button: Button::Left,
        });
    }

    pub fn click(&mut self, at: Point) {
        self.press(at);
        self.release();
    }

    pub fn key(&mut self, key: Key) -> bool {
        self.live.handle(Input::Key {
            key,
            modifiers: Modifiers::default(),
        })
    }
}

/// The picture of a screen that shows these parameters, drawn afresh at 100 %.
pub fn picture_of(params: &Params, controls: &Controls) -> Vec<u32> {
    let mut screen = asd4op_ui::Screen::new(1.0);
    screen.draw(&controls.view(&|id| params.get(id)));
    let (pixels, _) = screen.pixels().as_chunks::<4>();
    let number = |[r, g, b, a]: &[u8; 4]| u32::from_be_bytes([*a, *r, *g, *b]);
    pixels.iter().map(number).collect()
}

/// A screen as it is when the window opens: operator A, its envelope, the default colour.
pub fn untouched() -> Controls {
    Controls::new(Accent::default())
}

/// Drawing parts may round a colour differently than drawing everything, by one step.
#[track_caller]
pub fn assert_same_picture(shown: &[u32], expected: &[u32]) {
    assert_eq!(shown.len(), expected.len());
    let far = |(a, b): (&u32, &u32)| {
        let (a, b) = (a.to_be_bytes(), b.to_be_bytes());
        a.iter().zip(b).any(|(a, b)| a.abs_diff(b) > 1)
    };
    let wrong = shown.iter().zip(expected).filter(|pair| far(*pair)).count();
    assert_eq!(wrong, 0, "pixels differ");
}

/// One change of a parameter by the host.
pub fn automation(id: usize, value: f64) -> EventBuffer {
    let mut events = EventBuffer::new();
    let everything = Pckn::new(Match::All, Match::All, Match::All, Match::All);
    let id = ClapId::new(id as u32);
    events.push(&ParamValueEvent::new(0, id, everything, value));
    events
}
