//! What the screen shows of the sound: remembered while the plugin lives, and saved in the
//! project after the sound.
//!
//! It is no parameter, so the host hears nothing of it, and the audio thread never reads it.

use crate::project_parts;
use asd4op_engine::NUM_OPS;
use asd4op_ui::{Page, Selection};
use std::sync::atomic::{AtomicU32, Ordering};

/// The part has a byte for the operator, 0 to 3 for A to D, one for the page, 0 for the
/// operator's own or else the number of a `Page`, and, only if the operator's own is its wave
/// rather than its envelope, one that is 1. Without it, as in projects from before there was a
/// wave, the envelope is shown. More bytes may follow in later versions.
const VIEW: &project_parts::Name = b"VIEW";

/// In the operator's byte while the selection is shared: its wave is shown.
const WAVE: u8 = 0x80;

/// The selection that the window shares with the project.
///
/// All of it is one atomic, so the window's thread always sees a whole one: a byte each for the
/// operator with [`WAVE`] and the page, then two for the number of projects loaded.
#[derive(Default)]
pub(crate) struct SharedSelection(AtomicU32);

/// A selection at one time. After a project was loaded it is another one, even if the project
/// has the same operator and page.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Remembered {
    pub(crate) selection: Selection,
    loads: u16,
}

impl Remembered {
    fn to_bits(self) -> u32 {
        let [operator, page, wave] = to_bytes(self.selection);
        let operator = if wave == 1 { operator | WAVE } else { operator };
        let [low, high] = self.loads.to_le_bytes();
        u32::from_le_bytes([operator, page, low, high])
    }

    fn from_bits(bits: u32) -> Self {
        let [operator, page, low, high] = bits.to_le_bytes();
        let wave = u8::from(operator & WAVE != 0);
        Self {
            selection: from_bytes([operator & !WAVE, page, wave]).unwrap_or_default(),
            loads: u16::from_le_bytes([low, high]),
        }
    }
}

fn to_bytes(selection: Selection) -> [u8; 3] {
    [
        selection.operator as u8,
        selection.page.map_or(0, Page::number),
        u8::from(selection.wave && selection.page.is_none()),
    ]
}

fn from_bytes([operator, page, wave]: [u8; 3]) -> Option<Selection> {
    let page = match page {
        0 => None,
        number => Some(Page::from_number(number)?),
    };
    let operator = usize::from(operator);
    (operator < NUM_OPS).then_some(Selection {
        operator,
        page,
        wave: page.is_none() && wave == 1,
    })
}

impl SharedSelection {
    pub(crate) fn get(&self) -> Remembered {
        Remembered::from_bits(self.0.load(Ordering::Relaxed))
    }

    /// The user selects something while `seen` is shown. Returns what is remembered from now
    /// on, or `seen` if a project was loaded meanwhile: then the project's selection stays.
    pub(crate) fn select(&self, seen: Remembered, selection: Selection) -> Remembered {
        let new = Remembered { selection, ..seen };
        let (old, relaxed) = (seen.to_bits(), Ordering::Relaxed);
        match self
            .0
            .compare_exchange(old, new.to_bits(), relaxed, relaxed)
        {
            Ok(_) => new,
            Err(_) => seen,
        }
    }

    pub(crate) fn save(&self) -> Vec<u8> {
        let bytes = to_bytes(self.get().selection);
        // Only the wave needs the third byte, so the views of other projects stay as they were.
        let len = if bytes[2] == 0 { 2 } else { 3 };
        project_parts::part(VIEW, &bytes[..len])
    }

    /// Takes the selection from what follows the sound in a state, or the default if there is
    /// none that can be read.
    pub(crate) fn load(&self, parts: &[u8]) {
        let selection = parse(parts).unwrap_or_default();
        let relaxed = Ordering::Relaxed;
        let mut current = self.0.load(relaxed);
        loop {
            let loads = Remembered::from_bits(current).loads.wrapping_add(1);
            let new = Remembered { selection, loads }.to_bits();
            match self.0.compare_exchange_weak(current, new, relaxed, relaxed) {
                Ok(_) => return,
                // The window has selected something at the same time.
                Err(actual) => current = actual,
            }
        }
    }
}

fn parse(parts: &[u8]) -> Option<Selection> {
    let part = project_parts::find(VIEW, parts)?;
    let [operator, page] = *part.first_chunk()?;
    let wave = part.get(2).copied().unwrap_or(0);
    from_bytes([operator, page, wave])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_project_loaded_just_before_the_user_selects_wins() {
        let shared = SharedSelection::default();
        let seen = shared.get();
        shared.load(b"");
        let chosen = Selection {
            operator: 2,
            page: Some(Page::Main),
            wave: false,
        };
        assert!(shared.select(seen, chosen) == seen);
        let loaded = shared.get();
        assert!(loaded != seen, "the window has yet to follow");
        assert_eq!(loaded.selection, Selection::default());

        assert_eq!(shared.select(loaded, chosen).selection, chosen);
        assert_eq!(shared.get().selection, chosen);
    }
}
