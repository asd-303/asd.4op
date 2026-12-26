//! The saturation of each note: its curves, what it adds to a wave and what it leaves alone.

use asd4op_engine::env::EnvParams;
use asd4op_engine::params::{
    FILTER_SATURATION, FILTER_SATURATION_CURVE, Kind, LAST_LADDER, LAST_SATURATION_CURVE,
    format_value, param, parse_value, patch as patch_of,
};
use asd4op_engine::{
    Engine, FilterPatch, FilterType, Matrix, MatrixSource, OP_B, Patch, Route, SaturationCurve,
    Shape, Target, key_to_hz,
};
use std::f64::consts::{PI, TAU};

mod spectrum;

use spectrum::energy_off_partials;

const SR: f32 = 48_000.0;
const KEY: u8 = 57;

const HELD: EnvParams = EnvParams {
    attack_s: 0.0,
    decay_s: 0.0,
    sustain: 1.0,
    release_s: 0.05,
};

fn saturated(curve: SaturationCurve, amount: f32) -> FilterPatch {
    FilterPatch {
        saturation: amount,
        saturation_curve: curve,
        env: HELD,
        ..FilterPatch::default()
    }
}

/// One wave of an operator at the pitch of its key, at full level.
fn wave(shape: Shape, filter: FilterPatch) -> Patch {
    let mut patch = Patch {
        gain: 1.0,
        filter,
        ..Patch::default()
    };
    // Nothing modulates, or a source would have saws play at twice the sample rate.
    patch.algorithm = 11;
    for op in &mut patch.ops {
        op.level = 0.0;
        op.env = HELD;
    }
    patch.ops[0].level = 1.0;
    patch.ops[0].wave.shape = shape;
    patch
}

fn play(rate: f32, patch: &Patch, keys: &[u8]) -> Engine {
    let mut engine = Engine::new(rate);
    engine.set_patch(patch);
    for key in keys {
        engine.note_on(*key, 1.0);
    }
    engine
}

fn render(engine: &mut Engine, samples: usize) -> Vec<f32> {
    let mut sound = vec![0.0; samples];
    engine.render(&mut sound);
    sound
}

fn largest_difference(a: &[f32], b: &[f32]) -> f32 {
    let differences = a.iter().zip(b).map(|(a, b)| (a - b).abs());
    differences.fold(0.0, f32::max)
}

/// How strong a sine of `hz` is in a sound, in decibels.
fn level(sound: &[f32], hz: f64, rate: f32) -> f64 {
    let (mut re, mut im, mut all) = (0.0, 0.0, 0.0);
    for (n, sample) in sound.iter().enumerate() {
        let window = (PI * (n as f64 + 0.5) / sound.len() as f64).sin().powi(2);
        let angle = TAU * hz * n as f64 / f64::from(rate);
        re += window * f64::from(*sample) * angle.cos();
        im += window * f64::from(*sample) * angle.sin();
        all += window;
    }
    20.0 * (2.0 * re.hypot(im) / all).log10()
}

/// The partial with a number of a saturated sine.
fn partial(curve: SaturationCurve, amount: f32, number: u32) -> f64 {
    let mut engine = play(SR, &wave(Shape::Sine, saturated(curve, amount)), &[KEY]);
    render(&mut engine, 24_000);
    let hz = f64::from(key_to_hz(KEY)) * f64::from(number);
    level(&render(&mut engine, 24_000), hz, SR)
}

/// The partials of a sine that a curve bends, from the curve as it is written down.
#[test]
fn a_sine_gets_the_partials_of_the_curve() {
    fn bent(curve: SaturationCurve, x: f64) -> f64 {
        let round = |x: f64, height: f64| x / (1.0 + (x / height).powi(2)).sqrt();
        match curve {
            SaturationCurve::Soft => round(x, 1.0),
            SaturationCurve::Warm => round(x, if x < 0.0 { 1.0 } else { 7.0 }),
            SaturationCurve::Hard => x.clamp(-1.0, 1.0),
            SaturationCurve::Fold => x.sin(),
        }
    }
    for curve in SaturationCurve::ALL {
        for amount in [0.2f32, 0.5, 0.8] {
            // As if the wave was up to 16 times higher.
            let gain = 17f64.powf(amount.into()) - 1.0;
            let top = match curve {
                SaturationCurve::Fold => gain.min(PI / 2.0),
                _ => gain,
            };
            // As high as it was.
            let height = 0.5 * (bent(curve, top) - bent(curve, -top));
            for number in 1..=5 {
                const PARTS: usize = 40_000;
                let (mut re, mut im) = (0.0, 0.0);
                for n in 0..PARTS {
                    let angle = TAU * (n as f64 + 0.5) / PARTS as f64;
                    let out = bent(curve, gain * angle.sin()) / height;
                    re += out * (f64::from(number) * angle).cos();
                    im += out * (f64::from(number) * angle).sin();
                }
                let expected = 20.0 * (2.0 * re.hypot(im) / PARTS as f64).log10();
                let measured = partial(curve, amount, number);
                if expected < -80.0 {
                    assert!(measured < -80.0, "{curve:?} {amount}, {number}: {measured}");
                } else {
                    let off = measured - expected;
                    assert!(off.abs() < 0.1, "{curve:?} {amount}, {number}: {off} dB");
                }
            }
        }
    }
}

#[test]
fn only_the_warm_curve_brings_even_partials() {
    for curve in SaturationCurve::ALL {
        for number in [2, 4] {
            let even = partial(curve, 0.5, number);
            if curve == SaturationCurve::Warm {
                assert!(even > -30.0, "{number}: {even}");
            } else {
                assert!(even < -90.0, "{curve:?}, {number}: {even}");
            }
        }
    }
}

/// What a lopsided curve does to the middle goes, however the note began.
#[test]
fn the_middle_of_a_wave_stays_where_it_is() {
    for rate in [44_100.0, 48_000.0, 192_000.0] {
        for shape in [Shape::Sine, Shape::Saw] {
            let patch = wave(shape, saturated(SaturationCurve::Warm, 0.8));
            let mut engine = play(rate, &patch, &[69]);
            render(&mut engine, rate as usize / 2);
            // Whole cycles of 440 Hz.
            let sound = render(&mut engine, rate as usize / 4);
            let middle: f32 = sound.iter().sum::<f32>() / sound.len() as f32;
            assert!(middle.abs() < 1e-3, "{rate}, {shape:?}: {middle}");
        }
    }
}

/// Notes are bent each for itself, so what two make together is what each makes alone.
#[test]
fn two_notes_make_no_tones_with_each_other() {
    for curve in SaturationCurve::ALL {
        for poles in [0, 4] {
            let mut filter = saturated(curve, 0.7);
            (filter.on, filter.ladder, filter.drive) = (true, poles, 0.5);
            let patch = wave(Shape::Saw, filter);
            let keys = [45, 52];
            let both = render(&mut play(SR, &patch, &keys), 9600);
            let alone = keys.map(|key| render(&mut play(SR, &patch, &[key]), 9600));
            let sum: Vec<f32> = alone[0].iter().zip(&alone[1]).map(|(a, b)| a + b).collect();
            assert!(largest_difference(&both, &sum) < 1e-5, "{curve:?}, {poles}");
        }
    }
}

#[test]
fn at_0_it_changes_no_sample() {
    for on in [false, true] {
        let plain = FilterPatch {
            on,
            drive: 0.4,
            resonance: 0.5,
            ..FilterPatch::default()
        };
        let other = FilterPatch {
            saturation_curve: SaturationCurve::Fold,
            ..plain
        };
        let sound = |filter| render(&mut play(SR, &wave(Shape::Saw, filter), &[45]), 9600);
        assert_eq!(sound(plain), sound(other));
    }
}

/// From next to nothing on it comes in without a step in the sound. All that is heard is the pole at the end
/// of the way, which turns a sine of 1760 Hz by 14.65 / 1760.
#[test]
fn very_little_of_it_is_next_to_none() {
    for curve in SaturationCurve::ALL {
        let sound = |amount| {
            let mut engine = play(SR, &wave(Shape::Sine, saturated(curve, amount)), &[93]);
            render(&mut engine, 4800);
            render(&mut engine, 4800)
        };
        let off = largest_difference(&sound(0.0), &sound(0.001));
        assert!(off < 0.012, "{curve:?}: {off}");
    }
}

#[test]
fn it_works_after_every_filter_and_without_one() {
    for (on, ladder, filter_type) in [
        (false, 0, FilterType::Low),
        (true, 0, FilterType::Low),
        (true, 0, FilterType::High),
        (true, 0, FilterType::Band),
        (true, 0, FilterType::Notch),
        (true, 1, FilterType::Low),
        (true, 4, FilterType::Low),
    ] {
        let patch = |saturation| {
            let filter = FilterPatch {
                on,
                ladder,
                filter_type,
                saturation,
                hz: 700.0,
                env: HELD,
                ..FilterPatch::default()
            };
            wave(Shape::Sine, filter)
        };
        let second = |saturation| {
            let mut engine = play(SR, &patch(saturation), &[69]);
            render(&mut engine, 24_000);
            let sound = render(&mut engine, 24_000);
            level(&sound, 880.0, SR) - level(&sound, 440.0, SR)
        };
        let what = format!("{on}, {ladder}, {filter_type:?}");
        assert!(second(0.0) < -80.0, "{what}: {}", second(0.0));
        assert!(second(0.7) > -40.0, "{what}: {}", second(0.7));
    }
}

/// What bending makes above the band stays out of the sound, as far as the design says.
#[test]
fn it_does_not_fold() {
    use SaturationCurve::*;
    for rate in [44_100.0f32, 48_000.0] {
        let len = ((rate / 3.0) as usize).next_power_of_two();
        let width = rate / len as f32;
        for (curve, amount, limits) in [
            (Soft, 0.5, [-75.0, -70.0, -55.0]),
            (Warm, 0.5, [-75.0, -70.0, -55.0]),
            (Hard, 0.5, [-65.0, -48.0, -38.0]),
            (Fold, 0.5, [-75.0, -75.0, -70.0]),
            (Soft, 0.8, [-75.0, -55.0, -40.0]),
            (Warm, 0.8, [-75.0, -55.0, -40.0]),
        ] {
            for (key, highest) in [60, 84, 96].into_iter().zip(limits) {
                let bin = (key_to_hz(key) / width).round() as usize | 1;
                let mut patch = wave(Shape::Sine, saturated(curve, amount));
                patch.ops[0].ratio = bin as f32 * width / key_to_hz(KEY);
                let mut engine = play(rate, &patch, &[KEY]);
                render(&mut engine, len);
                let off = energy_off_partials(&render(&mut engine, len), bin);
                assert!(
                    off <= highest,
                    "{curve:?} {amount}, {key} at {rate}: {off:.1} dB"
                );
            }
        }
    }
}

#[test]
fn a_note_with_it_is_not_late() {
    for rate in [44_100.0f32, 48_000.0, 96_000.0, 192_000.0] {
        let hz = 1000.0;
        let phase = |amount: f32| {
            let mut patch = wave(Shape::Sine, saturated(SaturationCurve::Soft, amount));
            patch.ops[0].ratio = hz / key_to_hz(KEY);
            let mut engine = play(rate, &patch, &[KEY]);
            let samples = (0.1 * rate) as usize;
            render(&mut engine, samples);
            let sound = render(&mut engine, samples);
            let part = |of: fn(f64) -> f64| {
                let angle = |n: usize| TAU * f64::from(hz) * n as f64 / f64::from(rate);
                let samples = sound.iter().enumerate();
                samples
                    .map(|(n, s)| f64::from(*s) * of(angle(n)))
                    .sum::<f64>()
            };
            part(f64::cos).atan2(part(f64::sin))
        };
        // Taking the middle away below 14.65 Hz turns a wave a little ahead.
        let ahead = (14.65 / f64::from(hz)).atan();
        let late = phase(0.0) + ahead - phase(0.4);
        let late = late / (TAU * f64::from(hz)) * f64::from(rate);
        assert!(late.abs() < 0.02, "{rate}: {late} samples");
    }
}

/// The wheel leads it as its knob does, also up from 0 where it would not be there.
#[test]
fn a_source_moves_it_like_its_knob() {
    for (set, amount, led) in [(0.0, 0.5, 0.5f32), (0.3, 0.4, 0.7), (0.6, -0.6, 0.0)] {
        let with = |saturation, wheel: f32| {
            let mut patch = wave(Shape::Sine, saturated(SaturationCurve::Warm, saturation));
            let mut matrix = Matrix::default();
            matrix.0[MatrixSource::ModWheel as usize][0] = Route {
                target: Target::Saturation,
                amount,
            };
            if wheel > 0.0 {
                patch.matrix = matrix;
            }
            let mut engine = Engine::new(SR);
            engine.set_patch(&patch);
            engine.mod_wheel(wheel);
            engine.note_on(KEY, 1.0);
            render(&mut engine, 4800);
            render(&mut engine, 4800)
        };
        let off = largest_difference(&with(set, 1.0), &with(led.max(1e-5), 0.0));
        // Led to 0 it goes on along its way, as if there was next to nothing of it.
        let most = if led == 0.0 { 2e-3 } else { 1e-3 };
        assert!(off < most, "{set} by {amount}: {off}");
        assert!(largest_difference(&with(set, 1.0), &with(set, 0.0)) > 0.1);
    }
}

#[test]
fn another_curve_comes_without_a_click() {
    let largest_step = |sound: &[f32]| {
        let steps = sound.windows(2).map(|w| (w[1] - w[0]).abs());
        steps.fold(0.0, f32::max)
    };
    for from in SaturationCurve::ALL {
        for to in SaturationCurve::ALL {
            for wait in [4800, 4830, 4860, 4890] {
                let mut engine = play(SR, &wave(Shape::Sine, saturated(from, 0.4)), &[KEY]);
                let before = render(&mut engine, wait);
                engine.set_patch(&wave(Shape::Sine, saturated(to, 0.4)));
                let mut sound = vec![before[wait - 1]];
                sound.extend(render(&mut engine, 9600));
                let after = render(&mut engine, 2400);
                let steady = largest_step(&before[2400..]).max(largest_step(&after));
                let step = largest_step(&sound);
                assert!(
                    step < steady + 0.01,
                    "{from:?} to {to:?}: {step}, {steady} without"
                );
            }
        }
    }
}

/// An operator that modulates is not heard by itself, and what it does is not bent.
#[test]
fn it_bends_what_a_note_sounds_like_with_its_fm() {
    let mut patch = wave(Shape::Sine, saturated(SaturationCurve::Soft, 0.6));
    patch.algorithm = 4;
    patch.ops[OP_B].level = 0.3;
    let sound = render(&mut play(SR, &patch, &[KEY]), 9600);
    assert!(sound.iter().all(|s| s.abs() < 1.1));
    patch.filter.saturation = 0.0;
    let plain = render(&mut play(SR, &patch, &[KEY]), 9600);
    assert!(largest_difference(&sound, &plain) > 0.1);
}

#[test]
fn the_texts_go_by_their_names_and_unknown_numbers_are_kept() {
    for (number, name) in ["soft", "warm", "hard", "fold"].into_iter().enumerate() {
        let kind = Kind::SaturationCurve;
        assert_eq!(format_value(kind, number as f64), name);
        assert_eq!(parse_value(kind, name), Some(number as f64));
    }
    let names = ["off", "1 pole", "2 poles", "3 poles", "4 poles"];
    for (number, name) in names.into_iter().enumerate() {
        assert_eq!(format_value(Kind::Ladder, number as f64), name);
        assert_eq!(parse_value(Kind::Ladder, name), Some(number as f64));
    }
    assert_eq!(parse_value(Kind::Ladder, "3"), Some(3.0));
    assert_eq!(parse_value(Kind::Ladder, "7"), None);
    // Those that a later asd.4op may have.
    for (kind, last) in [
        (Kind::Ladder, LAST_LADDER),
        (Kind::SaturationCurve, LAST_SATURATION_CURVE),
    ] {
        let mut texts: Vec<String> = (0..=last as u8)
            .map(|number| format_value(kind, number.into()))
            .collect();
        for (number, text) in texts.iter().enumerate() {
            assert_eq!(parse_value(kind, text), Some(number as f64), "{text}");
        }
        texts.dedup();
        assert_eq!(texts.len(), last as usize + 1);
    }
}

#[test]
fn a_sound_without_it_has_it_off() {
    let filter = patch_of(|id| param(id).default).filter;
    assert_eq!((filter.ladder, filter.saturation), (0, 0.0));
    assert_eq!(filter.saturation_curve, SaturationCurve::Warm);
    // A number that this asd.4op does not know is no ladder, and bends as a new sound does.
    let unknown = patch_of(|id| match id {
        asd4op_engine::params::FILTER_LADDER => 9.0,
        FILTER_SATURATION_CURVE => 9.0,
        FILTER_SATURATION => 0.5,
        id => param(id).default,
    });
    assert_eq!(unknown.filter.ladder, 0);
    assert_eq!(unknown.filter.saturation_curve, SaturationCurve::Warm);
}
