//! The operators' ratios as targets: whatever moves them, what sounds is a whole multiple of the
//! note.

use asd4op_engine::env::EnvParams;
use asd4op_engine::params::{
    OP_BASE, OP_EXTRA_BASE, matrix_amount, matrix_target, param, patch as patch_of,
};
use asd4op_engine::{
    Engine, Lfo, LfoRate, LfoShape, MatrixSource, Patch, Route, Steps, Target, Transport,
};
use std::f64::consts::TAU;

const SR: f32 = 48_000.0;
/// 110 Hz.
const KEY: u8 = 45;
const NOTE_HZ: f64 = 110.0;
/// The riff of the acceptance, on an operator whose Coarse is at 3.
const RIFF: [u8; 5] = [3, 5, 6, 9, 14];

/// Operator A alone, or modulated by B at the note's own pitch.
fn sound(with_modulator: bool) -> Patch {
    let mut patch = Patch::default();
    for op in &mut patch.ops {
        op.level = 0.0;
        op.ratio = 1.0;
        op.env = EnvParams {
            attack_s: 0.0,
            decay_s: 0.0,
            sustain: 1.0,
            release_s: 0.005,
        };
    }
    patch.ops[0].level = 1.0;
    patch.ops[0].ratio = 3.0;
    if with_modulator {
        patch.ops[1].level = 0.2;
    }
    patch
}

fn riff(rate: LfoRate) -> Lfo {
    let mut steps = Steps {
        on: true,
        count: RIFF.len() as u8,
        ..Steps::default()
    };
    for (level, ratio) in steps.levels.iter_mut().zip(RIFF) {
        // In whole percent, as they are drawn.
        *level = (f32::from(ratio - 3) / 16.0 * 100.0).round() / 100.0;
    }
    Lfo {
        steps,
        rate,
        amount: 1.0,
        target: Target::RatioA,
        ..Lfo::default()
    }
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

/// The amplitude and the phase, in cycles, of a sound around a frequency, under a Hann window.
fn partial(sound: &[f32], hz: f64) -> (f64, f64) {
    let (mut re, mut im) = (0.0, 0.0);
    for (n, sample) in sound.iter().enumerate() {
        let window = 1.0 - (TAU * n as f64 / sound.len() as f64).cos();
        let angle = TAU * hz * n as f64 / f64::from(SR);
        re += window * f64::from(*sample) * angle.cos();
        im -= window * f64::from(*sample) * angle.sin();
    }
    let amplitude = 2.0 * re.hypot(im) / sound.len() as f64;
    (amplitude, im.atan2(re) / TAU)
}

/// How far, in cents, the partial near a frequency is from it: by how much its phase runs away
/// from that frequency's.
fn cents_off(sound: &[f32], hz: f64) -> f64 {
    let half = sound.len() / 2;
    let (_, first) = partial(&sound[..half], hz);
    let (_, second) = partial(&sound[half..], hz);
    let expected = hz * half as f64 / f64::from(SR);
    let drift = (second - first - expected + 0.5).rem_euclid(1.0) - 0.5;
    1200.0 * (1.0 + drift / (hz * half as f64 / f64::from(SR))).log2()
}

/// The multiple of the note that is loudest.
fn loudest(sound: &[f32]) -> u8 {
    let amplitude = |multiple: u8| partial(sound, NOTE_HZ * f64::from(multiple)).0;
    (1..=40)
        .max_by(|a, b| amplitude(*a).total_cmp(&amplitude(*b)))
        .unwrap()
}

#[test]
fn a_riff_of_ratios_plays_in_order_on_one_held_key() {
    // Sixteenths at 140 beats a minute.
    let mut patch = sound(false);
    patch.lfo = riff(LfoRate::Synced { beats: 0.25 });
    let mut engine = engine(&patch);
    engine.set_transport(&Transport {
        tempo: Some(140.0),
        tempo_step: 0.0,
        beats: Some(0.0),
    });
    engine.note_on(KEY, 1.0);
    let sound = render(&mut engine, 100_000);
    let step = f64::from(SR) * 60.0 / 140.0 / 4.0;
    let mut played = Vec::new();
    for n in 0..15 {
        let start = (f64::from(n) * step).ceil() as usize;
        // All of the step, from its first sample on.
        played.push(loudest(&sound[start..start + step as usize]));
    }
    assert_eq!(played, RIFF.repeat(3));
}

#[test]
fn all_partials_of_each_step_are_whole_multiples_of_the_note() {
    let step = 24_000;
    let mut patch = sound(true);
    patch.lfo = riff(LfoRate::Free { hz: 2.0 });
    let mut engine = engine(&patch);
    engine.note_on(KEY, 1.0);
    for ratio in RIFF {
        let sound = render(&mut engine, step);
        // The glides are over, and the window has no edge to see.
        let sound = &sound[480..];
        let mut heard = Vec::new();
        for multiple in 1..=30 {
            let hz = NOTE_HZ * f64::from(multiple);
            let (amplitude, _) = partial(sound, hz);
            let (between, _) = partial(sound, hz + NOTE_HZ / 2.0);
            assert!(between < 1e-5, "{between} above {multiple} at {ratio}");
            if amplitude > 1e-3 {
                heard.push(multiple);
                let off = cents_off(sound, hz);
                assert!(off.abs() < 0.1, "{multiple} at {ratio} is off by {off}");
            }
        }
        assert!(heard.len() >= 4, "{heard:?} at {ratio}");
        assert!(heard.contains(&ratio), "{heard:?} at {ratio}");
    }
}

#[test]
fn the_measure_notices_a_ratio_a_little_beside_the_whole_one() {
    let mut patch = sound(false);
    for (cents, expected) in [(0.3, 0.3), (-2.0, -2.0)] {
        patch.ops[0].ratio = 5.0 * (cents / 1200.0f32).exp2();
        let mut engine = engine(&patch);
        engine.note_on(KEY, 1.0);
        let off = cents_off(&render(&mut engine, 24_000), 5.0 * NOTE_HZ);
        assert!((off - expected).abs() < 0.01, "{off}, not {expected}");
    }
}

/// Every other source leads to whole ratios too, wherever it stands.
#[test]
fn the_wheel_and_the_velocity_stop_at_whole_ratios_only() {
    for source in [MatrixSource::ModWheel, MatrixSource::Velocity] {
        for place in [0.0f32, 0.1, 0.33, 0.5, 0.77, 1.0] {
            let mut patch = sound(false);
            patch.matrix.0[source as usize][0] = Route {
                target: Target::RatioA,
                amount: 0.7,
            };
            let mut engine = engine(&patch);
            engine.mod_wheel(place);
            // Loud enough to measure.
            engine.note_on(KEY, place.max(0.05));
            let sound = render(&mut engine, 24_000);
            let place = if source == MatrixSource::Velocity {
                place.max(0.05)
            } else {
                place
            };
            let ratio = 3.0 + (16.0 * 0.7 * f64::from(place)).round();
            let off = cents_off(&sound, NOTE_HZ * ratio.min(16.0));
            assert!(off.abs() < 0.1, "{source:?} at {place}: {off}");
            assert_eq!(f64::from(loudest(&sound)), ratio.min(16.0));
        }
    }
}

/// The wheel moves up while the note is held: at every moment the pitch is one of the whole
/// ratios, never one between them.
#[test]
fn a_moving_source_jumps_from_ratio_to_ratio() {
    let mut patch = sound(false);
    patch.lfo = Lfo {
        shape: LfoShape::Triangle,
        rate: LfoRate::Free { hz: 0.5 },
        phase: 90.0,
        amount: 0.8,
        target: Target::RatioA,
        ..Lfo::default()
    };
    let mut engine = engine(&patch);
    engine.note_on(KEY, 1.0);
    let sound = render(&mut engine, 24_000);
    // A sine's samples obey s[n-1] + s[n+1] = 2 cos(w) s[n], which gives its frequency at once.
    let mut seen = Vec::new();
    let mut was_whole = true;
    for three in sound.windows(3) {
        if three[1].abs() < 0.1 {
            // Too near to a zero to measure.
            was_whole = true;
            continue;
        }
        let half = f64::from(three[0] + three[2]) / (2.0 * f64::from(three[1]));
        let ratio = half.clamp(-1.0, 1.0).acos() * f64::from(SR) / TAU / NOTE_HZ;
        let whole = (ratio - ratio.round()).abs() < 0.05;
        // The one sample where it jumps has a ratio on either side.
        assert!(whole || was_whole, "{ratio} for longer than a sample");
        if whole && was_whole && seen.last() != Some(&ratio.round()) {
            seen.push(ratio.round());
        }
        was_whole = whole;
    }
    assert_eq!(seen, (3..=16).map(f64::from).collect::<Vec<_>>());
}

/// The parameters by id with some of them set.
fn settings(set: &[(usize, f64)]) -> Patch {
    patch_of(|id| {
        let own = set.iter().find(|(own, _)| *own == id);
        own.map_or(param(id).default, |(_, value)| *value)
    })
}

fn wheel_on_a(set: &[(usize, f64)], wheel: f32) -> Vec<f32> {
    let route = [
        (matrix_target(MatrixSource::ModWheel, 0), 20.0),
        (matrix_amount(MatrixSource::ModWheel, 0), 0.25),
    ];
    let mut engine = engine(&settings(&[set, &route[..]].concat()));
    engine.mod_wheel(wheel);
    engine.note_on(KEY, 1.0);
    render(&mut engine, 4800)
}

#[test]
fn an_operator_at_a_fixed_frequency_is_not_moved() {
    let fixed = [(OP_EXTRA_BASE[0] + 1, 1.0)];
    assert!(wheel_on_a(&fixed, 1.0) == wheel_on_a(&fixed, 0.0));
    assert!(wheel_on_a(&[], 1.0) != wheel_on_a(&[], 0.0));
}

#[test]
fn the_wheel_does_what_coarse_does_and_leaves_fine_alone() {
    for fine in [0.0, 7.0, 333.0] {
        for coarse in [0.0, 1.0, 11.0, 14.0] {
            let at = |coarse: f64| [(OP_BASE[0], coarse), (OP_BASE[0] + 1, fine)];
            let moved = wheel_on_a(&at(coarse), 1.0);
            let set = wheel_on_a(&at((coarse + 4.0).min(48.0)), 0.0);
            for (a, b) in moved.iter().zip(&set) {
                assert!((a - b).abs() < 2e-3, "{coarse} {fine}: {a}, not {b}");
            }
        }
    }
}

#[test]
fn a_jump_of_the_ratio_does_not_click() {
    let mut patch = sound(false);
    patch.gain = 1.0;
    let steady = {
        let mut highest = patch;
        highest.ops[0].ratio = 14.0;
        let mut engine = engine(&highest);
        engine.note_on(KEY, 1.0);
        largest_step(&render(&mut engine, 9600))
    };
    patch.lfo = riff(LfoRate::Free { hz: 20.0 });
    let mut engine = engine(&patch);
    engine.note_on(KEY, 1.0);
    let steps = largest_step(&render(&mut engine, 48_000));
    assert!(steps <= steady * 1.001, "{steps}, at the highest {steady}");
}

fn largest_step(sound: &[f32]) -> f32 {
    let steps = sound.windows(2).map(|pair| (pair[1] - pair[0]).abs());
    steps.fold(0.0, f32::max)
}

#[test]
fn the_size_of_blocks_does_not_change_the_riff() {
    let mut patch = sound(true);
    patch.lfo = riff(LfoRate::Free { hz: 11.3 });
    let play = |size: usize| {
        let mut engine = engine(&patch);
        engine.note_on(KEY, 1.0);
        let blocks = 48_000 / size;
        let sound = (0..blocks).flat_map(|_| render(&mut engine, size));
        sound.collect::<Vec<f32>>()
    };
    let whole = play(48_000);
    for size in [1, 7, 100, 1000] {
        for (n, (a, b)) in play(size).iter().zip(&whole).enumerate() {
            assert!((a - b).abs() < 1e-3, "{size}, sample {n}: {a}, not {b}");
        }
    }
}
