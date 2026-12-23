//! When asd.4op's window has the keyboard: only while something is typed. The rest of the time it
//! belongs to the host, where it may be playing notes.
//!
//! The rule knows no window system. Each system does its part through [`FocusSystem`].

use std::cell::Cell;

/// What a window system does about the keyboard focus of asd.4op's window.
pub trait FocusSystem {
    /// Gives the focus to asd.4op's window.
    fn take(&self);

    /// Gives the focus back to the window that had it before [`Self::take`], if that is still
    /// there and asd.4op's window still has the focus.
    fn give_back(&self);

    /// The system has said that asd.4op's window lost the focus it took. Returns whether that is
    /// so: X11 says it at other times too.
    fn is_lost(&self) -> bool;
}

/// Has a [`FocusSystem`] take the focus and give it back at the right times.
pub struct KeyboardFocus<S> {
    system: S,
    taken: Cell<bool>,
}

impl<S: FocusSystem> KeyboardFocus<S> {
    pub fn new(system: S) -> Self {
        Self {
            system,
            taken: Cell::new(false),
        }
    }

    pub fn system(&self) -> &S {
        &self.system
    }

    /// To be called after everything that can begin or end typing. May run the window's event
    /// handler, because some systems tell of the new focus before this returns.
    pub fn follow(&self, typing: bool) {
        match (self.taken.replace(typing), typing) {
            (false, true) => self.system.take(),
            (true, false) => self.system.give_back(),
            _ => {}
        }
    }

    /// To be called when the system says that the window lost the focus. Returns whether that
    /// ends the typing. The focus then stays where the user has put it.
    pub fn left(&self) -> bool {
        let lost = self.taken.get() && self.system.is_lost();
        if lost {
            self.taken.set(false);
        }
        lost
    }
}
