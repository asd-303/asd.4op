//! Unison: several detuned copies of each note, spread between left and right; and the two voices
//! of Spread, which it left as they were.

use asd4op_engine::env::EnvParams;
use asd4op_engine::params::*;
use asd4op_engine::{
    Engine, LfoRate, LfoShape, MAX_UNISON, MAX_VOICES, MatrixSource, OP_A, OP_B, OpPatch, Patch,
    Route, Rules, Shape, Target, Unison, VoiceMode,
};
use std::f64::consts::TAU;

const SR: f32 = 48_000.0;
/// For what needs many notes, and not their highs.
const LOW_SR: f32 = 24_000.0;

/// The parameters by id with some of them set.
fn settings(set: &[(usize, f64)]) -> Patch {
    let patch = patch(|id| {
        let own = set.iter().find(|(own, _)| *own == id);
        own.map_or(param(id).default, |(_, value)| *value)
    });
    // As in asd.4op 0.1.0 and before.
    Patch {
        rules: Rules::FIRST,
        ..patch
    }
}

/// Appends the next samples to both sides.
fn play(engine: &mut Engine, [left, right]: &mut [Vec<f32>; 2], samples: usize) {
    let at = left.len();
    left.resize(at + samples, 0.0);
    right.resize(at + samples, 0.0);
    engine.render_stereo(&mut left[at..], &mut right[at..]);
}

/// Two notes, a third that may have to take the place of one, Spread and pan turned while they
/// sound, and the release.
fn performance(set: &[(usize, f64)]) -> [Vec<f32>; 2] {
    let mut engine = Engine::new(SR);
    let mut sound = [Vec::new(), Vec::new()];
    engine.set_patch(&settings(set));
    engine.note_on(48, 0.9);
    play(&mut engine, &mut sound, 600);
    engine.note_on(60, 0.7);
    play(&mut engine, &mut sound, 300);
    for (spread, pan) in [(0.8, 0.0), (0.4, -0.5), (0.0, 0.3)] {
        let mut turned = set.to_vec();
        turned.retain(|(id, _)| ![SPREAD, PAN].contains(id));
        turned.extend([(SPREAD, spread), (PAN, pan)]);
        engine.set_patch(&settings(&turned));
        engine.mod_wheel(spread as f32);
        play(&mut engine, &mut sound, 250);
    }
    engine.set_patch(&settings(set));
    engine.note_on(67, 1.0);
    play(&mut engine, &mut sound, 500);
    engine.note_on(67, 0.5);
    engine.note_off(60);
    play(&mut engine, &mut sound, 300);
    engine.release_all();
    play(&mut engine, &mut sound, 400);
    sound
}

/// `fixtures/before-unison.f32` holds what these projects sounded like in asd.4op f4a0a11, when
/// Spread was the only way to more than one voice for a note, as bare little-endian samples: of
/// each project the left side and then the right. Never change it: old projects have to sound as
/// they did.
#[test]
fn old_projects_render_the_same_samples() {
    // The sine comes from the system, and another version of it may differ in the last bit.
    const ROUNDING: f32 = 1e-5;
    let wave = |operator: usize, shape: f64| (OP_WAVE_BASE[operator], shape);
    let projects: [&[(usize, f64)]; 6] = [
        &[],
        &[(SPREAD, 1.0), (RANDOM_PAN, 0.6)],
        // The second voice has a filter and feedback of its own.
        &[
            (SPREAD, 0.7),
            wave(0, 1.0),
            (OP_FEEDBACK[1], 0.6),
            (FILTER_ON, 1.0),
            (FILTER_STEEP, 1.0),
            (FILTER_RESONANCE, 0.6),
            (FILTER_ENVELOPE, 0.5),
            (FILTER_DRIVE, 0.4),
        ],
        // Both take turns with the noise, and one voice gives way to another.
        &[(SPREAD, 0.5), wave(1, 4.0), (VOICES, 1.0), (KEY_PAN, 1.0)],
        // One voice that glides, while the pitch falls in stages and the wheel moves it.
        &[
            (SPREAD, 0.9),
            (VOICE_MODE, 1.0),
            (GLIDE_TIME, seconds_to_glide(0.02)),
            (PITCH_INITIAL, 24.0),
            (PITCH_ATTACK, ms_to_time(4.0)),
            (matrix_target(MatrixSource::ModWheel, 0), 1.0),
            (matrix_amount(MatrixSource::ModWheel, 0), 0.2),
            wave(0, 2.0),
        ],
        &[
            (SPREAD, 0.3),
            (LFO_AMOUNT, 0.4),
            (LFO_RATE, 1.0),
            (SHAPER_ON, 1.0),
            (TONE, 0.5),
        ],
    ];
    let sound: Vec<f32> = projects
        .iter()
        .flat_map(|p| performance(p).concat())
        .collect();
    let (expected, _) = include_bytes!("fixtures/before-unison.f32").as_chunks::<4>();
    assert_eq!(sound.len(), expected.len());
    for (n, (a, b)) in sound.iter().zip(expected).enumerate() {
        let b = f32::from_le_bytes(*b);
        assert!((a - b).abs() <= ROUNDING, "sample {n}: {a}, not {b}");
    }
}

/// A saw or a sine of operator A alone that starts at once, with this unison.
fn alone(shape: Shape, unison: Unison) -> Patch {
    let mut patch = Patch {
        gain: 1.0,
        ..Patch::default()
    };
    patch.ops[OP_B].level = 0.0;
    patch.ops[OP_A].wave.shape = shape;
    patch.ops[OP_A].env = HELD;
    patch.global.unison = unison;
    patch.global.voices = MAX_VOICES as u8;
    patch
}

const HELD: EnvParams = EnvParams {
    attack_s: 0.0,
    decay_s: 0.0,
    sustain: 1.0,
    release_s: 0.005,
};

fn unison(voices: usize, detune: f32, width: f32) -> Unison {
    Unison {
        voices: voices as u8,
        detune,
        width,
        ..Unison::default()
    }
}

fn engine(patch: &Patch) -> Engine {
    let mut engine = Engine::new(SR);
    engine.set_patch(patch);
    engine
}

fn stereo(engine: &mut Engine, samples: usize) -> [Vec<f32>; 2] {
    let mut sound = [Vec::new(), Vec::new()];
    play(engine, &mut sound, samples);
    sound
}

/// The first samples of a note.
fn note(patch: &Patch, key: u8, samples: usize) -> [Vec<f32>; 2] {
    let mut engine = engine(patch);
    engine.note_on(key, 1.0);
    stereo(&mut engine, samples)
}

fn hz(key: u8, cents: f64) -> f64 {
    440.0 * ((f64::from(key) - 69.0) / 12.0 + cents / 1200.0).exp2()
}

/// How strong one frequency is in a signal, as the amplitude of its sine, through a Hann window.
fn amplitude_at(x: &[f32], hz: f64) -> f64 {
    let (step, turn) = (TAU * hz / f64::from(SR), TAU / x.len() as f64);
    let (mut re, mut im) = (0.0, 0.0);
    for (n, s) in x.iter().enumerate() {
        let sample = f64::from(*s) * (1.0 - (turn * n as f64).cos());
        let (sin, cos) = (step * n as f64).sin_cos();
        re += sample * cos;
        im += sample * sin;
    }
    2.0 * re.hypot(im) / x.len() as f64
}

fn energy(x: &[f32]) -> f64 {
    x.iter().map(|s| f64::from(*s).powi(2)).sum()
}

fn steepest(x: &[f32]) -> f32 {
    x.windows(2).fold(0.0, |m, w| m.max((w[1] - w[0]).abs()))
}

/// The cents beside the note of every copy, from the lowest.
fn cents(copies: usize, detune: f32) -> Vec<f64> {
    let place = |copy: usize| copy as f64 / (copies - 1) as f64 - 0.5;
    (0..copies)
        .map(|copy| place(copy) * f64::from(detune))
        .collect()
}

// Criterion 2.
#[test]
fn each_copy_is_a_line_at_its_own_pitch() {
    const KEY: u8 = 93;
    for copies in 2..=MAX_UNISON {
        let patch = alone(Shape::Sine, unison(copies, 100.0, 0.0));
        let [left, _] = note(&patch, KEY, 16_000);
        let at = |cents: f64| amplitude_at(&left, hz(KEY, cents));
        let lines = cents(copies, 100.0);
        for line in &lines {
            let height = at(*line);
            assert!(height > 0.2, "{copies}, {line}: {height}");
            // As strong on both sides of the pitch, so the line is there and not next to it.
            let (below, above) = (at(line - 1.5), at(line + 1.5));
            assert!(
                below < height && above < height && (below / above - 1.0).abs() < 0.05,
                "{copies}, {line}: {below}, {height}, {above}"
            );
        }
        for pair in lines.windows(2) {
            let between = at(0.5 * (pair[0] + pair[1]));
            assert!(between < 0.05, "{copies}, after {}: {between}", pair[0]);
        }
        for beyond in [-65.0, 65.0] {
            assert!(at(beyond) < 0.02, "{copies}");
        }
    }
}

/// How alike the two sides are: 1 for the same, 0 for sides that have nothing to do with each
/// other.
fn correlation(left: &[f32], right: &[f32]) -> f64 {
    let both: f64 = left.iter().zip(right).map(|(l, r)| f64::from(l * r)).sum();
    both / (energy(left) * energy(right)).sqrt()
}

/// Short notes of a saw, one after the other: how alike the sides are through all of them, and
/// on average in the first 50 ms of each.
fn phrase_correlation(patch: &Patch) -> (f64, f64) {
    const NOTE: usize = 1600;
    const START: usize = 1200;
    const END: usize = 200;
    let mut engine = Engine::new(LOW_SR);
    engine.set_patch(patch);
    let mut sound = [Vec::new(), Vec::new()];
    for n in 0..32 {
        let key = 48 + (n * 7 % 24) as u8;
        engine.note_on(key, 1.0);
        play(&mut engine, &mut sound, NOTE - END);
        engine.note_off(key);
        play(&mut engine, &mut sound, END);
    }
    let [left, right] = &sound;
    let notes = left.chunks(NOTE).zip(right.chunks(NOTE));
    let starts: Vec<f64> = notes
        .map(|(left, right)| correlation(&left[..START], &right[..START]))
        .collect();
    let mean = starts.iter().sum::<f64>() / starts.len() as f64;
    (correlation(left, right), mean)
}

// Criterion 3.
#[test]
fn the_sides_have_little_in_common_from_the_first_moment_of_a_note() {
    for copies in 4..=MAX_UNISON {
        let (whole, start) = phrase_correlation(&alone(Shape::Saw, unison(copies, 20.0, 1.0)));
        println!("{copies} copies: {whole:.3} in the phrase, {start:.3} in the first 50 ms");
        assert!(whole.abs() < 0.2, "{copies}: {whole}");
        assert!(start.abs() < 0.2, "{copies}: {start}");
    }
    let mut spread = alone(Shape::Saw, Unison::default());
    spread.global.spread = 1.0;
    println!("Spread: {:.3?}", phrase_correlation(&spread));
}

#[test]
fn width_goes_from_the_same_on_both_sides_to_nothing_in_common() {
    for copies in 2..=MAX_UNISON {
        let [left, right] = note(&alone(Shape::Saw, unison(copies, 20.0, 0.0)), 48, 2400);
        assert_eq!(left, right, "{copies}");
        assert!(energy(&left) > 0.0);
    }
    let alike = [0.0, 0.4, 0.7, 1.0]
        .map(|width| phrase_correlation(&alone(Shape::Saw, unison(6, 20.0, width))).0);
    assert!(alike.windows(2).all(|w| w[0] > w[1] + 0.05), "{alike:?}");
}

/// The mean pitch of a side in cents beside the note, and its power.
fn side(sound: &[f32], key: u8, copies: usize, detune: f32) -> (f64, f64) {
    let lines = cents(copies, detune).into_iter();
    let powers: Vec<(f64, f64)> = lines
        .map(|cents| (cents, amplitude_at(sound, hz(key, cents)).powi(2)))
        .collect();
    let power: f64 = powers.iter().map(|(_, power)| power).sum();
    let mean: f64 = powers.iter().map(|(cents, power)| cents * power).sum();
    (mean / power, power)
}

// Criterion 4.
#[test]
fn neither_side_is_sharp_or_flat_or_louder() {
    for (key, detune) in [(117, 20.0), (93, 100.0)] {
        for copies in 3..=MAX_UNISON {
            for width in [0.5, 1.0] {
                let patch = alone(Shape::Sine, unison(copies, detune, width));
                let powers = note(&patch, key, 16_000).map(|sound| {
                    let (mean, power) = side(&sound, key, copies, detune);
                    assert!(mean.abs() < 0.3, "{copies}, {detune}, {width}: {mean}");
                    power
                });
                assert!((powers[0] / powers[1] - 1.0).abs() < 0.02, "{powers:?}");
            }
        }
    }
}

// Criterion 5.
#[test]
fn a_held_note_is_as_loud_with_any_number_of_copies() {
    let power = |shape: Shape, copies: usize, width: f32| {
        let mut engine = Engine::new(LOW_SR);
        engine.set_patch(&alone(shape, unison(copies, 50.0, width)));
        let mut power = 0.0;
        for key in 72..96 {
            engine.note_on(key, 1.0);
            power += energy(&stereo(&mut engine, 1200).concat());
            engine.note_off(key);
            stereo(&mut engine, 120);
        }
        power
    };
    for (shape, width) in [(Shape::Sine, 0.0), (Shape::Saw, 1.0)] {
        let one = power(shape, 1, width);
        for copies in 2..=MAX_UNISON {
            let db = 10.0 * (power(shape, copies, width) / one).log10();
            println!("{copies} copies of a {shape:?}: {db:+.2} dB");
            assert!(db.abs() < 1.5, "{shape:?}, {copies}: {db:.2} dB");
        }
    }
}

#[test]
fn each_copy_of_each_note_starts_elsewhere() {
    // Two copies at full width are each alone on their side. At its crest a sine that starts at
    // its beginning is 1.
    let mut engine = engine(&alone(Shape::Sine, unison(2, 0.0, 1.0)));
    let mut starts = Vec::new();
    for _ in 0..24 {
        engine.note_on(69, 1.0);
        starts.extend(stereo(&mut engine, 480).map(|side| side[0]));
        engine.note_off(69);
        stereo(&mut engine, 960);
    }
    for n in 1..starts.len() {
        assert!(!starts[..n].contains(&starts[n]), "{n}: {starts:?}");
    }
    assert!(starts.iter().any(|s| *s > 0.7) && starts.iter().any(|s| *s < -0.7));
    let mean = starts.iter().sum::<f32>() / starts.len() as f32;
    assert!(mean.abs() < 0.3, "{mean}");
}

#[test]
fn a_copy_of_an_fm_sound_has_its_colour() {
    // B, at twice the frequency and starting a quarter of a cycle later, modulates A.
    let mut patch = alone(Shape::Sine, unison(2, 0.0, 1.0));
    patch.ops[OP_B] = OpPatch {
        ratio: 2.0,
        level: 0.2,
        env: HELD,
        phase: 90.0,
        ..OpPatch::default()
    };
    let harmonics =
        |sound: &[f32]| [1.0, 3.0, 5.0, 7.0].map(|n| amplitude_at(sound, n * hz(57, 0.0)));
    let mut plain = patch;
    plain.global.unison.voices = 1;
    let expected = harmonics(&note(&plain, 57, 4800)[0]);
    // Had B started later by as much as A, or by itself, the lower sidebands, folded at 0 Hz,
    // would meet the upper ones another way.
    let mut turned = plain;
    turned.ops[OP_B].phase = 10.0;
    let other = harmonics(&note(&turned, 57, 4800)[0]);
    let apart = |a: &[f64; 4], b: &[f64; 4]| {
        let pairs = a.iter().zip(b);
        pairs.fold(0.0f64, |m, (a, b)| m.max((a - b).abs()))
    };
    assert!(apart(&other, &expected) > 0.05, "{other:?}");
    let mut engine = engine(&patch);
    for _ in 0..4 {
        engine.note_on(57, 1.0);
        let sides = stereo(&mut engine, 4800);
        assert!(largest_difference(&sides[0], &sides[1]) > 0.1);
        for side in sides {
            // Each at 1, as the note alone.
            let copy = harmonics(&side);
            assert!(apart(&copy, &expected) < 0.01, "{copy:?}, not {expected:?}");
        }
        engine.note_off(57);
        stereo(&mut engine, 960);
    }
}

fn largest_difference(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).fold(0.0, |m, (a, b)| m.max((a - b).abs()))
}

fn routed(mut patch: Patch, target: Target, amount: f32) -> Patch {
    patch.matrix.0[MatrixSource::ModWheel as usize][0] = Route { target, amount };
    patch
}

// Criterion 6.
#[test]
fn the_wheel_moves_the_width_and_the_detune_while_a_note_sounds() {
    const KEY: u8 = 93;
    let patch = alone(Shape::Sine, unison(5, 0.0, 0.0));
    let mut engine = engine(&routed(patch, Target::UnisonWidth, 1.0));
    engine.note_on(KEY, 1.0);
    let [left, right] = stereo(&mut engine, 2400);
    assert_eq!(left, right);
    engine.mod_wheel(1.0);
    stereo(&mut engine, 480);
    let [left, right] = stereo(&mut engine, 2400);
    assert!(largest_difference(&left, &right) > 0.1);

    let tight = alone(Shape::Sine, unison(5, 0.0, 0.0));
    let mut engine = self::engine(&routed(tight, Target::UnisonDetune, 0.6));
    engine.note_on(KEY, 1.0);
    stereo(&mut engine, 480);
    engine.mod_wheel(1.0);
    stereo(&mut engine, 480);
    let [left, _] = stereo(&mut engine, 24_000);
    for line in cents(5, 60.0) {
        let height = amplitude_at(&left, hz(KEY, line));
        assert!(height > 0.3, "{line}: {height}");
    }
}

/// Plays a low note of sines while something turns, and expects no step that they could not make
/// by themselves.
fn assert_no_click(name: &str, patch: &Patch, turn: impl Fn(&mut Engine, usize)) {
    const KEY: u8 = 33;
    let mut engine = engine(patch);
    engine.note_on(KEY, 1.0);
    let mut sound = stereo(&mut engine, 2400);
    for n in 0..40 {
        turn(&mut engine, n);
        play(&mut engine, &mut sound, 331);
    }
    // At most, all copies are on one side and at their steepest together. The rest is for the
    // glides, which take 5 ms.
    let copies = f32::from(patch.global.unison.voices);
    let slope = copies.sqrt() * (TAU * hz(KEY, 50.0)) as f32 / SR;
    let glide = copies.sqrt() / (0.005 * SR);
    for side in &sound {
        let steepest = steepest(side);
        assert!(steepest < slope + glide, "{name}: {steepest}");
    }
    assert!(largest_difference(&sound[0], &sound[1]) > 0.1, "{name}");
}

#[test]
fn nothing_clicks_while_the_width_and_the_detune_move() {
    let patch = alone(Shape::Sine, unison(7, 50.0, 0.5));
    let places = [1.0, 0.0, 0.3, 0.9, 0.1];
    for target in [Target::UnisonWidth, Target::UnisonDetune] {
        let name = target.name();
        for amount in [1.0, -1.0] {
            assert_no_click(name, &routed(patch, target, amount), |engine, n| {
                engine.mod_wheel(places[n % places.len()]);
            });
        }
        for shape in [LfoShape::Sine, LfoShape::Square] {
            let mut patch = patch;
            patch.lfo.shape = shape;
            patch.lfo.rate = LfoRate::Free { hz: 20.0 };
            patch.lfo.amount = 0.5;
            patch.lfo.target = target;
            assert_no_click(name, &patch, |_, _| {});
        }
    }
    assert_no_click("the knobs", &patch, |engine, n| {
        let mut turned = patch;
        turned.global.unison.width = places[n % places.len()];
        turned.global.unison.detune = 100.0 * places[(n + 1) % places.len()];
        engine.set_patch(&turned);
    });
    assert_no_click("pan", &patch, |engine, n| {
        let mut turned = patch;
        turned.global.pan = places[n % places.len()] - 0.5;
        engine.set_patch(&turned);
    });
}

// Criterion 7.
#[test]
fn the_same_notes_give_the_same_samples_in_blocks_of_any_size() {
    let mut patch = alone(Shape::Saw, unison(7, 30.0, 0.8));
    patch.filter.on = true;
    patch.filter.resonance = 0.5;
    patch.lfo.target = Target::UnisonWidth;
    patch.lfo.amount = 0.4;
    patch.global.random_pan = 0.5;
    let sound = |block: usize| {
        let mut engine = engine(&patch);
        let mut sound = [Vec::new(), Vec::new()];
        for key in [48, 55, 48, 60] {
            engine.note_on(key, 0.9);
            for _ in 0..3072 / block {
                play(&mut engine, &mut sound, block);
            }
            engine.note_off(key);
        }
        sound.concat()
    };
    let whole = sound(1024);
    assert_eq!(whole, sound(1024));
    for block in [16, 64, 512] {
        let apart = largest_difference(&whole, &sound(block));
        assert!(apart < 2e-3, "{block}: {apart}");
    }
    // Started again from the beginning, the engine draws the same numbers.
    let mut engine = engine(&patch);
    engine.note_on(48, 1.0);
    let first = stereo(&mut engine, 480);
    engine.reset();
    engine.note_on(48, 1.0);
    assert_eq!(stereo(&mut engine, 480), first);
}

#[test]
fn spread_does_nothing_to_a_note_in_unison() {
    for copies in [2, 7] {
        let patch = alone(Shape::Saw, unison(copies, 20.0, 1.0));
        let mut spread = patch;
        spread.global.spread = 1.0;
        assert_eq!(note(&spread, 57, 2400), note(&patch, 57, 2400), "{copies}");
        // Nor when it is turned while the note sounds.
        let (mut turned, mut still) = (engine(&patch), engine(&patch));
        for engine in [&mut turned, &mut still] {
            engine.note_on(57, 1.0);
            stereo(engine, 480);
        }
        turned.set_patch(&spread);
        assert_eq!(stereo(&mut turned, 2400), stereo(&mut still, 2400));
    }
}

#[test]
fn a_note_alone_does_not_hear_the_detune_and_the_width() {
    let sound = |detune, width| note(&alone(Shape::Saw, unison(1, detune, width)), 57, 2400);
    assert_eq!(sound(100.0, 0.0), sound(20.0, 1.0));
}

#[test]
fn a_number_of_copies_applies_to_the_notes_that_start_after_it() {
    let (one, four) = (
        alone(Shape::Saw, Unison::default()),
        alone(Shape::Saw, unison(4, 20.0, 1.0)),
    );
    let mut engine = engine(&one);
    engine.note_on(48, 1.0);
    stereo(&mut engine, 480);
    engine.set_patch(&four);
    let [left, right] = stereo(&mut engine, 4800);
    assert_eq!(left, right, "the note that sounds stays alone");
    for playing in [VoiceMode::Poly, VoiceMode::Mono, VoiceMode::Legato] {
        let with = |mut patch: Patch| {
            patch.playing.mode = playing;
            patch.ops[OP_A].env.release_s = 5.0;
            patch
        };
        let mut engine = self::engine(&with(one));
        engine.note_on(48, 1.0);
        let mut sound = stereo(&mut engine, 4800);
        engine.note_off(48);
        engine.set_patch(&with(four));
        // The voice of the first note still sounds, and would go on with the second one.
        engine.note_on(48, 1.0);
        play(&mut engine, &mut sound, 480);
        assert!(
            largest_difference(&sound[0], &sound[1]) > 0.1,
            "{playing:?}"
        );
        // The one before has faded out.
        assert_eq!(
            engine.active_voices(),
            1 + usize::from(playing == VoiceMode::Poly)
        );
    }
    // A key played legato goes on with the note there is.
    let mut legato = one;
    legato.playing.mode = VoiceMode::Legato;
    let mut engine = self::engine(&legato);
    engine.note_on(48, 1.0);
    stereo(&mut engine, 480);
    legato.global.unison.voices = 4;
    engine.set_patch(&legato);
    engine.note_on(50, 1.0);
    let [left, right] = stereo(&mut engine, 2400);
    assert_eq!(left, right);
}

// Criterion 8: every voice there is, in turn taken from its note by a newer one.
#[test]
fn all_voices_with_all_copies_stay_finite_and_bounded() {
    let mut patch = alone(Shape::Saw, unison(MAX_UNISON, 100.0, 1.0));
    patch.filter.on = true;
    patch.filter.steep = true;
    patch.filter.resonance = 1.0;
    for op in &mut patch.ops {
        op.level = 1.0;
        op.feedback = 1.0;
        op.env = HELD;
    }
    let mut engine = engine(&routed(patch, Target::UnisonDetune, -1.0));
    for round in 0..6u8 {
        engine.mod_wheel(f32::from(round % 2));
        for key in 0..MAX_VOICES as u8 {
            engine.note_on(20 + (key * 3 + round) % 100, 1.0);
        }
        let sound = stereo(&mut engine, 64).concat();
        assert!(sound.iter().all(|s| s.is_finite() && s.abs() < 1000.0));
    }
    stereo(&mut engine, 480);
    assert_eq!(engine.active_voices(), MAX_VOICES);
}

#[test]
fn broken_settings_play_something_sane() {
    for voices in [0, 1, 9, 255] {
        for value in [f32::NAN, f32::INFINITY, -1.0] {
            let broken = Unison {
                voices,
                detune: value,
                width: value,
                ..Unison::default()
            };
            let sound = note(&alone(Shape::Sine, broken), 60, 480).concat();
            assert!(sound.iter().all(|s| s.is_finite() && s.abs() < 3.0));
            assert!(energy(&sound) > 0.0);
        }
    }
}
