//! The ladder: its slopes, the tone it makes by itself, what drive does to it, and that nothing moves it
//! to a click or away.

use asd4op_engine::env::EnvParams;
use asd4op_engine::{
    Engine, FilterPatch, FilterType, Moment, Patch, Shape, Source, Target, key_to_hz,
};
use std::f64::consts::{PI, TAU};

mod spectrum;

use spectrum::energy_off_partials;

const SR: f32 = 48_000.0;
const RATES: [f32; 5] = [44_100.0, 48_000.0, 88_200.0, 96_000.0, 192_000.0];
const KEY: u8 = 69;

/// The design in numbers: what goes in, how late the stages are, and the loop gain by the resonance.
const INTO: f64 = 1.98;
const LOSS_S: f64 = 2.15e-6;

/// It turns at 60 %, where the loop is about to sound by itself, and goes slowly there.
fn loop_gain(resonance: f64, hz: f64) -> f64 {
    let away = resonance - 0.6;
    let bend = if away < 0.0 {
        // 0.35 at 0,
        -(4.1 - 0.35 - 3.0 * 0.6) * (away / 0.6).powi(2)
    } else {
        // and 16 at 100 %.
        (16.0 - 4.1 - 3.0 * 0.4) * (away / 0.4).powi(3)
    };
    (4.1 + 3.0 * away + bend).min(86_000.0 / hz)
}

const HELD: EnvParams = EnvParams {
    attack_s: 0.0,
    decay_s: 0.0,
    sustain: 1.0,
    release_s: 0.05,
};

fn ladder(poles: u8, hz: f32, resonance: f32) -> FilterPatch {
    FilterPatch {
        on: true,
        ladder: poles,
        hz,
        resonance,
        env: HELD,
        ..FilterPatch::default()
    }
}

/// One wave of `hz` and this level, whatever key is played.
fn wave(shape: Shape, hz: f32, level: f32, filter: FilterPatch) -> Patch {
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
    patch.ops[0].wave.shape = shape;
    patch.ops[0].level = level;
    patch.ops[0].ratio = hz / key_to_hz(KEY);
    patch
}

fn sine(hz: f32, level: f32, filter: FilterPatch) -> Patch {
    wave(Shape::Sine, hz, level, filter)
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

fn largest_difference(a: &[f32], b: &[f32]) -> f32 {
    let differences = a.iter().zip(b).map(|(a, b)| (a - b).abs());
    differences.fold(0.0, f32::max)
}

fn power(sound: &[f32]) -> f64 {
    sound.iter().map(|s| f64::from(s * s)).sum::<f64>() / sound.len() as f64
}

fn db(gain: f64) -> f64 {
    20.0 * gain.log10()
}

/// A sine of `hz` in a sound: its height, and the angle it starts at as a sine.
fn part(sound: &[f32], hz: f64, rate: f32) -> (f64, f64) {
    let (mut re, mut im, mut all) = (0.0, 0.0, 0.0);
    for (n, sample) in sound.iter().enumerate() {
        let window = (PI * (n as f64 + 0.5) / sound.len() as f64).sin().powi(2);
        let angle = TAU * hz * n as f64 / f64::from(rate);
        re += window * f64::from(*sample) * angle.cos();
        im += window * f64::from(*sample) * angle.sin();
        all += window;
    }
    (2.0 * re.hypot(im) / all, re.atan2(im))
}

type Complex = (f64, f64);

fn times((a, b): Complex, (c, d): Complex) -> Complex {
    (a * c - b * d, a * d + b * c)
}

fn over((a, b): Complex, (c, d): Complex) -> Complex {
    let size = c * c + d * d;
    ((a * c + b * d) / size, (b * c - a * d) / size)
}

/// What four such stages in a loop make of a quiet sine, heard after some of them: G^poles / (1 + k G⁴).
/// They work at twice the rate, which squeezes the frequencies together towards its end.
fn designed(poles: u8, hz: f64, cutoff: f64, k: f64, rate: f64) -> Complex {
    let squeezed = |hz: f64| (PI * hz / (2.0 * rate)).tan();
    let lost = 4.0 * rate * LOSS_S * squeezed(cutoff);
    // So that a stage turns a sine at the cutoff by an eighth.
    let own = (1.0 - lost) / (1.0 + lost * lost);
    let integrator = (own * lost, -own * squeezed(cutoff) / squeezed(hz));
    let stage = over(integrator, (1.0 + integrator.0, integrator.1));
    let to_the = |count: u8| (0..count).fold((INTO, 0.0), |all, _| times(all, stage));
    let four = to_the(4);
    over(to_the(poles), (1.0 + k * four.0 / INTO, k * four.1 / INTO))
}

/// The one pole at the end of the way of a note, a high-pass at 14.65 Hz.
fn at_the_end(hz: f64, sound: Complex) -> Complex {
    over(sound, (1.0, -14.65 / hz))
}

/// How far a quiet sine goes in, so that the limit does nothing to it.
const QUIET: f32 = 1e-4;

#[test]
fn each_number_of_poles_has_the_slope_it_is_designed_for() {
    for (rate, cutoff) in [
        (44_100.0, 100.0f32),
        (48_000.0, 1000.0),
        (48_000.0, 6000.0),
        (96_000.0, 12_000.0),
        (192_000.0, 1000.0),
    ] {
        for poles in 1..=4 {
            for resonance in [0.0, 0.3, 0.45] {
                let k = loop_gain(resonance.into(), cutoff.into());
                for octave in [-2.0f32, -0.7, 0.0, 0.5, 1.6] {
                    let hz = cutoff * octave.exp2();
                    if hz > 0.45 * rate {
                        continue;
                    }
                    let patch = sine(hz, QUIET, ladder(poles, cutoff, resonance));
                    let mut engine = sounding(rate, &patch);
                    let samples = (60.0 / cutoff.min(hz) * rate) as usize;
                    render(&mut engine, samples);
                    let (height, _) = part(&render(&mut engine, samples), hz.into(), rate);
                    let measured = db(height / f64::from(QUIET));
                    let out = designed(poles, hz.into(), cutoff.into(), k, rate.into());
                    let (re, im) = at_the_end(hz.into(), out);
                    let expected = db(re.hypot(im));
                    assert!(
                        (measured - expected).abs() < 0.1,
                        "{poles} poles, {cutoff} Hz at {rate}, resonance {resonance}, at {hz} Hz: \
                         {measured:.2} dB, not {expected:.2}"
                    );
                }
            }
        }
    }
}

#[test]
fn the_response_for_the_screen_is_that_of_the_sound() {
    for poles in 1..=4 {
        for resonance in [0.0, 0.3, 0.45] {
            for cutoff in [200.0f32, 2000.0] {
                let patch = ladder(poles, cutoff, resonance);
                for octave in [-2.0f32, 0.0, 1.0, 2.0] {
                    let hz = cutoff * octave.exp2();
                    let k = loop_gain(resonance.into(), cutoff.into());
                    // At a rate that squeezes nothing.
                    let (re, im) = designed(poles, hz.into(), cutoff.into(), k, 1e6);
                    let off = db(patch.response(hz).into()) - db(re.hypot(im));
                    assert!(off.abs() < 0.1, "{poles}, {resonance}, {hz}: {off}");
                }
            }
        }
    }
}

/// A ladder of its own tone: what goes in is far below hearing, and only starts it.
fn whistling(cutoff: f32, resonance: f32) -> Patch {
    sine(cutoff, QUIET, ladder(4, cutoff, resonance))
}

/// The frequency of a tone, from the times at which it goes up through 0.
fn frequency(sound: &[f32], rate: f32) -> f64 {
    let ups: Vec<f64> = (1..sound.len())
        .filter(|n| sound[n - 1] <= 0.0 && sound[*n] > 0.0)
        .map(|n| {
            let (before, after) = (f64::from(sound[n - 1]), f64::from(sound[n]));
            (n - 1) as f64 + before / (before - after)
        })
        .collect();
    let (first, last) = (ups[0], ups[ups.len() - 1]);
    (ups.len() - 1) as f64 * f64::from(rate) / (last - first)
}

#[test]
fn it_sounds_by_itself_in_tune_until_it_stops() {
    for rate in RATES {
        for resonance in [0.7, 0.8, 0.9, 1.0f32] {
            for cutoff in [100.0f32, 220.0, 1000.0, 3000.0, 5000.0, 8000.0, 10_000.0] {
                let mut patch = whistling(cutoff, resonance);
                // Away from the tone, so that it does not pull it.
                patch.ops[0].ratio *= 0.31;
                let mut engine = sounding(rate, &patch);
                render(&mut engine, (rate + 200.0 / cutoff * rate) as usize);
                let sound = render(&mut engine, rate as usize / 2);
                // Four stages, each of which loses this at the cutoff, against the loop.
                let lost = TAU * f64::from(cutoff) * LOSS_S;
                let stage = (1.0 - lost) * 0.5f64.sqrt() / (1.0 + lost * lost).sqrt();
                let around = loop_gain(resonance.into(), cutoff.into()) * stage.powi(4);
                let case = format!("{cutoff} Hz at {rate}, resonance {resonance}: {around:.3}");
                if around > 1.05 {
                    assert!(peak(&sound) > 0.05, "{case}, silent");
                    let cents = 1200.0 * (frequency(&sound, rate) / f64::from(cutoff)).log2();
                    assert!(cents.abs() < 5.0, "{case}: {cents:.1} cents");
                } else if around < 0.95 {
                    assert!(peak(&sound) < 0.05, "{case}: {}", peak(&sound));
                }
            }
        }
    }
}

#[test]
fn it_stops_sounding_by_itself_high_up() {
    for rate in RATES {
        let sound = |cutoff| {
            let mut engine = sounding(rate, &whistling(cutoff, 1.0));
            render(&mut engine, (0.5 * rate) as usize);
            peak(&render(&mut engine, 4800))
        };
        assert!(sound(7000.0) > 0.1);
        assert!(sound(19_000.0) < 0.01, "{rate}: {}", sound(19_000.0));
    }
}

/// 1 and -1, for so many samples each.
fn square(moment: &Moment, samples: u64) -> f32 {
    if (moment.clock / samples).is_multiple_of(2) {
        1.0
    } else {
        -1.0
    }
}

#[test]
fn it_stays_whole_while_everything_jumps() {
    let jumping: Source = |moment, offsets| {
        offsets.add(Target::FilterFrequency, square(moment, 48));
        offsets.add(Target::Resonance, square(moment, 80));
        offsets.add(Target::LevelA, square(moment, 208));
        offsets.add(Target::Saturation, square(moment, 368));
    };
    for rate in RATES {
        for poles in 1..=4 {
            for (hz, note) in [(200.0, 55.0f32), (3000.0, 440.0), (20_000.0, 3000.0)] {
                let mut patch = wave(Shape::Saw, note, 0.5, ladder(poles, hz, 0.5));
                let mut engine = sounding(rate, &patch);
                engine.set_source(Some(jumping));
                for block in 0..200 {
                    patch.filter.drive = if block % 7 < 3 { 1.0 } else { 0.0 };
                    patch.filter.hz = if block % 5 < 2 { hz } else { 20.0 };
                    engine.set_patch(&patch);
                    let sound = render(&mut engine, 97);
                    // The limit holds the first stage, and the others follow it.
                    let highest = peak(&sound);
                    assert!(highest < 2.5, "{rate}, {poles}, {hz} Hz: {highest}");
                }
            }
        }
    }
}

/// Sines through a ladder that is wide open, whose limit bends them: what folds is no partial.
#[test]
fn the_limit_does_not_fold() {
    for rate in [44_100.0f32, 48_000.0] {
        let len = ((rate / 3.0) as usize).next_power_of_two();
        let width = rate / len as f32;
        // After the first stage nothing takes the top away again.
        for (poles, key, drive, highest) in [
            (1, 60, 0.0, -75.0),
            (1, 84, 0.0, -75.0),
            (1, 96, 0.0, -70.0),
            (1, 60, 0.75, -75.0),
            (1, 84, 0.75, -50.0),
            (1, 96, 0.75, -32.0),
            (4, 84, 0.75, -55.0),
            (4, 96, 0.75, -38.0),
        ] {
            let bin = (key_to_hz(key) / width).round() as usize | 1;
            let filter = FilterPatch {
                drive,
                ..ladder(poles, 20_000.0, 0.0)
            };
            let mut engine = sounding(rate, &sine(bin as f32 * width, 1.0, filter));
            render(&mut engine, len);
            let off = energy_off_partials(&render(&mut engine, len), bin);
            assert!(
                off <= highest,
                "{poles} poles, {key} at {rate}, by {drive}: {off:.1} dB"
            );
        }
    }
}

/// A saw as loud as an operator usually is, after it has come to rest.
fn saw(drive: f32, resonance: f32) -> Vec<f32> {
    let filter = FilterPatch {
        drive,
        ..ladder(4, 1000.0, resonance)
    };
    let mut engine = sounding(SR, &wave(Shape::Saw, 55.0, 0.67, filter));
    render(&mut engine, 24_000);
    render(&mut engine, 48_000)
}

/// A wave that is driven hard gets squarer. It is turned down for that by the cube root of what drive adds,
/// a little more than it gains at the end.
#[test]
fn drive_keeps_the_level() {
    let plain = power(&saw(0.0, 0.0));
    let mut before = f64::INFINITY;
    for (drive, most) in [(0.2, 2.0), (0.4, 2.0), (0.6, 2.0), (0.7, 2.0), (1.0, 4.5)] {
        let louder = 10.0 * (power(&saw(drive, 0.0)) / plain).log10();
        assert!(louder.abs() < most, "{drive}: {louder:.2} dB");
        assert!(louder < before + 0.5);
        before = louder;
    }
}

/// The loop takes from the bass, and the limit from the loop: by the lowest partial.
#[test]
fn resonance_thins_the_bass_and_drive_brings_it_back() {
    let bass = |drive, resonance| {
        let lowest = |resonance| part(&saw(drive, resonance), 55.0, SR).0;
        db(lowest(resonance) / lowest(0.0))
    };
    assert!(bass(0.0, 0.25) < -2.0);
    let thin = bass(0.0, 0.5);
    assert!(thin < bass(0.0, 0.25) - 1.0);
    let mut before = thin;
    for drive in [0.3, 0.6, 1.0] {
        let now = bass(drive, 0.5);
        assert!(now > before + 0.3, "{drive}: {now:.2} dB after {before:.2}");
        before = now;
    }
    assert!(before > -1.5, "{before:.2}");
}

#[test]
fn a_note_is_not_late() {
    for rate in RATES {
        let (hz, cutoff) = (200.0f32, 2000.0f32);
        let samples = (0.1 * rate) as usize;
        let mut plain = sounding(rate, &sine(hz, QUIET, FilterPatch::default()));
        let mut through = sounding(rate, &sine(hz, QUIET, ladder(4, cutoff, 0.3)));
        render(&mut plain, samples);
        render(&mut through, samples);
        let phase = |engine: &mut Engine| part(&render(engine, samples), hz.into(), rate).1;
        let k = loop_gain(0.3f32.into(), cutoff.into());
        let out = designed(4, hz.into(), cutoff.into(), k, rate.into());
        let (re, im) = at_the_end(hz.into(), out);
        let late = phase(&mut plain) + im.atan2(re) - phase(&mut through);
        let late = late / (TAU * f64::from(hz)) * f64::from(rate);
        assert!(late.abs() < 0.02, "{rate}: {late} samples");
    }
}

/// All that moves the other filters moves this one: each by a knob, and as if the knob were turned.
#[test]
fn all_that_moves_a_filter_moves_it() {
    let base = ladder(4, 500.0, 0.3);
    let up: Source = |_, offsets| offsets.add(Target::FilterFrequency, 0.2);
    let sharper: Source = |_, offsets| offsets.add(Target::Resonance, 0.4);
    let far_down: Source = |_, offsets| offsets.add(Target::FilterFrequency, -9.0);
    let play = |filter, source| {
        let mut engine = Engine::new(SR);
        engine.set_patch(&wave(Shape::Saw, 110.0, 0.5, filter));
        engine.set_source(source);
        engine.note_on(KEY, 1.0);
        render(&mut engine, 9600)
    };
    let by_envelope = FilterPatch {
        envelope: 1.0 / 9.0,
        ..base
    };
    for (filter, source, turned) in [
        (base, Some(up), FilterPatch { hz: 1000.0, ..base }),
        (
            base,
            Some(sharper),
            FilterPatch {
                resonance: 0.7,
                ..base
            },
        ),
        (base, Some(far_down), FilterPatch { hz: 20.0, ..base }),
        (by_envelope, None, FilterPatch { hz: 1000.0, ..base }),
    ] {
        let (moved, expected) = (play(filter, source), play(turned, None));
        let apart = largest_difference(&moved, &expected);
        assert!(apart < 1e-3, "{turned:?}: {apart}");
        assert!(largest_difference(&moved, &play(base, None)) > 0.05);
    }
}

#[test]
fn another_kind_of_filter_or_none_comes_without_a_click() {
    let kinds = [
        ladder(1, 700.0, 0.5),
        ladder(4, 700.0, 0.5),
        ladder(4, 700.0, 0.9),
        FilterPatch {
            drive: 0.7,
            ..ladder(2, 700.0, 0.5)
        },
        FilterPatch {
            drive: 0.5,
            ..ladder(0, 700.0, 0.5)
        },
        FilterPatch {
            filter_type: FilterType::High,
            ..ladder(0, 700.0, 0.5)
        },
        FilterPatch {
            on: false,
            ..ladder(4, 700.0, 0.5)
        },
        FilterPatch {
            on: false,
            saturation: 0.7,
            ..ladder(0, 700.0, 0.5)
        },
    ];
    for (n, from) in kinds.iter().enumerate() {
        for (m, to) in kinds.iter().enumerate() {
            for wait in [4800, 4827, 4854, 4881] {
                let mut engine = sounding(SR, &sine(440.0, 0.7, *from));
                let before = render(&mut engine, wait);
                engine.set_patch(&sine(440.0, 0.7, *to));
                let mut sound = vec![before[wait - 1]];
                sound.extend(render(&mut engine, 9600));
                let after = render(&mut engine, 1200);
                let steady = largest_step(&before[wait - 1200..]).max(largest_step(&after));
                let step = largest_step(&sound);
                // On the way the wave may be higher than before and after. A cut would be as far as it is high.
                assert!(
                    step < 1.6 * steady + 0.01,
                    "{n} to {m}: {step}, not {steady}"
                );
            }
        }
    }
}

#[test]
fn once_it_is_off_nothing_of_it_is_left() {
    let off = FilterPatch {
        on: false,
        ..ladder(4, 300.0, 1.0)
    };
    // One that was switched on while it sounded, as one that starts with it runs ahead.
    let mut engine = sounding(SR, &sine(440.0, 0.7, off));
    let mut plain = sounding(SR, &sine(440.0, 0.7, off));
    render(&mut engine, 4800);
    engine.set_patch(&sine(440.0, 0.7, ladder(4, 300.0, 1.0)));
    render(&mut engine, 4800);
    engine.set_patch(&sine(440.0, 0.7, off));
    render(&mut engine, 9600);
    render(&mut plain, 19_200);
    assert_eq!(render(&mut engine, 480), render(&mut plain, 480));
}

#[test]
fn a_silent_ladder_is_silent() {
    let mut patch = sine(440.0, 0.7, ladder(4, 200.0, 0.3));
    let mut engine = sounding(SR, &patch);
    render(&mut engine, 4800);
    patch.ops[0].level = 0.0;
    engine.set_patch(&patch);
    render(&mut engine, 96_000);
    assert_eq!(engine.active_voices(), 1);
    assert_eq!(peak(&render(&mut engine, 480)), 0.0);
}

/// A quiet sine beside the tone that the ladder makes by itself, against the response for the screen. That
/// has its peak at the tone.
#[test]
fn the_response_holds_beside_a_tone_of_its_own() {
    const CUTOFF: f32 = 957.0;
    const LEVEL: f32 = 0.003;
    for resonance in [0.7, 0.8, 1.0] {
        for poles in [1, 4] {
            let filter = ladder(poles, CUTOFF, resonance);
            for hz in [101.0, 401.0, 757.0, 857.0, 911.0, 1009.0, 1163.0, 1607.0] {
                let mut engine = sounding(SR, &sine(hz, LEVEL, filter));
                render(&mut engine, 48_000);
                let (height, _) = part(&render(&mut engine, 48_000), hz.into(), SR);
                let measured = db(height / f64::from(LEVEL));
                let (re, im) = at_the_end(hz.into(), (filter.response(hz).into(), 0.0));
                let expected = db(re.hypot(im));
                assert!(
                    (measured - expected).abs() < 0.35,
                    "{poles} poles, resonance {resonance}, {hz} Hz: {measured:.2} dB, not {expected:.2}"
                );
            }
            assert!(filter.response(CUTOFF) > 1000.0);
        }
    }
}
