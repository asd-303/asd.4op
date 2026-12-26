//! The key events of asd.4op's window on X11, as a second connection gets them, and which of them
//! are repeats of a key that is held.
//!
//! The server reports every repeat as a release and a press at the same moment. To a host that
//! would be a key let go and pressed again, so for one that plays notes a new note each time. A host
//! can ask the server to leave those releases out, as GTK does, but only the program that a key
//! goes to can ask for that, and baseview does not.

use std::collections::VecDeque;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::KeyPressEvent;

/// Follows the key events that baseview gets, which do not tell their time.
#[derive(Default)]
pub struct KeyEvents {
    waiting: VecDeque<KeyEvent>,
    /// The last release was the first half of a repeat.
    repeating: bool,
}

struct KeyEvent {
    down: bool,
    key: KeyPressEvent,
}

impl KeyEvents {
    /// Takes in what the server has sent. Only presses and releases matter.
    pub fn add(&mut self, event: Event) {
        let (down, key) = match event {
            Event::KeyPress(key) => (true, key),
            Event::KeyRelease(key) => (false, key),
            _ => return,
        };
        self.waiting.push_back(KeyEvent { down, key });
    }

    /// The event that baseview is telling of, a press if it is `down`, and whether it belongs to a
    /// repeat. All that the server has sent up to now has to be added before: it sends both halves
    /// of a repeat at once, so the second is then there too.
    pub fn next(&mut self, down: bool) -> Option<(KeyPressEvent, bool)> {
        let key = self.next_key(down)?;
        if down {
            return Some((key, std::mem::take(&mut self.repeating)));
        }
        self.repeating = self.waiting.front().is_some_and(|next| {
            next.down && (next.key.detail, next.key.time) == (key.detail, key.time)
        });
        Some((key, self.repeating))
    }

    /// The server tells everyone but the maker of a window of one more release just before each
    /// press, also the first, and those have to be skipped.
    fn next_key(&mut self, down: bool) -> Option<KeyPressEvent> {
        while let Some(event) = self.waiting.pop_front() {
            if event.down == down {
                return Some(event.key);
            }
        }
        None
    }
}
