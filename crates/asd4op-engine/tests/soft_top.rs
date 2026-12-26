//! The soft top: the same curve in hertz at every sample rate, for the waves and not for noise, and
//! nothing else about a note changes.

use asd4op_engine::env::EnvParams;
use asd4op_engine::params::{SOFT_TOP, format_value, param, parse_value, patch as patch_of};
use asd4op_engine::{Engine, FilterPatch, FmKind, OP_A, OP_B, OpPatch, Patch, Shape};
use std::f64::consts::TAU;

const RATES: [f32; 5] = [44_100.0, 48_000.0, 88_200.0, 96_000.0, 192_000.0];
const SR: f32 = 48_000.0;
/// What the curve is at some frequencies, in hertz and decibels.
const CURVE: [(f64, f64); 8] = [
    (1_000.0, 0.0),
    (7_000.0, 0.0),
    (10_500.0, -0.2),
    (12_600.0, -0.8),
    (14_600.0, -2.3),
    (16_600.0, -3.9),
    (18_600.0, -5.7),
    // On the line from there to -8.3 dB at 20.6 kHz.
    (20_000.0, -7.52),
];
const KEY: u8 = 45;
const KEY_HZ: f64 = 110.0;

const HELD: EnvParams = EnvParams {
    attack_s: 0.0,
    decay_s: 0.0,
    sustain: 1.0,
    release_s: 0.05,
};

/// Of every note, which is [`KEY`].
fn tune(op: &mut OpPatch, hz: f64) {
    op.ratio = (hz / KEY_HZ) as f32;
}

/// A alone is heard, a sine at a frequency. If `twice`, B starts it again whenever it begins anyway,
/// which changes nothing but that the voice runs at twice the sample rate.
fn sine(hz: f64, twice: bool) -> Patch {
    let mut patch = Patch {
        algorithm: 11,
        gain: 0.5,
        ..Patch::default()
    };
    for op in &mut patch.ops {
        op.env = HELD;
        op.level = 0.0;
        tune(op, hz);
    }
    patch.ops[OP_A].level = 1.0;
    patch.ops[OP_A].sync = twice.then_some(OP_B);
    patch
}

/// The same with another wave, at the pitch of the key.
fn wave(shape: Shape, twice: bool) -> Patch {
    let mut patch = sine(1000.0, twice);
    for op in &mut patch.ops {
        op.ratio = 1.0;
        op.wave.shape = shape;
    }
    patch
}

fn soft(patch: &Patch) -> Patch {
    let mut patch = *patch;
    patch.global.soft_top = true;
    patch
}

fn engine(patch: &Patch, rate: f32) -> Engine {
    let mut engine = Engine::new(rate);
    engine.set_patch(patch);
    engine
}

fn render(engine: &mut Engine, len: usize) -> Vec<f32> {
    let mut sound = vec![0.0; len];
    for block in sound.chunks_mut(240) {
        engine.render(block);
    }
    sound
}

/// The first samples of a note.
fn note(patch: &Patch, rate: f32, len: usize) -> Vec<f32> {
    let mut engine = engine(patch, rate);
    engine.note_on(KEY, 1.0);
    render(&mut engine, len)
}

/// The height and the phase, in cycles, of a frequency in a sound.
fn found(sound: &[f32], hz: f64, rate: f32) -> (f64, f64) {
    let (mut re, mut im) = (0.0, 0.0);
    for (n, sample) in sound.iter().enumerate() {
        let window = (0.5 * TAU * n as f64 / sound.len() as f64).sin().powi(2);
        let turn = TAU * hz * n as f64 / f64::from(rate);
        re += window * f64::from(*sample) * turn.cos();
        im += window * f64::from(*sample) * turn.sin();
    }
    (re.hypot(im), im.atan2(re) / TAU)
}

/// By how many decibels the soft top turns a frequency down, and by how many seconds it makes it late.
fn change(patch: &Patch, hz: f64, rate: f32) -> (f64, f64) {
    let held = |patch: &Patch| {
        let sound = note(patch, rate, 12_000);
        found(&sound[4_000..], hz, rate)
    };
    let ((before, early), (after, late)) = (held(patch), held(&soft(patch)));
    let turned = (late - early + 1.5).rem_euclid(1.0) - 0.5;
    (20.0 * (after / before).log10(), turned / hz)
}

fn furthest(x: &[f32], y: &[f32]) -> f32 {
    assert_eq!(x.len(), y.len());
    let apart = x.iter().zip(y).map(|(x, y)| (x - y).abs());
    apart.fold(0.0, f32::max)
}

#[test]
fn it_is_the_same_curve_at_every_sample_rate() {
    for rate in RATES {
        for twice in [false, true] {
            for (hz, db) in CURVE {
                let (is, _) = change(&sine(hz, twice), hz, rate);
                assert!(
                    (is - db).abs() < 1.0,
                    "{hz} Hz at {rate}, twice {twice}: {is} dB, not {db}"
                );
            }
        }
    }
}

#[test]
fn above_what_is_heard_it_goes_on_falling() {
    for (rate, highest) in [(48_000.0, 23_000), (96_000.0, 46_000), (192_000.0, 90_000)] {
        let of = |hz: u32| {
            let hz = f64::from(hz);
            change(&sine(hz, false), hz, rate).0
        };
        let falls: Vec<f64> = (20_000..=highest).step_by(1_000).map(of).collect();
        assert!(falls.is_sorted_by(|a, b| a > b), "{rate}: {falls:?}");
    }
}

#[test]
fn every_copy_of_a_note_has_the_curve() {
    let (hz, db) = CURVE[4];
    for copies in 2..=8 {
        let mut patch = sine(hz, copies % 2 == 0);
        patch.global.unison.voices = copies;
        patch.global.unison.detune = 0.0;
        let (is, _) = change(&patch, hz, SR);
        assert!((is - db).abs() < 1.0, "{copies} copies: {is} dB");
    }
}

#[test]
fn noise_passes_as_it_is() {
    let noise = wave(Shape::Noise, false);
    assert!(note(&noise, SR, 4_800) == note(&soft(&noise), SR, 4_800));

    // Beside a saw, whose top alone is rounded off.
    let both = |shape: Shape| {
        let mut patch = wave(Shape::Saw, false);
        patch.algorithm = 11;
        patch.ops[OP_B].level = 0.5;
        patch.ops[OP_B].wave.shape = shape;
        patch
    };
    let mut saw = both(Shape::Noise);
    saw.ops[OP_B].on = false;
    let taken = |patch: &Patch| -> Vec<f32> {
        let (with, without) = (note(&soft(patch), SR, 4_800), note(patch, SR, 4_800));
        with.iter().zip(without).map(|(a, b)| a - b).collect()
    };
    let (of_both, of_saw) = (taken(&both(Shape::Noise)), taken(&saw));
    assert!(furthest(&of_both, &of_saw) < 1e-6);
    assert!(furthest(&of_saw, &vec![0.0; 4_800]) > 0.01);
}

#[test]
fn a_note_is_not_late() {
    for rate in RATES {
        for twice in [false, true] {
            let (_, late) = change(&sine(440.0, twice), 440.0, rate);
            // Half a sample, and never more than sound needs for 4 mm.
            let most = (0.51 / f64::from(rate)).min(12e-6);
            assert!(late.abs() < most, "{rate}, twice {twice}: {late} s");
        }
    }
}

/// A low sine loses nothing to the curve, so all of its note is there as it was: its start, a filter
/// that its envelope moves, its end.
#[test]
fn a_note_starts_and_ends_as_before() {
    for rate in RATES {
        for twice in [false, true] {
            let mut patch = sine(100.0, twice);
            patch.ops[OP_A].env = EnvParams {
                attack_s: 0.005,
                decay_s: 0.02,
                sustain: 0.5,
                release_s: 0.02,
            };
            patch.filter = FilterPatch {
                on: true,
                hz: 200.0,
                envelope: 0.6,
                env: EnvParams {
                    attack_s: 0.002,
                    ..patch.ops[OP_A].env
                },
                ..FilterPatch::default()
            };
            let played = |patch: &Patch| {
                let mut engine = engine(patch, rate);
                engine.note_on(KEY, 1.0);
                let mut sound = render(&mut engine, (0.06 * rate) as usize);
                engine.note_off(KEY);
                sound.extend(render(&mut engine, (0.2 * rate) as usize));
                assert_eq!(engine.active_voices(), 0);
                sound
            };
            let apart = furthest(&played(&patch), &played(&soft(&patch)));
            // What half a sample at 48 kHz is of a wave of this height and pitch.
            let most = 0.5 * TAU as f32 * 100.0 * 12e-6;
            assert!(apart < most, "{rate}, twice {twice}: {apart}");
        }
    }
}

/// While it comes in or goes out over 10 ms, the sound is never further from what it was than the
/// share of the way it has gone.
#[test]
fn switching_during_a_note_does_not_click() {
    let fade = (0.01 * SR) as usize;
    for (shape, twice) in [
        (Shape::Sine, false),
        (Shape::Saw, false),
        (Shape::Saw, true),
    ] {
        let dry = wave(shape, twice);
        for (from, to) in [(dry, soft(&dry)), (soft(&dry), dry)] {
            let (mut switched, mut kept) = (engine(&from, SR), engine(&from, SR));
            let mut arrived = engine(&to, SR);
            for engine in [&mut switched, &mut kept, &mut arrived] {
                engine.note_on(KEY, 1.0);
                render(engine, 4_803);
            }
            switched.set_patch(&to);
            let [now, before, after] =
                [&mut switched, &mut kept, &mut arrived].map(|engine| render(engine, 6 * fade));
            for n in 0..fade {
                let share = (n + 1) as f32 / fade as f32;
                let apart = (now[n] - before[n]).abs();
                // The two are never as far apart as twice the height of the wave.
                assert!(apart <= 1.01 * share, "{shape:?}, {twice}, {n}: {apart}");
            }
            // The way back from twice the rate takes some time to forget.
            let left = furthest(&now[4 * fade..], &after[4 * fade..]);
            assert!(left < 1e-5, "{shape:?}, {twice}: {left}");
            if !to.global.soft_top && !twice {
                assert!(now[fade..] == after[fade..]);
            }
        }
    }
}

/// Turning it on and off again before it has come in is as smooth.
#[test]
fn it_turns_back_on_the_way() {
    let dry = wave(Shape::Saw, false);
    let (mut switched, mut kept) = (engine(&dry, SR), engine(&dry, SR));
    let mut last = 0.0;
    for engine in [&mut switched, &mut kept] {
        engine.note_on(KEY, 1.0);
        render(engine, 4_800);
    }
    for block in 0..60 {
        let on = block < 40 && block % 3 != 2;
        switched.set_patch(&if on { soft(&dry) } else { dry });
        let (now, before) = (render(&mut switched, 100), render(&mut kept, 100));
        last = furthest(&now, &before);
        assert!(last < 0.5, "{block}: {last}");
    }
    assert_eq!(last, 0.0);
}

/// Spread gives a sounding note its second copy, which goes on from the first.
#[test]
fn spread_can_be_turned_up_with_it() {
    let patch = soft(&wave(Shape::Saw, true));
    let (mut spread, mut alone) = (engine(&patch, SR), engine(&patch, SR));
    for engine in [&mut spread, &mut alone] {
        engine.note_on(KEY, 1.0);
        render(engine, 4_800);
    }
    let mut turned = patch;
    turned.global.spread = 1e-6;
    spread.set_patch(&turned);
    let apart = furthest(&render(&mut spread, 2_400), &render(&mut alone, 2_400));
    assert!(apart < 1e-3, "{apart}");
}

#[test]
fn it_is_a_switch_that_is_off_in_sounds_without_it() {
    let def = param(SOFT_TOP);
    assert_eq!((def.default, def.in_new_sound()), (0.0, 0.0));
    assert!(!Patch::default().global.soft_top);
    assert!(!patch_of(|id| param(id).default).global.soft_top);
    let on = |id| {
        if id == SOFT_TOP {
            1.0
        } else {
            param(id).default
        }
    };
    assert!(patch_of(on).global.soft_top);
    for (value, text) in [(0.0, "Off"), (1.0, "On")] {
        assert_eq!(format_value(def.shown_as, value), text);
        assert_eq!(parse_value(def.shown_as, text), Some(value));
    }
}

/// With the filter's drive, for which a note runs ahead too.
#[test]
fn rates_that_are_seldom_used_do_no_harm() {
    for rate in [8_000.0, 22_050.0, 32_000.0, 384_000.0, 768_000.0] {
        for twice in [false, true] {
            let (is, _) = change(&sine(1_000.0, twice), 1_000.0, rate);
            assert!(is.abs() < 0.1, "{rate}, twice {twice}: {is} dB");
            let mut patch = soft(&wave(Shape::Saw, twice));
            patch.filter.on = true;
            patch.filter.drive = 1.0;
            let sound = note(&patch, rate, 24_000);
            assert!(sound.iter().all(|s| s.abs() < 2.0), "{rate}, twice {twice}");
        }
    }
}

/// B, at the pitch of A, raises it to twice that in the mean, so that its partials are at the multiples
/// of the pitch before. The third is strong.
#[test]
fn upward_fm_has_the_curve_too() {
    let (hz, db) = CURVE[4];
    let mut patch = sine(hz / 3.0, false);
    patch.algorithm = 4;
    patch.ops[OP_B].level = 0.125;
    patch.ops[OP_B].fm = FmKind::Up;
    for rate in RATES {
        let (is, _) = change(&patch, hz, rate);
        assert!((is - db).abs() < 1.0, "{rate}: {is} dB");
    }
}
