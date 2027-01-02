//! Plays the author's [`Audio`]: cuts the blocks of the host at their events, and keeps a panic in there
//! from the host.

use crate::edit_events::report_edits;
use crate::event::{Event, Transport};
use crate::main_thread::{MainThread, ask_to_tell_changes};
use crate::plugin::{Audio as _, Next, Plugin, Setup, Stretch};
use clack_extensions::params::PluginAudioProcessorParams;
use clack_plugin::events::spaces::CoreEventSpace;
use clack_plugin::prelude::*;
use plug_core::ParamValues;
use std::panic::{AssertUnwindSafe, catch_unwind};

pub struct AudioThread<'a, P: Plugin> {
    host: HostAudioProcessorHandle<'a>,
    plugin: &'a P,
    audio: P::Audio,
    max_frames: usize,
    /// It has panicked. No one knows what state it is in, so it is not called again.
    failed: bool,
}

impl<'a, P: Plugin> PluginAudioProcessor<'a, P, MainThread<'a, P>> for AudioThread<'a, P> {
    fn activate(
        host: HostAudioProcessorHandle<'a>,
        _main_thread: &MainThread<'a, P>,
        plugin: &'a P,
        config: PluginAudioConfiguration,
    ) -> Result<Self, PluginError> {
        let setup = Setup {
            sample_rate: config.sample_rate,
            max_frames: (config.max_frames_count as usize).max(1),
        };
        Ok(Self {
            host,
            plugin,
            audio: plugin.audio(&setup),
            max_frames: setup.max_frames,
            failed: false,
        })
    }

    fn process(
        &mut self,
        process: Process,
        mut audio: Audio,
        events: Events,
    ) -> Result<ProcessStatus, PluginError> {
        let mut port = audio
            .output_port(0)
            .ok_or(PluginError::Message("No output port"))?;
        let mut channels = port
            .channels()?
            .into_f32()
            .ok_or(PluginError::Message("Expected f32 output"))?;
        // What is not written, such as further channels than two, is silent.
        channels.iter_mut().for_each(|side| side.fill(0.0));
        let (mut first, mut rest) = channels.split_at_mut(1);
        let left = first
            .channel_mut(0)
            .ok_or(PluginError::Message("No output channel"))?;
        let mut right = rest.channel_mut(0);

        let transport = Transport::of(process.transport);
        let next = self.guarded(|shell| {
            let right = right.as_deref_mut();
            shell.play(&transport, events.input, Stretch { left, right })
        });
        let next = next.unwrap_or_else(|| {
            left.fill(0.0);
            if let Some(right) = right {
                right.fill(0.0);
            }
            // Songs go on with what the host has automated.
            for event in events.input {
                take_value(self.plugin.values(), event);
            }
            Next::Sleep
        });

        // At the last frame, so that a host which sorts by time also ends up at the edit.
        let last_frame = audio.frames_count().saturating_sub(1);
        self.report(last_frame, events.output);
        Ok(match next {
            Next::Continue => ProcessStatus::Continue,
            Next::Sleep => ProcessStatus::Sleep,
        })
    }

    fn start_processing(&mut self) -> Result<(), PluginError> {
        self.guarded(|shell| shell.audio.start());
        Ok(())
    }

    fn stop_processing(&mut self) {
        self.guarded(|shell| shell.audio.stop());
    }
}

/// Whether the event is a value of a parameter, which then is in force.
fn take_value(values: &ParamValues, event: &UnknownEvent) -> bool {
    let Some(CoreEventSpace::ParamValue(event)) = event.as_core_event() else {
        return false;
    };
    if let Some(id) = event.param_id() {
        values.set(id.into(), event.value());
    }
    true
}

impl<P: Plugin> AudioThread<'_, P> {
    /// Calls the author's code, or not if it has panicked before. `None` if it has now or then.
    fn guarded<T>(&mut self, call: impl FnOnce(&mut Self) -> T) -> Option<T> {
        if self.failed {
            return None;
        }
        // Nothing of it is looked at after a panic.
        let result = catch_unwind(AssertUnwindSafe(|| call(self)));
        self.failed = result.is_err();
        result.ok()
    }

    fn play(&mut self, transport: &Transport, events: &InputEvents, mut block: Stretch) -> Next {
        self.audio.block(transport);
        let end = block.left.len();
        let mut at = 0;
        for event in events {
            // One before the last, or after the end, comes as soon or as late as it can.
            let time = (event.header().time() as usize).min(end);
            if time > at {
                self.render(&mut block, at, time);
                at = time;
            }
            self.pass_on(event);
        }
        self.render(&mut block, at, end);
        self.audio.next()
    }

    fn render(&mut self, block: &mut Stretch, mut from: usize, to: usize) {
        while from < to {
            let end = to.min(from + self.max_frames);
            self.audio.process(&mut Stretch {
                left: &mut block.left[from..end],
                right: block.right.as_deref_mut().map(|side| &mut side[from..end]),
            });
            from = end;
        }
    }

    fn pass_on(&mut self, event: &UnknownEvent) {
        if !take_value(self.plugin.values(), event)
            && let Some(event) = Event::of(event)
        {
            self.audio.event(&event);
        }
    }

    /// Tells the host what the plugin has changed by itself or for its user.
    fn report(&self, time: u32, output: &mut OutputEvents) {
        report_edits(self.plugin.values(), time, output);
        ask_to_tell_changes(self.plugin, &self.host);
    }
}

impl<P: Plugin> PluginAudioProcessorParams for AudioThread<'_, P> {
    fn flush(&mut self, input: &InputEvents, output: &mut OutputEvents) {
        for event in input {
            if self.guarded(|shell| shell.pass_on(event)).is_none() {
                take_value(self.plugin.values(), event);
            }
        }
        self.report(0, output);
    }
}
