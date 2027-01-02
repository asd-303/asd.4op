#![forbid(unsafe_code)]
//! asd.4op without a host or a window: the values of its sound, the presets, the screen that shows
//! and changes them, and who plays its keys. The plugin puts it into a host, and the browser's version
//! into a page.

mod drawn_levels;
mod drawn_phases;
pub mod factory_sounds;
pub mod live_screen;
mod own_files;
pub mod params;
mod preset_browser;
pub mod preset_folder;
pub mod preset_library;
pub mod screen_keyboard;
pub mod selection;
pub mod settings;
/// A page starts no programs, so there the same is done by the browser.
#[cfg(target_family = "wasm")]
#[path = "browser_opener.rs"]
pub mod system_opener;

#[cfg(not(target_family = "wasm"))]
pub use plug_core::system_opener;
