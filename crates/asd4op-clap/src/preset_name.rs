//! The name of the preset that the sound came from: shared by the window and the project, and
//! saved in the project after the sound.
//!
//! It is no parameter, and the audio thread never touches it, so it may be behind a lock.

use crate::preset_folder::is_possible_name;
use crate::project_parts;
use std::sync::{Mutex, MutexGuard, PoisonError};

/// The part has the name in UTF-8. Without a preset there is none.
const PRESET: &project_parts::Name = b"PRES";

#[derive(Default)]
pub(crate) struct SharedPresetName(Mutex<PresetName>);

#[derive(Default)]
struct PresetName {
    name: Option<String>,
    loads: u32,
}

impl SharedPresetName {
    fn lock(&self) -> MutexGuard<'_, PresetName> {
        // What a thread that panicked has left is still a name.
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The number of projects loaded so far.
    pub(crate) fn loads(&self) -> u32 {
        self.lock().loads
    }

    /// The name, and the number of projects loaded when it was read.
    pub(crate) fn get(&self) -> (Option<String>, u32) {
        let shared = self.lock();
        (shared.name.clone(), shared.loads)
    }

    /// The user takes another preset, having seen so many projects loaded. If there is one more
    /// by now, its name stays, and this returns `false`.
    pub(crate) fn set(&self, name: Option<String>, seen_loads: u32) -> bool {
        let mut shared = self.lock();
        let is_latest = shared.loads == seen_loads;
        if is_latest {
            shared.name = name;
        }
        is_latest
    }

    pub(crate) fn save(&self) -> Vec<u8> {
        let shared = self.lock();
        let name = shared.name.as_deref().map(str::as_bytes);
        name.map_or_else(Vec::new, |name| project_parts::part(PRESET, name))
    }

    /// Takes the name from what follows the sound in a state, if there is one that a preset can
    /// have.
    pub(crate) fn load(&self, parts: &[u8]) {
        let name = project_parts::find(PRESET, parts)
            .and_then(|name| std::str::from_utf8(name).ok())
            .filter(|name| is_possible_name(name));
        let mut shared = self.lock();
        shared.name = name.map(str::to_string);
        shared.loads = shared.loads.wrapping_add(1);
    }
}
