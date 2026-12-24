//! The LFO's steps: a pattern of drawn levels, held in time with the song, and what plays when
//! they are not used.

use asd4op_engine::env::EnvParams;
use asd4op_engine::params::{
    FILTER_ON, FILTER_RESONANCE, LFO_AMOUNT, LFO_FADE_IN, LFO_PHASE, LFO_RATE, LFO_SHAPE, LFO_SYNC,
    LFO_SYNCED_RATE, LFO_TARGET, OP_BASE, OP_EXTRA_BASE, UNISON_VOICES, matrix_amount,
    matrix_target, ms_to_time, param, patch,
};
use asd4op_engine::{
    Engine, Lfo, LfoRate, LfoShape, MAX_STEPS, MatrixSource, Patch, Rules, Steps, Target, Transport,
};

const SR: f32 = 48_000.0;

/// The parameters by id with some of them set.
fn settings(set: &[(usize, f64)]) -> Patch {
    let patch = patch(|id| {
        let own = set.iter().find(|(own, _)| *own == id);
        own.map_or(param(id).default, |(_, value)| *value)
    });
    // As in asd.4op 0.1.0 and before.
    Patch {
        rules: Rules::FIRST,
        ..patch
    }
}

/// Two notes, a wheel that moves, and a song that changes its tempo and jumps.
fn performance(set: &[(usize, f64)]) -> Vec<f32> {
    let mut engine = Engine::new(SR);
    engine.set_patch(&settings(set));
    let (mut left, mut right): (Vec<f32>, Vec<f32>) = (Vec::new(), Vec::new());
    for (block, (samples, tempo, beats)) in [
        (500, 140.0, 3.9),
        (333, 140.0, 3.924_305),
        (640, 90.0, 3.940_5),
        (127, 200.0, 17.3),
        (800, 200.0, 17.308_8),
    ]
    .into_iter()
    .enumerate()
    {
        engine.set_transport(&Transport {
            tempo: Some(tempo),
            tempo_step: 0.0,
            beats: Some(beats),
        });
        match block {
            0 => engine.note_on(48, 0.9),
            1 => engine.note_on(67, 0.6),
            _ => engine.mod_wheel(0.2 * block as f32),
        }
        let mut sides = [vec![0.0; samples], vec![0.0; samples]];
        let [l, r] = &mut sides;
        engine.render_stereo(l, r);
        left.extend(l.iter());
        right.extend(r.iter());
    }
    left.extend(right);
    left
}

/// `fixtures/before-lfo-steps.f32` holds what these projects sounded like in asd.4op af19767,
/// before the LFO had steps and ratios were targets, as bare little-endian samples: of each project the
/// left side and then the right. Never change it: old projects have to sound as they did.
#[test]
fn old_projects_render_the_same_samples() {
    // The sine comes from the system, and another version of it may differ in the last bit.
    const ROUNDING: f32 = 1e-5;
    let number = |target: Target| f64::from(target.number());
    let shape = |shape: LfoShape| (LFO_SHAPE, f64::from(shape.number()));
    let wheel = (
        matrix_target(MatrixSource::ModWheel, 0),
        matrix_amount(MatrixSource::ModWheel, 0),
    );
    let projects: [&[(usize, f64)]; 3] = [
        // In time with the song, over a ratio that Fine takes off the whole numbers.
        &[
            shape(LfoShape::Square),
            (LFO_SYNC, 1.0),
            (LFO_SYNCED_RATE, 21.0),
            (LFO_PHASE, 90.0),
            (LFO_AMOUNT, 0.5),
            (LFO_TARGET, number(Target::Resonance)),
            (FILTER_ON, 1.0),
            (FILTER_RESONANCE, 0.4),
            (OP_BASE[1], 3.0),
            (OP_BASE[1] + 1, 333.0),
            (wheel.0, number(Target::PitchB)),
            (wheel.1, 0.3),
        ],
        // The lowest ratio, moved by a wave with jumps.
        &[
            shape(LfoShape::Saw),
            (LFO_RATE, 1.0),
            (LFO_AMOUNT, -0.6),
            (LFO_FADE_IN, ms_to_time(20.0)),
            (LFO_TARGET, number(Target::PitchA)),
            (OP_BASE[0], 0.0),
            (OP_BASE[1], 16.0),
            (wheel.0, number(Target::LfoRate)),
            (wheel.1, -0.4),
        ],
        // A fixed frequency beside a ratio, in unison, moved together.
        &[
            shape(LfoShape::Triangle),
            (LFO_RATE, 0.9),
            (LFO_AMOUNT, 0.7),
            (LFO_TARGET, number(Target::Pitch)),
            (OP_EXTRA_BASE[1] + 1, 1.0),
            (UNISON_VOICES, 3.0),
            (wheel.0, number(Target::FmDepth)),
            (wheel.1, 1.0),
        ],
    ];
    let sound: Vec<f32> = projects.iter().flat_map(|p| performance(p)).collect();
    let (expected, _) = include_bytes!("fixtures/before-lfo-steps.f32").as_chunks::<4>();
    assert_eq!(sound.len(), expected.len());
    for (n, (a, b)) in sound.iter().zip(expected).enumerate() {
        let b = f32::from_le_bytes(*b);
        assert!((a - b).abs() <= ROUNDING, "sample {n}: {a}, not {b}");
    }
}

const SIXTEENTH: LfoRate = LfoRate::Synced { beats: 0.25 };

fn free(hz: f32) -> LfoRate {
    LfoRate::Free { hz }
}

/// These levels, and as many steps.
fn steps(levels: &[f32]) -> Steps {
    let mut steps = Steps {
        on: true,
        count: levels.len() as u8,
        ..Steps::default()
    };
    steps.levels[..levels.len()].copy_from_slice(levels);
    steps
}

const LEVELS: [f32; 7] = [0.0, 0.5, -1.0, 1.0, 1.0, -0.25, 0.1];
const AMOUNT: f32 = 0.4;

/// Operator A alone, half as loud as it gets, with the steps on the volume.
fn on_volume(levels: &[f32], rate: LfoRate) -> Patch {
    let mut patch = Patch {
        gain: 0.5,
        // So that an amount to the volume is added to it.
        rules: Rules::FIRST,
        lfo: Lfo {
            steps: steps(levels),
            rate,
            amount: AMOUNT,
            target: Target::Volume,
            ..Lfo::default()
        },
        ..Patch::default()
    };
    for op in &mut patch.ops {
        op.level = 0.0;
        op.env = EnvParams {
            attack_s: 0.0,
            decay_s: 0.0,
            sustain: 1.0,
            release_s: 0.005,
        };
    }
    patch.ops[0].level = 1.0;
    patch
}

/// The same with a wave so slow that for a while it stays at its crest, so that every sample is
/// the volume.
fn steady(levels: &[f32], rate: LfoRate) -> Patch {
    let mut patch = on_volume(levels, rate);
    patch.ops[0].fixed = true;
    patch.ops[0].fixed_hz = 0.1;
    patch.ops[0].phase = 90.0;
    patch
}

fn engine(patch: &Patch) -> Engine {
    let mut engine = Engine::new(SR);
    engine.set_patch(patch);
    engine
}

fn render(engine: &mut Engine, length: usize) -> Vec<f32> {
    let mut out = vec![0.0; length];
    engine.render(&mut out);
    out
}

/// A song that says before each block of `block` samples where it is and how fast.
struct Song {
    block: usize,
    beats: f64,
    tempo: f64,
}

impl Song {
    fn beats_at(&self, sample: usize) -> f64 {
        self.beats + sample as f64 * self.tempo / (60.0 * f64::from(SR))
    }

    /// Plays `length` samples. Returns them, and the position of the song at each.
    fn play(&mut self, engine: &mut Engine, length: usize) -> (Vec<f32>, Vec<f64>) {
        let (mut sound, mut places) = (Vec::new(), Vec::new());
        let mut left = length;
        while left > 0 {
            let samples = self.block.min(left);
            left -= samples;
            engine.set_transport(&Transport {
                tempo: Some(self.tempo),
                tempo_step: 0.0,
                beats: Some(self.beats),
            });
            sound.extend(render(engine, samples));
            places.extend((0..samples).map(|n| self.beats_at(n)));
            self.beats = self.beats_at(samples);
        }
        (sound, places)
    }
}

/// Checks each sample of [`steady`] against the step that its time, counted in steps, is in. The
/// way from one level to the next begins at the first sample of the step, and takes 1 ms for a
/// level of 1.
#[track_caller]
fn assert_plays(sound: &[f32], times: &[f64], levels: &[f32], what: &str) {
    let level_at = |time: f64| {
        // A sample right on a step may be a rounding error before it.
        let step = (time + 1e-6).floor().rem_euclid(levels.len() as f64);
        levels[step as usize]
    };
    let mut level = level_at(times[0]);
    for (n, (sample, time)) in sound.iter().zip(times).enumerate() {
        let crest = (std::f32::consts::TAU * 0.1 * n as f32 / SR).cos();
        let expected = (0.5 + AMOUNT * level) * crest;
        let off = (sample - expected).abs();
        assert!(off < 1e-4, "{what}, sample {n}: {sample}, not {expected}");
        let way = 1000.0 / SR;
        level += (level_at(*time) - level).clamp(-way, way);
    }
}

const BLOCKS: [usize; 6] = [1, 7, 16, 100, 512, 20_000];

#[test]
fn each_step_is_held_from_its_first_sample_whatever_the_block_size() {
    for block in BLOCKS {
        for tempo in [140.0, 93.7] {
            let mut song = Song {
                block,
                beats: -0.6,
                tempo,
            };
            let mut engine = engine(&steady(&LEVELS, SIXTEENTH));
            engine.note_on(60, 1.0);
            let (sound, beats) = song.play(&mut engine, 60_000);
            let times: Vec<f64> = beats.iter().map(|beats| beats / 0.25).collect();
            assert_plays(&sound, &times, &LEVELS, &format!("{block} at {tempo}"));
        }
    }
}

#[test]
fn a_change_of_tempo_and_a_jump_of_the_song_are_followed() {
    for block in BLOCKS {
        let mut song = Song {
            block,
            beats: 16.0,
            tempo: 140.0,
        };
        let mut engine = engine(&steady(&LEVELS, SIXTEENTH));
        engine.note_on(60, 1.0);
        let (mut sound, mut beats) = song.play(&mut engine, 9000);
        song.tempo = 87.0;
        let (more, places) = song.play(&mut engine, 15_000);
        sound.extend(more);
        beats.extend(places);
        for jump in [3.1, 40.35] {
            song.beats = jump;
            let (more, places) = song.play(&mut engine, 9000);
            sound.extend(more);
            beats.extend(places);
        }
        let times: Vec<f64> = beats.iter().map(|beats| beats / 0.25).collect();
        assert_plays(&sound, &times, &LEVELS, &format!("{block}"));
    }
}

#[test]
fn a_tempo_that_changes_all_the_time_is_followed_within_a_block() {
    let mut engine = engine(&steady(&LEVELS, SIXTEENTH));
    engine.set_transport(&Transport {
        tempo: Some(60.0),
        tempo_step: 0.004,
        beats: Some(2.0),
    });
    engine.note_on(60, 1.0);
    let sound = render(&mut engine, 30_000);
    let time = |n: usize| {
        let n = n as f64;
        (2.0 + (60.0 + 0.002 * n) * n / (60.0 * f64::from(SR))) / 0.25
    };
    let times: Vec<f64> = (0..30_000).map(time).collect();
    assert_plays(&sound, &times, &LEVELS, "faster and faster");
}

#[test]
fn free_each_note_starts_at_the_first_step() {
    for block in BLOCKS {
        for wait in [0, 5000] {
            let mut engine = engine(&steady(&LEVELS, free(10.0)));
            render(&mut engine, wait);
            engine.note_on(60, 1.0);
            let sound: Vec<f32> = (0..60_000usize.div_ceil(block))
                .flat_map(|_| render(&mut engine, block))
                .collect();
            let times: Vec<f64> = (0..sound.len()).map(|n| n as f64 / 4800.0).collect();
            assert_plays(&sound, &times, &LEVELS, &format!("{block} after {wait}"));
        }
    }
}

#[test]
fn the_phase_starts_further_on_in_the_pattern() {
    let levels = [0.0, 0.3, 0.6, 0.9];
    let mut patch = steady(&levels, free(10.0));
    patch.lfo.phase = 90.0;
    let mut engine = engine(&patch);
    engine.note_on(60, 1.0);
    let sound = render(&mut engine, 30_000);
    let times: Vec<f64> = (0..sound.len()).map(|n| 1.0 + n as f64 / 4800.0).collect();
    assert_plays(&sound, &times, &levels, "a quarter on");
}

#[test]
fn only_as_many_steps_play_as_are_set() {
    for count in 1..=MAX_STEPS {
        let levels: Vec<f32> = (0..count).map(|n| n as f32 / 16.0).collect();
        let mut patch = steady(&levels, free(20.0));
        // Would be heard at once.
        patch.lfo.steps.levels[count..].fill(-1.0);
        let mut engine = engine(&patch);
        engine.note_on(60, 1.0);
        let sound = render(&mut engine, 48_000);
        let times: Vec<f64> = (0..sound.len()).map(|n| n as f64 / 2400.0).collect();
        assert_plays(&sound, &times, &levels, &format!("{count} steps"));
    }
}

#[test]
fn new_steps_move_nothing_and_replace_the_shape() {
    let mut patch = on_volume(&[0.0; MAX_STEPS], SIXTEENTH);
    assert_eq!(
        patch.lfo.steps,
        Steps {
            on: true,
            ..Steps::default()
        }
    );
    let play = |patch: &Patch| {
        let mut engine = engine(patch);
        engine.note_on(60, 1.0);
        render(&mut engine, 30_000)
    };
    let sound = play(&patch);
    patch.lfo.on = false;
    assert!(sound == play(&patch));
}

/// The largest step of a note whose volume makes one jump as fast as the LFO rounds them, on top
/// of the note's own.
#[test]
fn the_steps_do_not_click() {
    const LOW_KEY: u8 = 24;
    let largest_step = |sound: &[f32]| {
        let steps = sound.windows(2).map(|pair| (pair[1] - pair[0]).abs());
        steps.fold(0.0, f32::max)
    };
    let own = {
        let mut still = on_volume(&[0.0], free(1.0));
        still.gain = 1.0;
        let mut engine = engine(&still);
        engine.note_on(LOW_KEY, 1.0);
        largest_step(&render(&mut engine, 9600))
    };
    let mut patch = on_volume(&[1.0, -1.0, 0.3, -0.7, 1.0], free(20.0));
    patch.lfo.amount = 0.5;
    let mut engine = engine(&patch);
    engine.note_on(LOW_KEY, 1.0);
    let steps = largest_step(&render(&mut engine, 96_000));
    // From silence to all of the volume in 2 ms.
    let glide = 1.0 / (0.002 * SR);
    assert!(steps <= own + glide, "{steps}, the note alone {own}");
    assert!(steps > 0.5 * glide, "{steps}: nothing jumps");
}

#[test]
fn a_level_drawn_under_a_note_is_heard_without_a_click() {
    let mut patch = steady(&[0.2, 0.2], free(0.02));
    let mut engine = engine(&patch);
    engine.note_on(60, 1.0);
    let mut sound = render(&mut engine, 480);
    patch.lfo.steps.levels[0] = 1.0;
    engine.set_patch(&patch);
    sound.extend(render(&mut engine, 480));
    assert!((sound[479] - 0.58).abs() < 1e-3, "{}", sound[479]);
    assert!((sound[959] - 0.9).abs() < 1e-3, "{}", sound[959]);
    let largest = sound.windows(2).map(|pair| (pair[1] - pair[0]).abs());
    assert!(largest.fold(0.0, f32::max) < 0.41 * 1000.0 / SR);
}
