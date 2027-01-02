//! While the host processes audio, `process` reports edits by itself. When it does not, the
//! plugin has to ask for a flush, and the window's thread cannot call the host. So while the
//! window exists the host runs a timer, and its callback on the main thread asks. It also tells
//! the host what else has changed, and lets the window do its own part.

use crate::main_thread::MainThread;
use crate::plugin::Plugin;
use clack_extensions::timer::{HostTimer, PluginTimerImpl, TimerId};
use clack_plugin::prelude::*;

/// About 30 Hz, the rate the CLAP headers say hosts should allow.
const PERIOD_MS: u32 = 33;

/// A running host timer. Dropping it stops it.
pub(crate) struct FlushTimer<'a> {
    host: HostMainThreadHandle<'a>,
    timer: HostTimer,
    id: TimerId,
}

impl<'a> FlushTimer<'a> {
    /// `None` in a host without timers. Edits are still heard, saved and readable there, but
    /// while it processes nothing it hears of them only at its next flush or when the window
    /// closes.
    pub(crate) fn start(host: HostMainThreadHandle<'a>) -> Option<Self> {
        let timer = host.get_extension::<HostTimer>()?;
        let id = timer.register_timer(&host, PERIOD_MS).ok()?;
        Some(Self { host, timer, id })
    }
}

impl Drop for FlushTimer<'_> {
    fn drop(&mut self) {
        // If the host refuses, the timer ticks on, which does no harm.
        let _ = self.timer.unregister_timer(&self.host, self.id);
    }
}

impl<P: Plugin> PluginTimerImpl for MainThread<'_, P> {
    fn on_timer(&self, _timer_id: TimerId) {
        self.request_flush_of_edits();
        self.tell_changes();
        if let Some(window) = &self.window {
            window.tick();
        }
    }
}
