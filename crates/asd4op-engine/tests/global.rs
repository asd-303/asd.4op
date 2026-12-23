//! What shapes the whole sound: spread, tone, transpose, pan, the shaper and the number of
//! voices, and the two channels they come out of.

use asd4op_engine::env::EnvParams;
use asd4op_engine::{
    DEFAULT_VOICES, Engine, Global, MAX_VOICES, OP_A, OP_B, Patch, SHAPER_DELAY, Shaper,
    ShaperCurve,
};

const SR: f32 = 48_000.0;

/// A held sine of operator A alone, at full gain.
fn sine() -> Patch {
    let mut patch = Patch::default();
    patch.ops[OP_B].level = 0.0;
    patch.ops[OP_A].env = EnvParams {
        attack_s: 0.0,
        decay_s: 0.1,
        sustain: 1.0,
        release_s: 0.05,
    };
    patch.gain = 1.0;
    patch
}

/// B modulates A hard, so there is a lot above a few kHz.
fn bright() -> Patch {
    let mut patch = sine();
    patch.ops[OP_B].level = 0.6;
    patch.ops[OP_B].ratio = 1.0;
    patch.ops[OP_B].env = patch.ops[OP_A].env;
    patch.gain = 0.5;
    patch
}

fn with(patch: Patch, global: Global) -> Patch {
    Patch { global, ..patch }
}

fn engine(patch: &Patch) -> Engine {
    let mut engine = Engine::new(SR);
    engine.set_patch(patch);
    engine
}

fn stereo(engine: &mut Engine, len: usize) -> (Vec<f32>, Vec<f32>) {
    let (mut left, mut right) = (vec![0.0; len], vec![0.0; len]);
    engine.render_stereo(&mut left, &mut right);
    (left, right)
}

fn mono(engine: &mut Engine, len: usize) -> Vec<f32> {
    let mut out = vec![0.0; len];
    engine.render(&mut out);
    out
}

/// One second of a key, after a short settling time, on both channels.
fn played(patch: &Patch, key: u8) -> (Vec<f32>, Vec<f32>) {
    let mut engine = engine(patch);
    engine.note_on(key, 1.0);
    stereo(&mut engine, 480);
    stereo(&mut engine, SR as usize)
}

fn zero_crossings(x: &[f32]) -> usize {
    x.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count()
}

fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |m, s| m.max(s.abs()))
}

fn energy(x: &[f32]) -> f64 {
    x.iter().map(|s| f64::from(*s).powi(2)).sum()
}

/// How strong one frequency is in a signal, as the amplitude of its sine.
fn amplitude_at(x: &[f32], hz: f64) -> f64 {
    let step = std::f64::consts::TAU * hz / f64::from(SR);
    let (mut re, mut im) = (0.0, 0.0);
    for (n, s) in x.iter().enumerate() {
        let angle = step * n as f64;
        re += f64::from(*s) * angle.cos();
        im += f64::from(*s) * angle.sin();
    }
    2.0 * (re * re + im * im).sqrt() / x.len() as f64
}

/// The power of each frequency, through a Hann window. `x.len()` must be a power of two.
fn spectrum(x: &[f32]) -> Vec<f64> {
    let n = x.len();
    assert!(n.is_power_of_two());
    let window = |i: usize| 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n as f64).cos();
    let mut re: Vec<f64> = x
        .iter()
        .enumerate()
        .map(|(i, s)| f64::from(*s) * window(i))
        .collect();
    let mut im = vec![0.0; n];
    // In place, radix two.
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let angle = -std::f64::consts::TAU / len as f64;
        for start in (0..n).step_by(len) {
            for k in 0..len / 2 {
                let (wr, wi) = ((angle * k as f64).cos(), (angle * k as f64).sin());
                let (a, b) = (start + k, start + k + len / 2);
                let (br, bi) = (re[b] * wr - im[b] * wi, re[b] * wi + im[b] * wr);
                re[b] = re[a] - br;
                im[b] = im[a] - bi;
                re[a] += br;
                im[a] += bi;
            }
        }
        len *= 2;
    }
    (0..n / 2).map(|k| re[k] * re[k] + im[k] * im[k]).collect()
}

/// The share of the power above a frequency, in decibels.
fn share_above_db(x: &[f32], hz: f64) -> f64 {
    let power = spectrum(x);
    let first = (hz / f64::from(SR) * x.len() as f64) as usize;
    let above: f64 = power[first..].iter().sum();
    10.0 * (above / power.iter().sum::<f64>()).log10()
}

const FFT_LEN: usize = 16_384;

#[test]
fn with_everything_at_its_default_both_channels_are_the_samples_of_before() {
    let mut patch = Patch::default();
    patch.ops[OP_B].feedback = 0.3;
    let mut one = engine(&patch);
    let mut two = engine(&patch);
    for key in [48, 55, 64] {
        one.note_on(key, 0.8);
        two.note_on(key, 0.8);
    }
    for len in [1, 64, 300, 4800] {
        let before = mono(&mut one, len);
        let (left, right) = stereo(&mut two, len);
        assert_eq!(left, before);
        assert_eq!(right, before);
    }
    assert_eq!(Patch::default().global, Global::default());
}

// Criterion 1.
#[test]
fn spread_plays_two_detuned_voices_one_on_each_side() {
    let spread = with(
        sine(),
        Global {
            spread: 1.0,
            ..Global::default()
        },
    );
    let (left, right) = played(&spread, 69);
    let (low, high) = (zero_crossings(&left), zero_crossings(&right));
    assert!((430..=436).contains(&low), "left {low} Hz");
    assert!((444..=450).contains(&high), "right {high} Hz");
    // Each alone, and as loud as one voice in the middle.
    let (centre, _) = played(&sine(), 69);
    for side in [&left, &right] {
        assert!((peak(side) / peak(&centre) - 1.0).abs() < 0.01);
    }
    // What is measured of the other voice is only what spills over from this one.
    assert!(amplitude_at(&left, 446.4) < 0.05 && amplitude_at(&right, 433.7) < 0.05);

    // Halfway, each side has both voices, the nearer one louder.
    let half = with(
        sine(),
        Global {
            spread: 0.5,
            ..Global::default()
        },
    );
    let (left, right) = played(&half, 69);
    let (near, far) = (amplitude_at(&left, 436.8), amplitude_at(&left, 443.2));
    assert!(
        near > 0.6 && far > 0.15 && near > 2.0 * far,
        "{near}, {far}"
    );
    let (near, far) = (amplitude_at(&right, 443.2), amplitude_at(&right, 436.8));
    assert!(
        near > 0.6 && far > 0.15 && near > 2.0 * far,
        "{near}, {far}"
    );
}

#[test]
fn spread_turned_up_while_a_note_sounds_does_not_jump() {
    let mut engine = engine(&sine());
    engine.note_on(60, 1.0);
    let (mut left, _) = stereo(&mut engine, 4800);
    engine.set_patch(&with(
        sine(),
        Global {
            spread: 0.3,
            ..Global::default()
        },
    ));
    let (after, right) = stereo(&mut engine, 4800);
    left.extend(after);
    let steepest = |x: &[f32]| x.windows(2).fold(0.0f32, |m, w| m.max((w[1] - w[0]).abs()));
    // The steepest a sine of key 60 at this height gets, with a little room.
    let sine_step = std::f32::consts::TAU * 261.6 / SR * 1.05;
    assert!(steepest(&left) < sine_step, "{}", steepest(&left));
    assert!(energy(&right) > 0.0);
}

// Criterion 2.
#[test]
fn tone_moves_the_highs_both_ways() {
    let measured = |tone: f32| {
        let patch = with(
            bright(),
            Global {
                tone,
                ..Global::default()
            },
        );
        let mut engine = engine(&patch);
        engine.note_on(48, 1.0);
        mono(&mut engine, 2400);
        share_above_db(&mono(&mut engine, FFT_LEN), 4000.0)
    };
    let (dark, plain, light) = (measured(-1.0), measured(0.0), measured(1.0));
    assert!(dark < plain - 3.0, "{dark:.1} dB, not below {plain:.1} dB");
    assert!(
        light > plain + 3.0,
        "{light:.1} dB, not above {plain:.1} dB"
    );
    // Gently: a little either way is a little.
    let (less, more) = (measured(-0.2), measured(0.2));
    assert!(less < plain && plain < more);
    assert!(plain - less < 3.0 && more - plain < 3.0);
}

#[test]
fn tone_at_0_leaves_every_sample_as_it_was() {
    let moved = with(
        bright(),
        Global {
            tone: 0.8,
            ..Global::default()
        },
    );
    let mut untouched = engine(&bright());
    let mut turned = engine(&bright());
    untouched.note_on(48, 1.0);
    turned.note_on(48, 1.0);
    // Turned up for a while and back: after the block it moves back in, nothing is left of it.
    mono(&mut untouched, 1000);
    mono(&mut turned, 500);
    turned.set_patch(&moved);
    mono(&mut turned, 500);
    turned.set_patch(&bright());
    assert_ne!(mono(&mut untouched, 256), mono(&mut turned, 256));
    assert_eq!(mono(&mut untouched, 4800), mono(&mut turned, 4800));
}

// Criterion 3.
#[test]
fn transpose_moves_every_note_by_semitones() {
    for (transpose, hz) in [(12.0, 880), (-12.0, 220), (7.0, 659), (0.0, 440)] {
        let patch = with(
            sine(),
            Global {
                transpose,
                ..Global::default()
            },
        );
        let (left, right) = played(&patch, 69);
        let measured = zero_crossings(&left);
        assert!(measured.abs_diff(hz) <= 1, "{transpose}: {measured} Hz");
        assert_eq!(left, right);
    }
}

#[test]
fn pan_moves_the_sound_to_one_side() {
    let (centre, _) = played(&sine(), 60);
    let panned = |pan: f32| {
        played(
            &with(
                sine(),
                Global {
                    pan,
                    ..Global::default()
                },
            ),
            60,
        )
    };
    let (left, right) = panned(-1.0);
    assert_eq!(left, centre);
    assert_eq!(peak(&right), 0.0);
    let (left, right) = panned(1.0);
    assert_eq!(peak(&left), 0.0);
    assert_eq!(right, centre);
    let (left, right) = panned(0.5);
    assert_eq!(right, centre);
    assert!((peak(&left) / peak(&right) - 0.5).abs() < 1e-3);
}

#[test]
fn pan_by_key_puts_high_keys_to_one_side_and_low_ones_to_the_other() {
    let patch = |key_pan: f32| {
        with(
            sine(),
            Global {
                key_pan,
                ..Global::default()
            },
        )
    };
    let balance = |patch: &Patch, key: u8| {
        let (left, right) = played(patch, key);
        (peak(&right) - peak(&left)) / (peak(&right) + peak(&left))
    };
    let right = patch(1.0);
    assert!(balance(&right, 108) > 0.3, "{}", balance(&right, 108));
    assert!(balance(&right, 24) < -0.3);
    assert!(
        balance(&right, 60).abs() < 1e-6,
        "middle C stays in the middle"
    );
    assert!(balance(&right, 84) < balance(&right, 108));
    let left = patch(-1.0);
    assert!(balance(&left, 108) < -0.3);
    assert!(balance(&patch(0.0), 108).abs() < 1e-6);
}

#[test]
fn random_pan_gives_each_note_a_place_of_its_own() {
    let balances = |random_pan: f32| {
        let patch = with(
            sine(),
            Global {
                random_pan,
                ..Global::default()
            },
        );
        let mut engine = engine(&patch);
        let mut balances = Vec::new();
        for _ in 0..12 {
            engine.note_on(60, 1.0);
            let (left, right) = stereo(&mut engine, 2400);
            balances.push((peak(&right) - peak(&left)) / (peak(&right) + peak(&left)));
            engine.note_off(60);
            stereo(&mut engine, 4800);
        }
        balances
    };
    let random = balances(1.0);
    assert!(random.iter().any(|b| *b > 0.2), "{random:?}");
    assert!(random.iter().any(|b| *b < -0.2), "{random:?}");
    assert!(
        random.windows(2).all(|pair| pair[0] != pair[1]),
        "{random:?}"
    );
    // The same every time, so a song renders the same twice.
    assert_eq!(balances(1.0), random);
    assert!(balances(0.0).iter().all(|b| b.abs() < 1e-6));
}

fn shaped(curve: ShaperCurve, drive: f32, mix: f32) -> Patch {
    with(
        sine(),
        Global {
            shaper: Shaper {
                on: true,
                curve,
                drive,
                mix,
            },
            ..Global::default()
        },
    )
}

// Criterion 4.
#[test]
fn each_curve_shapes_the_way_it_says() {
    let (plain, _) = played(&sine(), 57);
    let plain_crossings = zero_crossings(&plain);
    let (hard, _) = played(&shaped(ShaperCurve::Hard, 1.0, 1.0), 57);
    // Cut flat at full height: most samples are at the top or the bottom. Keeping the band
    // makes the edges ring a little above it.
    const RING: f32 = 1.12;
    let flat = hard.iter().filter(|s| s.abs() > 0.97).count();
    assert!(peak(&hard) <= RING && flat > hard.len() * 3 / 4, "{flat}");
    assert_eq!(zero_crossings(&hard), plain_crossings);

    let (soft, _) = played(&shaped(ShaperCurve::Soft, 1.0, 1.0), 57);
    assert!(peak(&soft) <= RING && peak(&soft) > 0.95);
    assert_eq!(zero_crossings(&soft), plain_crossings);
    // Rounder than cut flat.
    assert!(share_above_db(&soft[..FFT_LEN], 2000.0) < share_above_db(&hard[..FFT_LEN], 2000.0));

    let (fold, _) = played(&shaped(ShaperCurve::Fold, 1.0, 1.0), 57);
    assert!(peak(&fold) <= RING);
    assert!(
        zero_crossings(&fold) > 5 * plain_crossings,
        "{}",
        zero_crossings(&fold)
    );

    // At no drive a quiet sound goes through about as it was.
    let mut quiet = shaped(ShaperCurve::Soft, 0.0, 1.0);
    quiet.gain = 0.1;
    let (through, _) = played(&quiet, 57);
    let (reference, _) = played(
        &Patch {
            gain: 0.1,
            ..sine()
        },
        57,
    );
    assert!((peak(&through) / peak(&reference) - 1.0).abs() < 0.01);
}

#[test]
fn more_drive_is_more_distortion() {
    for curve in ShaperCurve::ALL {
        let highs = [0.0, 0.3, 0.6, 1.0].map(|drive| {
            let (left, _) = played(&shaped(curve, drive, 1.0), 45);
            share_above_db(&left[..FFT_LEN], 1000.0)
        });
        assert!(
            highs.windows(2).all(|pair| pair[0] < pair[1]),
            "{curve:?}: {highs:?}"
        );
    }
}

#[test]
fn dry_wet_blends_the_shaped_sound_with_the_plain_one() {
    let (plain, _) = played(&sine(), 57);
    for curve in ShaperCurve::ALL {
        let (dry, _) = played(&shaped(curve, 0.8, 0.0), 57);
        // As late as the shaped sound, which the way to twice the sample rate and back makes.
        let late = plain.len() - SHAPER_DELAY;
        assert_eq!(dry[SHAPER_DELAY..], plain[..late], "{curve:?}");
        let (wet, _) = played(&shaped(curve, 0.8, 1.0), 57);
        let (half, _) = played(&shaped(curve, 0.8, 0.5), 57);
        for ((h, d), w) in half.iter().zip(&dry).zip(&wet) {
            assert!((h - 0.5 * (d + w)).abs() < 1e-5, "{curve:?}");
        }
    }
}

#[test]
fn a_shaper_that_is_off_changes_nothing() {
    let (plain, _) = played(&sine(), 57);
    let mut off = shaped(ShaperCurve::Fold, 1.0, 1.0);
    off.global.shaper.on = false;
    assert_eq!(played(&off, 57).0, plain);
}

/// The power below 16 kHz that is not at a harmonic of a key, nor next to one, in decibels
/// below all of it. What the window spills puts a plain sine at about -60 dB.
fn inharmonic_db(x: &[f32], hz: f64) -> f64 {
    let power = spectrum(x);
    let bin = f64::from(SR) / x.len() as f64;
    let near_harmonic = |k: usize| {
        let place = k as f64 * bin / hz;
        (place - place.round()).abs() * hz < 6.0 * bin
    };
    let heard = (16_000.0 / bin) as usize;
    let inharmonic: f64 = (1..heard)
        .filter(|k| !near_harmonic(*k))
        .map(|k| power[k])
        .sum();
    10.0 * (inharmonic / power.iter().sum::<f64>()).log10()
}

#[test]
fn full_drive_makes_no_burst_of_aliasing() {
    // Up to E7, whose harmonics go far above what the sample rate holds.
    for (key, hz) in [(69, 440.0), (95, 1975.53), (100, 2637.02)] {
        for curve in ShaperCurve::ALL {
            let (left, _) = played(&shaped(curve, 1.0, 1.0), key);
            let inharmonic = inharmonic_db(&left[..FFT_LEN], hz);
            assert!(inharmonic < -45.0, "{key}, {curve:?}: {inharmonic:.1} dB");
        }
    }
    // The same curves bent the plain way, a sample at a time, are full of it.
    let (plain, _) = played(&sine(), 95);
    for curve in [ShaperCurve::Hard, ShaperCurve::Fold] {
        let gain = shaped(curve, 1.0, 1.0).global.shaper.gain();
        let bent: Vec<f32> = plain[..FFT_LEN]
            .iter()
            .map(|s| curve.shape(f64::from(s * gain)) as f32)
            .collect();
        let inharmonic = inharmonic_db(&bent, 1975.53);
        assert!(inharmonic > -30.0, "{curve:?}: {inharmonic:.1} dB");
    }
}

// Criterion 5.
#[test]
fn voices_limit_how_many_notes_sound() {
    for voices in [1, 4, DEFAULT_VOICES as u8, MAX_VOICES as u8] {
        let patch = with(
            sine(),
            Global {
                voices,
                ..Global::default()
            },
        );
        let mut engine = engine(&patch);
        for key in 30..30 + voices + 3 {
            engine.note_on(key, 1.0);
            mono(&mut engine, 32);
        }
        mono(&mut engine, 4800);
        assert_eq!(engine.active_voices(), usize::from(voices), "{voices}");
    }
    // Spread does not count twice.
    let patch = with(
        sine(),
        Global {
            voices: 2,
            spread: 1.0,
            ..Global::default()
        },
    );
    let mut engine = engine(&patch);
    for key in [60, 64] {
        engine.note_on(key, 1.0);
    }
    stereo(&mut engine, 4800);
    assert_eq!(engine.active_voices(), 2);
}

#[test]
fn a_stolen_voice_fades_out_without_a_click() {
    let mut patch = with(
        sine(),
        Global {
            voices: 1,
            ..Global::default()
        },
    );
    patch.ops[OP_A].env.attack_s = 0.005;
    let mut engine = engine(&patch);
    engine.note_on(69, 1.0);
    let mut out = mono(&mut engine, 4801);
    engine.note_on(64, 1.0);
    out.extend(mono(&mut engine, 4800));
    let steepest = out
        .windows(2)
        .fold(0.0f32, |m, w| m.max((w[1] - w[0]).abs()));
    // Never steeper than the sine of A4 at full height, with a little room.
    let sine_step = std::f32::consts::TAU * 440.0 / SR * 1.05;
    assert!(steepest < sine_step, "{steepest}, not below {sine_step}");
    // And the stolen note is gone soon.
    assert_eq!(engine.active_voices(), 1);
}

#[test]
fn many_steals_at_once_stay_finite_and_bounded() {
    let patch = with(
        bright(),
        Global {
            voices: MAX_VOICES as u8,
            spread: 1.0,
            ..Global::default()
        },
    );
    let mut engine = engine(&patch);
    for round in 0..8u8 {
        for key in 0..MAX_VOICES as u8 {
            engine.note_on(20 + (key * 3 + round) % 90, 1.0);
        }
        let (left, right) = stereo(&mut engine, 64);
        assert!(left.iter().chain(&right).all(|s| s.is_finite()));
    }
    // Once the notes that gave way have faded out.
    stereo(&mut engine, 480);
    assert_eq!(engine.active_voices(), MAX_VOICES);
}

#[test]
fn the_shaper_comes_in_and_goes_without_a_jump() {
    let quiet = Patch {
        gain: 0.5,
        ..sine()
    };
    let mut on = shaped(ShaperCurve::Soft, 0.0, 1.0);
    on.gain = 0.5;
    let mut engine = engine(&quiet);
    engine.note_on(69, 1.0);
    let mut out = mono(&mut engine, 2401);
    for patch in [&on, &quiet, &on] {
        engine.set_patch(patch);
        out.extend(mono(&mut engine, 1000));
    }
    let steepest = out
        .windows(2)
        .fold(0.0f32, |m, w| m.max((w[1] - w[0]).abs()));
    // The steepest the plain sine gets, with room for the blend of the two ways through, the
    // shaped one a little later. Cut off at once, it would jump by more than ten times that.
    let sine_step = 0.5 * std::f32::consts::TAU * 440.0 / SR * 1.25;
    assert!(steepest < sine_step, "{steepest}, not below {sine_step}");
}
