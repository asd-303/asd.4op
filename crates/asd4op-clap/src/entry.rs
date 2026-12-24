//! How a host gets hold of asd.4op: the plugin with the settings and presets of the user who runs
//! the host.
//!
//! `SinglePluginEntry<Synth>` gives the same plugin without either. The tests use that
//! or files of their own, so they never touch the real ones.

use crate::params::Params;
use crate::preset_library::PresetLibrary;
use crate::settings::SettingsFile;
use crate::system_opener::SystemOpener;
use crate::{Synth, SynthShared};
use clack_plugin::entry::DefaultPluginFactory;
use clack_plugin::entry::prelude::*;
use std::ffi::CStr;

/// The factory of a plugin that keeps its user's settings and presets in the given places.
pub struct SynthFactory {
    descriptor: PluginDescriptor,
    settings: SettingsFile,
    presets: PresetLibrary,
    opener: SystemOpener,
}

impl SynthFactory {
    pub fn new(settings: SettingsFile, presets: impl Into<PresetLibrary>) -> Self {
        Self {
            descriptor: Synth::get_descriptor(),
            settings,
            presets: presets.into(),
            opener: SystemOpener::none(),
        }
    }

    /// With a way to open the page of the downloads.
    pub fn opening_with(self, opener: SystemOpener) -> Self {
        Self { opener, ..self }
    }
}

impl PluginFactoryImpl for SynthFactory {
    fn plugin_count(&self) -> u32 {
        1
    }

    fn plugin_descriptor(&self, index: u32) -> Option<&PluginDescriptor> {
        (index == 0).then_some(&self.descriptor)
    }

    fn create_plugin<'a>(
        &'a self,
        host: HostInfo<'a>,
        plugin_id: &CStr,
    ) -> Option<PluginInstance<'a>> {
        if self.descriptor.id() != Some(plugin_id) {
            return None;
        }
        let settings = self.settings.clone();
        let presets = self.presets.clone();
        let opener = self.opener.clone();
        Some(PluginInstance::new::<Synth>(
            host,
            &self.descriptor,
            |_| {
                let shared = SynthShared::new(Params::default(), settings, presets);
                Ok(shared.opening_with(opener))
            },
            Synth::new_main_thread,
        ))
    }
}

pub(crate) struct SynthEntry(PluginFactoryWrapper<SynthFactory>);

impl Entry for SynthEntry {
    fn new(_plugin_path: Option<&CStr>) -> Result<Self, EntryLoadError> {
        let factory = SynthFactory::new(SettingsFile::of_user(), PresetLibrary::of_user());
        let factory = factory.opening_with(SystemOpener::of_system());
        Ok(Self(PluginFactoryWrapper::new(factory)))
    }

    fn declare_factories<'a>(&'a self, builder: &mut EntryFactories<'a>) {
        builder.register_factory(&self.0);
    }
}
