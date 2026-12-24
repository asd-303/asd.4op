//! Edits made on asd.4op's screen, seen from a CLAP host. The screen's part is played by calls to
//! `Params`, the same ones the window makes.

mod support;

use asd4op_clap::live_screen::LiveScreen;
use asd4op_clap::params::{ALGORITHM, GAIN, PARAMS, ParamDef, Params, operator_params, param};
use asd4op_clap::preset_folder::PresetFolder;
use asd4op_clap::settings::SettingsFile;
use asd4op_ui::{Button, Input, Modifiers, Point};
use clack_extensions::params::PluginParams;
use clack_extensions::state::PluginState;
use clack_host::events::event_types::{NoteOnEvent, ParamValueEvent};
use clack_host::events::io::{OutputEventBuffer, TryPushError};
use clack_host::events::spaces::CoreEventSpace;
use clack_host::events::{Match, UnknownEvent};
use clack_host::prelude::*;
use std::sync::Arc;
use std::time::Instant;

const FRAMES: usize = 64;
/// A's level: 0..=1.
const LEVEL: usize = 3;

struct Handlers;

impl HostHandlers for Handlers {
    type Shared<'a> = ();
    type MainThread<'a> = ();
    type AudioProcessor<'a> = ();
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Sent {
    Begin(usize),
    Value(usize, f64),
    End(usize),
}
use Sent::*;

/// What the plugin sends to the host, in a list with room for only so many events.
struct Outbox {
    sent: Vec<Sent>,
    room: usize,
}

impl Outbox {
    fn with_room(room: usize) -> Self {
        Self {
            sent: Vec::new(),
            room,
        }
    }
}

impl OutputEventBuffer for Outbox {
    fn try_push(&mut self, event: &UnknownEvent) -> Result<(), TryPushError> {
        if self.sent.len() == self.room {
            return Err(TryPushError::new());
        }
        let index = |id: Option<ClapId>| u32::from(id.unwrap()) as usize;
        self.sent.push(match event.as_core_event().unwrap() {
            CoreEventSpace::ParamGestureBegin(e) => Begin(index(e.param_id())),
            CoreEventSpace::ParamValue(e) => Value(index(e.param_id()), e.value()),
            CoreEventSpace::ParamGestureEnd(e) => End(index(e.param_id())),
            other => panic!("unexpected event {other:?}"),
        });
        Ok(())
    }
}

struct Rig {
    plugin: PluginInstance<Handlers>,
    processor: Option<PluginAudioProcessor<Handlers>>,
    screen: Arc<Params>,
}

impl Rig {
    /// Loaded, but not activated.
    fn inactive() -> Self {
        let (plugin, screen) = support::load::<Handlers>(PARAMS, |_| (), |_| ());
        Self {
            plugin,
            processor: None,
            screen,
        }
    }

    fn processing() -> Self {
        let mut rig = Self::inactive();
        let config = PluginAudioConfiguration {
            sample_rate: 48_000.0,
            min_frames_count: 1,
            max_frames_count: FRAMES as u32,
        };
        let stopped = rig.plugin.activate(|_, _| (), config).unwrap();
        rig.processor = Some(stopped.start_processing().unwrap().into());
        rig
    }

    fn process(&mut self, events: &EventBuffer, outbox: &mut OutputEvents) -> Vec<f32> {
        let mut out = [vec![0f32; FRAMES], vec![0f32; FRAMES]];
        let mut ports = AudioPorts::with_capacity(2, 1);
        let mut outputs = ports.with_output_buffers([AudioPortBuffer {
            channels: AudioPortBufferType::f32_output_only(
                out.iter_mut().map(|b| b.as_mut_slice()),
            ),
            latency: 0,
        }]);
        self.processor
            .as_mut()
            .unwrap()
            .as_started_mut()
            .unwrap()
            .process(
                &InputAudioBuffers::empty(),
                &mut outputs,
                &events.as_input(),
                outbox,
                None,
                None,
            )
            .unwrap();
        let [left, _] = out;
        left
    }

    /// One block with the given host events, and what the plugin sent in it.
    fn block_with(&mut self, events: &EventBuffer) -> Vec<Sent> {
        let mut outbox = Outbox::with_room(usize::MAX);
        self.process(events, &mut OutputEvents::from_buffer(&mut outbox));
        outbox.sent
    }

    fn block(&mut self) -> Vec<Sent> {
        self.block_with(&EventBuffer::new())
    }

    /// The flush a host calls while the plugin is not active, on the main thread.
    fn flush_inactive(&mut self, events: &EventBuffer) -> Vec<Sent> {
        let mut outbox = Outbox::with_room(usize::MAX);
        let params = self.params();
        params.flush(
            &mut self.plugin.inactive_plugin_handle().unwrap(),
            &events.as_input(),
            &mut OutputEvents::from_buffer(&mut outbox),
        );
        outbox.sent
    }

    /// The flush a host calls while the plugin is active but not processing.
    fn flush_active(&mut self, events: &EventBuffer) -> Vec<Sent> {
        let mut outbox = Outbox::with_room(usize::MAX);
        let params = self.params();
        params.flush_active(
            &mut self.processor.as_mut().unwrap().plugin_handle(),
            &events.as_input(),
            &mut OutputEvents::from_buffer(&mut outbox),
        );
        outbox.sent
    }

    fn params(&mut self) -> PluginParams {
        self.plugin.plugin_handle().get_extension().unwrap()
    }

    /// The value as the host reads it.
    fn host_value(&mut self, id: usize) -> f64 {
        let params = self.params();
        params
            .get_value(&self.plugin.plugin_handle(), ClapId::new(id as u32))
            .unwrap()
    }

    fn load(&mut self, mut state: &[u8]) {
        let handle = self.plugin.plugin_handle();
        let extension = handle.get_extension::<PluginState>().unwrap();
        extension.load(&handle, &mut state).unwrap();
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        if let Some(processor) = self.processor.take() {
            self.plugin.deactivate(processor.into_stopped());
        }
    }
}

fn automation(id: usize, time: u32, value: f64) -> EventBuffer {
    let mut events = EventBuffer::new();
    events.push(&ParamValueEvent::new(
        time,
        ClapId::new(id as u32),
        Pckn::match_all(),
        value,
    ));
    events
}

/// A project whose A level is 0.125 and whose other values are the defaults.
fn project() -> Vec<u8> {
    let params = Params::default();
    params.set(LEVEL, 0.125);
    params.save()
}

#[test]
fn a_drag_is_one_begin_its_values_and_one_end() {
    let mut rig = Rig::processing();
    let mut sent = rig.block();
    assert_eq!(sent, [], "nothing to send before an edit");

    rig.screen.begin_edit(LEVEL);
    sent.extend(rig.block());
    for value in [0.75, 0.5, 0.25] {
        rig.screen.edit(LEVEL, value);
        sent.extend(rig.block());
        sent.extend(rig.block()); // holding still sends nothing
    }
    rig.screen.end_edit(LEVEL);
    sent.extend(rig.block());
    sent.extend(rig.block());

    assert_eq!(
        sent,
        [
            Begin(LEVEL),
            Value(LEVEL, 0.75),
            Value(LEVEL, 0.5),
            Value(LEVEL, 0.25),
            End(LEVEL)
        ]
    );
}

#[test]
fn a_drag_between_two_blocks_is_still_whole() {
    let mut rig = Rig::processing();
    rig.screen.begin_edit(LEVEL);
    rig.screen.edit(LEVEL, 0.5);
    rig.screen.edit(LEVEL, 0.25);
    rig.screen.end_edit(LEVEL);
    assert_eq!(
        rig.block(),
        [Begin(LEVEL), Value(LEVEL, 0.25), End(LEVEL)],
        "the last value of the block, between begin and end"
    );
    assert_eq!(rig.block(), []);
}

#[test]
fn a_new_drag_before_the_host_heard_the_last_one_end_continues_it() {
    let mut rig = Rig::processing();
    rig.screen.begin_edit(LEVEL);
    rig.screen.edit(LEVEL, 0.5);
    assert_eq!(rig.block(), [Begin(LEVEL), Value(LEVEL, 0.5)]);
    rig.screen.end_edit(LEVEL);
    rig.screen.begin_edit(LEVEL);
    rig.screen.edit(LEVEL, 0.25);
    assert_eq!(rig.block(), [Value(LEVEL, 0.25)]);
    rig.screen.end_edit(LEVEL);
    assert_eq!(rig.block(), [End(LEVEL)]);
    assert_eq!(rig.block(), []);
}

#[test]
fn edits_arrive_through_flush_while_inactive() {
    let mut rig = Rig::inactive();
    rig.screen.begin_edit(LEVEL);
    rig.screen.edit(LEVEL, 0.5);
    let none = EventBuffer::new();
    assert_eq!(rig.flush_inactive(&none), [Begin(LEVEL), Value(LEVEL, 0.5)]);
    rig.screen.end_edit(LEVEL);
    assert_eq!(rig.flush_inactive(&none), [End(LEVEL)]);
    assert_eq!(rig.flush_inactive(&none), []);
}

#[test]
fn edits_arrive_through_flush_while_active_but_not_processing() {
    let mut rig = Rig::processing();
    rig.processor.as_mut().unwrap().ensure_processing_stopped();
    rig.screen.begin_edit(LEVEL);
    rig.screen.edit(LEVEL, 0.5);
    rig.screen.end_edit(LEVEL);
    let none = EventBuffer::new();
    assert_eq!(
        rig.flush_active(&none),
        [Begin(LEVEL), Value(LEVEL, 0.5), End(LEVEL)]
    );
    assert_eq!(rig.flush_active(&none), []);
}

#[test]
fn several_parameters_are_edited_at_once() {
    let mut rig = Rig::processing();
    let ParamDef { id: last, max, .. } = PARAMS[PARAMS.len() - 1];
    for id in [last, GAIN, LEVEL] {
        rig.screen.begin_edit(id);
    }
    rig.screen.edit(GAIN, -24.0);
    rig.screen.edit(last, max);
    let sent = rig.block();
    let of = |id: usize, sent: &[Sent]| -> Vec<Sent> {
        let mine = |s: &&Sent| matches!(**s, Begin(i) | Value(i, _) | End(i) if i == id);
        sent.iter().filter(mine).copied().collect()
    };
    assert_eq!(sent.len(), 5);
    assert_eq!(of(GAIN, &sent), [Begin(GAIN), Value(GAIN, -24.0)]);
    assert_eq!(of(LEVEL, &sent), [Begin(LEVEL)]);
    assert_eq!(of(last, &sent), [Begin(last), Value(last, max)]);

    rig.screen.end_edit(GAIN);
    rig.screen.edit(LEVEL, 0.25);
    assert_eq!(rig.block(), [Value(LEVEL, 0.25), End(GAIN)]);
}

#[test]
fn values_are_clamped_and_unknown_parameters_ignored() {
    let mut rig = Rig::processing();
    rig.screen.edit(LEVEL, 7.0);
    // In the gap between two ranges of ids.
    const UNKNOWN: usize = 99;
    rig.screen.begin_edit(UNKNOWN);
    rig.screen.edit(UNKNOWN, 1.0);
    rig.screen.end_edit(UNKNOWN);
    assert_eq!(rig.block(), [Value(LEVEL, 1.0)]);
}

#[test]
fn an_end_without_a_begin_sends_nothing() {
    let mut rig = Rig::processing();
    rig.screen.end_edit(LEVEL);
    assert_eq!(rig.block(), []);
}

#[test]
fn host_automation_during_a_drag_moves_the_value_and_is_not_echoed() {
    let mut rig = Rig::processing();
    rig.screen.begin_edit(LEVEL);
    rig.screen.edit(LEVEL, 0.5);
    rig.block();

    assert_eq!(rig.block_with(&automation(LEVEL, 0, 0.25)), []);
    assert_eq!(rig.screen.get(LEVEL), 0.25, "the screen follows the host");

    rig.screen.edit(LEVEL, 0.75);
    assert_eq!(rig.block(), [Value(LEVEL, 0.75)]);
    rig.screen.end_edit(LEVEL);
    assert_eq!(rig.block(), [End(LEVEL)]);
}

/// The host hears about the edit after it sent its own value, so both must end up at the edit.
#[test]
fn an_edit_the_host_has_not_heard_of_wins_over_automation() {
    let mut rig = Rig::processing();
    rig.screen.begin_edit(LEVEL);
    rig.screen.edit(LEVEL, 0.75);
    let time = FRAMES as u32 - 1;
    let events = automation(LEVEL, time, 0.25);
    let mut out = EventBuffer::new();
    rig.process(&events, &mut out.as_output());
    assert_eq!(rig.host_value(LEVEL), 0.75);
    assert_eq!(out.len(), 2);
    for event in &out {
        assert!(
            event.header().time() >= time,
            "a host that sorts by time must see the edit last"
        );
        assert!((event.header().time() as usize) < FRAMES);
    }

    let mut rig = Rig::inactive();
    rig.screen.edit(LEVEL, 0.75);
    let sent = rig.flush_inactive(&automation(LEVEL, 0, 0.25));
    assert_eq!(sent, [Value(LEVEL, 0.75)]);
    assert_eq!(rig.host_value(LEVEL), 0.75);
}

#[test]
fn a_project_loaded_during_a_drag_replaces_the_edit() {
    let mut rig = Rig::processing();
    rig.screen.begin_edit(LEVEL);
    rig.screen.edit(LEVEL, 0.5);
    rig.block();
    rig.screen.edit(LEVEL, 0.75);
    rig.screen.begin_edit(ALGORITHM);
    rig.screen.edit(ALGORITHM, 9.0);

    rig.load(&project());
    assert_eq!(
        rig.block(),
        [Begin(ALGORITHM)],
        "edits from before the load are gone, the held control is not"
    );
    assert_eq!(rig.host_value(LEVEL), 0.125);
    assert_eq!(rig.host_value(ALGORITHM), param(ALGORITHM).default);

    rig.screen.edit(LEVEL, 0.25);
    rig.screen.end_edit(LEVEL);
    rig.screen.end_edit(ALGORITHM);
    assert_eq!(
        rig.block(),
        [Value(LEVEL, 0.25), End(LEVEL), End(ALGORITHM)]
    );
}

#[test]
fn a_full_event_list_delays_events_but_loses_none() {
    for room in 1..=3 {
        let mut rig = Rig::processing();
        for id in [GAIN, LEVEL] {
            rig.screen.begin_edit(id);
            rig.screen.edit(id, 0.0);
            rig.screen.end_edit(id);
        }
        let mut sent = Vec::new();
        for _ in 0..6 {
            let mut outbox = Outbox::with_room(room);
            rig.process(
                &EventBuffer::new(),
                &mut OutputEvents::from_buffer(&mut outbox),
            );
            sent.extend(outbox.sent);
        }
        assert_eq!(
            sent,
            [
                Begin(GAIN),
                Begin(LEVEL),
                Value(GAIN, 0.0),
                Value(LEVEL, 0.0),
                End(GAIN),
                End(LEVEL)
            ],
            "room for {room}"
        );
    }
}

#[test]
fn an_edit_is_heard_in_the_next_block_and_read_at_once() {
    let mut rig = Rig::processing();
    let mut note = EventBuffer::new();
    note.push(&NoteOnEvent::new(
        0,
        Pckn::new(0u16, 0u16, 60u16, Match::All),
        1.0,
    ));
    let mut void = OutputEvents::void();
    rig.process(&note, &mut void);
    let peak = |x: Vec<f32>| x.into_iter().fold(0f32, |m, s| m.max(s.abs()));
    for _ in 0..20 {
        rig.process(&EventBuffer::new(), &mut void);
    }
    let loud = (0..10)
        .map(|_| peak(rig.process(&EventBuffer::new(), &mut void)))
        .fold(0f32, f32::max);
    assert!(loud > 0.01);

    rig.screen.edit(GAIN, -48.0);
    assert_eq!(rig.screen.get(GAIN), -48.0);
    assert_eq!(rig.host_value(GAIN), -48.0);
    let quiet = (0..10)
        .map(|_| peak(rig.process(&EventBuffer::new(), &mut void)))
        .collect::<Vec<_>>();
    assert!(quiet.iter().all(|&q| q < loud * 0.1), "{quiet:?} vs {loud}");
}

/// The window's thread edits while the audio thread runs: whatever the timing, the host gets
/// whole gestures, values in order, and the final value.
#[test]
fn edits_from_another_thread_arrive_whole_and_in_order() {
    const DRAGS: usize = 200;
    const STEPS: usize = 50;
    let mut rig = Rig::processing();
    let screen = Arc::clone(&rig.screen);
    let window = std::thread::spawn(move || {
        for drag in 0..DRAGS {
            screen.begin_edit(LEVEL);
            for step in 1..=STEPS {
                screen.edit(LEVEL, (drag * STEPS + step) as f64 / (DRAGS * STEPS) as f64);
            }
            screen.end_edit(LEVEL);
        }
    });
    let mut sent = Vec::new();
    while !window.is_finished() {
        sent.extend(rig.block());
    }
    window.join().unwrap();
    sent.extend(rig.block());
    sent.extend(rig.block());

    let (mut open, mut last) = (false, 0.0);
    for event in sent {
        match event {
            Begin(LEVEL) => assert!(!std::mem::replace(&mut open, true), "begin twice"),
            Value(LEVEL, value) => {
                assert!(open, "a value outside the gesture");
                assert!(value >= last, "{value} after {last}");
                last = value;
            }
            End(LEVEL) => assert!(std::mem::replace(&mut open, false), "end twice"),
            other => panic!("{other:?}"),
        }
    }
    assert!(!open);
    assert_eq!(last, 1.0);
}

/// Edits again at the worst moment: while the plugin is sending the previous edit.
struct EditsWhileSending {
    outbox: Outbox,
    screen: Arc<Params>,
    edit: Option<fn(&Params)>,
}

impl OutputEventBuffer for EditsWhileSending {
    fn try_push(&mut self, event: &UnknownEvent) -> Result<(), TryPushError> {
        self.outbox.try_push(event)?;
        if matches!(self.outbox.sent.last(), Some(Value(..)))
            && let Some(edit) = self.edit.take()
        {
            edit(&self.screen);
        }
        Ok(())
    }
}

#[test]
fn an_edit_made_while_the_last_one_is_sent_is_sent_next() {
    let mut rig = Rig::processing();
    rig.screen.begin_edit(LEVEL);
    rig.screen.edit(LEVEL, 0.5);
    rig.screen.end_edit(LEVEL);
    let mut busy = EditsWhileSending {
        outbox: Outbox::with_room(usize::MAX),
        screen: Arc::clone(&rig.screen),
        edit: Some(|screen| {
            screen.begin_edit(LEVEL);
            screen.edit(LEVEL, 0.25);
            screen.end_edit(LEVEL);
        }),
    };
    rig.process(
        &EventBuffer::new(),
        &mut OutputEvents::from_buffer(&mut busy),
    );
    let mut sent = busy.outbox.sent;
    sent.extend(rig.block());
    sent.extend(rig.block());
    assert_eq!(
        sent,
        [
            Begin(LEVEL),
            Value(LEVEL, 0.5),
            Value(LEVEL, 0.25),
            End(LEVEL)
        ]
    );
    assert_eq!(rig.host_value(LEVEL), 0.25);
}

const ALT: Modifiers = Modifiers {
    shift: false,
    alt: true,
    control: false,
};

/// Drags operator B onto C in the graph of a new asd.4op, which has the default algorithm.
fn copy_b_to_c(params: &Arc<Params>) {
    let mut screen = LiveScreen::new(
        Arc::clone(params),
        SettingsFile::none(),
        PresetFolder::none(),
    );
    screen.resize(960, 560);
    let (b, c) = (Point::new(76.0, 190.0), Point::new(146.0, 190.0));
    screen.handle(Input::Press {
        at: b,
        button: Button::Left,
        modifiers: ALT,
        time: Instant::now(),
    });
    screen.handle(Input::Move {
        at: c,
        modifiers: ALT,
    });
    screen.handle(Input::Release {
        button: Button::Left,
    });
}

/// A host that opens a step of its history with the first gesture that begins and closes it with the
/// last one that ends gets one step.
#[test]
fn a_copied_operator_is_one_group_of_overlapping_gestures() {
    let mut rig = Rig::processing();
    rig.block();
    copy_b_to_c(&rig.screen);
    let sent = rig.block();
    let count = sent.len() / 3;
    assert!(count > 2, "{sent:?}");
    let ids = |sent: &[Sent]| -> Vec<usize> {
        let id = |sent: &Sent| match *sent {
            Begin(id) | Value(id, _) | End(id) => id,
        };
        sent.iter().map(id).collect()
    };
    let (begins, rest) = sent.split_at(count);
    let (values, ends) = rest.split_at(count);
    assert!(begins.iter().all(|sent| matches!(sent, Begin(_))));
    assert!(values.iter().all(|sent| matches!(sent, Value(..))));
    assert!(ends.iter().all(|sent| matches!(sent, End(_))));
    assert_eq!(ids(begins), ids(values));
    assert_eq!(ids(begins), ids(ends));
    assert_eq!(rig.block(), []);
    for (b, c) in operator_params(1).zip(operator_params(2)) {
        assert_eq!(rig.screen.get(b), rig.screen.get(c));
    }
}
