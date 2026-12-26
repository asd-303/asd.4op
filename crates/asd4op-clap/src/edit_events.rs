//! Edits made on the screen, as events for the host.

use asd4op_instrument::edits::{EditEvents, Full};
use asd4op_instrument::params::Params;
use clack_plugin::events::event_types::{
    ParamGestureBeginEvent, ParamGestureEndEvent, ParamValueEvent,
};
use clack_plugin::events::io::TryPushError;
use clack_plugin::prelude::*;

/// Sends the host every edit it has not heard of, at `time`. Never blocks or allocates.
pub(crate) fn report_edits(params: &Params, time: u32, output: &mut OutputEvents) {
    params.report_edits(&mut HostEvents { time, output });
}

struct HostEvents<'a, 'b> {
    time: u32,
    output: &'a mut OutputEvents<'b>,
}

fn clap_id(id: usize) -> ClapId {
    ClapId::new(id as u32)
}

fn sent(result: Result<(), TryPushError>) -> Result<(), Full> {
    result.map_err(|_| Full)
}

impl EditEvents for HostEvents<'_, '_> {
    fn begin(&mut self, id: usize) -> Result<(), Full> {
        let event = ParamGestureBeginEvent::new(self.time, clap_id(id));
        sent(self.output.try_push(event))
    }

    fn value(&mut self, id: usize, value: f64) -> Result<(), Full> {
        let event = ParamValueEvent::new(self.time, clap_id(id), Pckn::match_all(), value);
        sent(self.output.try_push(event))
    }

    fn end(&mut self, id: usize) -> Result<(), Full> {
        let event = ParamGestureEndEvent::new(self.time, clap_id(id));
        sent(self.output.try_push(event))
    }
}
