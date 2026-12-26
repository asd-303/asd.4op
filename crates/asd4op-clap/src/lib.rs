// No unsafe code of our own. `deny`, not `forbid`: the CLAP entry point is a C ABI export that
// clack's `clack_export_entry!` must mark unsafe; that macro is the only exception.
#![deny(unsafe_code)]
//! asd.4op as a CLAP plugin. Other formats (VST3, AU, stand-alone) come from clap-wrapper.

mod drawn_levels;
mod drawn_phases;
mod edits;
pub mod entry;
pub mod factory_sounds;
mod flush_timer;
mod gui;
#[cfg(all(test, target_os = "linux"))]
mod held_key_on_x11;
#[cfg(target_os = "linux")]
pub mod key_events;
pub mod keyboard_focus;
pub mod live_screen;
pub mod params;
mod preset_browser;
pub mod preset_folder;
pub mod preset_library;
mod preset_name;
mod project_parts;
mod replacements;
mod screen_keyboard;
mod selection;
pub mod settings;
mod sound_rules;
pub mod system_opener;
mod transport;
mod user_files;
mod window;
mod window_focus;
mod window_input;
#[cfg(target_os = "linux")]
mod x11_focus;
#[cfg(target_os = "linux")]
mod x11_keycodes;

use asd4op_engine::Engine;
use clack_extensions::gui::PluginGui;
use clack_extensions::state::{PluginState, PluginStateImpl};
use clack_extensions::timer::PluginTimer;
use clack_extensions::{audio_ports::*, note_ports::*, params::*};
use clack_plugin::events::Match;
use clack_plugin::events::event_types::{NoteExpressionEvent, NoteExpressionType};
use clack_plugin::events::spaces::CoreEventSpace;
use clack_plugin::prelude::*;
use clack_plugin::stream::{InputStream, OutputStream};
use entry::SynthEntry;
use gui::Gui;
use params::Params;
use preset_folder::PresetFolder;
use preset_library::PresetLibrary;
use screen_keyboard::Players;
use settings::SettingsFile;
use std::ffi::CStr;
use std::fmt::Write as _;
use std::io::{Read, Write as _};
use std::sync::Arc;
use system_opener::SystemOpener;
use transport::transport;

pub struct Synth;

impl Plugin for Synth {
    type AudioProcessor<'a> = SynthAudio<'a>;
    type Shared<'a> = SynthShared;
    type MainThread<'a> = SynthMain<'a>;

    fn declare_extensions(builder: &mut PluginExtensions<Self>, _shared: Option<&SynthShared>) {
        builder
            .register::<PluginAudioPorts>()
            .register::<PluginGui>()
            .register::<PluginNotePorts>()
            .register::<PluginParams>()
            .register::<PluginState>()
            .register::<PluginTimer>();
    }
}

impl DefaultPluginFactory for Synth {
    fn get_descriptor() -> PluginDescriptor {
        use clack_plugin::plugin::features::*;
        PluginDescriptor::new("dev.asd303.4op", "asd.4op")
            .with_vendor("ASD.303")
            .with_version(env!("CARGO_PKG_VERSION"))
            .with_description("Four-operator FM and additive synthesizer")
            .with_features([INSTRUMENT, SYNTHESIZER, STEREO])
    }

    /// Without a settings file or presets. Hosts get theirs from `SynthFactory`.
    fn new_shared(_host: HostSharedHandle) -> Result<SynthShared, PluginError> {
        Ok(SynthShared::new(
            Params::default(),
            SettingsFile::none(),
            PresetFolder::none(),
        ))
    }

    fn new_main_thread<'a>(
        host: HostMainThreadHandle<'a>,
        shared: &'a SynthShared,
    ) -> Result<SynthMain<'a>, PluginError> {
        Ok(SynthMain {
            shared,
            gui: Gui::new(host),
        })
    }
}

pub struct SynthShared {
    params: Arc<Params>,
    settings: SettingsFile,
    presets: PresetLibrary,
    opener: SystemOpener,
}

impl SynthShared {
    /// `settings` is where the user's own choices are kept, which are not part of a project, and
    /// `presets` where the sounds are that belong to none.
    pub fn new(params: Params, settings: SettingsFile, presets: impl Into<PresetLibrary>) -> Self {
        Self {
            params: Arc::new(params),
            settings,
            presets: presets.into(),
            opener: SystemOpener::none(),
        }
    }

    /// With a way to open the page of the downloads.
    pub fn opening_with(self, opener: SystemOpener) -> Self {
        Self { opener, ..self }
    }

    /// The parameters, for the screen to read and edit from the thread its window runs on.
    pub fn params(&self) -> &Arc<Params> {
        &self.params
    }
}

impl PluginShared<'_> for SynthShared {}

pub struct SynthMain<'a> {
    shared: &'a SynthShared,
    gui: Gui<'a>,
}

impl<'a> PluginMainThread<'a, SynthShared> for SynthMain<'a> {}

pub struct SynthAudio<'a> {
    engine: Engine,
    players: Players,
    shared: &'a SynthShared,
}

impl<'a> PluginAudioProcessor<'a, SynthShared, SynthMain<'a>> for SynthAudio<'a> {
    fn activate(
        _host: HostAudioProcessorHandle<'a>,
        _main_thread: &SynthMain,
        shared: &'a SynthShared,
        audio_config: PluginAudioConfiguration,
    ) -> Result<Self, PluginError> {
        Ok(Self {
            players: Players::new(&shared.params.keyboard),
            engine: Engine::with_drawn_waves(
                audio_config.sample_rate as f32,
                Arc::clone(shared.params.drawn_waves()),
            ),
            shared,
        })
    }

    fn process(
        &mut self,
        process: Process,
        mut audio: Audio,
        events: Events,
    ) -> Result<ProcessStatus, PluginError> {
        let mut port = audio
            .output_port(0)
            .ok_or(PluginError::Message("No output port"))?;
        let mut channels = port
            .channels()?
            .into_f32()
            .ok_or(PluginError::Message("Expected f32 output"))?;

        // Before any note event: a note played right after a state load or a parameter change
        // between blocks starts on the new patch, not the previous one.
        self.follow_params();
        self.engine.set_transport(&transport(process.transport));
        (self.players).play_screen(&self.shared.params.keyboard, &mut self.engine);
        {
            let (mut first, mut rest) = channels.split_at_mut(1);
            let left = first
                .channel_mut(0)
                .ok_or(PluginError::Message("No output channel"))?;
            // A host that gives one channel gets both sides added up in it.
            let mut right = rest.channel_mut(0);
            for batch in events.input.batch() {
                for event in batch.events() {
                    self.handle_event(event);
                }
                self.follow_params();
                let bounds = batch.sample_bounds();
                match right.as_deref_mut() {
                    Some(right) => self
                        .engine
                        .render_stereo(&mut left[bounds], &mut right[bounds]),
                    None => self.engine.render(&mut left[bounds]),
                }
            }
        }

        // asd.4op is stereo: any further channels are silent.
        if channels.channel_count() > 2 {
            let (_, rest) = channels.split_at_mut(2);
            for other in rest {
                other.fill(0.0);
            }
        }

        // At the last frame, so that a host which sorts by time also ends up at the edit.
        let last_frame = audio.frames_count().saturating_sub(1);
        self.shared.params.report_edits(last_frame, events.output);

        // A key on the screen may be pressed at any time, and has to sound at once.
        let may_play = self.shared.params.keyboard.is_open();
        Ok(if may_play || self.engine.active_voices() > 0 {
            ProcessStatus::Continue
        } else {
            ProcessStatus::Sleep
        })
    }

    fn start_processing(&mut self) -> Result<(), PluginError> {
        self.players.begin(&self.shared.params.keyboard);
        Ok(())
    }

    fn stop_processing(&mut self) {
        (self.players).silence(&self.shared.params.keyboard, &mut self.engine);
    }
}

impl SynthAudio<'_> {
    /// While all of the sound is being replaced, the old one goes on for another block.
    fn follow_params(&mut self) {
        if let Some(patch) = self.shared.params.whole_patch() {
            self.engine.set_patch(&patch);
        }
    }

    fn handle_event(&mut self, event: &UnknownEvent) {
        let (engine, players) = (&mut self.engine, &mut self.players);
        let keyboard = &self.shared.params.keyboard;
        match event.as_core_event() {
            Some(CoreEventSpace::NoteOn(e)) => {
                if let Match::Specific(key) = e.key() {
                    players.press(key as u8, e.velocity() as f32, keyboard, engine);
                }
            }
            Some(CoreEventSpace::NoteOff(e)) => match e.key() {
                Match::Specific(key) => players.release(key as u8, keyboard, engine),
                Match::All => players.release_all(keyboard, engine),
            },
            Some(CoreEventSpace::NoteChoke(_)) => players.silence(keyboard, engine),
            Some(CoreEventSpace::NoteExpression(e)) => self.handle_expression(e),
            Some(CoreEventSpace::Midi(e)) => self.handle_midi(e.data()),
            Some(CoreEventSpace::Transport(e)) => {
                engine.set_transport(&transport(Some(e)));
            }
            Some(CoreEventSpace::ParamValue(e)) => {
                if let Some(id) = e.param_id() {
                    self.shared.params.set(u32::from(id) as usize, e.value())
                }
            }
            _ => {}
        }
    }

    /// Hosts send aftertouch of a key in this form if they prefer it to MIDI. So does the
    /// wrapper of the VST3 plugin.
    fn handle_expression(&mut self, event: &NoteExpressionEvent) {
        if event.expression_type() == Some(NoteExpressionType::Pressure) {
            let pressure = event.value() as f32;
            match event.key() {
                Match::Specific(key) => self.engine.key_aftertouch(key as u8, pressure),
                Match::All => self.engine.aftertouch(pressure),
            }
        }
    }

    fn handle_midi(&mut self, [status, d1, d2]: [u8; 3]) {
        let (engine, players) = (&mut self.engine, &mut self.players);
        let keyboard = &self.shared.params.keyboard;
        let share = |value: u8| f32::from(value) / 127.0;
        match (status & 0xF0, d1, d2) {
            (0x90, key, vel) if vel > 0 => players.press(key, share(vel), keyboard, engine),
            (0x80, key, _) | (0x90, key, 0) => players.release(key, keyboard, engine),
            (0xA0, key, pressure) => engine.key_aftertouch(key, share(pressure)),
            (0xD0, pressure, _) => engine.aftertouch(share(pressure)),
            (0xE0, low, high) => players.bend(bend(low, high), keyboard, engine),
            (0xB0, 1, position) => players.mod_wheel(share(position), keyboard, engine),
            // All sound off / all notes off.
            (0xB0, 120, _) => players.silence(keyboard, engine),
            (0xB0, 123, _) => players.release_all(keyboard, engine),
            (0xB0, 121, _) => players.reset_wheels(keyboard, engine),
            _ => {}
        }
    }
}

/// The position of the bend wheel, -1..=1, from the two halves of its 14 bits. The middle is
/// 8192, so there is one step less above it than below.
fn bend(low: u8, high: u8) -> f32 {
    let steps = f32::from(u16::from(high & 0x7F) << 7 | u16::from(low & 0x7F)) - 8192.0;
    steps / if steps > 0.0 { 8191.0 } else { 8192.0 }
}

impl PluginAudioPortsImpl for SynthMain<'_> {
    fn count(&self, is_input: bool) -> u32 {
        if is_input { 0 } else { 1 }
    }

    fn get(&self, index: u32, is_input: bool, writer: &mut AudioPortInfoWriter) {
        if !is_input && index == 0 {
            writer.set(&AudioPortInfo {
                id: ClapId::new(1),
                name: b"main",
                channel_count: 2,
                flags: AudioPortFlags::IS_MAIN,
                port_type: Some(AudioPortType::STEREO),
                in_place_pair: None,
            });
        }
    }
}

impl PluginNotePortsImpl for SynthMain<'_> {
    fn count(&self, is_input: bool) -> u32 {
        if is_input { 1 } else { 0 }
    }

    fn get(&self, index: u32, is_input: bool, writer: &mut NotePortInfoWriter) {
        if is_input && index == 0 {
            writer.set(&NotePortInfo {
                id: ClapId::new(1),
                name: b"main",
                preferred_dialect: Some(NoteDialect::Clap),
                supported_dialects: NoteDialects::CLAP | NoteDialects::MIDI,
            })
        }
    }
}

impl PluginMainThreadParams for SynthMain<'_> {
    fn count(&self) -> u32 {
        self.shared.params.table().len() as u32
    }

    fn get_info(&self, param_index: u32, info: &mut ParamInfoWriter) {
        let Some(d) = self.shared.params.table().get(param_index as usize) else {
            return;
        };
        let mut flags = ParamInfoFlags::IS_AUTOMATABLE;
        if d.kind.is_stepped() {
            flags |= ParamInfoFlags::IS_STEPPED;
        }
        info.set(&ParamInfo {
            id: ClapId::new(d.id as u32),
            flags,
            cookie: Default::default(),
            name: d.name.as_bytes(),
            module: d.module.as_bytes(),
            min_value: d.min,
            max_value: d.max,
            default_value: d.in_new_sound(),
        })
    }

    fn get_value(&self, param_id: ClapId) -> Option<f64> {
        let (_, value) = self.shared.params.find(u32::from(param_id) as usize)?;
        Some(value.get())
    }

    fn value_to_text(
        &self,
        param_id: ClapId,
        value: f64,
        writer: &mut ParamDisplayWriter,
    ) -> std::fmt::Result {
        let id = u32::from(param_id) as usize;
        let (d, _) = self.shared.params.find(id).ok_or(std::fmt::Error)?;
        let rules = self.shared.params.rules();
        write!(writer, "{}", rules.format_value(d.shown_as, value))
    }

    fn text_to_value(&self, param_id: ClapId, text: &CStr) -> Option<f64> {
        let (d, _) = self.shared.params.find(u32::from(param_id) as usize)?;
        let rules = self.shared.params.rules();
        rules.parse_value(d.shown_as, text.to_str().ok()?)
    }

    fn flush(&self, input: &InputEvents, output: &mut OutputEvents) {
        for event in input {
            if let Some(CoreEventSpace::ParamValue(e)) = event.as_core_event()
                && let Some(id) = e.param_id()
            {
                self.shared.params.set(u32::from(id) as usize, e.value())
            }
        }
        self.shared.params.report_edits(0, output);
    }
}

impl PluginAudioProcessorParams for SynthAudio<'_> {
    fn flush(&mut self, input: &InputEvents, output: &mut OutputEvents) {
        for event in input {
            self.handle_event(event)
        }
        self.shared.params.report_edits(0, output);
    }
}

impl PluginStateImpl for SynthMain<'_> {
    fn save(&self, output: &mut OutputStream) -> Result<(), PluginError> {
        let params = &self.shared.params;
        output.write_all(&params.save())?;
        output.write_all(&params.selection.save())?;
        output.write_all(&params.preset.save())?;
        Ok(())
    }

    fn load(&self, input: &mut InputStream) -> Result<(), PluginError> {
        let mut data = Vec::new();
        input.read_to_end(&mut data)?;
        let params = &self.shared.params;
        let rules = params.rules();
        let rest = params.load(&data).map_err(PluginError::Message)?;
        params.selection.load(rest);
        params.preset.load(rest);
        // Hosts that keep the values themselves, as Audio Unit hosts do, still have the old ones.
        let mut flags = ParamRescanFlags::VALUES;
        if params.rules() != rules {
            // The same value may have another text now.
            flags |= ParamRescanFlags::TEXT;
        }
        let host = self.gui.host();
        if let Some(params) = host.get_extension::<HostParams>() {
            params.rescan(host, flags);
        }
        Ok(())
    }
}

clack_export_entry!(SynthEntry);
