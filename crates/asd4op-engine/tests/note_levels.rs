//! Levels that follow the note: those of the operators by its velocity and its key, and the volume by
//! its velocity.

use asd4op_engine::env::EnvParams;
use asd4op_engine::heard::{Heard, Obstacle};
use asd4op_engine::params::*;
use asd4op_engine::reach::Mover;
use asd4op_engine::{
    Engine, Matrix, MatrixSource, OP_A, OP_B, Patch, Playing, Route, Shape, Tap, Target, VoiceMode,
};

const SR: f32 = 48_000.0;
const HELD: EnvParams = EnvParams {
    attack_s: 0.0,
    decay_s: 0.0,
    sustain: 1.0,
    release_s: 0.05,
};

/// Operator A alone, a held sine at this level.
fn sine(level: f32, by_velocity: f32, by_key: f32) -> Patch {
    let mut patch = Patch::default();
    patch.ops[OP_B].level = 0.0;
    let a = &mut patch.ops[OP_A];
    a.level = level;
    a.env = HELD;
    (a.level_by_velocity, a.level_by_key) = (by_velocity, by_key);
    patch
}

fn engine(patch: &Patch, tap: Tap) -> Engine {
    let mut engine = Engine::new(SR);
    engine.set_patch(patch);
    engine.set_tap(tap);
    engine
}

fn render(engine: &mut Engine, samples: usize) -> Vec<f32> {
    let mut out = vec![0.0; samples];
    for block in out.chunks_mut(256) {
        engine.render(block);
    }
    out
}

fn peak(sound: &[f32]) -> f32 {
    sound.iter().fold(0.0, |most, s| most.max(s.abs()))
}

/// How high operator A's sine is in a note.
fn height(patch: &Patch, key: u8, velocity: f32) -> f32 {
    let mut engine = engine(patch, Tap::Op(OP_A));
    engine.note_on(key, velocity);
    peak(&render(&mut engine, 12_000))
}

fn db(ratio: f32) -> f32 {
    20.0 * ratio.log10()
}

#[track_caller]
fn assert_db(height: f32, level: f32, expected: f32) {
    let by = db(height / level);
    assert!((by - expected).abs() < 0.05, "{by} dB, not {expected}");
}

#[test]
fn the_velocity_lowers_a_level_by_up_to_40_db_in_a_straight_line() {
    for amount in [1.0, 0.5, 0.1] {
        for velocity in [1.0, 100.0 / 127.0, 0.5, 20.0 / 127.0, 0.0] {
            let softer = height(&sine(0.8, amount, 0.0), 60, velocity);
            assert_db(softer, 0.8, -40.0 * amount * (1.0 - velocity));
            let harder = height(&sine(0.8, -amount, 0.0), 60, velocity);
            assert_db(harder, 0.8, -40.0 * amount * velocity);
        }
    }
}

#[test]
fn the_key_moves_a_level_by_up_to_12_db_an_octave_from_middle_c() {
    for amount in [1.0, 0.5, -0.25, -1.0] {
        for key in [36, 48, 59, 60, 61, 72, 84] {
            let octaves = (f32::from(key) - 60.0) / 12.0;
            let height = height(&sine(0.05, 0.0, amount), key, 0.5);
            assert_db(height, 0.05, 12.0 * amount * octaves);
        }
    }
    // At middle C it is the same to the last bit, whatever the amount.
    let plays = |by_key| {
        let mut engine = engine(&sine(0.7, 0.0, by_key), Tap::Mix);
        engine.note_on(60, 0.8);
        render(&mut engine, 4800)
    };
    assert_eq!(plays(1.0), plays(0.0));
}

#[test]
fn both_add_up_and_a_level_goes_no_higher_than_full() {
    // 6 dB up by the key and 20 dB down by the velocity.
    let both = height(&sine(0.3, 1.0, 0.5), 72, 0.5);
    assert_db(both, 0.3, 6.0 - 20.0);
    // Counted before the limit, so what one takes the other can give back.
    let full = height(&sine(1.0, 1.0, 1.0), 72, 0.9);
    assert_db(full, 1.0, 0.0);
    for (key, amount) in [(127, 1.0), (0, -1.0)] {
        assert_db(height(&sine(0.5, 0.0, amount), key, 1.0), 1.0, 0.0);
    }
}

#[test]
fn a_silent_operator_stays_silent_and_broken_amounts_count_as_none() {
    for amount in [1.0, -1.0] {
        for key in [0, 60, 127] {
            for velocity in [0.0, 1.0] {
                let height = height(&sine(0.0, amount, amount), key, velocity);
                assert_eq!(height, 0.0);
            }
        }
    }
    let broken = height(&sine(0.5, f32::NAN, f32::NAN), 72, 0.5);
    assert_db(broken, 0.5, 0.0);
}

#[test]
fn a_source_moves_the_level_from_where_the_note_puts_it() {
    let mut patch = sine(0.5, 1.0, 0.0);
    patch.matrix.0[MatrixSource::ModWheel as usize][0] = Route {
        target: Target::LevelA,
        amount: 0.3,
    };
    let moved = |patch: &Patch, velocity: f32| {
        let mut engine = engine(patch, Tap::Op(OP_A));
        engine.mod_wheel(1.0);
        engine.note_on(60, velocity);
        peak(&render(&mut engine, 12_000))
    };
    assert!((moved(&patch, 1.0) - 0.8).abs() < 1e-3);
    // 20 dB down from 0.5, and the same amount on top.
    assert!((moved(&patch, 0.5) - 0.35).abs() < 1e-3);
    // The key would lift it far above full level, and the source goes on from there.
    patch.ops[OP_A].level_by_key = 1.0;
    let high = |amount: f32| {
        let mut patch = patch;
        patch.matrix.0[MatrixSource::ModWheel as usize][0].amount = amount;
        let mut engine = engine(&patch, Tap::Op(OP_A));
        engine.mod_wheel(1.0);
        engine.note_on(120, 1.0);
        peak(&render(&mut engine, 12_000))
    };
    assert!((high(0.3) - 1.0).abs() < 1e-3);
    assert!((high(-0.4) - 0.6).abs() < 1e-3);
}

#[test]
fn a_modulator_that_follows_the_velocity_makes_hard_notes_brighter() {
    let mut patch = sine(1.0, 0.0, 0.0);
    patch.ops[OP_B].level = 0.5;
    patch.ops[OP_B].env = HELD;
    patch.ops[OP_B].level_by_velocity = 1.0;
    let index = |velocity: f32| {
        let mut engine = engine(&patch, Tap::Mod(OP_A));
        engine.note_on(60, velocity);
        peak(&render(&mut engine, 12_000))
    };
    assert_db(index(1.0), 5.0, 0.0);
    assert_db(index(0.75), 5.0, -10.0);
}

fn solo(mode: VoiceMode, patch: Patch) -> Patch {
    let playing = Playing {
        mode,
        ..Playing::default()
    };
    Patch { playing, ..patch }
}

/// Plays a second key over the first and lets go of it again. Returns how high A's sine is, once it
/// has settled, on the first key, on the second and back on the first, and the largest step from one
/// sample to the next.
fn there_and_back(patch: &Patch, notes: [(u8, f32); 2]) -> ([f32; 3], f32) {
    let mut engine = engine(patch, Tap::Op(OP_A));
    let [(first, soft), (second, hard)] = notes;
    engine.note_on(first, soft);
    // So long that the next note comes where the sine is far from 0.
    let mut sound = render(&mut engine, 9_640);
    engine.note_on(second, hard);
    sound.extend(render(&mut engine, 9_640));
    engine.note_off(second);
    sound.extend(render(&mut engine, 9_640));
    let heights = [0, 1, 2].map(|n| peak(&sound[9_640 * n + 1000..9_640 * (n + 1)]));
    let steps = sound.windows(2).map(|pair| (pair[1] - pair[0]).abs());
    (heights, steps.skip(1).fold(0.0, f32::max))
}

/// From one sample to the next a sine of this key at full level moves by no more than this, and its
/// level by a little more on its way.
fn steepest(key: u8) -> f32 {
    std::f32::consts::TAU * asd4op_engine::key_to_hz(key) / SR + 0.03
}

#[test]
fn a_mono_voice_has_the_velocity_and_key_of_the_note_it_plays_without_a_click() {
    let patch = solo(VoiceMode::Mono, sine(0.5, 1.0, -0.5));
    let (heights, step) = there_and_back(&patch, [(60, 0.2), (72, 1.0)]);
    for (height, expected) in heights.into_iter().zip([-32.0, -6.0, -32.0]) {
        assert_db(height, 0.5, expected);
    }
    assert!(step < steepest(72), "{step}");
}

#[test]
fn a_legato_voice_keeps_the_velocity_and_follows_the_key_without_a_click() {
    let patch = solo(VoiceMode::Legato, sine(0.5, 1.0, -1.0));
    let (heights, step) = there_and_back(&patch, [(48, 0.6), (72, 1.0)]);
    for (height, expected) in heights.into_iter().zip([6.0 - 10.0, -28.0, 6.0 - 10.0]) {
        // 12 dB up and 16 down.
        assert_db(height, 0.5, expected);
    }
    assert!(step < steepest(72), "{step}");
}

#[test]
fn a_key_pressed_again_gets_its_new_velocity_without_a_click() {
    let patch = sine(1.0, 1.0, 0.0);
    let mut engine = engine(&patch, Tap::Op(OP_A));
    engine.note_on(60, 1.0);
    let mut sound = render(&mut engine, 9_640);
    engine.note_on(60, 0.5);
    sound.extend(render(&mut engine, 9_640));
    assert_db(peak(&sound[10_640..]), 1.0, -20.0);
    let steps = sound.windows(2).map(|pair| (pair[1] - pair[0]).abs());
    assert!(steps.skip(1).fold(0.0, f32::max) < steepest(60));
}

/// How loud a note comes out of the engine.
fn loudness(by_velocity: f32, velocity: f32) -> f32 {
    let mut patch = sine(1.0, 0.0, 0.0);
    patch.global.volume_by_velocity = by_velocity;
    let mut engine = engine(&patch, Tap::Mix);
    engine.note_on(60, velocity);
    peak(&render(&mut engine, 12_000))
}

#[test]
fn the_volume_follows_the_velocity_as_far_as_it_is_told() {
    let soft = 20.0 / 127.0;
    // Not at all: a soft and a hard note have the same samples.
    let plays = |velocity: f32| {
        let mut patch = Patch::default();
        patch.global.volume_by_velocity = 0.0;
        let mut engine = engine(&patch, Tap::Mix);
        engine.note_on(60, velocity);
        render(&mut engine, 12_000)
    };
    assert_eq!(plays(soft), plays(1.0));
    // All the way it is the velocity itself, and halfway half as many decibels.
    for velocity in [1.0, 0.5, soft] {
        let loud = loudness(1.0, 1.0);
        assert_db(loudness(1.0, velocity), loud, db(velocity));
        assert_db(loudness(0.5, velocity), loud, 0.5 * db(velocity));
        assert_db(loudness(0.0, velocity), loud, 0.0);
    }
    assert_eq!(loudness(1.0, 0.0), 0.0);
}

/// The value of every parameter of a new sound but some.
fn with(changed: &[(usize, f64)]) -> Patch {
    patch(|id| {
        let own = changed.iter().find(|(own, _)| *own == id);
        own.map_or(param(id).in_new_sound(), |(_, value)| *value)
    })
}

#[test]
fn the_parameters_reach_the_patch_and_never_change() {
    for (x, letter) in ["A", "B", "C", "D"].into_iter().enumerate() {
        for (id, number, what) in [
            (OP_LEVEL_BY_VELOCITY[x], 58 + 2 * x, "Velocity"),
            (OP_LEVEL_BY_KEY[x], 59 + 2 * x, "Key"),
        ] {
            let def = param(id);
            assert_eq!(id, number);
            assert_eq!(def.name, format!("{letter} Level by {what}"));
            assert_eq!(def.module, format!("Operator {letter}"));
            assert_eq!((def.min, def.max, def.default), (-1.0, 1.0, 0.0));
            assert_eq!(def.kind, Kind::SignedPercent);
            assert_eq!(def.in_new_sound(), 0.0);
        }
        let values = [(OP_LEVEL_BY_VELOCITY[x], 0.25), (OP_LEVEL_BY_KEY[x], -0.75)];
        let mut expected = with(&[]);
        let op = &mut expected.ops[x];
        (op.level_by_velocity, op.level_by_key) = (0.25, -0.75);
        assert_eq!(with(&values), expected);
    }
    let mut expected = with(&[]);
    assert_eq!(expected.global.volume_by_velocity, 1.0);
    expected.global.volume_by_velocity = 0.5;
    assert_eq!(with(&[(VOLUME_BY_VELOCITY, 0.5)]), expected);
}

const WHEEL: Mover = Mover::Matrix(MatrixSource::ModWheel, 0);

/// What keeps the wheel from being heard on A's level, checked with a note that is not the hardest.
fn obstacle(mut patch: Patch, amount: f32) -> Option<Obstacle> {
    patch.matrix.0[MatrixSource::ModWheel as usize][0] = Route {
        target: Target::LevelA,
        amount,
    };
    let height = |wheel: f32| {
        let mut engine = engine(&patch, Tap::Op(OP_A));
        engine.mod_wheel(wheel);
        engine.note_on(48, 0.5);
        peak(&render(&mut engine, 4800))
    };
    let obstacle = Heard::of(&patch).obstacle(WHEEL);
    assert_eq!(height(0.0) == height(1.0), obstacle.is_some());
    obstacle
}

#[test]
fn a_level_that_a_note_lowers_has_room_for_a_source() {
    assert_eq!(obstacle(sine(1.0, 0.0, 0.0), 0.5), Some(Obstacle::AtLimit));
    assert_eq!(obstacle(sine(1.0, 0.5, 0.0), 0.5), None);
    assert_eq!(obstacle(sine(1.0, 0.0, 0.5), 0.5), None);
    // A silent one stays at its limit.
    assert_eq!(obstacle(sine(0.0, 1.0, 1.0), -0.5), Some(Obstacle::AtLimit));
}

#[test]
fn an_operator_is_heard_or_not_whatever_its_level_follows() {
    for amount in [1.0, -1.0] {
        assert!(Heard::of(&sine(0.1, amount, amount)).operator(OP_A));
        assert!(!Heard::of(&sine(0.0, amount, amount)).operator(OP_A));
    }
}

/// The clean FM of waves goes by how strong the modulator is in the note.
#[test]
fn a_wave_is_as_clean_with_a_modulator_that_the_key_raises() {
    let mut patch = sine(1.0, 0.0, 0.0);
    patch.ops[OP_A].wave.shape = Shape::Saw;
    patch.ops[OP_B].env = HELD;
    let plays = |level: f32, by_key: f32| {
        let mut patch = patch;
        (patch.ops[OP_B].level, patch.ops[OP_B].level_by_key) = (level, by_key);
        let mut engine = engine(&patch, Tap::Mix);
        engine.note_on(84, 0.8);
        render(&mut engine, 9_600)
    };
    // Two octaves up at 50 % are 12 dB.
    let raised = plays(0.1, 0.5);
    let set = plays(0.1 * 10f32.powf(12.0 / 20.0), 0.0);
    let furthest = raised.iter().zip(&set).map(|(a, b)| (a - b).abs());
    assert!(furthest.fold(0.0, f32::max) < 1e-4);
}

/// Whether a voice plays its operators at twice the rate is settled when it starts, and a solo voice
/// may go on to a much harder note.
#[test]
fn a_hard_note_after_a_soft_one_in_mono_is_as_bright_as_after_a_hard_one() {
    let mut patch = solo(VoiceMode::Mono, sine(1.0, 0.0, 0.0));
    // All of its partials have room in the soft note.
    (patch.ops[OP_A].wave.shape, patch.ops[OP_A].wave.harmonics) = (Shape::Saw, 16);
    let b = &mut patch.ops[OP_B];
    (b.level, b.level_by_velocity, b.env) = (0.5, 1.0, HELD);
    let second = |first: f32| {
        let mut engine = engine(&patch, Tap::Mix);
        engine.note_on(72, first);
        render(&mut engine, 4_800);
        engine.note_on(84, 1.0);
        render(&mut engine, 9_600)[4_800..].to_vec()
    };
    let (after_soft, after_hard) = (second(0.05), second(1.0));
    let apart = after_soft
        .iter()
        .zip(&after_hard)
        .map(|(a, b)| (a - b).abs());
    let apart = apart.fold(0.0, f32::max);
    assert!(apart < 1e-3, "{apart}");
}

/// Run by hand: `cargo test --release -p asd4op-engine --test note_levels -- --ignored --nocapture`.
#[test]
#[ignore = "measures, checks nothing"]
fn cost_of_levels_that_follow_the_note() {
    let mut plain = with(&[]);
    for op in &mut plain.ops {
        (op.level, op.env) = (0.5, HELD);
    }
    let mut following = plain;
    for op in &mut following.ops {
        (op.level_by_velocity, op.level_by_key) = (0.5, 0.5);
    }
    following.global.volume_by_velocity = 0.5;
    let without_bend = Patch {
        matrix: Matrix::default(),
        ..plain
    };
    let moving = |mut patch: Patch| {
        patch.lfo.amount = 0.3;
        patch
    };
    let cases = [
        ("without the bend's route", without_bend),
        ("a new sound", plain),
        ("levels by velocity and key", following),
        ("a new sound, lfo moving", moving(plain)),
        ("levels by velocity and key, lfo moving", moving(following)),
    ];
    for (name, patch) in cases {
        let run = || {
            let mut engine = engine(&patch, Tap::Mix);
            (40..56).for_each(|key| engine.note_on(key, 0.8));
            let start = std::time::Instant::now();
            render(&mut engine, 10 * SR as usize);
            start.elapsed().as_secs_f64() * 10.0
        };
        let least = (0..5).map(|_| run()).fold(f64::INFINITY, f64::min);
        println!("{name}: {least:.2} % of one core");
    }
}
