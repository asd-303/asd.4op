//! The keyboard focus on X11, where baseview can take it but neither give it back nor pass on
//! keys that asd.4op has no use for.

use crate::key_events::KeyEvents;
use crate::x11_keycodes::keycode;
use baseview::WindowContext;
use keyboard_types::{KeyboardEvent, Modifiers};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::time::{Duration, Instant};
use x11rb::connection::Connection;
use x11rb::errors::ReplyError;
use x11rb::protocol::xproto::{
    ChangeWindowAttributesAux, ConnectionExt, EventMask, GetInputFocusReply, InputFocus,
    KEY_PRESS_EVENT, KEY_RELEASE_EVENT, KeyButMask, KeyPressEvent, MapState, Window,
};
use x11rb::rust_connection::RustConnection;
use x11rb::{CURRENT_TIME, NONE};

/// If the host sends a key this soon after it got the same one, it sends on also what comes back,
/// and that would never end. No one presses a key twice in this time.
const RETURNING: Duration = Duration::from_millis(20);

/// The bit in the kind of an event that a program has sent.
const SENT: u8 = 0x80;

/// Uses a connection of its own, as baseview's cannot be shared without unsafe code. That also
/// keeps errors about windows of the host, which can vanish at any time, away from baseview.
pub(crate) struct X11Focus {
    connection: RustConnection,
    window: Window,
    /// Who had the focus before asd.4op took it.
    previous: Cell<Option<GetInputFocusReply>>,
    keys: RefCell<KeyEvents>,
    /// The key event that baseview has told of last.
    key: Cell<Option<KeyPressEvent>>,
    /// When the host last got each press and release from here, by the number of the key.
    given: RefCell<HashMap<(u8, bool), Instant>>,
}

impl X11Focus {
    /// To be called before the window is shown, so that [`Self::repeats`] misses no key.
    pub(crate) fn new(window: &WindowContext) -> Option<Self> {
        let RawWindowHandle::Xlib(handle) = window.window_handle().ok()?.as_raw() else {
            return None;
        };
        let (connection, _) = RustConnection::connect(None).ok()?;
        let focus = Self {
            connection,
            window: handle.window.try_into().ok()?,
            previous: Cell::new(None),
            keys: RefCell::default(),
            key: Cell::new(None),
            given: RefCell::default(),
        };
        focus.listen_to_keys().ok()?;
        Some(focus)
    }

    fn listen_to_keys(&self) -> Result<(), ReplyError> {
        let keys = EventMask::KEY_PRESS | EventMask::KEY_RELEASE;
        let events = ChangeWindowAttributesAux::new().event_mask(keys);
        self.connection
            .change_window_attributes(self.window, &events)?
            .check()
    }

    fn current(&self) -> Result<GetInputFocusReply, ReplyError> {
        self.connection.get_input_focus()?.reply()
    }

    fn set(&self, window: Window, revert_to: InputFocus) -> Result<(), ReplyError> {
        self.connection
            .set_input_focus(revert_to, window, CURRENT_TIME)?
            .check()
    }

    fn parent(&self) -> Result<Window, ReplyError> {
        Ok(self.connection.query_tree(self.window)?.reply()?.parent)
    }

    pub(crate) fn take(&self) -> Result<(), ReplyError> {
        self.previous.set(Some(self.current()?));
        // If asd.4op's window vanishes while it has the focus, its parent gets it.
        self.set(self.window, InputFocus::PARENT)
    }

    pub(crate) fn give_back(&self) -> Result<(), ReplyError> {
        let previous = self.previous.take();
        if self.current()?.focus != self.window {
            return Ok(());
        }
        self.restore(previous)
    }

    fn restore(&self, previous: Option<GetInputFocusReply>) -> Result<(), ReplyError> {
        if let Some(previous) = previous
            && self.set(previous.focus, previous.revert_to).is_ok()
        {
            return Ok(());
        }
        // That window is gone or hidden. The parent is the host's too.
        self.set(self.parent()?, InputFocus::PARENT)
    }

    pub(crate) fn is_lost(&self) -> Result<bool, ReplyError> {
        // Moves of the focus between other windows are told to the window under the pointer.
        if self.current()?.focus == self.window {
            return Ok(false);
        }
        let previous = self.previous.take();
        let window = self
            .connection
            .get_window_attributes(self.window)?
            .reply()?;
        // It was not the user who moved the focus, but the host that has hidden the window.
        if window.map_state == MapState::UNMAPPED {
            self.restore(previous)?;
        }
        Ok(true)
    }

    /// Follows the key events that baseview gets, one call for each. Returns whether this one is
    /// part of a repeat of a held key.
    pub(crate) fn repeats(&self, key: &KeyboardEvent) -> Result<bool, ReplyError> {
        self.key.set(None);
        // The answer comes after all events that baseview has got so far. Only that matters here.
        self.current()?;
        let mut keys = self.keys.borrow_mut();
        while let Some(event) = self.connection.poll_for_event()? {
            keys.add(event);
        }
        let keycode = keycode(key.code);
        if let Some((event, repeated)) = keys.next(key.state.is_down(), keycode)
            && event.response_type & SENT == 0
        {
            self.key.set(Some(event));
            return Ok(repeated);
        }
        // The host has sent it. What it sends is not told apart into repeats and others: it gets
        // back what it would have had without asd.4op.
        if let Some(keycode) = keycode
            && !self.is_returning(keycode, key.state.is_down())
        {
            self.key.set(Some(self.sent_key(key, keycode)?));
        }
        Ok(false)
    }

    fn is_returning(&self, keycode: u8, down: bool) -> bool {
        let given = self.given.borrow();
        let last = given.get(&(keycode, down));
        last.is_some_and(|last| last.elapsed() < RETURNING)
    }

    /// The event of a key that the host has sent, as far as baseview tells of it.
    fn sent_key(&self, key: &KeyboardEvent, keycode: u8) -> Result<KeyPressEvent, ReplyError> {
        let pointer = self.connection.query_pointer(self.window)?.reply()?;
        // Mouse buttons and the layout are only known as they are now.
        let mut state = pointer.mask;
        for (modifier, bit) in [
            (Modifiers::SHIFT, KeyButMask::SHIFT),
            (Modifiers::CONTROL, KeyButMask::CONTROL),
            (Modifiers::ALT, KeyButMask::MOD1),
            (Modifiers::NUM_LOCK, KeyButMask::MOD2),
            (Modifiers::META, KeyButMask::MOD4),
            (Modifiers::CAPS_LOCK, KeyButMask::LOCK),
        ] {
            state = state.remove(bit);
            if key.modifiers.contains(modifier) {
                state |= bit;
            }
        }
        Ok(KeyPressEvent {
            response_type: if key.state.is_down() {
                KEY_PRESS_EVENT
            } else {
                KEY_RELEASE_EVENT
            },
            detail: keycode,
            time: CURRENT_TIME,
            root: pointer.root,
            root_x: pointer.root_x,
            root_y: pointer.root_y,
            event_x: pointer.win_x,
            event_y: pointer.win_y,
            state,
            same_screen: pointer.same_screen,
            ..KeyPressEvent::default()
        })
    }

    /// Sends the last key event on to the host. asd.4op gets keys that are the host's even when
    /// it does not have the focus. X11 gives a key to the window under the pointer if that is
    /// inside the window with the focus. And some hosts, such as Reaper, send the keys that they
    /// get themselves on to the plugin, wherever the pointer is, to have back what it does not use.
    pub(crate) fn send_to_host(&self) -> Result<(), ReplyError> {
        let Some(key) = self.key.take() else {
            return Ok(());
        };
        let focus = self.current()?.focus;
        let nowhere = [NONE, InputFocus::POINTER_ROOT.into()].contains(&focus);
        let to = if nowhere || focus == self.window {
            self.parent()?
        } else {
            focus
        };
        let down = key.response_type == KEY_PRESS_EVENT;
        self.given
            .borrow_mut()
            .insert((key.detail, down), Instant::now());
        let key = KeyPressEvent {
            event: to,
            child: NONE,
            ..key
        };
        // Without a mask it goes to the program that made the window, whatever it listens to.
        self.connection
            .send_event(false, to, EventMask::NO_EVENT, key)?
            .check()
    }
}
