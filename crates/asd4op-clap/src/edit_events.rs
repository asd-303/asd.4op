//! Edits made on the screen, as events for the host.

use clack_plugin::events::event_types::{
    ParamGestureBeginEvent, ParamGestureEndEvent, ParamValueEvent,
};
use clack_plugin::events::io::TryPushError;
use clack_plugin::prelude::*;
use plug_core::{EditEvents, Full, ParamValues};

/// Sends the host every edit it has not heard of, at `time`. Never blocks or allocates.
pub(crate) fn report_edits(values: &ParamValues, time: u32, output: &mut OutputEvents) {
    values.report_edits(&mut HostEvents { time, output });
}

struct HostEvents<'a, 'b> {
    time: u32,
    output: &'a mut OutputEvents<'b>,
}

fn sent(result: Result<(), TryPushError>) -> Result<(), Full> {
    result.map_err(|_| Full)
}

impl EditEvents for HostEvents<'_, '_> {
    fn begin(&mut self, id: u32) -> Result<(), Full> {
        let event = ParamGestureBeginEvent::new(self.time, ClapId::new(id));
        sent(self.output.try_push(event))
    }

    fn value(&mut self, id: u32, value: f64) -> Result<(), Full> {
        let event = ParamValueEvent::new(self.time, ClapId::new(id), Pckn::match_all(), value);
        sent(self.output.try_push(event))
    }

    fn end(&mut self, id: u32) -> Result<(), Full> {
        let event = ParamGestureEndEvent::new(self.time, ClapId::new(id));
        sent(self.output.try_push(event))
    }
}
