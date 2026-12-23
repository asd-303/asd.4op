//! The renderer gives the samples that the plugin gives in a host, for the same sound, notes and
//! song.

use asd4op_clap::Synth;
use asd4op_clap::params::Params;
use asd4op_engine::Shape;
use asd4op_engine::wave::starting_levels;
use asd4op_lab::render::{BLOCK, Event, Note, Score, render};
use asd4op_lab::sound as lab_sound;
use clack_extensions::state::PluginState;
use clack_host::events::event_types::{NoteOffEvent, NoteOnEvent, TransportEvent, TransportFlags};
use clack_host::events::{EventFlags, EventHeader, Match};
use clack_host::prelude::*;
use clack_plugin::entry::SinglePluginEntry;

const RATE: u32 = 48_000;

fn sound(settings: &[&str]) -> Params {
    let params = lab_sound::new();
    for setting in settings {
        lab_sound::set(&params, setting).unwrap();
    }
    params
}

struct Handlers;

impl HostHandlers for Handlers {
    type Shared<'a> = ();
    type MainThread<'a> = ();
    type AudioProcessor<'a> = ();
}

const PLAYING: TransportFlags = TransportFlags::IS_PLAYING
    .union(TransportFlags::HAS_TEMPO)
    .union(TransportFlags::HAS_BEATS_TIMELINE);

fn song(tempo: f64, beats: f64) -> TransportEvent {
    TransportEvent {
        header: EventHeader::new_core(0, EventFlags::empty()),
        flags: PLAYING,
        song_pos_beats: beats.into(),
        song_pos_seconds: 0.0.into(),
        tempo,
        tempo_inc: 0.0,
        loop_start_beats: 0.0.into(),
        loop_end_beats: 0.0.into(),
        loop_start_seconds: 0.0.into(),
        loop_end_seconds: 0.0.into(),
        bar_start: 0.0.into(),
        bar_number: 0,
        time_signature_numerator: 4,
        time_signature_denominator: 4,
    }
}

/// What the plugin plays in a host that loads `sound` as a project and plays `score` in blocks
/// of [`BLOCK`] frames.
fn plugin_render(sound: &Params, score: &Score) -> Vec<f32> {
    let info = HostInfo::new("asd4op-lab-test", "", "", "").unwrap();
    let entry = PluginEntry::load_from_clack::<SinglePluginEntry<Synth>>(c"").unwrap();
    let id = c"dev.asd303.4op";
    let mut plugin = PluginInstance::<Handlers>::new(|_| (), |_| (), &entry, id, &info).unwrap();
    let state = plugin
        .plugin_handle()
        .get_extension::<PluginState>()
        .unwrap();
    let saved = sound.save();
    state
        .load(&plugin.plugin_handle(), &mut saved.as_slice())
        .unwrap();
    let config = PluginAudioConfiguration {
        sample_rate: f64::from(RATE),
        min_frames_count: 1,
        max_frames_count: BLOCK as u32,
    };
    let mut processor = plugin
        .activate(|_, _| (), config)
        .unwrap()
        .start_processing()
        .unwrap();

    let frames = score.frames(f64::from(RATE));
    let events = score.events(f64::from(RATE));
    let mut sound = Vec::with_capacity(frames);
    while sound.len() < frames {
        let start = sound.len();
        let length = BLOCK.min(frames - start);
        let mut input = EventBuffer::new();
        for timed in events
            .iter()
            .filter(|e| (start..start + length).contains(&e.frame))
        {
            let time = (timed.frame - start) as u32;
            match timed.event {
                Event::On { key, velocity } => {
                    let pckn = Pckn::new(0u16, 0u16, u16::from(key), Match::All);
                    input.push(&NoteOnEvent::new(time, pckn, f64::from(velocity)));
                }
                Event::Off { key } => {
                    let pckn = Pckn::new(0u16, 0u16, u16::from(key), Match::All);
                    input.push(&NoteOffEvent::new(time, pckn, 0.0));
                }
            }
        }
        let position = start as f64 * score.tempo / 60.0 / f64::from(RATE);
        let mut out = [vec![0f32; length], vec![0f32; length]];
        let mut ports = AudioPorts::with_capacity(2, 1);
        let mut outputs = ports.with_output_buffers([AudioPortBuffer {
            channels: AudioPortBufferType::f32_output_only(
                out.iter_mut().map(|b| b.as_mut_slice()),
            ),
            latency: 0,
        }]);
        processor
            .process(
                &InputAudioBuffers::empty(),
                &mut outputs,
                &input.as_input(),
                &mut EventBuffer::new().as_output(),
                None,
                Some(&song(score.tempo, position)),
            )
            .unwrap();
        let [left, right] = out;
        assert_eq!(left, right, "the plugin is mono in both channels");
        sound.extend(left);
    }
    plugin.deactivate(processor.stop_processing());
    sound
}

fn note(key: u8, start: f64, length: f64, velocity: f32) -> Note {
    Note {
        key,
        start,
        length,
        velocity,
    }
}

#[test]
fn the_renderer_gives_the_samples_of_the_plugin() {
    // Every part of the sound that moves with time or with the song: FM, feedback, the pitch
    // envelope, the filter with its envelope, and an LFO in time with the song.
    let sound = sound(&[
        "B Level=-6 dB",
        "B Feedback=30 %",
        "Pitch Amount=+24 st",
        "Pitch Decay=40 ms",
        "Filter On=On",
        "Filter Frequency=800 Hz",
        "Filter Resonance=40 %",
        "LFO Sync=On",
        "LFO Amount=60 %",
        "LFO Target=Volume",
    ]);
    // Overlapping notes, a chord, notes on and between block edges, and quiet ones.
    let score = Score {
        tempo: 143.0,
        notes: vec![
            note(33, 0.0, 0.3, 1.0),
            note(45, 0.25, 1.0, 0.5),
            note(52, 0.25, 0.5, 0.8),
            note(33, 1.0, 0.25, 1.0),
            note(40, 512.0 / 48_000.0 * 143.0 / 60.0, 0.4, 0.3),
            note(33, 2.0, 1.5, 1.0),
        ],
        beats: 4.0,
    };
    let lab = render(&sound, &score, RATE as f32);
    let plugin = plugin_render(&sound, &score);
    assert_eq!(lab.len(), plugin.len());
    assert!(lab.iter().any(|s| s.abs() > 0.05), "the sound is heard");
    if let Some(at) = lab.iter().zip(&plugin).position(|(a, b)| a != b) {
        panic!(
            "sample {at}: {} from the renderer, {} from the plugin",
            lab[at], plugin[at]
        );
    }
}

#[test]
fn notes_start_and_end_on_the_frame_of_their_beat() {
    let score = Score {
        tempo: 145.0,
        notes: vec![note(36, 1.0, 0.5, 0.7)],
        beats: 2.0,
    };
    let events = score.events(48_000.0);
    // 60 / 145 × 48000 = 19862.07 frames a beat.
    assert_eq!(events.len(), 2);
    assert_eq!(events[0].frame, 19_862);
    assert_eq!(
        events[0].event,
        Event::On {
            key: 36,
            velocity: 0.7
        }
    );
    assert_eq!(events[1].frame, 29_793);
    assert_eq!(events[1].event, Event::Off { key: 36 });
    assert_eq!(score.frames(48_000.0), 39_724);
}

#[test]
fn a_note_that_ends_where_the_next_begins_is_released_first() {
    let score = Score {
        tempo: 120.0,
        notes: vec![note(36, 1.0, 1.0, 1.0), note(36, 0.0, 1.0, 1.0)],
        beats: 2.0,
    };
    let events: Vec<Event> = score.events(48_000.0).iter().map(|e| e.event).collect();
    let on = Event::On {
        key: 36,
        velocity: 1.0,
    };
    let off = Event::Off { key: 36 };
    assert_eq!(events, [on, off, on, off]);
}

#[test]
fn the_renderer_plays_the_drawn_waves_of_the_sound() {
    let sound = sound(&["A Shape=drawn", "B Level=-inf dB"]);
    sound
        .drawn_waves()
        .set_levels(0, &starting_levels(Shape::Saw));
    let score = Score {
        tempo: 120.0,
        notes: vec![note(45, 0.0, 1.0, 1.0)],
        beats: 1.0,
    };
    let lab = render(&sound, &score, RATE as f32);
    assert_eq!(lab, plugin_render(&sound, &score));
    let sine = render(&self::sound(&["B Level=-inf dB"]), &score, RATE as f32);
    assert!(
        lab.iter().zip(&sine).any(|(a, b)| (a - b).abs() > 0.1),
        "a saw, not a sine"
    );
}
