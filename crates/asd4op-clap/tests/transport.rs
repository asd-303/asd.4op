//! The LFO and the envelopes' loops follow the song as a host plays it.

mod support;

use asd4op_clap::params::{
    ENV_BASE, GAIN, LFO_AMOUNT, LFO_AMOUNT_2, LFO_RANDOM, LFO_RATE, LFO_SHAPE, LFO_STEP_BASE,
    LFO_STEP_COUNT, LFO_STEPS_ON, LFO_SYNC, LFO_SYNCED_RATE, LFO_TARGET, LFO_TARGET_2, OP_BASE,
    OP_EXTRA_BASE, PARAMS,
};
use asd4op_engine::Target;
use clack_host::events::event_types::{
    NoteOnEvent, ParamValueEvent, TransportEvent, TransportFlags,
};
use clack_host::events::{EventFlags, EventHeader};
use clack_host::prelude::*;
use std::f64::consts::TAU;

const SR: f64 = 48_000.0;
/// A cycle of the tone that is played, whose first sample is its crest.
const CYCLE: usize = 48;
const FRAMES: usize = 512;

struct Handlers;

impl HostHandlers for Handlers {
    type Shared<'a> = ();
    type MainThread<'a> = ();
    type AudioProcessor<'a> = ();
}

/// A host with a song, which plays one note on asd.4op with the LFO on its volume.
struct Host {
    plugin: PluginInstance<Handlers>,
    processor: Option<StartedPluginAudioProcessor<Handlers>>,
    sound: Vec<f32>,
}

impl Host {
    fn new(settings: &[(usize, f64)]) -> Self {
        let (mut plugin, params) = support::load::<Handlers>(PARAMS, |_| (), |_| ());
        let a = OP_BASE[0];
        let extra = OP_EXTRA_BASE[0];
        let tone = [
            (GAIN, 20.0 * 0.5f64.log10()),
            // Open from the first sample to the last.
            (a + 3, 0.0),
            (a + 4, 0.0),
            (a + 5, 1.0),
            // The other operator is silent.
            (OP_BASE[1] + 2, 0.0),
            // 1 kHz, starting at its crest.
            (extra + 1, 1.0),
            (extra + 2, 1.0),
            (extra + 4, 90.0),
            // Of the gain: 0.4 up and down.
            (LFO_AMOUNT, 0.8),
            (LFO_TARGET, Target::Volume.number().into()),
        ];
        for (id, value) in tone.iter().chain(settings) {
            params.set(*id, *value);
        }
        let config = PluginAudioConfiguration {
            sample_rate: SR,
            min_frames_count: 1,
            max_frames_count: FRAMES as u32,
        };
        let stopped = plugin.activate(|_, _| (), config).unwrap();
        let processor = Some(stopped.start_processing().unwrap());
        let mut host = Self {
            plugin,
            processor,
            sound: Vec::new(),
        };
        let mut note = EventBuffer::new();
        note.push(&NoteOnEvent::new(
            0,
            Pckn::new(0u16, 0u16, 60u16, 0u32),
            1.0,
        ));
        host.process(0, &note, None);
        host
    }

    fn process(&mut self, frames: usize, events: &EventBuffer, song: Option<&TransportEvent>) {
        let mut out = [vec![0f32; frames], vec![0f32; frames]];
        let mut ports = AudioPorts::with_capacity(2, 1);
        let mut outputs = ports.with_output_buffers([AudioPortBuffer {
            channels: AudioPortBufferType::f32_output_only(
                out.iter_mut().map(|b| b.as_mut_slice()),
            ),
            latency: 0,
        }]);
        let started = self.processor.as_mut().unwrap();
        started
            .process(
                &InputAudioBuffers::empty(),
                &mut outputs,
                &events.as_input(),
                &mut EventBuffer::new().as_output(),
                None,
                song,
            )
            .unwrap();
        let [left, _] = out;
        self.sound.extend(left);
    }

    /// The volume every millisecond.
    fn volumes(&self) -> impl Iterator<Item = f64> {
        let crests = self.sound.iter().step_by(CYCLE);
        crests.map(|crest| f64::from(*crest))
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        if let Some(processor) = self.processor.take() {
            self.plugin.deactivate(processor.stop_processing());
        }
    }
}

const PLAYING: TransportFlags = TransportFlags::IS_PLAYING
    .union(TransportFlags::HAS_TEMPO)
    .union(TransportFlags::HAS_BEATS_TIMELINE);

fn song(time: usize, flags: TransportFlags, tempo: f64, beats: f64) -> TransportEvent {
    TransportEvent {
        header: EventHeader::new_core(time as u32, EventFlags::empty()),
        flags,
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

/// The volume a synced sine leads to at a position of the song.
fn volume_at(beats: f64) -> f64 {
    0.5 + 0.4 * (TAU * beats).sin()
}

#[track_caller]
fn assert_close(volume: f64, expected: f64, place: usize) {
    let off = (volume - expected).abs();
    assert!(off < 0.005, "{volume}, not {expected}, after {place} ms");
}

const SYNCED: (usize, f64) = (LFO_SYNC, 1.0);

#[test]
fn a_synced_lfo_makes_145_cycles_a_minute_in_phase_with_the_beat() {
    let mut host = Host::new(&[SYNCED]);
    let beats_per_sample = 145.0 / 60.0 / SR;
    let minute = 60 * SR as usize;
    while host.sound.len() < minute {
        let position = 3.0 + host.sound.len() as f64 * beats_per_sample;
        let now = song(0, PLAYING, 145.0, position);
        host.process(FRAMES, &EventBuffer::new(), Some(&now));
    }
    host.sound.truncate(minute);
    let volumes: Vec<f64> = host.volumes().collect();
    for (n, volume) in volumes.iter().enumerate() {
        let beats = 3.0 + (n * CYCLE) as f64 * beats_per_sample;
        assert_close(*volume, volume_at(beats), n);
    }
    let up = |pair: &&[f64]| pair[0] <= 0.5 && pair[1] > 0.5;
    assert_eq!(volumes.windows(2).filter(up).count(), 145);
}

#[test]
fn a_tempo_change_inside_a_block_is_followed_from_there() {
    let mut host = Host::new(&[SYNCED]);
    // A tempo and how many samples it lasts. No change falls on the start of a block.
    let tempos = [(145.0, 5000), (70.0, 9001), (190.0, 7777), (120.0, 4000)];
    let mut changes = Vec::new();
    let (mut start, mut beats) = (0, 0.0);
    for (tempo, length) in tempos {
        changes.push((start, tempo, beats));
        start += length;
        beats += length as f64 * tempo / 60.0 / SR;
    }
    let beats_at = |sample: usize| {
        let mut before = changes.iter().rev();
        let (start, tempo, beats) = before.find(|(start, ..)| *start <= sample).unwrap();
        (*tempo, beats + (sample - start) as f64 * tempo / 60.0 / SR)
    };
    while host.sound.len() < start {
        let from = host.sound.len();
        let (tempo, beats) = beats_at(from);
        let mut events = EventBuffer::new();
        for (at, tempo, beats) in &changes {
            if (from + 1..from + FRAMES).contains(at) {
                events.push(&song(at - from, PLAYING, *tempo, *beats));
            }
        }
        host.process(FRAMES, &events, Some(&song(0, PLAYING, tempo, beats)));
    }
    let volumes: Vec<f64> = host.volumes().collect();
    for (n, volume) in volumes.iter().enumerate() {
        assert_close(*volume, volume_at(beats_at(n * CYCLE).1), n);
    }
    // No click: a sine at the highest tempo is never steeper than this.
    let steepest = 0.4 * TAU * 190.0 / 60.0 / 1000.0 * 1.05;
    for pair in volumes.windows(2) {
        assert!((pair[1] - pair[0]).abs() < steepest, "{pair:?}");
    }
}

#[test]
fn a_stopped_song_leaves_the_lfo_running_at_the_last_tempo() {
    let mut host = Host::new(&[SYNCED]);
    let beats_per_sample = 90.0 / 60.0 / SR;
    for block in 0..200 {
        let position = host.sound.len() as f64 * beats_per_sample;
        // A stopped host keeps saying where it stands.
        let stopped = PLAYING.difference(TransportFlags::IS_PLAYING);
        match block {
            0..60 => {
                let now = song(0, PLAYING, 90.0, position);
                host.process(FRAMES, &EventBuffer::new(), Some(&now));
            }
            60..120 => {
                let now = song(0, stopped, 90.0, 17.25);
                host.process(FRAMES, &EventBuffer::new(), Some(&now));
            }
            // Neither does a host without a song, or one that does not know its tempo.
            120..160 => host.process(FRAMES, &EventBuffer::new(), None),
            _ => {
                let now = song(0, TransportFlags::empty(), 0.0, 0.0);
                host.process(FRAMES, &EventBuffer::new(), Some(&now));
            }
        }
    }
    for (n, volume) in host.volumes().enumerate() {
        assert_close(volume, volume_at((n * CYCLE) as f64 * beats_per_sample), n);
    }
}

#[test]
fn a_free_lfo_does_not_care_about_the_song() {
    let play = |tempo: f64| {
        let mut host = Host::new(&[(LFO_RATE, 0.7)]);
        for block in 0..50 {
            let now = song(0, PLAYING, tempo, f64::from(block) * 0.77);
            host.process(FRAMES, &EventBuffer::new(), Some(&now));
        }
        host.sound.clone()
    };
    assert_eq!(play(60.0), play(175.0));
}

#[test]
fn the_synced_rate_can_be_automated() {
    let mut host = Host::new(&[SYNCED]);
    let mut events = EventBuffer::new();
    // Half a beat, from the beginning.
    let id = ClapId::new(LFO_SYNCED_RATE as u32);
    events.push(&ParamValueEvent::new(0, id, Pckn::match_all(), 15.0));
    host.process(FRAMES, &events, None);
    for _ in 0..100 {
        host.process(FRAMES, &EventBuffer::new(), None);
    }
    // 120 beats a minute.
    for (n, volume) in host.volumes().enumerate().skip(3) {
        assert_close(volume, volume_at(2.0 * n as f64 / 1000.0 * 2.0), n);
    }
}

#[test]
fn a_synced_envelope_loop_starts_on_every_step_as_the_tempo_changes() {
    let (a, envelope) = (OP_BASE[0], ENV_BASE[0]);
    let gate = [
        (LFO_AMOUNT, 0.0),
        // On at once, back to nothing in 20 ms, on a straight line.
        (a + 4, asd4op_clap::params::ms_to_time(20.0)),
        (a + 5, 0.0),
        (envelope + 4, 0.0),
        // Synced, every 1/16.
        (envelope + 6, 3.0),
        (envelope + 8, 18.0),
    ];
    let mut host = Host::new(&gate);
    // No change falls on the start of a block.
    let tempos = [(145.0, 30_000), (90.0, 40_001), (175.0, 30_777)];
    let mut changes = Vec::new();
    let (mut start, mut beats) = (0, 2.9);
    for (tempo, length) in tempos {
        changes.push((start, tempo, beats));
        start += length;
        beats += length as f64 * tempo / 60.0 / SR;
    }
    let beats_at = |sample: usize| {
        let mut before = changes.iter().rev();
        let (start, tempo, beats) = before.find(|(start, ..)| *start <= sample).unwrap();
        (*tempo, beats + (sample - start) as f64 * tempo / 60.0 / SR)
    };
    while host.sound.len() < start {
        let from = host.sound.len();
        let (tempo, beats) = beats_at(from);
        let mut events = EventBuffer::new();
        for (at, tempo, beats) in &changes {
            if (from + 1..from + FRAMES).contains(at) {
                events.push(&song(at - from, PLAYING, *tempo, *beats));
            }
        }
        host.process(FRAMES, &events, Some(&song(0, PLAYING, tempo, beats)));
    }
    // Every step of the song, after the first, in milliseconds.
    let steps: Vec<usize> = (1..start)
        .filter(|n| (beats_at(*n).1 * 4.0).floor() > (beats_at(n - 1).1 * 4.0).floor())
        .map(|n| n.div_ceil(CYCLE))
        .collect();
    let volumes: Vec<f64> = host.volumes().collect();
    let up = |n: &usize| volumes[*n] > volumes[n - 1] + 0.2;
    let restarts: Vec<usize> = (1..volumes.len()).filter(up).collect();
    assert_eq!(restarts.len(), steps.len(), "{restarts:?}");
    for (found, step) in restarts.iter().zip(&steps) {
        assert!(found.abs_diff(*step) <= 1, "{found} ms, not {step} ms");
    }
}

/// Up, down and in between.
const PATTERN: [f64; 4] = [1.0, -1.0, 0.5, -0.25];

/// The LFO as [`PATTERN`], a sixteenth for each step.
fn stepped() -> Vec<(usize, f64)> {
    let levels = PATTERN.into_iter().enumerate();
    let mut settings: Vec<(usize, f64)> = levels
        .map(|(n, level)| (LFO_STEP_BASE + n, level))
        .collect();
    settings.extend([
        SYNCED,
        (LFO_SYNCED_RATE, 18.0),
        (LFO_STEPS_ON, 1.0),
        (LFO_STEP_COUNT, PATTERN.len() as f64),
    ]);
    settings
}

/// The volume at each crest, or `None` while a step may still be on its way from the one before.
fn volume_of_steps(beats_at: impl Fn(usize) -> f64, crest: usize) -> Option<f64> {
    let step = |sample: usize| (beats_at(sample) * 4.0 + 1e-6).floor();
    let now = step(crest * CYCLE);
    // From one end to the other takes 2 ms.
    let before = step((crest * CYCLE).saturating_sub(3 * CYCLE));
    let level = PATTERN[now.rem_euclid(PATTERN.len() as f64) as usize];
    (now == before).then_some(0.5 + 0.4 * level)
}

#[test]
fn steps_follow_a_new_tempo_and_a_jump_of_the_song_inside_a_block() {
    let mut host = Host::new(&stepped());
    // From a sample on: the tempo and the position. None falls on the start of a block.
    let changes = [(0, 145.0, 0.1), (20_001, 83.0, 3.456), (50_333, 170.0, 8.9)];
    let change_at = |sample: usize| {
        let mut before = changes.iter().rev();
        let (start, tempo, beats) = before.find(|(start, ..)| *start <= sample).unwrap();
        (*tempo, beats + (sample - start) as f64 * tempo / 60.0 / SR)
    };
    while host.sound.len() < 90_000 {
        let from = host.sound.len();
        let (tempo, beats) = change_at(from);
        let mut events = EventBuffer::new();
        for (at, tempo, beats) in changes {
            if (from + 1..from + FRAMES).contains(&at) {
                events.push(&song(at - from, PLAYING, tempo, beats));
            }
        }
        host.process(FRAMES, &events, Some(&song(0, PLAYING, tempo, beats)));
    }
    let mut held = 0;
    for (n, volume) in host.volumes().enumerate() {
        if let Some(expected) = volume_of_steps(|sample| change_at(sample).1, n) {
            assert_close(volume, expected, n);
            held += 1;
        }
    }
    assert!(held > 1500, "{held}");
}

#[test]
fn a_step_can_be_automated_while_it_sounds() {
    let mut host = Host::new(&stepped());
    let now = |at: usize| song(0, PLAYING, 60.0, at as f64 / SR);
    // The first step lasts a quarter of a second.
    for block in 0..20 {
        let mut events = EventBuffer::new();
        if block == 10 {
            let id = ClapId::new(LFO_STEP_BASE as u32);
            events.push(&ParamValueEvent::new(100, id, Pckn::match_all(), -0.5));
        }
        host.process(FRAMES, &events, Some(&now(block * FRAMES)));
    }
    let changed = (10 * FRAMES + 100) / CYCLE;
    for (n, volume) in host.volumes().enumerate() {
        if n <= changed {
            assert_close(volume, 0.9, n);
        } else if n > changed + 3 {
            assert_close(volume, 0.3, n);
        }
    }
}

fn automation(at: usize, id: usize, value: f64) -> EventBuffer {
    let id = ClapId::new(id as u32);
    let mut events = EventBuffer::new();
    events.push(&ParamValueEvent::new(
        at as u32,
        id,
        Pckn::match_all(),
        value,
    ));
    events
}

#[test]
fn random_levels_can_be_automated_and_come_on_the_beat() {
    // A second of a square, one of random levels, and one of the square again. A step takes an
    // eighth of a second.
    const SECOND: usize = SR as usize / FRAMES;
    let play = || {
        let settings = [SYNCED, (LFO_SYNCED_RATE, 18.0), (LFO_SHAPE, 2.0)];
        let mut host = Host::new(&settings);
        for block in 0..3 * SECOND {
            let events = match block {
                _ if block == SECOND => automation(100, LFO_RANDOM, 1.0),
                _ if block == 2 * SECOND => automation(100, LFO_RANDOM, 0.0),
                _ => EventBuffer::new(),
            };
            let beats = 2.0 * (block * FRAMES) as f64 / SR;
            host.process(FRAMES, &events, Some(&song(0, PLAYING, 120.0, beats)));
        }
        host.volumes().collect::<Vec<f64>>()
    };
    let volumes = play();
    // In milliseconds.
    let [on, off] = [1, 2].map(|second| (second * SECOND * FRAMES + 100) / CYCLE);
    let mut jumps = 0;
    for (n, volume) in volumes.iter().enumerate() {
        let into_step = n % 125;
        // From one end to the other takes 2 ms.
        let arrived = |since: usize| !(since..since + 4).contains(&n);
        if !arrived(on) || !arrived(off) {
            continue;
        }
        if (on..off).contains(&n) {
            assert!((0.09..=0.91).contains(volume), "{volume} after {n} ms");
            let before = volumes[n - 1];
            assert!(into_step < 4 || (volume - before).abs() < 1e-3, "{n}");
            jumps += usize::from(into_step == 3 && (volume - volumes[n - 4]).abs() > 0.01);
        } else if into_step % 62 >= 4 {
            let square = if into_step < 62 { 0.9 } else { 0.1 };
            assert_close(*volume, square, n);
        }
    }
    assert!(jumps >= 6, "{jumps}");
    // An offline render is the same each time.
    assert_eq!(play(), volumes);
}

#[test]
fn the_second_target_and_its_amount_can_be_automated() {
    let settings = [
        (LFO_SHAPE, 2.0),
        (LFO_RATE, 0.0),
        (LFO_TARGET, 0.0),
        (LFO_AMOUNT_2, 0.4),
    ];
    let mut host = Host::new(&settings);
    for (id, value, volume) in [
        (LFO_TARGET_2, f64::from(Target::Volume.number()), 0.7),
        (LFO_AMOUNT_2, -0.6, 0.2),
        (LFO_AMOUNT_2, 0.0, 0.5),
        (LFO_AMOUNT_2, 0.8, 0.9),
        (LFO_TARGET_2, 0.0, 0.5),
    ] {
        host.process(FRAMES, &automation(77, id, value), None);
        host.process(FRAMES, &EventBuffer::new(), None);
        let n = host.sound.len().div_ceil(CYCLE) - 1;
        assert_close(host.volumes().last().unwrap(), volume, n);
    }
}
