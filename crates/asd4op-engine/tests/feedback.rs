//! Feedback: every operator can modulate itself, in every algorithm.

use asd4op_engine::env::EnvParams;
use asd4op_engine::{
    DEFAULT_VOICES, Engine, NUM_ALGORITHMS, NUM_OPS, Patch, Rules, Source, Tap, Target,
};

const SR: f32 = 48_000.0;

/// How many algorithms there were when `fixtures/without-feedback.f32` was made.
const ALGORITHMS_THEN: usize = 11;

/// All operators on, without feedback, at steady levels.
fn steady(algorithm: usize) -> Patch {
    let mut patch = Patch {
        algorithm: algorithm as u8,
        gain: 1.0,
        ..Patch::default()
    };
    for (op, ratio) in patch.ops.iter_mut().zip([1.0, 2.0, 3.0, 4.0]) {
        op.ratio = ratio;
        op.level = 0.5;
        op.env = EnvParams {
            attack_s: 0.0,
            decay_s: 0.1,
            sustain: 1.0,
            release_s: 0.05,
        };
    }
    patch
}

fn sounding(patch: &Patch, keys: impl IntoIterator<Item = u8>) -> Engine {
    let mut engine = Engine::new(SR);
    engine.set_patch(patch);
    for key in keys {
        engine.note_on(key, 1.0);
    }
    engine
}

fn render(engine: &mut Engine, samples: usize) -> Vec<f32> {
    let mut sound = vec![0.0; samples];
    engine.render(&mut sound);
    sound
}

fn note(patch: &Patch) -> Vec<f32> {
    render(&mut sounding(patch, [60]), 4800)
}

fn largest_difference(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).fold(0.0, |m, (x, y)| m.max((x - y).abs()))
}

fn steepest(sound: &[f32]) -> f32 {
    largest_difference(sound, &sound[1..])
}

/// A name for the messages of failed tests.
fn case(algorithm: usize, operator: usize) -> String {
    format!("algorithm {algorithm}, {}", ["A", "B", "C", "D"][operator])
}

#[test]
fn feedback_changes_the_sound_of_every_operator_in_every_algorithm() {
    for algorithm in 1..=NUM_ALGORITHMS {
        for x in 0..NUM_OPS {
            let plain = steady(algorithm);
            let mut turned_up = plain;
            turned_up.ops[x].feedback = 1.0;
            let change = largest_difference(&note(&plain), &note(&turned_up));
            assert!(change > 1e-3, "{}: {change}", case(algorithm, x));
        }
    }
}

#[test]
fn feedback_of_an_operator_that_is_off_is_not_heard() {
    for algorithm in 1..=NUM_ALGORITHMS {
        for x in 0..NUM_OPS {
            let mut plain = steady(algorithm);
            plain.ops[x].on = false;
            let mut turned_up = plain;
            turned_up.ops[x].feedback = 1.0;
            assert_eq!(note(&plain), note(&turned_up), "{}", case(algorithm, x));
        }
    }
}

/// Two notes in an algorithm, a switch to the next algorithm, and the release.
fn performance(algorithm: usize, source: Option<Source>) -> Vec<f32> {
    // As in asd.4op 0.1.0 and before.
    let old = |algorithm| Patch {
        rules: Rules::FIRST,
        ..steady(algorithm)
    };
    let mut engine = sounding(&old(algorithm), [45, 64]);
    engine.set_source(source);
    let mut sound = render(&mut engine, 512);
    engine.set_patch(&old(algorithm % ALGORITHMS_THEN + 1));
    sound.extend(render(&mut engine, 512));
    engine.release_all();
    sound.extend(render(&mut engine, 512));
    sound
}

/// `fixtures/without-feedback.f32` holds what the performances sounded like in asd.4op d60d9e4,
/// where only operators that nothing modulates had feedback, as bare little-endian samples.
/// Never change it: sounds without feedback have to stay as they are.
#[test]
fn sounds_without_feedback_render_the_same_samples() {
    // The sine comes from the system, and another version of it may differ in the last bit.
    // The samples are from Linux. Deep modulation makes more of such a difference: on Windows it gets
    // to 2.6e-5 at most.
    const ROUNDING: f32 = if cfg!(target_os = "windows") {
        5e-5
    } else {
        1e-5
    };
    let moving: Source = |moment, offsets| {
        let offset = 0.3 * (moment.clock as f32 * 1e-2).sin();
        // The targets there were then.
        let targets = Target::working().filter(|target| target.number() <= Target::Volume.number());
        for target in targets.filter(|target| *target != Target::Feedback) {
            offsets.add(target, offset);
        }
    };
    let mut sound = Vec::new();
    for algorithm in 1..=ALGORITHMS_THEN {
        for source in [None, Some(moving)] {
            sound.extend(performance(algorithm, source));
        }
    }
    let (expected, _) = include_bytes!("fixtures/without-feedback.f32").as_chunks::<4>();
    assert_eq!(sound.len(), expected.len());
    for (n, (a, b)) in sound.iter().zip(expected).enumerate() {
        let b = f32::from_le_bytes(*b);
        assert!((a - b).abs() <= ROUNDING, "sample {n}: {a}, not {b}");
    }
}

#[test]
fn full_feedback_with_all_voices_stays_finite_while_it_is_turned() {
    for algorithm in 1..=NUM_ALGORITHMS {
        let mut patch = steady(algorithm);
        for op in &mut patch.ops {
            op.level = 1.0;
            op.feedback = 1.0;
        }
        let mut engine = sounding(&patch, 40..40 + DEFAULT_VOICES as u8);
        assert_eq!(engine.active_voices(), DEFAULT_VOICES);
        let mut sound = render(&mut engine, 24_000);
        for feedback in [0.0, 1.0, 0.3, 0.9, 0.0, 1.0] {
            for op in &mut patch.ops {
                op.feedback = feedback;
            }
            engine.set_patch(&patch);
            sound.extend(render(&mut engine, 100));
        }
        sound.extend(render(&mut engine, 24_000));
        let loudest = (DEFAULT_VOICES * NUM_OPS) as f32;
        let sane = |s: &f32| s.is_finite() && s.abs() <= loudest;
        assert!(sound.iter().all(sane), "algorithm {algorithm}");
    }
}

/// Turns the feedback of one operator after some samples of notes. The sound may not move
/// faster at the turn than twice as fast as it does before or after it.
fn assert_no_click(algorithm: usize, x: usize, (from, to): (f32, f32), keys: &[u8], at: usize) {
    let mut patch = steady(algorithm);
    patch.ops[x].feedback = from;
    let mut engine = sounding(&patch, keys.iter().copied());
    // Heard alone, so that nothing louder hides a click.
    engine.set_tap(Tap::Op(x));
    let before = render(&mut engine, at);
    patch.ops[x].feedback = to;
    engine.set_patch(&patch);
    let mut turn = vec![before[at - 1]];
    turn.extend(render(&mut engine, 1024));
    let after = render(&mut engine, 2400);

    let limit = 2.0 * steepest(&before[at - 2400..]).max(steepest(&after));
    let fastest = steepest(&turn);
    assert!(
        fastest <= limit,
        "{}, {from} to {to}, {} voices, at {at}: {fastest} > {limit}",
        case(algorithm, x),
        keys.len(),
    );
}

#[test]
fn turning_feedback_while_notes_sound_does_not_click() {
    let all_voices: Vec<u8> = (33..33 + DEFAULT_VOICES as u8).collect();
    for algorithm in 1..=NUM_ALGORITHMS {
        for x in 0..NUM_OPS {
            for turn in [(0.0, 0.3), (0.3, 0.0), (0.0, 1.0), (1.0, 0.0)] {
                for at in [2401, 2513, 3601, 5707] {
                    assert_no_click(algorithm, x, turn, &[45], at);
                }
                assert_no_click(algorithm, x, turn, &all_voices, 2401);
            }
        }
    }
}

#[test]
fn a_source_moves_feedback_from_where_the_knob_stands() {
    let sound = |feedback: f32, source: Option<Source>| {
        let mut patch = steady(11);
        for op in &mut patch.ops {
            op.feedback = feedback;
        }
        let mut engine = Engine::new(SR);
        engine.set_patch(&patch);
        engine.set_source(source);
        engine.note_on(60, 1.0);
        render(&mut engine, 4800)
    };
    let less: Source = |_, offsets| offsets.add(Target::Feedback, -0.5);
    let far_less: Source = |_, offsets| offsets.add(Target::Feedback, -3.0);
    assert!(largest_difference(&sound(0.75, Some(less)), &sound(0.25, None)) < 1e-4);
    assert!(largest_difference(&sound(0.75, Some(far_less)), &sound(0.0, None)) < 1e-4);
}
