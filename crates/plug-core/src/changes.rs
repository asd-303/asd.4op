//! What the host has yet to hear of a plugin, besides the edits of its parameters.

use std::sync::atomic::{AtomicBool, Ordering};

/// A plugin says here, from any thread, that something has changed by itself or by its user. Whoever
/// calls the host takes it from here and tells it.
#[derive(Default)]
pub struct Changes {
    data: AtomicBool,
    texts: AtomicBool,
}

impl Changes {
    /// Something that is saved and is no parameter has changed: one step for the host to save and to undo.
    pub fn data_changed(&self) {
        self.data.store(true, Ordering::Relaxed);
    }

    /// The same values have other texts now.
    pub fn texts_changed(&self) {
        self.texts.store(true, Ordering::Relaxed);
    }

    /// Whether there is anything to take.
    pub fn are_waiting(&self) -> bool {
        self.data.load(Ordering::Relaxed) || self.texts.load(Ordering::Relaxed)
    }

    /// Whether data have changed since the last call.
    pub fn take_data(&self) -> bool {
        self.data.swap(false, Ordering::Relaxed)
    }

    /// Whether texts have changed since the last call.
    pub fn take_texts(&self) -> bool {
        self.texts.swap(false, Ordering::Relaxed)
    }
}
