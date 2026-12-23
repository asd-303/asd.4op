//! The operators' waves: each shape measures as designed, no partial reaches half the sample
//! rate, a drawn wave is made of the partials it is given, and new levels do not click.

use asd4op_engine::env::EnvParams;
use asd4op_engine::operator::FIXED_HZ_MAX;
use asd4op_engine::wave::{MAX_PARTIALS, sine_levels, starting_levels};
use asd4op_engine::{Engine, Levels, OP_A, OP_B, Patch, Series, Shape, Tap, Target, Wave};
use std::f64::consts::PI;

const HELD: EnvParams = EnvParams {
    attack_s: 0.0,
    decay_s: 0.1,
    sustain: 1.0,
    release_s: 0.05,
};

/// Samples before a measurement, so that it starts on a steady sound.
const SETTLE: usize = 1024;

fn wave(shape: Shape) -> Wave {
    Wave {
        shape,
        ..Wave::default()
    }
}

/// Operator A alone, at a fixed frequency, playing a wave.
fn alone(wave: Wave, hz: f64) -> Patch {
    let mut patch = Patch::default();
    patch.ops[OP_B].level = 0.0;
    let a = &mut patch.ops[OP_A];
    a.fixed = true;
    a.fixed_hz = hz as f32;
    a.fixed_multi = 1.0;
    a.env = HELD;
    a.level = 1.0;
    a.wave = wave;
    patch
}

/// Operator A's own output while a note is held, after it has settled.
fn played(engine: &mut Engine, patch: &Patch, samples: usize) -> Vec<f32> {
    engine.set_patch(patch);
    engine.set_tap(Tap::Op(OP_A));
    engine.note_on(60, 1.0);
    let mut sound = vec![0.0; SETTLE];
    engine.render(&mut sound);
    sound.resize(samples, 0.0);
    engine.render(&mut sound);
    sound
}

fn render(patch: &Patch, rate: f32, samples: usize) -> Vec<f32> {
    played(&mut Engine::new(rate), patch, samples)
}

/// The amplitude in each bin of a sound whose length is a power of two, through a plain FFT.
fn spectrum(sound: &[f32]) -> Vec<f64> {
    let n = sound.len();
    assert!(n.is_power_of_two());
    let bits = n.trailing_zeros();
    let mut re = vec![0.0; n];
    let mut im = vec![0.0; n];
    for (i, sample) in sound.iter().enumerate() {
        re[i.reverse_bits() >> (usize::BITS - bits)] = f64::from(*sample);
    }
    let mut len = 2;
    while len <= n {
        let (step_re, step_im) = (
            (-2.0 * PI / len as f64).cos(),
            (-2.0 * PI / len as f64).sin(),
        );
        for start in (0..n).step_by(len) {
            let (mut w_re, mut w_im) = (1.0, 0.0);
            for k in 0..len / 2 {
                let (a, b) = (start + k, start + k + len / 2);
                let t_re = re[b] * w_re - im[b] * w_im;
                let t_im = re[b] * w_im + im[b] * w_re;
                (re[b], im[b]) = (re[a] - t_re, im[a] - t_im);
                re[a] += t_re;
                im[a] += t_im;
                (w_re, w_im) = (
                    w_re * step_re - w_im * step_im,
                    w_re * step_im + w_im * step_re,
                );
            }
        }
        len *= 2;
    }
    (0..=n / 2)
        .map(|k| 2.0 * re[k].hypot(im[k]) / n as f64)
        .collect()
}

fn db(ratio: f64) -> f64 {
    20.0 * ratio.max(1e-30).log10()
}

/// The amplitude of each partial, from the first.
type Amplitude = fn(usize) -> f64;
/// Whether a partial, from the first, is heard.
type Kept = fn(usize) -> bool;

const RATE: f32 = 48_000.0;
const LEN: usize = 8192;
/// 375 Hz: every partial falls on a bin of the spectrum, and the 63rd is the last below
/// half the sample rate.
const BIN: usize = 64;

/// The amplitude of each partial from the first, of operator A playing a wave at 375 Hz.
fn partials(patch: &Patch) -> Vec<f64> {
    let sound = render(patch, RATE, LEN);
    let bins = spectrum(&sound);
    (1..)
        .map(|n| n * BIN)
        .take_while(|bin| *bin < bins.len())
        .map(|bin| bins[bin])
        .collect()
}

fn hz() -> f64 {
    BIN as f64 * f64::from(RATE) / LEN as f64
}

/// Checks the partials against those wanted, within 0.5 dB; a partial that is not wanted has
/// to be 80 dB below the first.
fn assert_partials(name: &str, measured: &[f64], wanted: impl Fn(usize) -> f64) {
    let first = measured[0];
    for (place, amplitude) in measured.iter().enumerate() {
        let n = place + 1;
        let want = wanted(n);
        if want == 0.0 {
            let below = db(amplitude / first);
            assert!(below < -80.0, "{name}: partial {n} at {below:.1} dB");
        } else {
            let off = db(amplitude / want);
            assert!(off.abs() <= 0.5, "{name}: partial {n} off by {off:.2} dB");
        }
    }
}

#[test]
fn each_classic_shape_measures_as_its_series_up_to_the_count() {
    let series: [(Shape, Amplitude); 3] = [
        (Shape::Saw, |n| 2.0 / PI / n as f64),
        (Shape::Square, |n| {
            if n % 2 == 1 { 4.0 / PI / n as f64 } else { 0.0 }
        }),
        (Shape::Triangle, |n| {
            if n % 2 == 1 {
                8.0 / (PI * PI) / (n * n) as f64
            } else {
                0.0
            }
        }),
    ];
    for (shape, ideal) in series {
        for count in [1, 3, 20, 57] {
            let wave = Wave {
                harmonics: count,
                ..wave(shape)
            };
            let measured = partials(&alone(wave, hz()));
            let name = format!("{} with {count}", shape.name());
            assert_partials(&name, &measured, |n| {
                if n <= usize::from(count) {
                    ideal(n)
                } else {
                    0.0
                }
            });
        }
        // All of them: as many as stay below half the sample rate. Here that is 63, and the
        // last count up to it is 57.
        let measured = partials(&alone(wave(shape), hz()));
        assert_partials(shape.name(), &measured, |n| {
            if n <= 57 { ideal(n) } else { 0.0 }
        });
    }
    let sine = partials(&alone(wave(Shape::Sine), hz()));
    assert_partials("sine", &sine, |n| f64::from(u8::from(n == 1)));
}

#[test]
fn noise_is_even_across_the_spectrum() {
    let sound = render(&alone(wave(Shape::Noise), 100.0), RATE, 1 << 16);
    assert!(sound.iter().all(|s| s.abs() <= 1.0));
    let mean = sound.iter().map(|s| f64::from(*s)).sum::<f64>() / sound.len() as f64;
    assert!(mean.abs() < 0.01, "{mean}");
    let bins = spectrum(&sound);
    let power = |bins: &[f64]| bins.iter().map(|a| a * a).sum::<f64>() / bins.len() as f64;
    let quarter = bins.len() / 4;
    let quarters: Vec<f64> = bins[1..].chunks(quarter).take(4).map(power).collect();
    for q in &quarters {
        let off = 10.0 * (q / quarters[0]).log10();
        assert!(off.abs() < 0.5, "{quarters:?}");
    }
    // Two notes do not play the same noise.
    let mut engine = Engine::new(RATE);
    engine.set_patch(&alone(wave(Shape::Noise), 100.0));
    engine.set_tap(Tap::Op(OP_A));
    engine.note_on(60, 1.0);
    engine.note_on(61, 1.0);
    let mut both = vec![0.0; 4096];
    engine.render(&mut both);
    let single = render(&alone(wave(Shape::Noise), 100.0), RATE, 4096);
    let rms =
        |s: &[f32]| (s.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / s.len() as f64).sqrt();
    let ratio = rms(&both[SETTLE..]) / rms(&single[SETTLE..]);
    assert!((ratio - 2f64.sqrt()).abs() < 0.1, "{ratio}");
}

/// The strongest of the bins that partials of a wave at `bin` cannot reach, in decibels below
/// the first partial. The frequency is not quite in the middle of the bin, since operators take
/// it as an `f32`, so the sound is windowed and the bins next to each partial are left out.
fn strongest_outside_partials(sound: &[f32], bin: usize) -> f64 {
    // Four-term Blackman-Harris: its side lobes are 92 dB down, four bins out.
    const REACH: usize = 4;
    let len = sound.len() as f64;
    let windowed: Vec<f32> = sound
        .iter()
        .enumerate()
        .map(|(n, s)| {
            let x = 2.0 * PI * n as f64 / len;
            let w =
                0.35875 - 0.48829 * x.cos() + 0.14128 * (2.0 * x).cos() - 0.01168 * (3.0 * x).cos();
            (f64::from(*s) * w) as f32
        })
        .collect();
    let bins = spectrum(&windowed);
    let first = bins[bin];
    let off_partials = |k: usize| {
        let from_partial = (k % bin).min(bin - k % bin);
        from_partial > REACH
    };
    let outside = bins.iter().enumerate().filter(|(k, _)| off_partials(*k));
    let strongest = outside.fold(0.0f64, |m, (_, a)| m.max(*a));
    db(strongest / first)
}

/// A note's frequency moved to the middle of the nearest odd bin from the third, for a
/// spectrum of `len` at `rate`. The partials of a wave at an odd bin fall on its multiples,
/// and none that folds back from above half the sample rate can, as `len` is a power of two.
fn odd_bin(key: u8, rate: f32, len: usize) -> usize {
    let width = f64::from(rate) / len as f64;
    let bin = (f64::from(asd4op_engine::key_to_hz(key)) / width).round() as usize;
    (bin | 1).max(3)
}

fn len_at(rate: f32) -> usize {
    // About 3 Hz to a bin.
    ((rate / 3.0) as usize).next_power_of_two()
}

#[test]
fn no_partial_reaches_half_the_sample_rate_at_any_key() {
    for rate in [44_100.0, 48_000.0, 96_000.0, 192_000.0] {
        let len = len_at(rate);
        let mut engine = Engine::new(rate);
        // A drawn wave from the partials of a saw, all 64 of them.
        let saw = starting_levels(Shape::Saw);
        engine.drawn_waves().set_levels(OP_A, &saw);
        for key in 0..=127 {
            let bin = odd_bin(key, rate, len);
            let hz = bin as f64 * f64::from(rate) / len as f64;
            for shape in [Shape::Saw, Shape::Square, Shape::Drawn] {
                engine.reset();
                let sound = played(&mut engine, &alone(wave(shape), hz), len);
                let strongest = strongest_outside_partials(&sound, bin);
                assert!(
                    strongest < -80.0,
                    "{} at {key}, {rate}: {strongest:.1} dB",
                    shape.name()
                );
            }
        }
    }
}

#[test]
fn no_partial_reaches_half_the_sample_rate_when_the_pitch_is_moved() {
    // An octave up for all operators, and one down for A: the whole scale of both targets.
    let up: asd4op_engine::Source = |_, offsets| offsets.add(Target::Pitch, 1.0);
    let down: asd4op_engine::Source = |_, offsets| offsets.add(Target::PitchA, -1.0);
    for rate in [44_100.0, 96_000.0] {
        let len = len_at(rate);
        for key in (0..=127).step_by(5) {
            let bin = odd_bin(key, rate, len);
            // From the bin of the key, or an octave above it, to the other.
            for (source, from, to) in [(up, bin, 2 * bin), (down, 2 * bin, bin)] {
                let hz = from as f64 * f64::from(rate) / len as f64;
                // The first partial has to stay below half the sample rate, and an operator's
                // fixed frequency goes no higher than its limit.
                if 2 * bin >= len / 2 || hz > f64::from(FIXED_HZ_MAX) {
                    continue;
                }
                let mut engine = Engine::new(rate);
                engine.set_source(Some(source));
                let sound = played(&mut engine, &alone(wave(Shape::Saw), hz), len);
                let strongest = strongest_outside_partials(&sound, to);
                assert!(strongest < -80.0, "{key} at {rate}: {strongest:.1} dB");
            }
        }
    }
}

fn only(partial: usize) -> Levels {
    let mut levels = [0.0; MAX_PARTIALS];
    levels[partial - 1] = 1.0;
    levels
}

fn drawn(partials: u16, series: Series) -> Wave {
    Wave {
        shape: Shape::Drawn,
        partials,
        series,
        ..Wave::default()
    }
}

/// Operator A's drawn wave with levels.
fn drawn_partials(levels: &Levels, wave: Wave) -> Vec<f64> {
    let mut engine = Engine::new(RATE);
    engine.drawn_waves().set_levels(OP_A, levels);
    let sound = played(&mut engine, &alone(wave, hz()), LEN);
    let bins = spectrum(&sound);
    (1..)
        .map(|n| n * BIN)
        .take_while(|bin| *bin < bins.len())
        .map(|bin| bins[bin])
        .collect()
}

#[test]
fn a_drawn_wave_with_only_one_partial_is_a_sine_at_that_partial() {
    for partial in [1, 2, 3, 7, 16, 40, 57] {
        let measured = drawn_partials(&only(partial), drawn(64, Series::All));
        let wanted = |n: usize| f64::from(u8::from(n == partial));
        // Its own first partial is the one wanted.
        let first = measured[partial - 1];
        for (place, amplitude) in measured.iter().enumerate() {
            let n = place + 1;
            if wanted(n) == 1.0 {
                let off = db(*amplitude);
                assert!(off.abs() <= 0.5, "only {partial}: off by {off:.2} dB");
            } else {
                let below = db(amplitude / first);
                assert!(
                    below < -80.0,
                    "only {partial}: partial {n} at {below:.1} dB"
                );
            }
        }
    }
    // The 64th is above half the sample rate at 375 Hz: it is left out.
    let sound = {
        let mut engine = Engine::new(RATE);
        engine.drawn_waves().set_levels(OP_A, &only(64));
        played(&mut engine, &alone(drawn(64, Series::All), hz()), LEN)
    };
    assert!(sound.iter().all(|s| s.abs() < 1e-6));
}

#[test]
fn a_drawn_wave_has_the_levels_partials_and_series_it_is_given() {
    let saw = starting_levels(Shape::Saw);
    let level = |n: usize| f64::from(saw[n - 1]);
    let cases: [(u16, Series, Kept); 4] = [
        (64, Series::All, |n| n <= 57),
        (16, Series::All, |n| n <= 16),
        (32, Series::Odd, |n| n <= 32 && n % 2 == 1),
        (64, Series::Even, |n| n <= 57 && n % 2 == 0),
    ];
    for (count, series, kept) in cases {
        let measured = drawn_partials(&saw, drawn(count, series));
        // Each level is the amplitude of its partial, however loud they are together.
        let reference = if series == Series::Even { 2 } else { 1 };
        let strongest = measured[reference - 1];
        for (place, amplitude) in measured.iter().enumerate() {
            let n = place + 1;
            if kept(n) {
                let off = db(amplitude / level(n));
                assert!(
                    off.abs() <= 0.5,
                    "{count} {series:?}: partial {n} off by {off:.2} dB"
                );
            } else {
                let below = db(amplitude / strongest);
                assert!(
                    below < -80.0,
                    "{count} {series:?}: partial {n} at {below:.1} dB"
                );
            }
        }
    }
    // A sine stays as loud as an operator's sine.
    let sine = drawn_partials(&sine_levels(), drawn(64, Series::All));
    assert!(db(sine[0]).abs() < 0.05);
}

#[test]
fn new_levels_while_a_note_sounds_fade_in_without_a_click() {
    let rate = RATE;
    let hz = 200.0;
    let mut engine = Engine::new(rate);
    engine.drawn_waves().set_levels(OP_A, &only(1));
    let mut sound = played(&mut engine, &alone(drawn(64, Series::All), hz), 4096);
    // The steepest a sine of 400 Hz and amplitude 1 gets, and some room.
    let steepest_allowed = 1.05 * 2.0 * PI * 2.0 * hz / f64::from(rate);
    for partial in [2, 1, 3] {
        engine.drawn_waves().set_levels(OP_A, &only(partial));
        let mut next = vec![0.0; 1500];
        engine.render(&mut next);
        sound.extend(next);
    }
    let steepest = sound
        .windows(2)
        .map(|pair| f64::from((pair[1] - pair[0]).abs()))
        .fold(0.0, f64::max);
    let steepest_of_3 = 3.0 / 2.0 * steepest_allowed;
    assert!(steepest <= steepest_of_3, "{steepest} > {steepest_of_3}");
    // After the last fade it plays the third partial, at 600 Hz.
    let last = &sound[sound.len() - 512..];
    let crossings = last
        .windows(2)
        .filter(|p| p[0] < 0.0 && p[1] >= 0.0)
        .count();
    assert!((6..=7).contains(&crossings), "{crossings}");
}

#[test]
fn new_levels_while_nothing_sounds_are_there_at_once() {
    let mut engine = Engine::new(RATE);
    engine.drawn_waves().set_levels(OP_A, &only(3));
    let measured = {
        let sound = played(&mut engine, &alone(drawn(64, Series::All), hz()), LEN);
        spectrum(&sound)
    };
    assert!(db(measured[3 * BIN]).abs() < 0.5);

    // Also when the note that follows comes in the same block: it starts on the new levels, and
    // does not fade in from the levels before.
    let mut engine = Engine::new(RATE);
    engine.set_patch(&alone(drawn(64, Series::All), 200.0));
    engine.set_tap(Tap::Op(OP_A));
    engine.drawn_waves().set_levels(OP_A, &only(3));
    engine.note_on(60, 1.0);
    let mut first = vec![0.0; 960];
    engine.render(&mut first);
    let sine_at_600 = {
        let mut engine = Engine::new(RATE);
        engine.set_patch(&alone(wave(Shape::Sine), 600.0));
        engine.set_tap(Tap::Op(OP_A));
        engine.note_on(60, 1.0);
        let mut sound = vec![0.0; 960];
        engine.render(&mut sound);
        sound
    };
    let difference = first
        .iter()
        .zip(&sine_at_600)
        .fold(0.0f32, |m, (a, b)| m.max((a - b).abs()));
    assert!(difference < 1e-3, "{difference}");
}

#[test]
fn phase_modulation_moves_every_shape() {
    let modulated = |shape: Shape| {
        let mut patch = alone(wave(shape), 220.0);
        let b = &mut patch.ops[OP_B];
        b.level = 0.3;
        b.ratio = 2.0;
        b.env = HELD;
        render(&patch, RATE, 4096)
    };
    for shape in [Shape::Saw, Shape::Square, Shape::Triangle, Shape::Drawn] {
        let plain = render(&alone(wave(shape), 220.0), RATE, 4096);
        let moved = modulated(shape);
        let change = plain
            .iter()
            .zip(&moved)
            .fold(0.0f32, |m, (a, b)| m.max((a - b).abs()));
        assert!(change > 0.1, "{}: {change}", shape.name());
    }
    // A drawn sine is moved as an operator's sine is.
    let difference = modulated(Shape::Drawn)
        .iter()
        .zip(&modulated(Shape::Sine))
        .fold(0.0f32, |m, (a, b)| m.max((a - b).abs()));
    assert!(difference < 1e-3, "{difference}");
}

/// 17 cycles in [`LEN`]: every partial falls on a bin, and the tables are read between their
/// samples, which the measurement of a level has to include.
const BETWEEN_HZ: f64 = 17.0 * 48_000.0 / LEN as f64;

/// The amplitude of each of the first 64 partials of operator A's drawn wave at
/// [`BETWEEN_HZ`].
fn levels_heard(levels: &Levels, wave: Wave) -> Vec<f64> {
    let mut engine = Engine::new(RATE);
    engine.drawn_waves().set_levels(OP_A, levels);
    let sound = played(&mut engine, &alone(wave, BETWEEN_HZ), LEN);
    let bins = spectrum(&sound);
    (1..=MAX_PARTIALS).map(|n| bins[17 * n]).collect()
}

#[test]
fn each_level_is_the_amplitude_of_its_partial() {
    // Loud together, quiet and in between: none of them is turned down for the others.
    let full = [1.0; MAX_PARTIALS];
    let saw = starting_levels(Shape::Saw);
    let mixed: Levels = std::array::from_fn(|place| ((place * 37) % 101) as f32 / 100.0);
    for (name, levels) in [("full", full), ("saw", saw), ("mixed", mixed)] {
        for partials in [16, 32, 64] {
            for series in Series::ALL {
                let heard = levels_heard(&levels, drawn(partials, series));
                for (place, amplitude) in heard.iter().enumerate() {
                    let n = place + 1;
                    let level = f64::from(levels[place]);
                    let played = n <= usize::from(partials) && series.contains(n);
                    if played && level > 0.0 {
                        let off = db(amplitude / level);
                        assert!(
                            off.abs() <= 0.1,
                            "{name} {partials} {series:?}: partial {n} off by {off:.3} dB"
                        );
                    } else {
                        assert!(
                            *amplitude < 1e-4,
                            "{name} {partials} {series:?}: partial {n} at {amplitude}"
                        );
                    }
                }
            }
        }
    }
}
