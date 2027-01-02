// No unsafe code of our own. `deny`, not `forbid`: the CLAP entry point is a C ABI export that
// clack's `clack_export_entry!` must mark unsafe; that macro is the only exception.
#![deny(unsafe_code)]
//! asd.4op as a CLAP plugin: what `plug-clap` has to know of it, and its window. Other formats (VST3, AU,
//! stand-alone) come from clap-wrapper.

pub mod entry;
mod gui;
#[cfg(all(test, target_os = "linux"))]
mod held_key_on_x11;
#[cfg(target_os = "linux")]
pub mod key_events;
pub mod keyboard_focus;
mod sound;
mod window;
mod window_focus;
mod window_input;
#[cfg(target_os = "linux")]
mod x11_focus;
#[cfg(target_os = "linux")]
mod x11_keycodes;

pub use asd4op_instrument::{
    factory_sounds, live_screen, params, preset_folder, preset_library, settings, system_opener,
};
use clack_plugin::clack_export_entry;
use clack_plugin::plugin::{PluginShared, features};
use entry::SynthEntry;
use gui::Gui;
use params::Params;
use plug_clap::{Clap, Info, MakeWindow, Plugin, Setup};
use plug_core::{Changes, ParamValues};
use preset_folder::PresetFolder;
use preset_library::PresetLibrary;
use settings::SettingsFile;
use sound::SynthAudio;
use std::sync::Arc;
use system_opener::SystemOpener;

/// asd.4op as hosts load it.
pub type Synth = Clap<SynthShared>;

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

impl Plugin for SynthShared {
    const INFO: Info = Info {
        id: "dev.asd303.4op",
        name: "asd.4op",
        vendor: "ASD.303",
        version: env!("CARGO_PKG_VERSION"),
        description: "Four-operator FM and additive synthesizer",
        features: &[
            features::INSTRUMENT,
            features::SYNTHESIZER,
            features::STEREO,
        ],
    };
    const WINDOW: Option<MakeWindow<Self>> = Some(|synth, host| Box::new(Gui::new(synth, host)));

    type Audio = SynthAudio;

    /// Without a settings file or presets. Hosts get theirs from `SynthFactory`.
    fn new() -> Self {
        Self::new(
            Params::default(),
            SettingsFile::none(),
            PresetFolder::none(),
        )
    }

    fn values(&self) -> &ParamValues {
        &self.params.values
    }

    fn changes(&self) -> &Changes {
        &self.params.changes
    }

    fn save(&self) -> Vec<u8> {
        let params = &self.params;
        [params.save(), params.selection.save(), params.preset.save()].concat()
    }

    fn load(&self, state: &[u8]) -> Result<(), &'static str> {
        let rest = self.params.load(state)?;
        self.params.selection.load(rest);
        self.params.preset.load(rest);
        Ok(())
    }

    fn audio(&self, setup: &Setup) -> SynthAudio {
        SynthAudio::new(Arc::clone(&self.params), setup)
    }
}

clack_export_entry!(SynthEntry);
