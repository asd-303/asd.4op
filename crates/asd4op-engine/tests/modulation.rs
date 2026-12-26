//! Sources move targets per voice: they add up, keep to the targets' limits, and make no steps.

use asd4op_engine::env::EnvParams;
use asd4op_engine::{
    Engine, Moment, NUM_OPS, Offsets, Patch, Rules, Source, Tap, Target, key_to_hz,
};

const SR: f32 = 48_000.0;

/// Every number a project may hold, and what hosts and the screen call it.
#[test]
fn numbers_and_names_of_targets_never_change() {
    let names = [
        "none",
        "pitch",
        "A pitch",
        "B pitch",
        "C pitch",
        "D pitch",
        "A level",
        "B level",
        "C level",
        "D level",
        "feedback",
        "fm depth",
        "volume",
        "filter freq",
        "resonance",
        "lfo rate",
        "lfo amount",
        "pitch amount",
        "unison detune",
        "unison width",
        "A ratio",
        "B ratio",
        "C ratio",
        "D ratio",
        "saturation",
    ];
    assert_eq!(names.len(), Target::COUNT);
    for (number, name) in (0..).zip(names) {
        let target = Target::from_number(number);
        assert_eq!((target.number(), target.name()), (number, name));
    }
    assert_eq!(Target::from_number(25), Target::None);
    assert_eq!(Target::from_number(255), Target::None);
}

#[test]
fn only_targets_that_exist_in_the_sound_work() {
    let working: Vec<u8> = Target::working().map(Target::number).collect();
    let expected: Vec<u8> = (0..=24).collect();
    assert_eq!(working, expected);
}

#[test]
fn a_full_offset_goes_the_full_scale_and_not_past_the_limits() {
    use Target::*;
    for (target, base, offset, expected) in [
        (PitchB, 440.0, 1.0, 880.0),
        (Pitch, 440.0, -0.5, 311.127),
        (Pitch, 440.0, 5.0, 14_080.0),
        (LevelC, 0.25, 0.5, 0.75),
        (LevelC, 0.25, 1.0, 1.0),
        (LevelC, 0.25, -1.0, 0.0),
        (Feedback, 0.5, 0.1, 0.6),
        (FmDepth, 1.0, 1.0, 2.0),
        (FmDepth, 1.0, 1.5, 2.0),
        (FmDepth, 1.0, -1.0, 0.0),
        (Volume, 0.25, 0.5, 0.75),
        (FilterFrequency, 100.0, 1.0, 3200.0),
        (FilterFrequency, 1000.0, 1.0, 20_000.0),
        (FilterFrequency, 100.0, -1.0, 20.0),
        (Resonance, 0.0, 1.0, 1.0),
        (LfoRate, 1.0, 0.2, 2.0),
        (LfoRate, 1.0, 1.0, 20.0),
        (LfoRate, 0.1, -1.0, 0.02),
        (LfoAmount, 0.5, -0.25, 0.0),
        (LfoAmount, 0.0, 0.5, 1.0),
        (LfoAmount, 1.0, -1.0, -1.0),
        (LfoAmount, -1.0, 1.0, 1.0),
        (LfoAmount, -0.5, -1.0, -1.0),
        (PitchEnvelopeAmount, 0.0, 0.5, 60.0),
        (PitchEnvelopeAmount, -30.0, -1.0, -60.0),
        (UnisonDetune, 20.0, 0.5, 70.0),
        (UnisonDetune, 20.0, 1.0, 100.0),
        (UnisonDetune, 20.0, -1.0, 0.0),
        (UnisonWidth, 0.25, 0.5, 0.75),
        (UnisonWidth, 1.0, -2.0, 0.0),
        (RatioA, 1.0, 0.5, 9.0),
        (RatioB, 3.0, 1.0, 16.0),
        (RatioC, 5.0, -1.0, 1.0),
        // Whole ratios only: 0.04 is 0.64 of one.
        (RatioD, 3.0, 0.04, 4.0),
        (RatioD, 3.0, 0.03, 3.0),
        // The half ratio is a step below the first whole one, and nothing leads down to it.
        (RatioA, 0.5, 0.0625, 1.0),
        (RatioA, 0.5, 0.01, 0.5),
        (RatioA, 0.5, -1.0, 0.5),
    ] {
        let moved = target.moved(base, offset);
        let close = (moved - expected).abs() <= 1e-5 * expected.abs().max(1.0);
        assert!(close, "{target:?} {base} by {offset}: {moved}");
        assert_eq!(target.moved(base, 0.0), base, "{target:?}");
    }
}

fn flat(level: f32) -> Patch {
    let mut patch = Patch::default();
    for op in &mut patch.ops {
        op.env = EnvParams {
            attack_s: 0.0,
            decay_s: 0.0,
            sustain: 1.0,
            release_s: 0.05,
        };
        op.level = level;
        op.ratio = 1.0;
    }
    patch.gain = 0.5;
    // All parallel, so each operator is heard alone through its tap.
    patch.algorithm = 11;
    patch
}

fn engine(patch: &Patch, tap: Tap, source: Option<Source>) -> Engine {
    let mut engine = Engine::new(SR);
    engine.set_patch(patch);
    engine.set_tap(tap);
    engine.set_source(source);
    engine
}

fn render(engine: &mut Engine, length: usize) -> Vec<f32> {
    let mut out = vec![0.0; length];
    engine.render(&mut out);
    out
}

fn note(patch: &Patch, tap: Tap, source: Option<Source>, length: usize) -> Vec<f32> {
    let mut engine = engine(patch, tap, source);
    engine.note_on(69, 1.0);
    render(&mut engine, length)
}

fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |m, s| m.max(s.abs()))
}

fn largest_step(x: &[f32]) -> f32 {
    x.windows(2).fold(0.0, |m, w| m.max((w[1] - w[0]).abs()))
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
    let cents = 1200.0 * (actual / expected).log2();
    assert!(cents.abs() < 1.0, "{actual} Hz, not {expected}: {cents} ct");
}

fn pitch_up(_: &Moment, offsets: &mut Offsets) {
    offsets.add(Target::Pitch, 1.0);
}

#[test]
fn pitch_moves_every_operator_from_the_first_sample() {
    let patch = flat(0.5);
    for x in 0..NUM_OPS {
        let sound = note(&patch, Tap::Op(x), Some(pitch_up), 24_000);
        assert_cents(hz(&sound), 880.0);
        assert_cents(hz(&sound[..600]), 880.0);
    }
}

#[test]
fn an_operators_pitch_moves_it_alone_also_at_a_fixed_frequency() {
    let sources: [Source; NUM_OPS] = [
        |_, offsets| offsets.add(Target::PitchA, -1.0),
        |_, offsets| offsets.add(Target::PitchB, -1.0),
        |_, offsets| offsets.add(Target::PitchC, -1.0),
        |_, offsets| offsets.add(Target::PitchD, -1.0),
    ];
    for fixed in [false, true] {
        let mut patch = flat(0.5);
        for op in &mut patch.ops {
            op.fixed = fixed;
            op.fixed_hz = 440.0;
        }
        for (moved, source) in sources.into_iter().enumerate() {
            for x in 0..NUM_OPS {
                let sound = note(&patch, Tap::Op(x), Some(source), 24_000);
                assert_cents(hz(&sound), if x == moved { 220.0 } else { 440.0 });
            }
        }
    }
}

#[test]
fn an_operators_level_moves_it_alone() {
    let sources: [Source; NUM_OPS] = [
        |_, offsets| offsets.add(Target::LevelA, 0.25),
        |_, offsets| offsets.add(Target::LevelB, 0.25),
        |_, offsets| offsets.add(Target::LevelC, 0.25),
        |_, offsets| offsets.add(Target::LevelD, 0.25),
    ];
    for (moved, source) in sources.into_iter().enumerate() {
        for x in 0..NUM_OPS {
            let level = peak(&note(&flat(0.5), Tap::Op(x), Some(source), 4800));
            let expected = if x == moved { 0.75 } else { 0.5 };
            assert!((level - expected).abs() < 0.01, "{x}: {level}");
        }
    }
}

/// What a source does to a sound has to be what turning the knob does.
#[track_caller]
fn assert_like(source: Source, turned: &Patch, patch: &Patch, tap: Tap) {
    let (moved, expected) = (
        note(patch, tap, Some(source), 4800),
        note(turned, tap, None, 4800),
    );
    let pairs = moved.iter().zip(&expected);
    let apart = pairs.fold(0.0f32, |m, (a, b)| m.max((a - b).abs()));
    assert!(apart < 1e-4, "{apart}");
    assert_ne!(moved, note(patch, tap, None, 4800));
}

#[test]
fn feedback_and_volume_move_like_their_knobs() {
    let mut patch = flat(0.5);
    patch.rules = Rules::FIRST;
    let mut turned = patch;
    for op in &mut turned.ops {
        op.feedback = 0.3;
    }
    let source: Source = |_, offsets| offsets.add(Target::Feedback, 0.3);
    assert_like(source, &turned, &patch, Tap::Mix);

    let mut turned = patch;
    turned.gain = 0.25;
    let source: Source = |_, offsets| offsets.add(Target::Volume, -0.25);
    assert_like(source, &turned, &patch, Tap::Mix);
}

#[test]
fn the_volume_moves_by_the_same_decibels_at_any_gain() {
    let sources: [(Source, f64); 3] = [
        (|_, offsets| offsets.add(Target::Volume, -0.08), -0.724),
        (|_, offsets| offsets.add(Target::Volume, -0.5), -6.021),
        (|_, offsets| offsets.add(Target::Volume, 1.0), 6.021),
    ];
    for gain_db in [-48.0f32, -30.0, -12.0, 0.0] {
        let mut patch = flat(0.5);
        patch.gain = 10f32.powf(gain_db / 20.0);
        let still = peak(&note(&patch, Tap::Mix, None, 4800));
        for (source, expected) in sources {
            let moved = peak(&note(&patch, Tap::Mix, Some(source), 4800));
            let db = 20.0 * f64::from(moved / still).log10();
            assert!((db - expected).abs() < 0.01, "{db} dB at {gain_db} dB");
        }
        let silent: Source = |_, offsets| offsets.add(Target::Volume, -1.0);
        assert_eq!(peak(&note(&patch, Tap::Mix, Some(silent), 4800)), 0.0);
    }
}

#[test]
fn fm_depth_scales_the_modulation() {
    // D, C and B into A.
    let mut patch = flat(0.2);
    patch.algorithm = 4;
    let mut turned = patch;
    for op in &mut turned.ops[1..] {
        op.level = 0.3;
    }
    let source: Source = |_, offsets| offsets.add(Target::FmDepth, 0.5);
    assert_like(source, &turned, &patch, Tap::Mod(0));

    let none: Source = |_, offsets| offsets.add(Target::FmDepth, -1.0);
    assert_eq!(peak(&note(&patch, Tap::Mod(0), Some(none), 4800)), 0.0);
}

#[test]
fn sources_add_up_and_the_sum_keeps_to_the_limits() {
    let level = |source: Source| peak(&note(&flat(0.5), Tap::Op(0), Some(source), 4800));
    let both = level(|_, offsets| {
        offsets.add(Target::LevelA, 0.5);
        offsets.add(Target::LevelA, -0.25);
        offsets.add(Target::None, 0.7);
    });
    assert!((both - 0.75).abs() < 0.01, "{both}");
    // Each alone would reach a limit, but only the sum counts.
    let opposed = level(|_, offsets| {
        offsets.add(Target::LevelA, 3.0);
        offsets.add(Target::LevelA, -3.0);
    });
    assert!((opposed - 0.5).abs() < 0.01, "{opposed}");
    let far = level(|_, offsets| {
        offsets.add(Target::LevelA, 1.0);
        offsets.add(Target::LevelA, 1.0);
    });
    assert!((far - 1.0).abs() < 0.01, "{far}");
}

#[test]
fn each_voice_has_its_own_offsets() {
    // The upper key alone moves, by its velocity.
    let source: Source = |moment, offsets| {
        if moment.key > 60 {
            offsets.add(Target::LevelA, -moment.velocity);
        }
    };
    let patch = flat(0.5);
    let mut both = engine(&patch, Tap::Op(0), Some(source));
    both.note_on(45, 0.5);
    both.note_on(69, 0.5);
    let mut lower = engine(&patch, Tap::Op(0), None);
    lower.note_on(45, 0.5);
    assert_eq!(render(&mut both, 4800), render(&mut lower, 4800));
}

#[test]
fn without_offsets_no_sample_changes() {
    let mut patch = flat(0.7);
    for number in 1..=11 {
        patch.algorithm = number;
        let idle: Source = |_, offsets| offsets.add(Target::Pitch, 0.0);
        for length in [1, 15, 16, 17, 512, 5000] {
            assert_eq!(
                note(&patch, Tap::Mix, Some(idle), length),
                note(&patch, Tap::Mix, None, length)
            );
        }
    }
}

/// A square of 50 Hz, from 1 to -1.
fn square(moment: &Moment) -> f32 {
    if (moment.clock / 480).is_multiple_of(2) {
        1.0
    } else {
        -1.0
    }
}

/// Jumps between the ends of everything that can be moved.
fn jumping(moment: &Moment, offsets: &mut Offsets) {
    for target in Target::working() {
        offsets.add(target, square(moment));
    }
}

#[test]
fn a_jump_of_a_source_is_no_jump_in_the_sound() {
    // At full level, 16 samples from one end to the other are at most this per sample.
    let ramp = 1.0 / 16.0;
    let sine = std::f32::consts::TAU * 440.0 / SR;
    for target in [Target::LevelA, Target::Volume] {
        let source: Source = match target {
            Target::Volume => |moment, offsets| {
                offsets.add(Target::Volume, square(moment));
            },
            _ => |moment, offsets| {
                offsets.add(Target::LevelA, square(moment));
            },
        };
        let mut patch = flat(0.0);
        patch.gain = 0.5;
        patch.ops[0].level = 1.0;
        let step = largest_step(&note(&patch, Tap::Mix, Some(source), 9600));
        assert!(step <= ramp + sine + 1e-3, "{target:?}: {step}");
    }

    // A pitch that jumps only bends the wave: no step is larger than the highest pitch's own.
    let source: Source = |moment, offsets| {
        offsets.add(Target::Pitch, square(moment));
    };
    let mut patch = flat(0.0);
    patch.ops[0].level = 1.0;
    patch.gain = 1.0;
    let step = largest_step(&note(&patch, Tap::Mix, Some(source), 9600));
    assert!(step <= 2.0 * sine + 1e-3, "{step}");
}

#[test]
fn a_source_that_stops_lets_go_without_a_step() {
    let mut patch = flat(0.0);
    patch.ops[0].level = 0.2;
    patch.gain = 1.0;
    let source: Source = |_, offsets| offsets.add(Target::LevelA, 0.8);
    let mut engine = engine(&patch, Tap::Mix, Some(source));
    engine.note_on(69, 1.0);
    // Stops at the top of the wave.
    let mut sound = render(&mut engine, 27);
    engine.set_source(None);
    sound.extend(render(&mut engine, 480));
    assert!(peak(&sound[..27]) > 0.9);
    assert!(largest_step(&sound) < 0.12, "{}", largest_step(&sound));
    assert!((peak(&sound[100..]) - 0.2).abs() < 0.01);
}

#[test]
fn everything_moving_at_once_stays_finite_at_any_rate() {
    for rate in [8_000.0, 44_100.0, 192_000.0] {
        for number in 1..=11 {
            let mut patch = flat(1.0);
            patch.algorithm = number;
            let mut engine = Engine::new(rate);
            engine.set_patch(&patch);
            engine.set_source(Some(jumping));
            for key in 100..116 {
                engine.note_on(key, 1.0);
            }
            for length in [0, 1, 31, 4096] {
                let sound = render(&mut engine, length);
                assert!(sound.iter().all(|s| s.is_finite() && s.abs() <= 64.0));
            }
        }
    }
}

#[test]
fn the_size_of_blocks_does_not_change_the_pitch() {
    let source: Source = |moment, offsets| {
        // An octave down within a second.
        offsets.add(Target::Pitch, -(moment.clock as f32 / SR));
    };
    let mut cycles = Vec::new();
    for size in [1, 16, 100, 512] {
        let mut engine = engine(&flat(0.5), Tap::Op(0), Some(source));
        engine.note_on(69, 1.0);
        let sound: Vec<f32> = (0..48_000 / size)
            .flat_map(|_| render(&mut engine, size))
            .collect();
        cycles.push(
            sound
                .windows(2)
                .filter(|w| w[0] <= 0.0 && w[1] > 0.0)
                .count(),
        );
    }
    // The average of the falling pitch: 440 / (2 ln 2).
    let expected = f64::from(key_to_hz(69)) / (2.0 * std::f64::consts::LN_2);
    for count in cycles {
        assert!((count as f64 - expected).abs() <= 2.0, "{count} cycles");
    }
}
