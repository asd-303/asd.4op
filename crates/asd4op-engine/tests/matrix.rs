//! The modulation matrix: every source moves every target by the user's amount, without clicks.

use asd4op_engine::env::EnvParams;
use asd4op_engine::{
    Engine, FilterPatch, Lfo, LfoRate, Matrix, MatrixSource, Moment, Offsets, Patch, ROUTES, Route,
    Rules, Tap, Target, Unison,
};
use std::cell::Cell;
use std::f32::consts::TAU;

const SR: f32 = 48_000.0;
/// Longer than anything takes to glide.
const SETTLED: usize = 480;

/// Everything sounds here, so there is no target whose move would go unheard.
fn patch() -> Patch {
    let mut patch = Patch {
        // D, C and B into A.
        algorithm: 4,
        gain: 0.5,
        // So that an amount to the volume is added to it.
        rules: Rules::FIRST,
        filter: FilterPatch {
            on: true,
            hz: 3000.0,
            resonance: 0.4,
            ..FilterPatch::default()
        },
        ..Patch::default()
    };
    for (op, ratio) in patch.ops.iter_mut().zip([1.0, 2.0, 3.0, 5.0]) {
        op.ratio = ratio;
        op.level = 0.5;
        op.feedback = 0.4;
        op.env = open();
    }
    patch.lfo = Lfo {
        rate: LfoRate::Free { hz: 10.0 },
        amount: 0.5,
        target: Target::Volume,
        ..Lfo::default()
    };
    patch.global.unison = Unison {
        voices: 2,
        detune: 20.0,
        width: 0.5,
        ..Unison::default()
    };
    patch
}

fn open() -> EnvParams {
    EnvParams {
        attack_s: 0.0,
        decay_s: 0.0,
        sustain: 1.0,
        release_s: 0.05,
    }
}

/// Operator A alone, as loud as it gets.
fn sine() -> Patch {
    let mut patch = Patch {
        gain: 1.0,
        ..Patch::default()
    };
    for op in &mut patch.ops {
        op.level = 0.0;
        op.env = open();
    }
    patch.ops[0].level = 1.0;
    patch
}

fn with(patch: Patch, routes: &[(MatrixSource, usize, Target, f32)]) -> Patch {
    let mut matrix = Matrix::default();
    for (source, slot, target, amount) in routes {
        matrix.0[*source as usize][*slot] = Route {
            target: *target,
            amount: *amount,
        };
    }
    Patch { matrix, ..patch }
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

fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |m, s| m.max(s.abs()))
}

fn largest_step(x: &[f32]) -> f32 {
    x.windows(2).fold(0.0, |m, w| m.max((w[1] - w[0]).abs()))
}

fn largest_difference(x: &[f32], y: &[f32]) -> f32 {
    assert_eq!(x.len(), y.len());
    x.iter().zip(y).fold(0.0, |m, (a, b)| m.max((a - b).abs()))
}

thread_local! {
    /// A target, an offset, and how many samples from the first one the way there takes.
    static HELD: Cell<(Target, f32, f32)> = const { Cell::new((Target::None, 0.0, 0.0)) };
}

/// Moves one target by a fixed offset. What offsets do to the sound is tested in
/// `modulation.rs`.
fn hold(moment: &Moment, offsets: &mut Offsets) {
    let (target, offset, way) = HELD.get();
    let share = if (moment.clock as f32) < way {
        moment.clock as f32 / way
    } else {
        1.0
    };
    offsets.add(target, offset * share);
}

/// Something the player does before or after pressing a key, and where it puts the source.
struct Played {
    source: MatrixSource,
    key: u8,
    velocity: f32,
    before: fn(&mut Engine),
    after: fn(&mut Engine),
    value: f32,
}

fn everything_played() -> [Played; 9] {
    use MatrixSource::*;
    const NOTHING: fn(&mut Engine) = |_| {};
    let started = |source, key, velocity, value| Played {
        source,
        key,
        velocity,
        before: NOTHING,
        after: NOTHING,
        value,
    };
    let turned = |source, before, value| Played {
        before,
        ..started(source, 69, 1.0, value)
    };
    [
        started(Velocity, 69, 1.0, 1.0),
        started(Velocity, 69, 0.25, 0.25),
        started(Key, 90, 1.0, 0.5),
        started(Key, 45, 1.0, -0.25),
        turned(Aftertouch, |e| e.aftertouch(0.75), 0.75),
        // There is no key to press harder before it is down.
        Played {
            after: |e| e.key_aftertouch(69, 0.75),
            ..started(Aftertouch, 69, 1.0, 0.75)
        },
        turned(Bend, |e| e.bend(1.0), 1.0),
        turned(Bend, |e| e.bend(-0.5), -0.5),
        turned(ModWheel, |e| e.mod_wheel(1.0), 1.0),
    ]
}

#[test]
fn every_source_moves_every_target_by_its_amount_both_ways() {
    for (index, played) in everything_played().into_iter().enumerate() {
        let glide = if index == 5 { 240.0 } else { 0.0 };
        let sound = |patch: &Patch, target: Target, offset: f32| {
            let mut engine = engine(patch);
            // The matrix has to do without a source beside it.
            if target != Target::None {
                HELD.set((target, offset, glide));
                engine.set_source(Some(hold));
            }
            (played.before)(&mut engine);
            engine.note_on(played.key, played.velocity);
            (played.after)(&mut engine);
            render(&mut engine, 2400)
        };
        for target in Target::working().skip(1) {
            let mut patch = patch();
            // From the lowest ratio nothing leads down.
            match target {
                Target::RatioA => patch.ops[0].ratio = 5.0,
                Target::RatioB => patch.ops[1].ratio = 5.0,
                Target::RatioC => patch.ops[2].ratio = 5.0,
                Target::Saturation => patch.filter.saturation = 0.5,
                _ => {}
            }
            let still = sound(&patch, Target::None, 0.0);
            for amount in [0.4, -0.4] {
                let expected = sound(&patch, target, amount * played.value);
                assert!(largest_difference(&expected, &still) > 5e-3, "{target:?}");
                for slot in 0..ROUTES {
                    let routed = with(patch, &[(played.source, slot, target, amount)]);
                    let moved = sound(&routed, Target::None, 0.0);
                    let apart = largest_difference(&moved, &expected);
                    let source = played.source;
                    assert!(
                        apart < 1e-3,
                        "{source:?} {index} on {target:?}, {amount}: {apart}"
                    );
                }
            }
        }
    }
}

#[test]
fn every_source_turns_the_amount_of_the_pitch_envelope_like_its_knob() {
    // Pressure on a key only comes once it is down, so its way there would be heard too.
    let played = everything_played().into_iter().enumerate();
    for (index, played) in played.filter(|(index, _)| *index != 5) {
        for amount in [0.2, -0.2] {
            for (attack_s, start) in [(0.0, 0.0), (0.02, 0.0), (0.0, 6.0)] {
                let sound = |semitones: f32, routed: bool| {
                    let mut patch = patch();
                    patch.pitch_envelope.attack_s = attack_s;
                    patch.pitch_envelope.amount = semitones;
                    if routed {
                        let route = (played.source, 0, Target::PitchEnvelopeAmount, amount);
                        patch = with(patch, &[route]);
                    }
                    let mut engine = engine(&patch);
                    (played.before)(&mut engine);
                    engine.note_on(played.key, played.velocity);
                    render(&mut engine, 9600)
                };
                // From one end of its knob to the other are 120 semitones.
                let turned = sound(start + 120.0 * amount * played.value, false);
                let apart = largest_difference(&sound(start, true), &turned);
                let source = played.source;
                assert!(apart < 5e-3, "{source:?} {index}, {amount}: {apart}");
                assert!(largest_difference(&turned, &sound(start, false)) > 0.1);
            }
        }
    }
}

/// How loud operator A is once everything has arrived.
fn level(patch: &Patch, act: impl Fn(&mut Engine)) -> f32 {
    let mut engine = engine(patch);
    engine.set_tap(Tap::Op(0));
    engine.note_on(69, 1.0);
    act(&mut engine);
    render(&mut engine, SETTLED);
    peak(&render(&mut engine, 2400))
}

#[track_caller]
fn assert_level(actual: f32, expected: f32) {
    assert!((actual - expected).abs() < 0.01, "{actual}, not {expected}");
}

#[test]
fn sources_on_one_target_add_up_and_stay_in_its_range() {
    use MatrixSource::*;
    let mut patch = sine();
    patch.ops[0].level = 0.4;
    let both = |bend: f32, wheel: f32| {
        with(
            patch,
            &[
                (Bend, 1, Target::LevelA, bend),
                (ModWheel, 0, Target::LevelA, wheel),
            ],
        )
    };
    let act = |engine: &mut Engine| {
        engine.bend(1.0);
        engine.mod_wheel(0.5);
    };
    assert_level(level(&both(0.3, 0.2), act), 0.8);
    assert_level(level(&both(0.3, -0.8), act), 0.3);
    assert_level(level(&both(1.0, 1.0), act), 1.0);
    assert_level(level(&both(-1.0, -1.0), act), 0.0);
    // Only the sum is limited, so the two do not depend on their order.
    assert_level(level(&both(1.0, -1.0), act), 0.9);

    // Both routes of one source.
    let twice = with(
        patch,
        &[
            (Velocity, 0, Target::LevelA, 0.2),
            (Velocity, 1, Target::LevelA, 0.1),
        ],
    );
    assert_level(level(&twice, |_| {}), 0.7);
}

#[test]
fn keys_count_from_middle_c() {
    let mut patch = sine();
    patch.ops[0].level = 0.5;
    let patch = with(patch, &[(MatrixSource::Key, 0, Target::LevelA, 0.5)]);
    for (key, expected) in [(60, 0.5), (120, 1.0), (0, 0.0), (72, 0.6), (48, 0.4)] {
        let mut engine = engine(&patch);
        engine.set_tap(Tap::Op(0));
        engine.note_on(key, 1.0);
        assert_level(peak(&render(&mut engine, 48_000)), expected);
    }
}

#[test]
fn pressure_on_a_key_moves_only_that_key() {
    let patch = with(
        sine(),
        &[(MatrixSource::Aftertouch, 0, Target::LevelA, -1.0)],
    );
    let mut both = engine(&patch);
    both.note_on(45, 0.5);
    both.note_on(69, 0.5);
    let mut lower = engine(&patch);
    lower.note_on(45, 0.5);
    render(&mut both, SETTLED);
    render(&mut lower, SETTLED);
    both.key_aftertouch(69, 1.0);
    both.key_aftertouch(50, 1.0); // not held
    render(&mut both, SETTLED);
    render(&mut lower, SETTLED);
    let apart = largest_difference(&render(&mut both, 4800), &render(&mut lower, 4800));
    assert_eq!(
        apart, 0.0,
        "the upper key is silent, the lower one as before"
    );
}

#[test]
fn the_stronger_pressure_counts() {
    let patch = with(
        sine(),
        &[(MatrixSource::Aftertouch, 0, Target::LevelA, -1.0)],
    );
    for (key, channel, expected) in [(0.25, 0.5, 0.5), (0.75, 0.5, 0.25), (0.0, 0.0, 1.0)] {
        let act = |engine: &mut Engine| {
            engine.key_aftertouch(69, key);
            engine.aftertouch(channel);
        };
        assert_level(level(&patch, act), expected);
    }
}

#[test]
fn a_key_pressed_again_starts_without_pressure() {
    let patch = with(
        sine(),
        &[(MatrixSource::Aftertouch, 0, Target::LevelA, -1.0)],
    );
    let pressed_again = level(&patch, |engine| {
        engine.key_aftertouch(69, 1.0);
        render(engine, SETTLED);
        engine.note_on(69, 1.0);
    });
    assert_level(pressed_again, 1.0);
}

#[test]
fn a_controller_moved_in_silence_is_there_when_the_note_starts() {
    let patch = with(sine(), &[(MatrixSource::ModWheel, 0, Target::LevelA, -1.0)]);
    let mut engine = engine(&patch);
    engine.mod_wheel(1.0);
    engine.note_on(69, 1.0);
    assert_eq!(peak(&render(&mut engine, SETTLED)), 0.0);
}

/// Lets things happen shortly after each other under a low chord, whose own steps are small, at
/// many points of its wave, and returns the largest step.
fn step_when<F: Fn(&mut Engine)>(before: &Patch, happen: &[F]) -> f32 {
    let mut largest = 0.0f32;
    for wait in (0..1200).step_by(40) {
        let mut engine = engine(before);
        for key in [24, 31, 36] {
            engine.note_on(key, 1.0);
        }
        let mut sound = render(&mut engine, SETTLED + wait);
        for thing in happen {
            thing(&mut engine);
            // Has nothing to do with the spans inside the engine.
            sound.extend(render(&mut engine, 77));
        }
        sound.extend(render(&mut engine, SETTLED));
        largest = largest.max(largest_step(&sound));
    }
    largest
}

#[test]
fn nothing_clicks_when_it_moves_under_a_chord() {
    use MatrixSource::*;
    // Three sines at 33 to 65 Hz, and from one end of the range to the other in 5 ms.
    let sines: f32 = [32.7, 49.0, 65.4].iter().map(|hz| TAU * hz / SR).sum();
    let allowed = sines + 3.0 / (0.005 * SR) + 1e-3;
    for target in [Target::LevelA, Target::Volume] {
        for (source, move_it) in [
            (Aftertouch, (|e| e.aftertouch(1.0)) as fn(&mut Engine)),
            (Aftertouch, |e| {
                for key in [24, 31, 36] {
                    e.key_aftertouch(key, 1.0);
                }
            }),
            (Bend, |e| e.bend(1.0)),
            (ModWheel, |e| e.mod_wheel(1.0)),
        ] {
            let step = step_when(&with(sine(), &[(source, 0, target, -1.0)]), &[move_it]);
            assert!(step <= allowed, "{source:?} on {target:?}: {step}");
        }

        // Taking hold of a target, letting go, going to another one, and turning the amount.
        let at = |target, amount| with(sine(), &[(Velocity, 0, target, amount)]);
        for (before, after) in [
            (sine(), at(target, -1.0)),
            (at(target, -1.0), sine()),
            (at(target, -1.0), at(Target::PitchB, -1.0)),
            (at(target, -0.1), at(target, -0.9)),
        ] {
            let step = step_when(&before, &[|e: &mut Engine| e.set_patch(&after)]);
            assert!(step <= allowed, "{target:?}: {step}");
        }
    }
}

#[test]
fn a_change_in_the_middle_of_a_change_does_not_click() {
    let at = |amount| {
        with(
            sine(),
            &[(MatrixSource::Velocity, 0, Target::LevelA, amount)],
        )
    };
    let sines: f32 = [32.7, 49.0, 65.4].iter().map(|hz| TAU * hz / SR).sum();
    let changes = [-1.0, -0.2, -0.9, 0.0, -1.0].map(|a| move |e: &mut Engine| e.set_patch(&at(a)));
    let step = step_when(&at(0.0), &changes);
    assert!(step <= sines + 3.0 / (0.005 * SR) + 1e-3, "{step}");
}

#[test]
fn a_matrix_without_targets_changes_no_sample() {
    let play = |moving: bool| {
        let mut engine = engine(&patch());
        engine.note_on(60, 0.7);
        engine.note_on(67, 0.9);
        let mut sound = Vec::new();
        for block in 0..40 {
            if moving {
                let place = f32::from(block as u8) / 40.0;
                engine.mod_wheel(place);
                engine.aftertouch(1.0 - place);
                engine.key_aftertouch(60, place);
                engine.bend(2.0 * place - 1.0);
            }
            sound.extend(render(&mut engine, 100));
        }
        sound
    };
    assert_eq!(play(true), play(false));
}

#[test]
fn a_glide_takes_as_long_whatever_the_size_of_blocks() {
    let patch = with(sine(), &[(MatrixSource::Bend, 0, Target::LevelA, -1.0)]);
    let play = |size: usize| {
        let mut engine = engine(&patch);
        engine.note_on(60, 1.0);
        render(&mut engine, 480);
        engine.bend(1.0);
        let blocks = (0..480 / size).flat_map(|_| render(&mut engine, size));
        blocks.collect::<Vec<f32>>()
    };
    let whole = play(480);
    assert!(peak(&whole[..200]) > 0.1);
    assert_eq!(peak(&whole[256..]), 0.0, "arrived");
    assert!(largest_difference(&whole, &play(16)) < 1e-5);
}

#[test]
fn values_that_make_no_sense_do_not_break_the_sound() {
    for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 1e30, -1e30] {
        let every = MatrixSource::ALL.map(|source| (source, 0, Target::Pitch, value));
        let mut engine = engine(&with(patch(), &every));
        engine.note_on(60, 1.0);
        engine.aftertouch(value);
        engine.key_aftertouch(60, value);
        engine.bend(value);
        engine.mod_wheel(value);
        let sound = render(&mut engine, 4800);
        assert!(sound.iter().all(|s| s.is_finite()), "{value}");
    }
}
