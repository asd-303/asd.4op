//! The keyboard focus on X11, where baseview can take it but neither give it back nor pass on
//! keys that asd.4op has no use for.

use crate::key_events::KeyEvents;
use baseview::WindowContext;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::cell::{Cell, RefCell};
use x11rb::connection::Connection;
use x11rb::errors::ReplyError;
use x11rb::protocol::xproto::{
    ChangeWindowAttributesAux, ConnectionExt, EventMask, GetInputFocusReply, InputFocus,
    KEY_PRESS_EVENT, KEY_RELEASE_EVENT, KeyPressEvent, MapState, Window,
};
use x11rb::rust_connection::RustConnection;
use x11rb::{CURRENT_TIME, NONE};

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
    pub(crate) fn repeats(&self, down: bool) -> Result<bool, ReplyError> {
        self.key.set(None);
        // The answer comes after all events that baseview has got so far. Only that matters here.
        self.current()?;
        let mut keys = self.keys.borrow_mut();
        while let Some(event) = self.connection.poll_for_event()? {
            keys.add(event);
        }
        let next = keys.next(down);
        self.key.set(next.map(|(key, _)| key));
        Ok(next.is_some_and(|(_, repeated)| repeated))
    }

    /// Sends the last key event on to the host. asd.4op gets keys that are the host's even when
    /// it does not have the focus: X11 gives a key to the window under the pointer if that is
    /// inside the window with the focus.
    pub(crate) fn send_to_host(&self) -> Result<(), ReplyError> {
        let Some(key) = self.key.take() else {
            return Ok(());
        };
        // A key sent by a program comes from the host, and could go back and forth forever.
        let sent = !matches!(key.response_type, KEY_PRESS_EVENT | KEY_RELEASE_EVENT);
        if sent {
            return Ok(());
        }
        let focus = self.current()?.focus;
        let nowhere = [NONE, InputFocus::POINTER_ROOT.into()].contains(&focus);
        let to = if nowhere || focus == self.window {
            self.parent()?
        } else {
            focus
        };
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
