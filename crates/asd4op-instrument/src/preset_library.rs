//! All presets there are: the user's own and the factory sounds.

use crate::own_files::OwnFiles;

/// Where presets come from, as [`plug_core::PresetLibrary`].
pub type PresetLibrary = plug_core::PresetLibrary<OwnFiles>;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::factory_sounds::FACTORY_SOUNDS;

    /// The other tests bring their own library, so that none reads the real folder.
    #[test]
    fn the_user_gets_the_factory_sounds() {
        let library = PresetLibrary::of_user();
        assert!(!FACTORY_SOUNDS.is_empty());
        for sound in FACTORY_SOUNDS {
            assert_eq!(library.load_factory(sound.name), Some(sound.content));
        }
    }
}
