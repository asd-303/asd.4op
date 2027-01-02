//! The factory sounds: the files in the repo's folder `presets`, built into the plugin.

pub use plug_core::FactoryPreset as FactorySound;

/// All of them. `build.rs` makes the list.
pub const FACTORY_SOUNDS: &[FactorySound] =
    include!(concat!(env!("OUT_DIR"), "/factory_sounds.rs"));
