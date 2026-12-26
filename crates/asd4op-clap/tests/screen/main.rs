//! The live screen in the plugin: what the host, the project and the user do reaches each
//! other, and the user's settings stay out of the project. Nothing here needs a display.

mod audio;
mod factory_sounds;
mod follows;
mod harmonics;
mod keyboard_focus;
mod lfo_steps;
mod lfo_targets;
mod newer_versions;
mod parameter_gaps;
mod partial_phases;
mod presets;
mod rig;
mod rules;
mod screen_keyboard;
mod selection;
mod settings;
#[path = "../support/mod.rs"]
mod support;
mod switches;
mod user;
mod way_back;
mod window_size;
