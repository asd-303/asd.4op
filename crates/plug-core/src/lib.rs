#![forbid(unsafe_code)]
//! What every plugin has, whatever it does: its parameters, the edits that its user makes, and the
//! state that is saved in songs and presets; and the files it keeps for that user, its presets and
//! settings. It knows no host, no screen and no plugin.
//!
//! A plugin writes its parameters as a [`Table`] of [`Param`]s, each with what its values mean. The
//! [`ParamValues`] of a table are shared by the audio thread, the screen and the host.
//!
//! [`PluginFiles`] says what the files of a plugin are called. With it, a [`PresetLibrary`] finds the
//! presets, and a [`SettingsFile`] what the user has set.
//!
//! What a plugin that is out has saved has to open in every later version and be the same:
//!
//! - Ids, ranges and meanings never change. Parameters are only added.
//! - One that a state lacks takes [`Param::absent`], which leaves everything as it was. What a new
//!   plugin starts with is [`Param::new`] instead.
//! - If the same values have to do something else than before, that is a new number of the rules, which
//!   is saved with them. Plugins keep the old way for states with the old number.
//! - Parameters and [`parts`] that are not known are skipped, so older versions open newer states too.

mod changes;
mod edits;
pub mod meanings;
mod param;
mod param_values;
pub mod parts;
mod plugin_files;
mod preset_folder;
mod preset_library;
mod preset_name;
mod preset_problem;
mod replacements;
mod saved_state;
mod settings_file;
/// A web page starts no programs.
#[cfg(not(target_family = "wasm"))]
pub mod system_opener;
mod user_files;

pub use changes::Changes;
pub use edits::{EditEvents, Full};
pub use param::{Meaning, Param, Table};
pub use param_values::ParamValues;
pub use plugin_files::{FactoryPreset, PluginFiles};
pub use preset_folder::{PresetFolder, sort_key};
pub use preset_library::{Listed, PresetLibrary, is_same_name};
pub use preset_name::{SharedPresetName, WayBack};
pub use preset_problem::PresetProblem;
pub use saved_state::{Letters, SavedValues};
pub use settings_file::{LONGEST_SETTINGS, Settings, SettingsFile};
