#![forbid(unsafe_code)]
//! What every plugin has, whatever it does: its parameters, the edits that its user makes, and the
//! state that is saved in songs and presets. It knows no host, no screen and no plugin.
//!
//! A plugin writes its parameters as a [`Table`] of [`Param`]s, each with what its values mean. The
//! [`ParamValues`] of a table are shared by the audio thread, the screen and the host.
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
mod replacements;
mod saved_state;

pub use changes::Changes;
pub use edits::{EditEvents, Full};
pub use param::{Meaning, Param, Table};
pub use param_values::ParamValues;
pub use saved_state::{Letters, SavedValues};
