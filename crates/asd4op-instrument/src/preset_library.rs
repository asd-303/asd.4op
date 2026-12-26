//! All presets there are: the user's own, in a folder, and the factory sounds, which are part of
//! the plugin and never change. A preset of the user takes the place of a factory sound with the
//! same name.

use crate::factory_sounds::{FACTORY_SOUNDS, FactorySound};
use crate::preset_folder::{PresetFolder, sort_key};
use asd4op_ui::PresetProblem;
use std::io;

/// Where presets come from. Not for the audio thread: it reads and writes files.
#[derive(Clone, Debug)]
pub struct PresetLibrary {
    own: PresetFolder,
    factory: &'static [FactorySound],
}

/// A folder without factory sounds beside it.
impl From<PresetFolder> for PresetLibrary {
    fn from(own: PresetFolder) -> Self {
        Self::new(own, &[])
    }
}

/// The name of a preset, and whose it is.
pub(crate) struct Listed {
    pub(crate) name: String,
    pub(crate) is_factory: bool,
}

impl PresetLibrary {
    pub fn new(own: PresetFolder, factory: &'static [FactorySound]) -> Self {
        Self { own, factory }
    }

    /// What the user who runs the host has.
    pub fn of_user() -> Self {
        Self::new(PresetFolder::of_user(), FACTORY_SOUNDS)
    }

    /// Whether there is a place for the user's own.
    pub(crate) fn can_save(&self) -> bool {
        !self.own.is_none()
    }

    /// All names in the order of the alphabet, also those of factory sounds whose place a preset
    /// of the user may take. What is in the user's files is not looked at.
    pub(crate) fn list(&self) -> Vec<Listed> {
        let own = self.own.names().into_iter().map(|name| Listed {
            name,
            is_factory: false,
        });
        let factory = self.factory.iter().map(|sound| Listed {
            name: sound.name.to_string(),
            is_factory: true,
        });
        let mut all: Vec<Listed> = own.chain(factory).collect();
        all.sort_by_cached_key(|preset| sort_key(&preset.name));
        all
    }

    /// What the user's file of a preset holds, unchecked.
    pub(crate) fn load_own(&self, name: &str) -> io::Result<Vec<u8>> {
        self.own.load(name)
    }

    pub(crate) fn load_factory(&self, name: &str) -> Option<&'static [u8]> {
        let sound = self.factory.iter().find(|sound| sound.name == name)?;
        Some(sound.content)
    }

    /// Saves one of the user's own. The name of a factory sound is refused, unless the user had
    /// a preset with it before.
    pub fn save(&self, name: &str, sound: &[u8], may_replace: bool) -> Result<(), PresetProblem> {
        let is_factory = |factory: &FactorySound| is_same_name(factory.name, name);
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
pub(crate) fn is_same_name(a: &str, b: &str) -> bool {
    sort_key(a).0 == sort_key(b).0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The other tests bring their own library, so that none reads the real folder.
    #[test]
    fn the_user_gets_the_factory_sounds() {
        let library = PresetLibrary::of_user();
        assert!(!library.factory.is_empty());
        assert_eq!(library.factory.len(), FACTORY_SOUNDS.len());
    }
}
