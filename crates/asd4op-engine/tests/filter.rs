//! The filter: its response, its envelope, and that nothing it does clicks or runs away.

use asd4op_engine::env::{EnvParams, EnvShape, Looping};
use asd4op_engine::{
    Engine, FilterPatch, FilterType, Moment, NUM_ALGORITHMS, NUM_OPS, Patch, Rules,
    SaturationCurve, Shape, Source, Target, key_to_hz,
};
use std::f64::consts::{PI, TAU};

mod spectrum;

use spectrum::energy_off_partials;

const SR: f32 = 48_000.0;
const KEY: u8 = 69;

const HELD: EnvParams = EnvParams {
    attack_s: 0.0,
    decay_s: 0.0,
    sustain: 1.0,
    release_s: 0.05,
};

/// Every type with both slopes.
fn shapes() -> impl Iterator<Item = (FilterType, bool)> {
    let types = FilterType::ALL.into_iter();
    types.flat_map(|filter_type| [(filter_type, false), (filter_type, true)])
}

fn filter(filter_type: FilterType, steep: bool, hz: f32) -> FilterPatch {
    FilterPatch {
        on: true,
        filter_type,
        steep,
        hz,
        env: HELD,
        ..FilterPatch::default()
    }
}

/// One sine of full level, whatever key is played.
fn sine(hz: f32, filter: FilterPatch) -> Patch {
    let mut patch = Patch {
        gain: 1.0,
        filter,
        ..Patch::default()
    };
    for op in &mut patch.ops {
        op.level = 0.0;
        op.env = HELD;
    }
    patch.ops[0].level = 1.0;
    patch.ops[0].ratio = hz / key_to_hz(KEY);
    patch
}

fn sounding(rate: f32, patch: &Patch) -> Engine {
    let mut engine = Engine::new(rate);
    engine.set_patch(patch);
    engine.note_on(KEY, 1.0);
    engine
}

fn render(engine: &mut Engine, samples: usize) -> Vec<f32> {
    let mut sound = vec![0.0; samples];
    engine.render(&mut sound);
    sound
}

fn peak(sound: &[f32]) -> f32 {
    sound.iter().fold(0.0, |m, s| m.max(s.abs()))
}

fn largest_step(sound: &[f32]) -> f32 {
    let steps = sound.windows(2).map(|w| (w[1] - w[0]).abs());
    steps.fold(0.0, f32::max)
}

/// How strong a sine of `hz` is in a sound.
fn level(sound: &[f32], hz: f64, rate: f32) -> f64 {
    let (mut re, mut im, mut all) = (0.0, 0.0, 0.0);
    for (n, sample) in sound.iter().enumerate() {
        let window = (PI * (n as f64 + 0.5) / sound.len() as f64).sin().powi(2);
        let angle = TAU * hz * n as f64 / f64::from(rate);
        re += window * f64::from(*sample) * angle.cos();
        im += window * f64::from(*sample) * angle.sin();
        all += window;
    }
    2.0 * re.hypot(im) / all
}

/// What the filter makes of steady sines at full level, one for each operator. They sound at the
/// same time, which without drive makes no difference.
fn measured(hz: [f32; NUM_OPS], patch: FilterPatch, rate: f32) -> [f64; NUM_OPS] {
    let mut sines = sine(hz[0], patch);
    sines.algorithm = 11; // all parallel
    for (op, hz) in sines.ops.iter_mut().zip(hz) {
        op.level = 1.0;
        op.ratio = hz / key_to_hz(KEY);
    }
    let mut engine = sounding(rate, &sines);
    // Long enough for the filter to come to rest, and to tell the sines apart.
    let samples = (30.0 / patch.hz * rate) as usize;
    render(&mut engine, samples);
    let sound = render(&mut engine, samples);
    hz.map(|hz| level(&sound, f64::from(hz), rate))
}

fn db(gain: f64) -> f64 {
    20.0 * gain.log10()
}

/// The textbook response of two poles, `w` times above their frequency.
fn two_poles(filter_type: FilterType, w: f64, q: f64) -> f64 {
    let through = match filter_type {
        FilterType::Low => 1.0,
        FilterType::High => w * w,
        FilterType::Band => w / q,
        FilterType::Notch => (1.0 - w * w).abs(),
    };
    through / (1.0 - w * w).hypot(w / q)
}

/// Without resonance the response is as flat as it can be, and the knob goes up to a peak of
/// 20 dB in even steps of decibels. The second pair of poles of the steep slope has no resonance.
fn designed(patch: &FilterPatch, w: f64) -> f64 {
    let flat = 0.5f64.sqrt();
    let q = flat * (10.0 / flat).powf(f64::from(patch.resonance));
    let one = two_poles(patch.filter_type, w, q);
    if patch.steep {
        one * two_poles(patch.filter_type, w, flat)
    } else {
        one
    }
}

/// Ways from the filter's frequency, from two octaves below to two above, in groups that are
/// easy to tell apart. None is 0, where a notch lets nothing through.
const OCTAVES: [[f32; NUM_OPS]; 3] = [
    [-2.0, -0.8, 0.1, 1.2],
    [-1.6, -0.4, 0.4, 1.6],
    [-1.2, -0.1, 0.8, 2.0],
];

// Criterion 1.
#[test]
fn every_type_and_slope_has_the_response_it_is_designed_for() {
    // Two octaves above 8 kHz need a higher rate than the usual ones.
    for (rate, hz) in [
        (SR, 100.0f32),
        (SR, 1000.0),
        (44_100.0, 8000.0),
        (96_000.0, 8000.0),
    ] {
        for (filter_type, steep) in shapes() {
            for resonance in [0.0, 0.5, 1.0] {
                let patch = FilterPatch {
                    resonance,
                    ..filter(filter_type, steep, hz)
                };
                for octaves in OCTAVES {
                    let at = octaves.map(|octave| hz * octave.exp2());
                    for (at, gain) in at.into_iter().zip(measured(at, patch, rate)) {
                        if at > 0.45 * rate {
                            continue;
                        }
                        // A digital filter squeezes all frequencies in below half the rate, and
                        // is exact at its own.
                        let squeezed = |hz: f32| (PI * f64::from(hz / rate)).tan();
                        let expected = db(designed(&patch, squeezed(at) / squeezed(hz)));
                        assert!(
                            (db(gain) - expected).abs() < 1.0,
                            "{filter_type:?}, steep {steep}, {hz} Hz, resonance {resonance}, \
                             at {at} Hz: {:.2} dB, not {expected:.2}",
                            db(gain)
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn the_response_for_the_screen_is_that_of_the_sound() {
    for (filter_type, steep) in shapes() {
        for hz in [100.0, 1000.0] {
            let patch = FilterPatch {
                resonance: 0.4,
                ..filter(filter_type, steep, hz)
            };
            for octaves in OCTAVES {
                let at = octaves.map(|octave| hz * octave.exp2());
                for (at, heard) in at.into_iter().zip(measured(at, patch, SR)) {
                    let (shown, heard) = (db(patch.response(at).into()), db(heard));
                    assert!(
                        (shown - heard).abs() < 1.0,
                        "{filter_type:?}, steep {steep}, {at} Hz: {shown:.2} dB, not {heard:.2}"
                    );
                }
            }
        }
    }
}

#[test]
fn a_notch_lets_nothing_of_its_own_frequency_through() {
    for steep in [false, true] {
        let around = [250.0, 1000.0, 4000.0, 8000.0];
        let through = measured(around, filter(FilterType::Notch, steep, 1000.0), SR);
        assert!(db(through[1]) < -60.0, "{}", db(through[1]));
    }
}

/// Drive through a filter that is as open as it gets.
fn open(drive: f32) -> FilterPatch {
    FilterPatch {
        drive,
        ..filter(FilterType::Low, false, 20_000.0)
    }
}

/// Bending makes partials above half the sample rate. They stay out of the sound.
#[test]
fn drive_does_not_fold() {
    for rate in [44_100.0f32, 48_000.0] {
        let len = ((rate / 3.0) as usize).next_power_of_two();
        let width = rate / len as f32;
        // C sharp 4, and one low and one high.
        for key in [37, 61, 85] {
            // Odd, so that what folds falls beside the multiples.
            let bin = (key_to_hz(key) / width).round() as usize | 1;
            for (drive, highest) in [(0.0, -73.0), (0.1, -73.0), (0.25, -70.0), (1.0, -45.0)] {
                let mut patch = sine(bin as f32 * width, open(drive));
                patch.ops[0].wave.shape = Shape::Saw;
                let mut engine = sounding(rate, &patch);
                render(&mut engine, len);
                let off = energy_off_partials(&render(&mut engine, len), bin);
                assert!(off <= highest, "{key} at {rate}, by {drive}: {off:.1} dB");
            }
        }
    }
}

/// The way to twice the sample rate and back takes 5 samples. The note runs ahead by as many, so
/// that a song keeps its time.
#[test]
fn drive_does_not_make_a_note_late() {
    let hz = 200.0;
    let phase = |sound: &[f32]| {
        let angle = |n: usize| TAU * f64::from(hz) * n as f64 / f64::from(SR);
        let part = |of: fn(f64) -> f64| {
            let samples = sound.iter().enumerate();
            samples
                .map(|(n, s)| f64::from(*s) * of(angle(n)))
                .sum::<f64>()
        };
        part(f64::cos).atan2(part(f64::sin))
    };
    // Ten whole cycles.
    let samples = 2400;
    let mut plain = sounding(SR, &sine(hz, open(0.0)));
    let mut driven = sounding(SR, &sine(hz, open(0.3)));
    render(&mut plain, samples);
    render(&mut driven, samples);
    let late = phase(&render(&mut plain, samples)) - phase(&render(&mut driven, samples));
    let late = late / (TAU * f64::from(hz)) * f64::from(SR);
    assert!(late.abs() < 0.01, "{late} samples");

    // Turned down, it lets go of the sound within 60 ms, and nothing of it is left.
    driven.set_patch(&sine(hz, open(0.0)));
    let (turning, still) = (render(&mut driven, 4800), render(&mut plain, 4800));
    // Drive makes the middle of the wave steeper.
    let steepest = TAU * f64::from(hz) / f64::from(SR) * 2.5;
    assert!(f64::from(largest_step(&turning)) < steepest);
    let settled = |sound: &[f32]| sound[2880..].to_vec();
    let left = largest_difference(&settled(&turning), &settled(&still));
    assert!(left < 1e-6, "{left}");
}

#[test]
fn drive_bends_the_wave_and_keeps_its_height() {
    let third = |drive| measured_harmonic(3, open(drive));
    assert!(third(0.0) < 1e-4, "clean without drive: {}", third(0.0));
    let mut before = third(0.0);
    for drive in [0.25, 0.5, 0.75, 1.0] {
        let now = third(drive);
        assert!(now > before + 0.005, "{drive}: {now} after {before}");
        before = now;
        let sound = render(&mut sounding(SR, &sine(100.0, open(drive))), 4800);
        assert!((0.9..1.15).contains(&peak(&sound)), "{}", peak(&sound));
    }
}

fn measured_harmonic(number: u8, patch: FilterPatch) -> f64 {
    let mut engine = sounding(SR, &sine(100.0, patch));
    render(&mut engine, 4800);
    level(&render(&mut engine, 24_000), 100.0 * f64::from(number), SR)
}

/// Renders in blocks of 16 samples, and before each sets the filter's frequency to what `hz`
/// gives for the share of the way.
fn swept(rate: f32, patch: &Patch, seconds: f32, hz: impl Fn(f32) -> f32) -> Vec<f32> {
    let blocks = (seconds * rate) as usize / 16;
    let mut patch = *patch;
    patch.filter.hz = hz(0.0);
    let mut engine = sounding(rate, &patch);
    render(&mut engine, (0.1 * rate) as usize);
    let mut sound = Vec::new();
    for block in 0..blocks {
        patch.filter.hz = hz(block as f32 / blocks as f32);
        engine.set_patch(&patch);
        sound.extend(render(&mut engine, 16));
    }
    sound
}

// Criterion 2.
#[test]
fn a_fast_sweep_at_full_resonance_and_drive_stays_whole() {
    // What goes in never goes above 1. Close to a square, it has 4 / π of the note in it, which
    // full resonance makes 10 times louder.
    const LOUDEST: f32 = 12.8;
    // The whole range in 50 ms, up and down again: with the knob, and with the envelope.
    let up_and_down = |way: f32| 20.0 * 1000f32.powf(1.0 - (2.0 * way - 1.0).abs());
    let swept_by_envelope = EnvParams {
        attack_s: 0.05,
        decay_s: 0.05,
        sustain: 0.0,
        release_s: 0.05,
    };
    for rate in [44_100.0, 48_000.0, 96_000.0, 192_000.0] {
        for (filter_type, steep) in shapes() {
            for note in [55.0, 440.0, 3000.0] {
                let still = FilterPatch {
                    resonance: 1.0,
                    drive: 1.0,
                    ..filter(filter_type, steep, 20.0)
                };
                let by_envelope = FilterPatch {
                    envelope: 1.0,
                    env: swept_by_envelope,
                    ..still
                };
                let length = (0.1 * rate) as usize;
                let sounds = [
                    swept(rate, &sine(note, still), 0.1, up_and_down),
                    render(&mut sounding(rate, &sine(note, by_envelope)), length),
                ];
                for sound in sounds {
                    let case = format!("{filter_type:?}, steep {steep}, {note} Hz at {rate}");
                    assert!(sound.iter().all(|s| s.is_finite()), "{case}");
                    assert!(peak(&sound) < LOUDEST, "{case}: {}", peak(&sound));
                }
            }
        }
    }
}

/// The low-pass filter's output can move no faster than its frequency allows, so a click would
/// stand out.
#[test]
fn a_fast_sweep_does_not_click() {
    let down = |way: f32| 20.0 * 1000f32.powf(1.0 - way);
    for rate in [44_100.0, 48_000.0, 96_000.0, 192_000.0] {
        for steep in [false, true] {
            let patch = sine(
                110.0,
                FilterPatch {
                    resonance: 1.0,
                    drive: 1.0,
                    ..filter(FilterType::Low, steep, 20.0)
                },
            );
            let sound = swept(rate, &patch, 0.05, down);
            let window = (0.002 * rate) as usize;
            for (n, part) in sound.windows(window).enumerate().step_by(window / 2) {
                // 5 ms late at most, as the knob glides.
                let late = (n as f32 / rate - 0.005).max(0.0) / 0.05;
                let fastest = 6.0 * std::f32::consts::TAU * down(late) / rate;
                let step = largest_step(part);
                assert!(step < fastest, "{rate}, {n}: {step}, not {fastest}");
            }
        }
    }
}

fn largest_difference(a: &[f32], b: &[f32]) -> f32 {
    let differences = a.iter().zip(b).map(|(a, b)| (a - b).abs());
    differences.fold(0.0, f32::max)
}

// Criterion 3.
#[test]
fn the_envelope_moves_the_filter_by_the_set_amount_both_ways() {
    for (base, envelope, sustain, expected) in [
        (20.0, 1.0, 1.0, 20.0 * 512.0),
        (100.0, 0.5, 1.0, 100.0 * 4.5f32.exp2()),
        (100.0, 0.5, 0.5, 100.0 * 2.25f32.exp2()),
        (1000.0, 0.0, 1.0, 1000.0),
        (12_000.0, -1.0, 1.0, 12_000.0 / 512.0),
        (8000.0, -0.5, 0.5, 8000.0 / 2.25f32.exp2()),
        // As far as the range goes.
        (1000.0, 1.0, 1.0, 20_000.0),
        (1000.0, -1.0, 1.0, 20.0),
    ] {
        let moved = FilterPatch {
            envelope,
            env: EnvParams { sustain, ..HELD },
            ..filter(FilterType::Low, false, base)
        };
        let still = filter(FilterType::Low, false, expected);
        // Close to the frequency the filter is at, where its place makes the most difference.
        let settled = |patch| render(&mut sounding(SR, &sine(expected, patch)), 48_000);
        let apart = largest_difference(&settled(moved)[43_200..], &settled(still)[43_200..]);
        assert!(apart < 1e-3, "{envelope} from {base} Hz: {apart}");
        let hz = moved.hz_at(sustain);
        assert!((hz / expected - 1.0).abs() < 1e-3, "{hz}, not {expected}");
    }
}

#[test]
fn the_envelope_opens_in_its_attack_and_closes_in_its_release() {
    // Far below the note, so the envelope alone lets it through.
    let patch = FilterPatch {
        envelope: 1.0,
        env: EnvParams {
            attack_s: 0.2,
            release_s: 0.2,
            ..HELD
        },
        ..filter(FilterType::Low, true, 20.0)
    };
    let mut patch = sine(1000.0, patch);
    // The operator sounds on while the filter closes.
    patch.ops[0].env.release_s = 20.0;
    let mut engine = sounding(SR, &patch);
    let mut parts = Vec::new();
    for _ in 0..5 {
        parts.push(peak(&render(&mut engine, 2400)));
    }
    assert!(parts[0] < 0.01, "still closed: {parts:?}");
    assert!(parts[..3].is_sorted(), "opens: {parts:?}");
    assert!(parts[4] > 0.9, "open: {parts:?}");
    engine.note_off(KEY);
    parts.clear();
    for _ in 0..5 {
        parts.push(peak(&render(&mut engine, 2400)));
    }
    assert!(parts.is_sorted_by(|a, b| a >= b), "closes: {parts:?}");
    assert!(parts[4] < 0.01, "closed: {parts:?}");
}

#[test]
fn a_note_starts_with_the_filter_where_an_attack_of_nothing_puts_it() {
    let mut open = filter(FilterType::Low, false, 20.0 * 512.0);
    let expected = render(&mut sounding(SR, &sine(440.0, open)), 4800);
    open.hz = 20.0;
    open.envelope = 1.0;
    let sound = render(&mut sounding(SR, &sine(440.0, open)), 4800);
    let apart = largest_difference(&sound, &expected);
    assert!(apart < 1e-3, "{apart}");
}

#[test]
fn the_envelope_goes_on_while_the_filter_is_off() {
    let on = FilterPatch {
        envelope: 0.6,
        env: EnvParams {
            attack_s: 0.05,
            decay_s: 0.4,
            sustain: 0.2,
            release_s: 0.3,
        },
        ..filter(FilterType::Low, false, 100.0)
    };
    let mut always_on = sounding(SR, &sine(440.0, on));
    let mut switched_on = sounding(SR, &sine(440.0, FilterPatch { on: false, ..on }));
    for engine in [&mut always_on, &mut switched_on] {
        render(engine, 9600);
        engine.set_patch(&sine(440.0, on));
        render(engine, 4800);
    }
    let (always_on, switched_on) = (render(&mut always_on, 480), render(&mut switched_on, 480));
    let apart = largest_difference(&always_on, &switched_on);
    assert!(apart < 1e-2, "{apart}");
}

// Criterion 4.
#[test]
fn switching_while_a_note_sounds_does_not_click() {
    let mut settings: Vec<FilterPatch> = shapes()
        .map(|(filter_type, steep)| FilterPatch {
            resonance: 0.5,
            drive: 0.5,
            ..filter(filter_type, steep, 700.0)
        })
        .collect();
    settings.push(FilterPatch {
        on: false,
        ..settings[0]
    });
    let name = |f: &FilterPatch| format!("{} {:?} {}", f.on, f.filter_type, f.steep);
    for from in &settings {
        for to in &settings {
            // At several places of the wave.
            for wait in [4800, 4827, 4854, 4881] {
                let mut engine = sounding(SR, &sine(440.0, *from));
                let before = render(&mut engine, wait);
                engine.set_patch(&sine(440.0, *to));
                let mut sound = vec![before[wait - 1]];
                sound.extend(render(&mut engine, 4800));
                let after = render(&mut engine, 1200);
                let steady = largest_step(&before[wait - 1200..]).max(largest_step(&after));
                let step = largest_step(&sound);
                assert!(
                    step < steady + 0.015,
                    "{} to {}: {step}, {steady} without a switch",
                    name(from),
                    name(to)
                );
            }
        }
    }
}

#[test]
fn a_filter_that_was_switched_off_leaves_nothing_behind() {
    let on = FilterPatch {
        resonance: 1.0,
        drive: 1.0,
        ..filter(FilterType::Low, true, 300.0)
    };
    let off = FilterPatch { on: false, ..on };
    let mut engine = sounding(SR, &sine(440.0, on));
    let mut plain = sounding(SR, &sine(440.0, off));
    render(&mut engine, 4800);
    render(&mut plain, 4800);
    engine.set_patch(&sine(440.0, off));
    render(&mut engine, 9600);
    render(&mut plain, 9600);
    assert_eq!(render(&mut engine, 480), render(&mut plain, 480));
}

/// Every setting far from its default, apart from the switch.
fn unusual() -> FilterPatch {
    FilterPatch {
        on: false,
        filter_type: FilterType::Notch,
        steep: true,
        ladder: 4,
        hz: 50.0,
        resonance: 1.0,
        drive: 1.0,
        envelope: -1.0,
        env: EnvParams {
            attack_s: 1.0,
            decay_s: 1.0,
            sustain: 0.1,
            release_s: 1.0,
        },
        // On without the filter, so not here.
        saturation: 0.0,
        saturation_curve: SaturationCurve::Fold,
        env_shape: EnvShape {
            initial: 0.8,
            peak: 0.3,
            end: 0.5,
            attack_curve: -1.0,
            decay_curve: 0.5,
            release_curve: -0.5,
            looping: Looping::Free,
            time_by_velocity: 1.0,
            time_by_key: -1.0,
        },
    }
}

// Criterion 7, beside the stored renders.
#[test]
fn a_filter_that_is_off_changes_no_sample() {
    assert!(!Patch::default().filter.on);
    let moving: Source = |_, offsets| {
        offsets.add(Target::FilterFrequency, 0.5);
        offsets.add(Target::Resonance, 0.5);
    };
    for number in 1..=NUM_ALGORITHMS as u8 {
        let mut plain = Patch {
            algorithm: number,
            ..Patch::default()
        };
        for op in &mut plain.ops {
            op.level = 0.7;
        }
        let with_filter = Patch {
            filter: unusual(),
            ..plain
        };
        for source in [None, Some(moving)] {
            let mut filtered = sounding(SR, &with_filter);
            filtered.set_source(source);
            assert_eq!(
                render(&mut filtered, 5000),
                render(&mut sounding(SR, &plain), 5000)
            );
        }
    }
}

/// However long the filter's envelope takes. By the first rules it ends at once, and by the new ones when the
/// filter has rung out, which takes longest with this one.
#[test]
fn a_voice_ends_when_its_operators_are_silent() {
    let ringing = FilterPatch {
        resonance: 1.0,
        env: EnvParams {
            release_s: 20.0,
            ..HELD
        },
        ..filter(FilterType::Low, true, 20.0)
    };
    for (rules, samples) in [(Rules::FIRST, 9600), (Rules::NEWEST, 96_000)] {
        let patch = Patch {
            rules,
            ..sine(440.0, ringing)
        };
        let mut engine = sounding(SR, &patch);
        render(&mut engine, 4800);
        engine.note_off(KEY);
        render(&mut engine, samples);
        assert_eq!(engine.active_voices(), 0, "{rules:?}");
        assert_eq!(peak(&render(&mut engine, 480)), 0.0);
    }
}

fn note_with(patch: &Patch, source: Option<Source>) -> Vec<f32> {
    let mut engine = sounding(SR, patch);
    engine.set_source(source);
    render(&mut engine, 9600)
}

#[test]
fn frequency_and_resonance_move_like_their_knobs() {
    let base = filter(FilterType::Low, true, 500.0);
    let higher: Source = |_, offsets| offsets.add(Target::FilterFrequency, 0.2);
    let sharper: Source = |_, offsets| offsets.add(Target::Resonance, 0.75);
    let far_below: Source = |_, offsets| offsets.add(Target::FilterFrequency, -9.0);
    for (source, turned) in [
        (higher, FilterPatch { hz: 1000.0, ..base }),
        (
            sharper,
            FilterPatch {
                resonance: 0.75,
                ..base
            },
        ),
        (far_below, FilterPatch { hz: 20.0, ..base }),
    ] {
        let moved = note_with(&sine(440.0, base), Some(source));
        let expected = note_with(&sine(440.0, turned), None);
        let apart = largest_difference(&moved, &expected);
        assert!(apart < 1e-3, "{apart}");
        assert_ne!(moved, note_with(&sine(440.0, base), None));
    }
}

#[test]
fn modulation_and_the_envelope_add_up_before_they_meet_the_limits() {
    let down: Source = |_, offsets| offsets.add(Target::FilterFrequency, -0.6);
    // 9 octaves up, to beyond the range, and 3 down again.
    let patch = FilterPatch {
        envelope: 1.0,
        ..filter(FilterType::Low, true, 100.0)
    };
    let moved = note_with(&sine(6400.0, patch), Some(down));
    let expected = note_with(&sine(6400.0, filter(FilterType::Low, true, 6400.0)), None);
    let apart = largest_difference(&moved, &expected);
    assert!(apart < 1e-3, "{apart}");
}

/// 1 and -1, 50 times a second.
fn square(moment: &Moment) -> f32 {
    if (moment.clock / 480).is_multiple_of(2) {
        1.0
    } else {
        -1.0
    }
}

#[test]
fn a_jump_of_a_source_is_no_jump_in_the_sound() {
    let frequency: Source = |moment, offsets| {
        // Two octaves, across the note.
        offsets.add(Target::FilterFrequency, 0.2 * square(moment));
    };
    let resonance: Source = |moment, offsets| {
        offsets.add(Target::Resonance, 0.3 * square(moment));
    };
    for (filter_type, steep) in shapes() {
        let patch = sine(110.0, filter(filter_type, steep, 110.0));
        for source in [frequency, resonance] {
            let step = largest_step(&note_with(&patch, Some(source)));
            // From one end to the other in 16 samples, as with every target.
            assert!(step < 2.0 / 16.0, "{filter_type:?}, {steep}: {step}");
        }
    }
}

#[test]
fn the_filter_moves_without_steps() {
    // Slow and even enough to leave no trace of itself high up.
    fn wave(moment: &Moment) -> f32 {
        0.4 * (std::f32::consts::TAU * 5.0 * moment.clock as f32 / SR).sin()
    }
    let frequency: Source = |moment, offsets| {
        offsets.add(Target::FilterFrequency, wave(moment));
    };
    let resonance: Source = |moment, offsets| {
        offsets.add(Target::Resonance, wave(moment));
    };
    for (filter_type, steep) in shapes() {
        let patch = FilterPatch {
            resonance: 0.5,
            ..filter(filter_type, steep, 200.0)
        };
        for source in [frequency, resonance] {
            let sound = note_with(&sine(110.0, patch), Some(source));
            // How often a voice looks at its sources, where steps would sound, and right beside it.
            let looks = f64::from(SR) / 16.0;
            let steps = level(&sound, looks, SR).max(level(&sound, looks + 110.0, SR));
            assert!(
                db(steps) < -120.0,
                "{filter_type:?}, {steep}: {}",
                db(steps)
            );
        }
    }
}

#[test]
fn a_silent_note_leaves_the_filter_silent() {
    // An operator at level 0 keeps the voice, and the filter runs down to nothing.
    let mut patch = sine(440.0, filter(FilterType::Low, true, 200.0));
    let mut engine = sounding(SR, &patch);
    render(&mut engine, 4800);
    patch.ops[0].level = 0.0;
    engine.set_patch(&patch);
    render(&mut engine, 48_000);
    assert_eq!(engine.active_voices(), 1);
    assert_eq!(peak(&render(&mut engine, 480)), 0.0);
}
