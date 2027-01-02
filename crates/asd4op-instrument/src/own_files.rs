//! What asd.4op's files are called. The user has them by these names since the first release, so they
//! stay.

use crate::factory_sounds::{FACTORY_SOUNDS, FactorySound};
use crate::settings::Settings;
use plug_core::PluginFiles;

/// asd.4op, for the part of `plug-core` that keeps files.
#[derive(Clone, Debug)]
pub struct OwnFiles;

impl PluginFiles for OwnFiles {
    const FOLDER: &str = "asd.4op";
    const PRESET_EXTENSION: &str = ".4op";
    const FACTORY_PRESETS: &[FactorySound] = FACTORY_SOUNDS;
    type Settings = Settings;
}
