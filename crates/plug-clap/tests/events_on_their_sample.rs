//! Every event lands on its sample: the block is cut there.

mod support;

use clack_extensions::params::PluginParams;
use clack_host::events::event_types::{
    MidiEvent, NoteChokeEvent, NoteExpressionEvent, NoteExpressionType, NoteOffEvent, NoteOnEvent,
    TransportEvent, TransportFlags,
};
use clack_host::events::{EventFlags, EventHeader};
use clack_host::prelude::*;
use clack_host::utils::{BeatTime, SecondsTime};
use plug_clap::{Event, Transport};
use support::probe::{Call, LEVEL, OTHER};
use support::{Rig, events, key, note_off, note_on, value};

const ON: Call = Call::Event(Event::NoteOn {
    key: 60,
    velocity: 0.5,
});
const OFF: Call = Call::Event(Event::NoteOff { key: Some(60) });
const NO_SONG: Call = Call::Block(Transport {
    tempo: None,
    tempo_step: 0.0,
    beats: None,
});

#[test]
fn notes_sound_from_their_sample_to_their_end() {
    let mut rig = Rig::playing(512);
    for (on, off) in [(0, 16), (5, 9), (15, 16), (1, 2)] {
        let [left, right] = rig.block(16, &events([note_on(on).as_ref(), note_off(off).as_ref()]));
        for (at, (left, right)) in left.iter().zip(&right).enumerate() {
            let sounds = (on as usize..off as usize).contains(&at);
            let expected = if sounds { 1.0 } else { 0.0 };
            assert_eq!(
                (*left, *right),
                (expected, -expected),
                "{on}..{off} at {at}"
            );
        }
    }
}

#[test]
fn automation_lands_on_its_sample() {
    let mut rig = Rig::playing(512);
    let automation = [(3, 0.25), (4, 0.5), (4, 0.75), (9, 0.125)];
    let mut list = events([note_on(0)]);
    for (time, level) in automation {
        list.push(&value(time, LEVEL, level));
    }
    let [left, _] = rig.block(12, &list);
    let [one, a, b, c] = [1.0, 0.25, 0.75, 0.125];
    assert_eq!(left, [one, one, one, a, b, b, b, b, b, c, c, c]);
    assert_eq!(rig.inside.values.get(LEVEL), Some(0.125));
}

#[test]
fn all_events_of_a_sample_come_before_it_in_their_order() {
    let mut rig = Rig::playing(512);
    let list = events([
        note_on(4).as_ref(),
        note_off(4).as_ref(),
        note_on(4).as_ref(),
    ]);
    rig.block(10, &list);
    let expected = [NO_SONG, Call::Process(4), ON, OFF, ON, Call::Process(6)];
    assert_eq!(rig.inside.calls(), expected);
}

#[test]
fn what_is_out_of_order_or_after_the_end_is_heard_all_the_same() {
    let mut rig = Rig::playing(512);
    let list = events([
        note_on(7).as_ref(),
        note_off(3).as_ref(),
        note_on(10).as_ref(),
        note_off(u32::MAX).as_ref(),
    ]);
    rig.block(10, &list);
    let expected = [
        NO_SONG,
        Call::Process(7),
        ON,
        OFF,
        Call::Process(3),
        ON,
        OFF,
    ];
    assert_eq!(rig.inside.calls(), expected);
}

/// The calls for events alone, in a block without samples.
fn heard(rig: &mut Rig, list: &EventBuffer) -> Vec<Event> {
    rig.block(0, list);
    let calls = rig.inside.calls().into_iter();
    let events = calls.filter_map(|call| match call {
        Call::Event(event) => Some(event),
        _ => None,
    });
    events.collect()
}

#[test]
fn every_kind_of_event_is_passed_on() {
    let mut rig = Rig::playing(512);
    let all = Pckn::match_all();
    let pressure =
        |key, value| NoteExpressionEvent::new(0, key, NoteExpressionType::Pressure, value);
    let list = events([
        NoteOnEvent::new(0, key(127), 1.0).as_ref(),
        NoteOffEvent::new(0, all, 0.0).as_ref(),
        NoteChokeEvent::new(0, key(61)).as_ref(),
        NoteChokeEvent::new(0, all).as_ref(),
        pressure(key(62), 0.25).as_ref(),
        pressure(all, 0.5).as_ref(),
        MidiEvent::new(0, 0, [0xB0, 1, 90]).as_ref(),
    ]);
    let expected = [
        Event::NoteOn {
            key: 127,
            velocity: 1.0,
        },
        Event::NoteOff { key: None },
        Event::Choke { key: Some(61) },
        Event::Choke { key: None },
        Event::Pressure {
            key: Some(62),
            pressure: 0.25,
        },
        Event::Pressure {
            key: None,
            pressure: 0.5,
        },
        Event::Midi([0xB0, 1, 90]),
    ];
    assert_eq!(heard(&mut rig, &list), expected);
}

#[test]
fn what_says_nothing_to_a_plugin_is_left_out() {
    let mut rig = Rig::playing(512);
    let tuning = NoteExpressionEvent::new(0, key(60), NoteExpressionType::Tuning, 1.0);
    let list = events([
        // A note needs a key, and there are not so many.
        NoteOnEvent::new(0, Pckn::match_all(), 1.0).as_ref(),
        NoteOnEvent::new(0, key(300), 1.0).as_ref(),
        NoteOffEvent::new(0, key(300), 1.0).as_ref(),
        tuning.as_ref(),
        // The values have it already.
        value(0, OTHER, 0.5).as_ref(),
        value(0, 99, 0.5).as_ref(),
    ]);
    assert_eq!(heard(&mut rig, &list), []);
    assert_eq!(rig.inside.values.get(OTHER), Some(0.5));
}

fn song(time: u32, flags: TransportFlags, tempo: f64, beats: f64) -> TransportEvent {
    TransportEvent {
        header: EventHeader::new_core(time, EventFlags::empty()),
        flags,
        song_pos_beats: BeatTime::from_float(beats),
        song_pos_seconds: SecondsTime::from_int(0),
        tempo,
        tempo_inc: 0.001,
        loop_start_beats: BeatTime::from_int(0),
        loop_end_beats: BeatTime::from_int(0),
        loop_start_seconds: SecondsTime::from_int(0),
        loop_end_seconds: SecondsTime::from_int(0),
        bar_start: BeatTime::from_int(0),
        bar_number: 0,
        time_signature_numerator: 4,
        time_signature_denominator: 4,
    }
}

#[test]
fn the_song_is_known_before_the_first_event_and_changes_on_its_sample() {
    let mut rig = Rig::playing(512);
    let all =
        TransportFlags::HAS_TEMPO | TransportFlags::HAS_BEATS_TIMELINE | TransportFlags::IS_PLAYING;
    let begin = song(0, all, 120.0, 2.5);
    let stopped = song(6, TransportFlags::HAS_TEMPO, 90.0, 3.0);
    let nothing = song(8, TransportFlags::empty(), 90.0, 3.0);
    let list = events([note_on(0).as_ref(), stopped.as_ref(), nothing.as_ref()]);
    let mut out = [vec![0.0; 10], vec![0.0; 10]];
    rig.process(&mut out, &list, &mut OutputEvents::void(), Some(&begin));
    let playing = Transport {
        tempo: Some(120.0),
        tempo_step: 0.001,
        beats: Some(2.5),
    };
    let standing = Transport {
        tempo: Some(90.0),
        beats: None,
        ..playing
    };
    let expected = [
        Call::Block(playing),
        ON,
        Call::Process(6),
        Call::Event(Event::Transport(standing)),
        Call::Process(2),
        Call::Event(Event::Transport(Transport::default())),
        Call::Process(2),
    ];
    assert_eq!(rig.inside.calls(), expected);
}

#[test]
fn a_flush_while_it_plays_brings_events_and_values() {
    let mut rig = Rig::playing(512);
    let params: PluginParams = rig.plugin.plugin_handle().get_extension().unwrap();
    let list = events([note_on(0).as_ref(), value(0, LEVEL, 0.5).as_ref()]);
    let processor = rig.processor.as_mut().unwrap();
    let mut handle = processor.plugin_handle();
    params.flush_active(&mut handle, &list.as_input(), &mut OutputEvents::void());
    assert_eq!(rig.inside.calls(), [ON]);
    let [left, _] = rig.block(3, &EventBuffer::new());
    assert_eq!(left, [0.5; 3]);
}
