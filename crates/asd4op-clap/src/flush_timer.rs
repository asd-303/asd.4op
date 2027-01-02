//! While the host processes audio, `process` reports edits by itself. When it does not, the
//! plugin has to ask for a flush, and the window's thread cannot call the host. So while the
//! window exists the host runs a timer, and its callback on the main thread asks. It also tells
//! the host when the user has changed drawn levels, which are no parameters, or how the values are
//! written, and gives the window the size that the keyboard needs.

use crate::SynthMain;
use clack_extensions::params::{HostParams, ParamRescanFlags};
use clack_extensions::state::HostState;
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

impl SynthMain<'_> {
    /// Asks the host to flush if there are edits it has not heard of. Harmless while it is
    /// processing: then the next block brings them anyway.
    pub(crate) fn request_flush_of_edits(&self) {
        let host = self.gui.host();
        if self.shared.params.values.has_unreported_edits()
            && let Some(params) = host.get_extension::<HostParams>()
        {
            params.request_flush(&host.shared());
        }
    }

    /// Tells the host that the state has changed if the user has finished a change of drawn
    /// levels since the last time: once for each, so that a host which keeps a step to undo for
    /// each change keeps one for a whole drag.
    pub(crate) fn report_drawing(&self) {
        let host = self.gui.host();
        if self.shared.params.take_drawing_done()
            && let Some(state) = host.get_extension::<HostState>()
        {
            state.mark_dirty(host);
        }
    }

    /// Tells the host to read the texts of the values again if the user has taken a sound with other
    /// rules since the last time.
    pub(crate) fn report_texts(&self) {
        let host = self.gui.host();
        if self.shared.params.take_texts_changed()
            && let Some(params) = host.get_extension::<HostParams>()
        {
            // Of the texts alone, the VST3 wrapper tells its host nothing.
            params.rescan(host, ParamRescanFlags::VALUES | ParamRescanFlags::TEXT);
        }
    }
}

impl PluginTimerImpl for SynthMain<'_> {
    fn on_timer(&self, _timer_id: TimerId) {
        self.request_flush_of_edits();
        self.report_drawing();
        self.report_texts();
        self.follow_keyboard();
    }
}
