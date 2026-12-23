//! What the window system lets a plugin do about the keyboard focus.

use crate::keyboard_focus::FocusSystem;
#[cfg(target_os = "linux")]
use crate::x11_focus::X11Focus;
use baseview::WindowContext;

/// The focus of asd.4op's window. baseview can take it on every system. Giving it back needs the
/// system itself, which is only done for X11. On a Mac it matters little, because keys that
/// asd.4op ignores go on to the host. On Windows the focus stays until the user clicks elsewhere.
pub(crate) struct WindowFocus {
    window: WindowContext,
    /// `None` if it could not be set up. Then asd.4op can still take the focus.
    #[cfg(target_os = "linux")]
    x11: Option<X11Focus>,
}

impl WindowFocus {
    pub(crate) fn new(window: WindowContext) -> Self {
        Self {
            #[cfg(target_os = "linux")]
            x11: X11Focus::new(&window),
            window,
        }
    }

    /// To be called for every key event of the window: whether the key is `down` or up again,
    /// and whether it `stays` in asd.4op. Only X11 needs this: elsewhere baseview passes keys on,
    /// as far as it can.
    #[cfg(target_os = "linux")]
    pub(crate) fn key(&self, down: bool, stays: bool) {
        if let Some(x11) = &self.x11 {
            // If it fails, the host misses a key. There is no one to tell.
            let _ = x11.key(down, stays);
        }
    }
}

impl FocusSystem for WindowFocus {
    fn take(&self) {
        #[cfg(target_os = "linux")]
        if let Some(x11) = &self.x11
            && x11.take().is_ok()
        {
            return;
        }
        // If the system refuses, the user sees that nothing is typed and can try again.
        let _ = self.window.focus();
    }

    fn give_back(&self) {
        #[cfg(target_os = "linux")]
        if let Some(x11) = &self.x11 {
            // If it fails, the user gives the focus back with a click, as without this.
            let _ = x11.give_back();
        }
    }

    fn is_lost(&self) -> bool {
        #[cfg(target_os = "linux")]
        if let Some(x11) = &self.x11 {
            return x11.is_lost().unwrap_or(true);
        }
        true
    }
}
