//! The name of the preset that the sound came from, shared by the window and the project and
//! saved in the project after the sound; and the way back to a sound that a preset has replaced.
//!
//! Neither is a parameter, and the audio thread never touches them, so they may be behind a lock.

use crate::params::Sound;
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
    /// Kept here and not by the window, so that it outlives that. It is no part of the project: a
    /// loaded one takes it away, because the sound is the host's then.
    way_back: Option<WayBack>,
}

/// A sound with changes that are saved nowhere, as it was when a preset replaced it.
pub(crate) struct WayBack {
    /// The preset it came from.
    pub(crate) name: Option<String>,
    pub(crate) sound: Sound,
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

    pub(crate) fn has_way_back(&self) -> bool {
        self.lock().way_back.is_some()
    }

    /// Keeps the sound that is about to be replaced, unless a project was loaded meanwhile, as for
    /// [`Self::set`].
    pub(crate) fn keep(&self, replaced: WayBack, seen_loads: u32) {
        let mut shared = self.lock();
        if shared.loads == seen_loads {
            shared.way_back = Some(replaced);
        }
    }

    /// The way back, which is then gone. There is none if a project was loaded meanwhile.
    pub(crate) fn take_way_back(&self, seen_loads: u32) -> Option<WayBack> {
        let mut shared = self.lock();
        if shared.loads == seen_loads {
            shared.way_back.take()
        } else {
            None
        }
    }

    pub(crate) fn forget_way_back(&self) {
        self.lock().way_back = None;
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
        shared.way_back = None;
    }
}
