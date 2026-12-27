//! The fixed start of unison: the same key sounds the same each time, no louder than notes whose copies
//! start anywhere, and as wide. Off, every note has the random starts it always had.

use asd4op_engine::env::EnvParams;
use asd4op_engine::params::{UNISON_FIXED_START, format_value, param, patch as patch_of};
use asd4op_engine::{
    Engine, LfoShape, MAX_UNISON, NUM_OPS, OP_A, OP_B, OP_C, Patch, Shape, Target, Unison,
    VoiceMode,
};

/// For what needs many notes, and not their highs.
const LOW_SR: f32 = 24_000.0;
const HELD: EnvParams = EnvParams {
    attack_s: 0.0,
    decay_s: 0.0,
    sustain: 1.0,
    release_s: 0.005,
};
/// The first 50 ms of a note.
const START: usize = 1200;

type Stereo = [Vec<f32>; 2];

/// Operator A alone, which starts at once.
fn alone(shape: Shape, voices: usize, detune: f32) -> Patch {
    let mut patch = Patch {
        gain: 1.0,
        ..Patch::default()
    };
    for op in &mut patch.ops {
        op.level = 0.0;
        op.env = HELD;
        op.retrigger = true;
    }
    patch.ops[OP_A].level = 1.0;
    patch.ops[OP_A].wave.shape = shape;
    patch.global.unison = Unison {
        voices: voices as u8,
        detune,
        width: 1.0,
        fixed_start: true,
    };
    patch
}

/// A sine that another one modulates.
fn fm(voices: usize, detune: f32) -> Patch {
    let mut patch = alone(Shape::Sine, voices, detune);
    patch.ops[OP_B].level = 0.6;
    patch
}

/// Two saws at half the pitch and at the pitch, and FM at one and a half: what a table made for one saw
/// alone would miss.
fn at_half_ratios(voices: usize) -> Patch {
    let mut patch = alone(Shape::Saw, voices, 0.0);
    patch.algorithm = 11;
    patch.ops[OP_B].level = 0.5;
    patch.ops[OP_B].ratio = 0.5;
    patch.ops[OP_C].level = 0.5;
    patch.ops[OP_C].ratio = 1.5;
    patch
}

fn random(patch: &Patch) -> Patch {
    let mut patch = *patch;
    patch.global.unison.fixed_start = false;
    patch
}

fn engine(patch: &Patch) -> Engine {
    let mut engine = Engine::new(LOW_SR);
    engine.set_patch(patch);
    engine
}

fn play(engine: &mut Engine, samples: usize) -> Stereo {
    let mut sound = [vec![0.0; samples], vec![0.0; samples]];
    let [left, right] = &mut sound;
    engine.render_stereo(left, right);
    sound
}

/// The start of a note, which then ends.
fn note(engine: &mut Engine, key: u8) -> Stereo {
    engine.note_on(key, 1.0);
    let sound = play(engine, START);
    engine.note_off(key);
    play(engine, 2400);
    assert_eq!(engine.active_voices(), 0);
    sound
}

fn ten_notes(patch: &Patch) -> Vec<Stereo> {
    let mut engine = engine(patch);
    (0..10).map(|_| note(&mut engine, 50)).collect()
}

#[test]
fn it_is_off_unless_a_sound_says_otherwise() {
    let def = param(UNISON_FIXED_START);
    assert_eq!((def.name, def.module), ("Unison Fixed Start", "Global"));
    assert_eq!((def.default, def.in_new_sound()), (0.0, 0.0));
    assert_eq!(format_value(def.kind, 1.0), "On");
    assert!(!patch_of(|id| param(id).default).global.unison.fixed_start);
    let on = |id| match id {
        UNISON_FIXED_START => 1.0,
        id => param(id).default,
    };
    assert!(patch_of(on).global.unison.fixed_start);
}

#[test]
fn the_same_key_sounds_the_same_each_time() {
    for copies in 2..=MAX_UNISON {
        let mut filtered = alone(Shape::Saw, copies, 30.0);
        filtered.filter.on = true;
        filtered.filter.saturation = 0.4;
        for patch in [filtered, fm(copies, 12.0), at_half_ratios(copies)] {
            let notes = ten_notes(&patch);
            assert!(notes[1..].iter().all(|note| *note == notes[0]), "{copies}");
            let notes = ten_notes(&random(&patch));
            assert!(notes[1..].iter().all(|note| *note != notes[0]), "{copies}");
        }
    }
}

/// An octave up everything goes twice as fast, and from the same points.
#[test]
fn every_key_starts_at_the_same_points() {
    for copies in 2..=MAX_UNISON {
        let mut patch = alone(Shape::Sine, copies, 0.0);
        patch.ops[OP_B].level = 0.4;
        patch.ops[OP_B].ratio = 0.5;
        let mut engine = engine(&patch);
        let [low, high] = [45, 57].map(|key| note(&mut engine, key));
        for (low, high) in low.iter().zip(&high) {
            for (low, high) in low.iter().step_by(2).zip(high) {
                assert!((low - high).abs() < 2e-3, "{copies}: {low}, {high}");
            }
        }
    }
}

/// Where the engine's random numbers go is a part of every saved song.
#[test]
fn random_pan_places_the_notes_as_without_it() {
    let mut patch = alone(Shape::Sine, 5, 0.0);
    patch.global.unison.width = 0.0;
    patch.global.random_pan = 1.0;
    let sides = |patch: &Patch| -> Vec<f32> {
        let shares = ten_notes(patch).into_iter().map(|[left, right]| {
            let height = |side: Vec<f32>| side.iter().map(|s| s.abs()).fold(0.0, f32::max);
            let [left, right] = [left, right].map(height);
            left / (left + right)
        });
        shares.collect()
    };
    let (fixed, random) = (sides(&patch), sides(&random(&patch)));
    assert!((fixed[0] - fixed[1]).abs() > 1e-3);
    for (fixed, random) in fixed.iter().zip(&random) {
        assert!((fixed - random).abs() < 1e-3, "{fixed}, {random}");
    }
}

#[test]
fn a_free_operator_goes_on_running_free() {
    let mut patch = alone(Shape::Saw, 4, 20.0);
    patch.ops[OP_A].retrigger = false;
    let notes = ten_notes(&patch);
    assert!(notes[1..].iter().all(|note| *note != notes[0]));
}

/// The switch is for the notes after it.
#[test]
fn a_note_that_sounds_does_not_hear_the_switch() {
    let mut wobbling = alone(Shape::Saw, 6, 25.0);
    wobbling.lfo.on = true;
    wobbling.lfo.shape = LfoShape::Sine;
    wobbling.lfo.target = Target::UnisonDetune;
    wobbling.lfo.amount = 0.2;
    for mode in [VoiceMode::Poly, VoiceMode::Mono, VoiceMode::Legato] {
        for patch in [wobbling, random(&wobbling)] {
            let mut patch = patch;
            patch.playing.mode = mode;
            let mut other = patch;
            other.global.unison.fixed_start ^= true;
            let sound = |after: &Patch| {
                let mut engine = engine(&patch);
                engine.note_on(48, 1.0);
                play(&mut engine, 700);
                engine.set_patch(after);
                let mut sound = play(&mut engine, 700).concat();
                // A key that is pressed again, and in a solo mode another one, goes on with the voice.
                engine.note_on(if mode == VoiceMode::Poly { 48 } else { 55 }, 0.8);
                sound.extend(play(&mut engine, 700).concat());
                sound
            };
            assert_eq!(sound(&other), sound(&patch), "{mode:?}");
        }
    }
}

struct Measured {
    /// In decibels, of the louder side.
    peak: f64,
    /// Of both sides together.
    loudness: f64,
    /// 0 for sides that have nothing to do with each other, and below 0 for sides that go against each
    /// other, which gets thin where both are added up.
    alike: f64,
}

fn measured([left, right]: &Stereo) -> Measured {
    let energy = |x: &[f32]| x.iter().map(|s| f64::from(*s).powi(2)).sum::<f64>();
    let both: f64 = left.iter().zip(right).map(|(l, r)| f64::from(l * r)).sum();
    let highest = left.iter().chain(right).fold(0.0f32, |m, s| m.max(s.abs()));
    Measured {
        peak: 20.0 * f64::from(highest).log10(),
        loudness: 10.0 * (energy(left) + energy(right)).log10(),
        alike: both / (energy(left) * energy(right)).sqrt(),
    }
}

/// The value that a share of all is not above.
fn at_share(values: &[f64], share: f64) -> f64 {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    sorted[(share * (sorted.len() - 1) as f64) as usize]
}

fn mean(values: &[f64]) -> f64 {
    values.iter().sum::<f64>() / values.len() as f64
}

/// How a note stands beside many with random starts, in each of many cases.
#[derive(Default)]
struct Beside {
    /// How far it is above the middle one of them.
    above_middle: Vec<f64>,
    /// In how many cases it is above nine of ten of them, by more than nobody hears.
    above_most: usize,
}

impl Beside {
    fn add(&mut self, own: f64, random: &[f64]) {
        self.above_middle.push(own - at_share(random, 0.5));
        self.above_most += usize::from(own > at_share(random, 0.9) + 0.1);
    }

    fn assert_typical(&self, name: &str) {
        let cases = self.above_middle.len();
        let (mean, most) = (mean(&self.above_middle), at_share(&self.above_middle, 1.0));
        println!(
            "{name}: {mean:+.2} dB beside the middle, {most:+.2} at most, above nine of ten in {} of \
             {cases} cases",
            self.above_most
        );
        assert!(mean < 0.1, "{name}: {mean}");
        assert!(most < 3.0, "{name}: {most}");
        // As often as any note with random starts is.
        assert!(10 * self.above_most <= cases, "{name}: {}", self.above_most);
    }
}

/// The start is no louder than typical random ones, has no higher peaks, and its sides are no more alike.
#[test]
fn a_note_starts_no_louder_and_as_wide_as_with_random_starts() {
    const NOTES: usize = 40;
    const DETUNES: [f32; 5] = [0.0, 10.0, 25.0, 50.0, 100.0];
    // Not the ones that the points were chosen with.
    const KEYS: [u8; 3] = [41, 55, 70];
    for copies in 2..=MAX_UNISON {
        let (mut peak, mut loudness) = (Beside::default(), Beside::default());
        let (mut alike, mut random_alike) = (Vec::new(), Vec::new());
        for detune in DETUNES {
            for patch in [
                alone(Shape::Saw, copies, detune),
                alone(Shape::Square, copies, detune),
                fm(copies, detune),
            ] {
                let mut any = engine(&random(&patch));
                for key in KEYS {
                    let own = measured(&note(&mut engine(&patch), key));
                    let notes: Vec<Measured> =
                        (0..NOTES).map(|_| measured(&note(&mut any, key))).collect();
                    let of = |value: fn(&Measured) -> f64| -> Vec<f64> {
                        notes.iter().map(value).collect()
                    };
                    peak.add(own.peak, &of(|m| m.peak));
                    loudness.add(own.loudness, &of(|m| m.loudness));
                    alike.push(own.alike);
                    random_alike.push(at_share(&of(|m| m.alike.abs()), 0.5));
                }
            }
        }
        peak.assert_typical(&format!("{copies} copies, peak"));
        loudness.assert_typical(&format!("{copies} copies, loudness"));
        let either_way = mean(&alike.iter().map(|alike| alike.abs()).collect::<Vec<f64>>());
        let (alike, random_alike) = (mean(&alike), mean(&random_alike));
        println!(
            "{copies} copies: sides alike {either_way:.3}, random {random_alike:.3}; with its sign {alike:+.3}"
        );
        assert!(either_way < random_alike, "{copies}");
        assert!(alike > -0.1, "{copies}");
    }
}

#[test]
fn numbers_of_copies_that_there_are_not_play_something_sane() {
    for voices in [0, 1, 9, 255] {
        let [left, right] = note(&mut engine(&alone(Shape::Saw, voices, 20.0)), 60);
        let sound = left.iter().chain(&right);
        assert!(sound.clone().all(|s| s.is_finite() && s.abs() < 4.0));
        assert!(sound.clone().any(|s| *s != 0.0), "{voices}");
    }
}

#[test]
fn operators_that_are_all_silent_or_fixed_start_somewhere_sane() {
    let mut patch = alone(Shape::Sine, MAX_UNISON, 50.0);
    for op in 0..NUM_OPS {
        patch.ops[op].fixed = true;
        patch.ops[op].fixed_hz = 0.0;
        let [left, right] = note(&mut engine(&patch), 60);
        assert!(
            left.iter()
                .chain(&right)
                .all(|s| s.is_finite() && s.abs() < 4.0)
        );
    }
}
