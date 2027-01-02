//! All presets there are: the user's own, in a folder, and the factory presets, which are part of
//! the plugin and never change. A preset of the user takes the place of a factory preset with the
//! same name.

use crate::plugin_files::{FactoryPreset, PluginFiles};
use crate::preset_folder::{PresetFolder, sort_key};
use crate::preset_problem::PresetProblem;
use std::io;

/// Where presets come from. Not for the audio thread: it reads and writes files.
#[derive(Clone, Debug)]
pub struct PresetLibrary<P> {
    own: PresetFolder<P>,
    factory: &'static [FactoryPreset],
}

/// A folder without factory presets beside it.
impl<P: PluginFiles> From<PresetFolder<P>> for PresetLibrary<P> {
    fn from(own: PresetFolder<P>) -> Self {
        Self::new(own, &[])
    }
}

/// The name of a preset, and whose it is.
pub struct Listed {
    pub name: String,
    pub is_factory: bool,
}

impl<P: PluginFiles> PresetLibrary<P> {
    pub fn new(own: PresetFolder<P>, factory: &'static [FactoryPreset]) -> Self {
        Self { own, factory }
    }

    /// What the user who runs the host has.
    pub fn of_user() -> Self {
        Self::new(PresetFolder::of_user(), P::FACTORY_PRESETS)
    }

    /// Whether there is a place for the user's own.
    pub fn can_save(&self) -> bool {
        self.own.path().is_some()
    }

    /// All names in the order of the alphabet, also those of factory presets whose place a preset
    /// of the user may take. What is in the user's files is not looked at.
    pub fn list(&self) -> Vec<Listed> {
        let own = self.own.names().into_iter().map(|name| Listed {
            name,
            is_factory: false,
        });
        let factory = self.factory.iter().map(|preset| Listed {
            name: preset.name.to_string(),
            is_factory: true,
        });
        let mut all: Vec<Listed> = own.chain(factory).collect();
        all.sort_by_cached_key(|preset| sort_key(&preset.name));
        all
    }

    /// What the user's file of a preset holds, unchecked.
    pub fn load_own(&self, name: &str) -> io::Result<Vec<u8>> {
        self.own.load(name)
    }

    pub fn load_factory(&self, name: &str) -> Option<&'static [u8]> {
        let preset = self.factory.iter().find(|preset| preset.name == name)?;
        Some(preset.content)
    }

    /// Saves one of the user's own. The name of a factory preset is refused, unless the user had
    /// a preset with it before.
    pub fn save(&self, name: &str, sound: &[u8], may_replace: bool) -> Result<(), PresetProblem> {
        let is_factory = |factory: &FactoryPreset| is_same_name(factory.name, name);
        if self.factory.iter().any(is_factory) && !self.own.has(name) {
            return Err(PresetProblem::FactoryName);
        }
        self.own.save(name, sound, may_replace)
    }

    /// Deletes one of the user's own.
    pub fn delete(&self, name: &str) -> Result<(), PresetProblem> {
        if self.load_factory(name).is_some() && !self.own.has(name) {
            return Err(PresetProblem::NotDeleted);
        }
        self.own.delete(name)
    }
}

/// Capitals make no difference: on some systems the files would be the same.
pub fn is_same_name(a: &str, b: &str) -> bool {
    sort_key(a).0 == sort_key(b).0
}
