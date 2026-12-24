//! The pitch envelope: how far it moves the pitch, how smoothly, and of which operators.

use asd4op_engine::env::EnvParams;
use asd4op_engine::params::*;
use asd4op_engine::{
    Engine, MatrixSource, NUM_OPS, Patch, PitchEnvelope, Rules, Source, Tap, Target, key_to_hz,
};
use std::f64::consts::TAU;

const SR: f32 = 48_000.0;
const A4: u8 = 69;

const OWN_PITCH: [Target; NUM_OPS] = [
    Target::PitchA,
    Target::PitchB,
    Target::PitchC,
    Target::PitchD,
];

/// Four parallel sines at full level, so each one's tap is a plain sine.
fn sines(pitch_envelope: PitchEnvelope) -> Patch {
    let mut patch = Patch {
        algorithm: 11,
        gain: 1.0,
        pitch_envelope,
        ..Patch::default()
    };
    for op in &mut patch.ops {
        op.ratio = 1.0;
        op.level = 1.0;
        op.env = EnvParams {
            attack_s: 0.0,
            decay_s: 0.0,
            sustain: 1.0,
            release_s: 0.05,
        };
    }
    patch
}

fn moving(amount: f32, attack_s: f32, decay_s: f32) -> PitchEnvelope {
    PitchEnvelope {
        amount,
        attack_s,
        decay_s,
        ..PitchEnvelope::default()
    }
}

/// How far the pitch should be from the note some time after the note began, in semitones.
fn semitones(envelope: &PitchEnvelope, seconds: f32) -> f32 {
    let since_turn = seconds - envelope.attack_s;
    let level = if since_turn < 0.0 {
        seconds / envelope.attack_s
    } else {
        // -60 dB of the way in the decay time.
        1000f32.powf(-since_turn / envelope.decay_s)
    };
    envelope.amount * level
}

fn engine(patch: &Patch, tap: Tap) -> Engine {
    let mut engine = Engine::new(SR);
    engine.set_patch(patch);
    engine.set_tap(tap);
    engine
}

fn render(engine: &mut Engine, length: usize) -> Vec<f32> {
    let mut out = vec![0.0; length];
    engine.render(&mut out);
    out
}

/// What operator A plays.
fn note(envelope: PitchEnvelope, key: u8, length: usize) -> Vec<f32> {
    let mut engine = engine(&sines(envelope), Tap::Op(0));
    engine.note_on(key, 1.0);
    render(&mut engine, length)
}

/// From the first to the last upward crossing, with the crossings placed between samples.
fn hz(x: &[f32]) -> f64 {
    let crossings: Vec<f64> = (1..x.len())
        .filter(|&n| x[n - 1] <= 0.0 && x[n] > 0.0)
        .map(|n| n as f64 - f64::from(x[n]) / f64::from(x[n] - x[n - 1]))
        .collect();
    let (first, last) = (crossings[0], crossings[crossings.len() - 1]);
    (crossings.len() - 1) as f64 * f64::from(SR) / (last - first)
}

#[track_caller]
fn assert_cents(actual: f64, expected: f64) {
    let off = 1200.0 * (actual / expected).log2();
    assert!(off.abs() < 1.0, "{actual} Hz, not {expected}: {off} ct");
}

#[test]
fn a_note_starts_at_the_amount_and_settles_on_its_pitch() {
    for (amount, start) in [
        (12.0, 880.0),
        (-12.0, 220.0),
        (60.0, 14_080.0),
        (0.0, 440.0),
    ] {
        // So slow a decay that the first cycles are all at the amount.
        assert_cents(hz(&note(moving(amount, 0.0, 1e6), A4, 600)), start);
        let sound = note(moving(amount, 0.0, 0.1), A4, 48_000);
        assert_cents(hz(&sound[9600..]), 440.0);
    }
}

/// Compares a note with a sine that follows the curve exactly, sample by sample.
#[test]
fn the_pitch_follows_its_curve_up_and_down() {
    for (envelope, key) in [
        (moving(60.0, 0.0, 0.03), 33),
        (moving(48.0, 0.0, 0.03), 36),
        (moving(60.0, 0.0, 0.2), 33),
        (moving(-60.0, 0.0, 0.03), 60),
        (moving(24.0, 0.05, 0.1), 57),
        (moving(-12.0, 0.2, 0.3), 69),
    ] {
        let sound = note(envelope, key, 24_000);
        let mut phase = 0.0;
        for (n, sample) in sound.iter().enumerate() {
            let away = (f64::from(*sample) - (TAU * phase).sin()).abs();
            assert!(away < 0.1, "{envelope:?}, sample {n}: {away} away");
            let semitones = f64::from(semitones(&envelope, n as f32 / SR));
            let hz = f64::from(key_to_hz(key)) * 2f64.powf(semitones / 12.0);
            phase += hz / f64::from(SR);
        }
    }
}

/// No step from one sample to the next may be larger than the pitch at that moment needs.
#[track_caller]
fn assert_no_jumps(sound: &[f32], envelope: &PitchEnvelope, key: u8) {
    for (n, pair) in sound.windows(2).enumerate() {
        // Between two looks at the envelope the pitch goes in a straight line.
        let near = n.saturating_sub(16)..=n + 16;
        let near = near.map(|n| semitones(envelope, n as f32 / SR));
        let highest = near.fold(f32::NEG_INFINITY, f32::max);
        let hz = key_to_hz(key) * (highest / 12.0).exp2();
        let needed = std::f32::consts::TAU * hz / SR;
        let step = (pair[1] - pair[0]).abs();
        assert!(
            step <= needed + 1e-3,
            "{envelope:?}, key {key}, sample {n}: {step}, not {needed}"
        );
    }
}

#[test]
fn a_fast_drop_makes_no_clicks() {
    for key in [24, 33, 36, 48] {
        for amount in [60.0, 24.0, -60.0] {
            for (attack_s, decay_s) in [(0.0, 0.03), (0.001, 0.03), (0.0, 0.001), (0.02, 0.005)] {
                let envelope = moving(amount, attack_s, decay_s);
                assert_no_jumps(&note(envelope, key, 9600), &envelope, key);
            }
        }
    }
}

#[test]
fn a_key_pressed_again_starts_the_drop_again_without_a_click() {
    let envelope = moving(60.0, 0.0, 0.03);
    // At several places in the drop and in the wave.
    for length in [100, 700, 1500, 4801, 4950, 5100] {
        let mut engine = engine(&sines(envelope), Tap::Op(0));
        engine.note_on(36, 1.0);
        let mut sound = render(&mut engine, length);
        engine.note_on(36, 1.0);
        sound.extend(render(&mut engine, 9600));
        let highest = std::f32::consts::TAU * key_to_hz(36) * 32.0 / SR;
        let largest = |x: &[f32]| x.windows(2).fold(0.0f32, |m, w| m.max((w[1] - w[0]).abs()));
        assert!(largest(&sound) <= highest + 1e-3, "{length}");
        // It has gone up again, and comes back to the note.
        assert!(largest(&sound[length + 16..length + 60]) > 0.5 * highest);
        assert_cents(hz(&sound[length + 4800..]), key_to_hz(36).into());
    }
}

#[test]
fn the_target_moves_alone_also_at_a_fixed_frequency() {
    for fixed in [false, true] {
        for (moved, target) in OWN_PITCH.into_iter().enumerate() {
            for x in 0..NUM_OPS {
                let mut patch = sines(PitchEnvelope {
                    target,
                    ..moving(-12.0, 0.0, 1e6)
                });
                for op in &mut patch.ops {
                    op.fixed = fixed;
                    op.fixed_hz = 44.0;
                    op.fixed_multi = 10.0;
                }
                let mut engine = engine(&patch, Tap::Op(x));
                engine.note_on(A4, 1.0);
                let sound = render(&mut engine, 24_000);
                assert_cents(hz(&sound), if x == moved { 220.0 } else { 440.0 });
            }
        }
    }
}

#[test]
fn all_operators_move_together_one_of_them_at_a_fixed_frequency() {
    let mut patch = sines(moving(12.0, 0.0, 1e6));
    patch.ops[2].fixed = true;
    patch.ops[2].fixed_hz = 300.0;
    for x in 0..NUM_OPS {
        let mut engine = engine(&patch, Tap::Op(x));
        engine.note_on(A4, 1.0);
        let sound = render(&mut engine, 24_000);
        assert_cents(hz(&sound), if x == 2 { 600.0 } else { 880.0 });
    }
}

#[test]
fn off_or_without_an_amount_no_sample_changes() {
    let plain = note(PitchEnvelope::default(), 36, 5000);
    let off = PitchEnvelope {
        on: false,
        ..moving(60.0, 0.0, 0.03)
    };
    assert_eq!(note(off, 36, 5000), plain);
    assert_eq!(note(moving(0.0, 0.01, 3.0), 36, 5000), plain);
    assert_ne!(note(moving(60.0, 0.0, 0.03), 36, 5000), plain);
}

#[test]
fn turning_it_on_during_a_note_joins_the_drop_where_it_is() {
    let envelope = moving(24.0, 0.0, 0.2);
    let mut engine = engine(
        &sines(PitchEnvelope {
            on: false,
            ..envelope
        }),
        Tap::Op(0),
    );
    engine.note_on(36, 1.0);
    render(&mut engine, 24_000);
    engine.set_patch(&sines(envelope));
    let sound = render(&mut engine, 24_000);
    assert_cents(hz(&sound), key_to_hz(36).into());
}

#[test]
fn a_source_can_move_the_amount() {
    let steady = |amount| sines(moving(amount, 0.0, 1e6));
    for (amount, source, expected) in [
        (
            0.0,
            (|_, offsets| offsets.add(Target::PitchEnvelopeAmount, 0.1)) as Source,
            880.0,
        ),
        (
            -12.0,
            |_, offsets| offsets.add(Target::PitchEnvelopeAmount, 0.2),
            880.0,
        ),
        // Not past -60 semitones.
        (
            -48.0,
            |_, offsets| offsets.add(Target::PitchEnvelopeAmount, -1.0),
            13.75,
        ),
        // Together with a source that moves the same pitch.
        (12.0, |_, offsets| offsets.add(Target::Pitch, -1.0), 440.0),
    ] {
        let mut engine = engine(&steady(amount), Tap::Op(0));
        engine.set_source(Some(source));
        engine.note_on(A4, 1.0);
        assert_cents(hz(&render(&mut engine, 48_000)), expected);
    }
}

#[test]
fn blocks_of_any_size_end_on_the_same_pitch() {
    for size in [1, 16, 100, 512] {
        let mut engine = engine(&sines(moving(60.0, 0.002, 0.03)), Tap::Op(0));
        engine.note_on(36, 1.0);
        let blocks = (0..24_000usize).step_by(size);
        let sound: Vec<f32> = blocks.flat_map(|_| render(&mut engine, size)).collect();
        assert_cents(hz(&sound[4800..]), key_to_hz(36).into());
        let expected = note(moving(60.0, 0.002, 0.03), 36, 4800);
        let crossings = |x: &[f32]| x.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count();
        let (here, whole) = (crossings(&sound[..4800]), crossings(&expected));
        assert!(here.abs_diff(whole) <= 1, "{size}: {here}, not {whole}");
    }
}

#[test]
fn stays_finite_at_the_ends_of_every_setting() {
    for rate in [8_000.0, 192_000.0] {
        for amount in [-60.0, 60.0] {
            for time in [0.0, 1e-5, 20.0] {
                let mut engine = Engine::new(rate);
                engine.set_patch(&sines(moving(amount, time, time)));
                for key in [0, 60, 127] {
                    engine.note_on(key, 1.0);
                }
                let sound = render(&mut engine, 4096);
                assert!(sound.iter().all(|s| s.is_finite() && s.abs() <= 12.0));
            }
        }
    }
}

/// Notes in blocks of odd sizes: held, let go in the fall, pressed again, and their ends.
fn performance(changes: &[(usize, f64)]) -> Vec<f32> {
    let mut engine = Engine::new(SR);
    let old = patch(|id| {
        let changed = changes.iter().find(|(own, _)| *own == id);
        changed.map_or(param(id).default, |(_, value)| *value)
    });
    // As in asd.4op 0.1.0 and before.
    engine.set_patch(&Patch {
        rules: Rules::FIRST,
        ..old
    });
    let mut sound = Vec::new();
    let mut play = |engine: &mut Engine, samples: usize| {
        for start in (0..samples).step_by(333) {
            sound.extend(render(engine, 333.min(samples - start)));
        }
    };
    // Let go in the attack, if there is one, and in the decay.
    engine.note_on(41, 0.8);
    play(&mut engine, 300);
    engine.note_off(41);
    play(&mut engine, 1200);
    engine.note_on(48, 1.0);
    engine.mod_wheel(0.7);
    play(&mut engine, 1500);
    engine.note_off(48);
    play(&mut engine, 700);
    // Held, and pressed again while it falls and after it has settled.
    engine.note_on(36, 0.6);
    play(&mut engine, 900);
    engine.note_on(36, 1.0);
    play(&mut engine, 4000);
    engine.note_on(36, 1.0);
    play(&mut engine, 700);
    engine.release_all();
    play(&mut engine, 1500);
    sound
}

/// `fixtures/before-pitch-stages.f32` holds what these projects sounded like in asd.4op 95477a0,
/// when the pitch envelope went from the note to the amount and back and did not hear the end
/// of a note, as bare little-endian samples. Never change it: old projects have to sound as they
/// did.
#[test]
fn old_projects_render_the_same_samples() {
    // The sine and the powers come from the system, and another version of them may differ in the
    // last bit. The samples are from Linux. While a pitch falls, such differences add up in the
    // phase: on a Mac to 5.1e-5 at most.
    const ROUNDING: f32 = if cfg!(target_os = "macos") {
        1e-4
    } else {
        1e-5
    };
    let ms = |ms: f64| ms_to_time(ms);
    let projects: [&[(usize, f64)]; 7] = [
        &[(PITCH_AMOUNT, 48.0), (PITCH_DECAY, ms(40.0))],
        &[
            (PITCH_AMOUNT, -24.0),
            (PITCH_ATTACK, ms(15.0)),
            (PITCH_DECAY, ms(60.0)),
        ],
        // On one operator of the two, and shorter than a look at the envelope.
        &[
            (PITCH_AMOUNT, 60.0),
            (PITCH_ATTACK, ms(0.2)),
            (PITCH_DECAY, ms(1.0)),
            (PITCH_TARGET, 3.0),
        ],
        // Only what is played moves the amount.
        &[
            (matrix_target(MatrixSource::ModWheel, 0), 17.0),
            (matrix_amount(MatrixSource::ModWheel, 0), 0.4),
            (matrix_target(MatrixSource::Velocity, 0), 17.0),
            (matrix_amount(MatrixSource::Velocity, 0), -0.2),
            (PITCH_ATTACK, ms(10.0)),
        ],
        // The LFO moves it too, and the filter and the time of all envelopes are at work.
        &[
            (PITCH_AMOUNT, 30.0),
            (PITCH_DECAY, ms(80.0)),
            (LFO_TARGET, 17.0),
            (LFO_AMOUNT, 0.3),
            (LFO_RATE, 1.0),
            (FILTER_ON, 1.0),
            (ENVELOPE_TIME, factor_to_time(0.5)),
        ],
        // One voice that glides, with a saw on it.
        &[
            (PITCH_AMOUNT, 36.0),
            (PITCH_ATTACK, ms(20.0)),
            (PITCH_DECAY, ms(50.0)),
            (VOICE_MODE, 1.0),
            (GLIDE_TIME, seconds_to_glide(0.03)),
            (OP_WAVE_BASE[0], 1.0),
        ],
        // Off.
        &[(PITCH_AMOUNT, 60.0), (PITCH_ON, 0.0)],
    ];
    let sound: Vec<f32> = projects.iter().flat_map(|p| performance(p)).collect();
    let (expected, _) = include_bytes!("fixtures/before-pitch-stages.f32").as_chunks::<4>();
    assert_eq!(sound.len(), expected.len());
    let differences = sound
        .iter()
        .zip(expected)
        .map(|(a, b)| (a - f32::from_le_bytes(*b)).abs());
    let (n, largest) = differences
        .enumerate()
        .max_by(|(_, a), (_, b)| a.total_cmp(b))
        .unwrap();
    assert!(largest <= ROUNDING, "sample {n} is off by {largest}");
}
