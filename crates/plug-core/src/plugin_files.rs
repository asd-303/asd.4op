//! What a plugin says of the files it keeps for its user.

use crate::settings_file::Settings;
use std::fmt::Debug;

/// A preset that comes with a plugin.
#[derive(Debug)]
pub struct FactoryPreset {
    /// The name of its file, without the extension.
    pub name: &'static str,
    /// Its file, which is one like those the user's presets are kept in.
    pub content: &'static [u8],
}

/// What a plugin's files are called, and what comes with it. A type without content stands for the
/// plugin.
///
/// Once a plugin is out, its folder and its extension never change: its users would miss their files. No
/// other plugin may have the same folder.
pub trait PluginFiles: Clone + Debug + Send + Sync + 'static {
    /// The plugin's own folder, in the one where programs keep the files of their user.
    const FOLDER: &str;
    /// What the names of the files with presets end with, with the dot.
    const PRESET_EXTENSION: &str;
    /// No two have the same name, in capitals or not.
    const FACTORY_PRESETS: &[FactoryPreset];
    type Settings: Settings;
}
