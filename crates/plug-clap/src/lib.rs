#![forbid(unsafe_code)]
//! Puts a plugin into a CLAP host. Other formats (VST3, AU) come from clap-wrapper.
//!
//! An author writes a type with [`Plugin`], which every thread sees, and one with [`Audio`], which plays.
//! [`Clap`] makes a plugin of clack out of them, for clack's entry of a library:
//!
//! ```
//! use clack_plugin::plugin::{PluginShared, features::INSTRUMENT};
//! use plug_clap::{Audio, Info, Next, Plugin, Setup, Stretch};
//! use plug_core::{Changes, Param, ParamValues, Table, meanings::Percent};
//! use std::sync::Arc;
//!
//! static TABLE: Table = Table::new(&[Param {
//!     id: 1,
//!     name: "Loudness",
//!     group: "",
//!     min: 0.0,
//!     max: 1.0,
//!     steps: false,
//!     absent: 0.5,
//!     new: 0.5,
//!     meaning: &Percent,
//! }]);
//!
//! struct Hum {
//!     values: Arc<ParamValues>,
//!     changes: Changes,
//! }
//!
//! impl PluginShared<'_> for Hum {}
//!
//! impl Plugin for Hum {
//!     const INFO: Info = Info {
//!         id: "org.example.hum",
//!         name: "Hum",
//!         vendor: "Example",
//!         version: "1.0.0",
//!         description: "Hums at 50 Hz",
//!         features: &[INSTRUMENT],
//!     };
//!     type Audio = Humming;
//!
//!     fn new() -> Self {
//!         let (values, changes) = (ParamValues::new(TABLE, 0).into(), Changes::default());
//!         Self { values, changes }
//!     }
//!
//!     fn values(&self) -> &ParamValues {
//!         &self.values
//!     }
//!
//!     fn changes(&self) -> &Changes {
//!         &self.changes
//!     }
//!
//!     fn save(&self) -> Vec<u8> {
//!         self.values.save(*b"HUMS", &[])
//!     }
//!
//!     fn load(&self, state: &[u8]) -> Result<(), &'static str> {
//!         let (saved, _) = self.values.read(*b"HUMS", state)?;
//!         self.values.load(&saved.values, saved.rules);
//!         Ok(())
//!     }
//!
//!     fn audio(&self, setup: &Setup) -> Humming {
//!         let step = (50.0 / setup.sample_rate) as f32;
//!         Humming { values: Arc::clone(&self.values), step, turn: 0.0 }
//!     }
//! }
//!
//! struct Humming {
//!     values: Arc<ParamValues>,
//!     step: f32,
//!     turn: f32,
//! }
//!
//! impl Audio for Humming {
//!     fn process(&mut self, stretch: &mut Stretch) {
//!         let loudness = self.values.get(1).unwrap_or(0.0) as f32;
//!         for sample in &mut *stretch.left {
//!             *sample = loudness * (self.turn * std::f32::consts::TAU).sin();
//!             self.turn = (self.turn + self.step).fract();
//!         }
//!         if let Some(right) = &mut stretch.right {
//!             right.copy_from_slice(stretch.left);
//!         }
//!     }
//!
//!     fn next(&self) -> Next {
//!         Next::Continue
//!     }
//! }
//!
//! type Entry = clack_plugin::entry::SinglePluginEntry<plug_clap::Clap<Hum>>;
//! // In the library itself: clack_plugin::clack_export_entry!(Entry);
//! ```
//!
//! So far all plugins take notes and give stereo.

mod audio_thread;
mod edit_events;
mod event;
mod flush_timer;
mod main_thread;
mod plugin;
mod window;

pub use audio_thread::AudioThread;
pub use event::{Event, Transport};
pub use main_thread::MainThread;
pub use plugin::{Audio, Clap, Info, Next, Plugin, Setup, Stretch};
pub use window::{MakeWindow, Window};
