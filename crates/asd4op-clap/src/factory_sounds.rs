//! The factory sounds: the files in the repo's folder `presets`, built into the plugin.

/// A sound that comes with the plugin.
#[derive(Debug)]
pub struct FactorySound {
    /// The name of its file, without the extension.
    pub name: &'static str,
    /// Its file, which is one like those the user's presets are kept in.
    pub content: &'static [u8],
}

/// All of them. `build.rs` makes the list.
pub const FACTORY_SOUNDS: &[FactorySound] =
    include!(concat!(env!("OUT_DIR"), "/factory_sounds.rs"));
