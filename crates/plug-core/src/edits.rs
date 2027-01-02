//! Edits that the user makes on the plugin's own screen: in force at once, and reported to the host as
//! gestures.
//!
//! The screen calls [`ParamValues::begin_edit`], [`ParamValues::edit`] and [`ParamValues::end_edit`] from
//! whichever thread its window runs on. `process` and `flush` then send the host what it has not
//! heard yet, so nothing here calls the host from the window's thread.

use crate::param_values::ParamValues;
use std::sync::atomic::{AtomicU64, Ordering};

/// Where the host hears of edits. Parameters are given by their ids.
pub trait EditEvents {
    fn begin(&mut self, id: u32) -> Result<(), Full>;
    fn value(&mut self, id: u32, value: f64) -> Result<(), Full>;
    fn end(&mut self, id: u32) -> Result<(), Full>;
}

/// The host takes no more events for now.
#[derive(Clone, Copy, Debug)]
pub struct Full;

/// The user holds the control.
const HELD: u64 = 1 << 32;
/// The control was grabbed since the last report. Tells a drag that is already over from none.
const GRABBED: u64 = 1 << 33;
/// The value is an edit the host has not heard of.
const CHANGED: u64 = 1 << 34;
/// The host has heard the gesture begin, but not end.
const OPEN: u64 = 1 << 35;

/// A parameter's value, and what of its edits the host has yet to hear.
///
/// All of it is one atomic: the low half holds the value as `f32` bits, the high half the flags
/// above. So a value never parts from its flags, whichever threads edit, automate, load a
/// project and report at the same time. No order between parameters is needed, hence `Relaxed`.
pub(crate) struct EditableValue(AtomicU64);

fn value_bits(value: f64) -> u64 {
    u64::from((value as f32).to_bits())
}

fn value_of(state: u64) -> f64 {
    f64::from(f32::from_bits(state as u32))
}

fn is_reported(state: u64) -> bool {
    state & (GRABBED | CHANGED) == 0 && (state & HELD != 0) == (state & OPEN != 0)
}

impl EditableValue {
    pub(crate) fn new(value: f64) -> Self {
        Self(AtomicU64::new(value_bits(value)))
    }

    pub(crate) fn get(&self) -> f64 {
        value_of(self.state())
    }

    /// A value from the host. An edit it has not heard of stays: it hears of it right after
    /// sending this value, so both sides end up at the edit.
    pub(crate) fn automate(&self, value: f64) {
        self.update(|state| {
            if state & CHANGED == 0 {
                with_value(state, value)
            } else {
                state
            }
        });
    }

    /// A value from a loaded project, which also replaces an edit the host has not heard of.
    pub(crate) fn load(&self, value: f64) {
        self.update(|state| with_value(state, value) & !CHANGED);
    }

    fn let_go(&self) {
        self.update(|state| state & !HELD);
    }

    fn state(&self) -> u64 {
        self.0.load(Ordering::Relaxed)
    }

    /// Changes the state and returns the new one.
    fn update(&self, change: impl Fn(u64) -> u64) -> u64 {
        let mut current = self.state();
        loop {
            let new = change(current);
            match self
                .0
                .compare_exchange_weak(current, new, Ordering::Relaxed, Ordering::Relaxed)
            {
                Ok(_) => return new,
                Err(actual) => current = actual,
            }
        }
    }

    /// Sends what the host has not heard yet of one step. A flag is cleared only once its event is in
    /// the list, so with a full list the rest goes out next time.
    fn report(&self, step: Step, id: u32, output: &mut impl EditEvents) -> Result<(), Full> {
        let state = self.state();
        if is_reported(state) {
            return Ok(());
        }
        match step {
            Step::Begin if state & (HELD | GRABBED) != 0 => {
                if state & OPEN == 0 {
                    output.begin(id)?;
                }
                self.update(|state| (state | OPEN) & !GRABBED);
            }
            // One that was grabbed since the host heard the others begin waits for its own
            // beginning.
            Step::Value if state & CHANGED != 0 && state & (GRABBED | OPEN) != GRABBED => {
                output.value(id, value_of(state))?;
                let sent = state as u32;
                self.update(|state| {
                    if state as u32 == sent {
                        state & !CHANGED
                    } else {
                        state // edited again meanwhile
                    }
                });
            }
            // Only when nothing else is left: a control grabbed again meanwhile keeps the gesture.
            Step::End if state & (HELD | GRABBED | CHANGED | OPEN) == OPEN => {
                output.end(id)?;
                self.update(|state| state & !OPEN);
            }
            Step::Begin | Step::Value | Step::End => {}
        }
        Ok(())
    }
}

/// The host hears of all parameters that begin to change, then of their values, then of those that
/// are let go. So gestures that belong together overlap, and are one change to a host that counts
/// from the first beginning to the last end.
#[derive(Clone, Copy)]
enum Step {
    Begin,
    Value,
    End,
}

fn with_value(state: u64, value: f64) -> u64 {
    state & !u64::from(u32::MAX) | value_bits(value)
}

/// For the screen, from any thread. Unknown ids are ignored.
///
/// The host hears one begin, the latest value per block, and one end. If a control is let go and
/// grabbed again before the host has heard of the end, the two drags become one gesture.
impl ParamValues {
    /// The user grabs a control.
    pub fn begin_edit(&self, id: u32) {
        if let Some((_, slot)) = self.find(id) {
            slot.update(|state| state | HELD | GRABBED);
        }
    }

    /// The user gives a parameter a new value, clamped to its range. It is in force from the
    /// next block on.
    pub fn edit(&self, id: u32, value: f64) {
        if let Some((param, slot)) = self.find(id) {
            let value = param.sanitize(value);
            slot.update(|state| with_value(state, value) | CHANGED);
        }
    }

    /// The user lets go of a control.
    pub fn end_edit(&self, id: u32) {
        if let Some((_, slot)) = self.find(id) {
            slot.let_go();
        }
    }

    /// The user replaces all of them, such as by a preset: every value that this changes is an edit, of
    /// which the host hears a begin, the value and an end. `values` are in the order of the table and
    /// within the parameters' ranges.
    pub fn edit_all(&self, values: &[f64], rules: u32) {
        self.replace_all(values, rules, |slot, value| {
            slot.update(|state| {
                if state as u32 == (value as f32).to_bits() {
                    state
                } else {
                    with_value(state, value) | GRABBED | CHANGED
                }
            });
        });
    }

    /// Lets go of every control.
    pub fn end_all_edits(&self) {
        self.values.iter().for_each(EditableValue::let_go);
    }

    pub fn has_unreported_edits(&self) -> bool {
        !self.values.iter().all(|slot| is_reported(slot.state()))
    }

    /// Sends the host every edit it has not heard of. Never blocks or allocates.
    pub fn report_edits(&self, output: &mut impl EditEvents) {
        for step in [Step::Begin, Step::Value, Step::End] {
            for (param, slot) in self.table().params().iter().zip(&self.values) {
                if slot.report(step, param.id, output).is_err() {
                    return; // The list is full.
                }
            }
        }
    }
}
