//! The LFO's second target: an amount of its own, everything else shared with the first.

use asd4op_engine::env::EnvParams;
use asd4op_engine::heard::{Heard, Obstacle};
use asd4op_engine::params::{
    FILTER_RESONANCE, LFO_AMOUNT, LFO_AMOUNT_2, LFO_RATE, param, patch as patch_of,
};
use asd4op_engine::reach::{self, Mover};
use asd4op_engine::{
    Engine, FilterPatch, Lfo, LfoRate, LfoShape, MatrixSource, Moment, OP_A, Offsets, Patch,
    Random, Route, Rules, Steps, Target, Unison, key_to_hz,
};
use std::cell::Cell;

const SR: f32 = 48_000.0;

fn to(target: Target, amount: f32) -> Route {
    Route { target, amount }
}

/// Everything sounds here, so no target can move unheard.
fn everything() -> Patch {
    let mut patch = Patch {
        algorithm: 4,
        gain: 0.5,
        filter: FilterPatch {
            on: true,
            hz: 3000.0,
            resonance: 0.4,
            ..FilterPatch::default()
        },
        ..Patch::default()
    };
    for (op, ratio) in patch.ops.iter_mut().zip([5.0, 6.0, 7.0, 9.0]) {
        op.ratio = ratio;
        op.level = 0.5;
        op.feedback = 0.4;
        op.env = EnvParams {
            attack_s: 0.0,
            decay_s: 0.0,
            sustain: 1.0,
            release_s: 0.05,
        };
    }
    patch.global.unison = Unison {
        voices: 2,
        detune: 20.0,
        width: 0.5,
        ..Unison::default()
    };
    patch.pitch_envelope.amount = 5.0;
    patch
}

/// The waves that the LFO can play.
fn waves() -> Vec<Lfo> {
    let lfo = Lfo {
        rate: LfoRate::Free { hz: 11.0 },
        ..Lfo::default()
    };
    let mut steps = Steps {
        on: true,
        count: 3,
        ..Steps::default()
    };
    steps.levels[..3].copy_from_slice(&[0.5, -1.0, 0.9]);
    let shapes = LfoShape::ALL.map(|shape| Lfo { shape, ..lfo });
    let randoms = Random::ALL.map(|random| Lfo {
        random: Some(random),
        ..lfo
    });
    let mut waves = shapes.to_vec();
    waves.push(Lfo { steps, ..lfo });
    waves.extend(randoms);
    waves
}

fn note(patch: &Patch, length: usize) -> Vec<f32> {
    let mut engine = Engine::new(SR);
    engine.set_patch(patch);
    engine.note_on(57, 1.0);
    let mut out = vec![0.0; length];
    out.chunks_mut(500).for_each(|block| engine.render(block));
    out
}

const OWN: [Target; 2] = [Target::LfoRate, Target::LfoAmount];

fn moved_by_it() -> impl Iterator<Item = Target> {
    Target::working().filter(|target| *target != Target::None && !OWN.contains(target))
}

#[test]
fn it_moves_every_target_as_the_first_one_does() {
    for wave in waves() {
        for target in moved_by_it() {
            for amount in [0.3, -0.8] {
                let with = |lfo: Lfo| Patch {
                    lfo,
                    ..everything()
                };
                let first = with(Lfo {
                    target,
                    amount,
                    ..wave
                });
                let second = with(Lfo {
                    target: Target::None,
                    second: to(target, amount),
                    ..wave
                });
                let moved = note(&second, 9600);
                let what = format!("{target:?} by {:?}", second.lfo);
                assert_near(&moved, &note(&first, 9600), 1e-4, &what);
                assert!(moved != note(&everything(), 9600), "{target:?} is unheard");
            }
        }
    }
}

thread_local! {
    static HELD: Cell<[(Target, f32); 2]> = const { Cell::new([(Target::None, 0.0); 2]) };
}

fn hold(_: &Moment, offsets: &mut Offsets) {
    for (target, offset) in HELD.get() {
        offsets.add(target, offset);
    }
}

#[test]
fn both_targets_move_by_their_own_amounts() {
    let targets: Vec<Target> = moved_by_it().collect();
    for (n, first) in targets.iter().enumerate() {
        for second in [
            targets[(n + 1) % targets.len()],
            targets[(n + 8) % targets.len()],
        ] {
            // The upper and the lower half of a square that is slower than the note is long.
            for (phase, side) in [(0.0, 1.0), (180.0, -1.0)] {
                let mut patch = everything();
                patch.lfo = Lfo {
                    shape: LfoShape::Square,
                    rate: LfoRate::Free { hz: 0.02 },
                    phase,
                    amount: 0.4,
                    target: *first,
                    second: to(second, -0.15),
                    ..Lfo::default()
                };
                HELD.set([(*first, 0.4 * side), (second, -0.15 * side)]);
                let mut held = Engine::new(SR);
                held.set_patch(&everything());
                held.set_source(Some(hold));
                held.note_on(57, 1.0);
                let mut expected = vec![0.0; 4800];
                expected
                    .chunks_mut(500)
                    .for_each(|block| held.render(block));
                assert!(note(&patch, 4800) == expected, "{first:?} and {second:?}");
            }
        }
    }
}

/// Operator A alone at a height that every sample shows, with the LFO on the volume.
fn steady(lfo: Lfo) -> Patch {
    let mut patch = Patch {
        gain: 0.5,
        // So that an amount to the volume is added to it.
        rules: Rules::FIRST,
        lfo,
        ..everything()
    };
    patch.algorithm = 11;
    patch.filter.on = false;
    patch.global.unison.voices = 1;
    patch.pitch_envelope.on = false;
    for op in &mut patch.ops {
        op.level = 0.0;
        op.feedback = 0.0;
    }
    let a = &mut patch.ops[OP_A];
    a.level = 1.0;
    // The wave stands still at its crest.
    a.ratio = 0.0;
    a.phase = 90.0;
    patch
}

#[track_caller]
fn assert_near(actual: &[f32], expected: &[f32], tolerance: f32, what: &str) {
    for (n, (a, b)) in actual.iter().zip(expected).enumerate() {
        assert!((a - b).abs() < tolerance, "{what}, {n}: {a}, not {b}");
    }
}

#[test]
fn on_the_same_target_the_two_add_up() {
    for wave in waves() {
        for (first, second) in [(0.3, 0.1), (0.3, -0.2), (-0.1, -0.3), (0.4, -0.4)] {
            let with = |first, second| {
                let lfo = Lfo {
                    target: Target::Volume,
                    amount: first,
                    second: to(Target::Volume, second),
                    ..wave
                };
                note(&steady(lfo), 24_000)
            };
            let (both, one) = (with(first, second), with(first + second, 0.0));
            assert_near(&both, &one, 1e-5, &format!("{first} and {second}"));
        }
    }
}

#[test]
fn a_ratio_jumps_and_the_volume_beside_it_is_rounded() {
    let mut steps = Steps {
        on: true,
        count: 2,
        ..Steps::default()
    };
    steps.levels[..2].copy_from_slice(&[0.5, -0.5]);
    let lfo = Lfo {
        steps,
        rate: LfoRate::Free { hz: 10.0 },
        target: Target::RatioB,
        amount: 0.5,
        second: to(Target::Volume, 0.4),
        ..Lfo::default()
    };
    // B is not heard, so the ratio must not change how the volume moves.
    let beside = note(&steady(lfo), 24_000);
    let alone = note(
        &steady(Lfo {
            target: Target::None,
            ..lfo
        }),
        24_000,
    );
    assert_near(&beside, &alone, 1e-6, "the volume");
    let largest = beside.windows(2).map(|pair| (pair[1] - pair[0]).abs());
    let largest = largest.fold(0.0, f32::max);
    assert!((largest - 0.4 * 1000.0 / SR).abs() < 1e-5, "{largest}");
}

#[test]
fn without_a_target_or_an_amount_it_changes_no_sample() {
    for wave in waves() {
        for (target, amount) in [
            (Target::None, 0.0),
            (Target::Volume, 0.6),
            (Target::RatioB, 0.6),
        ] {
            let mut patch = everything();
            // Moves both amounts, of which only the first leads somewhere.
            patch.matrix.0[MatrixSource::Velocity as usize][0] = to(Target::LfoAmount, 0.1);
            patch.lfo = Lfo {
                target,
                amount,
                ..wave
            };
            let expected = note(&patch, 9600);
            patch.lfo.second = to(Target::None, 1.0);
            assert!(note(&patch, 9600) == expected, "{:?}", patch.lfo);
            patch.matrix = Default::default();
            let expected = note(&patch, 9600);
            patch.lfo.second = to(Target::Pitch, 0.0);
            assert!(note(&patch, 9600) == expected, "{:?}", patch.lfo);
        }
    }
}

#[test]
fn neither_target_moves_the_lfo_itself() {
    for wave in waves() {
        for own in OWN {
            let mut patch = everything();
            patch.lfo = Lfo {
                target: Target::Volume,
                amount: 0.4,
                ..wave
            };
            let expected = note(&patch, 9600);
            patch.lfo.second = to(own, 1.0);
            assert!(note(&patch, 9600) == expected, "second on {own:?}");
            patch.lfo.target = own;
            patch.lfo.amount = 1.0;
            patch.lfo.second = to(Target::Volume, 0.4);
            assert!(note(&patch, 9600) == expected, "first on {own:?}");
        }
    }
}

#[test]
fn a_source_moves_both_amounts_by_the_same_and_the_rate_of_both() {
    let wheel = |target, amount, first, second| {
        let mut patch = steady(Lfo {
            shape: LfoShape::Square,
            rate: LfoRate::Free { hz: 5.0 },
            target: Target::None,
            amount: first,
            second: to(Target::Volume, second),
            ..Lfo::default()
        });
        patch.matrix.0[MatrixSource::ModWheel as usize][0] = to(target, amount);
        let mut engine = Engine::new(SR);
        engine.set_patch(&patch);
        engine.mod_wheel(1.0);
        engine.note_on(57, 1.0);
        let mut second = vec![0.0; 24_000];
        engine.render(&mut second);
        patch.lfo.target = Target::Volume;
        patch.lfo.second.target = Target::None;
        engine = Engine::new(SR);
        engine.set_patch(&patch);
        engine.mod_wheel(1.0);
        engine.note_on(57, 1.0);
        let mut first = vec![0.0; 24_000];
        engine.render(&mut first);
        (first, second)
    };
    // 100 % is from one end of the amount to the other.
    let (first, second) = wheel(Target::LfoAmount, 0.1, 0.1, -0.3);
    assert!((first[2000] - 0.8).abs() < 1e-4, "{}", first[2000]);
    assert!((second[2000] - 0.4).abs() < 1e-4, "{}", second[2000]);
    // An octave faster: a half of the square takes 50 ms.
    let (_, second) = wheel(Target::LfoRate, 0.2, 0.0, 0.2);
    assert!((second[2300] - 0.7).abs() < 1e-4 && (second[2600] - 0.3).abs() < 1e-4);
}

#[test]
fn a_source_raises_the_second_amount_from_nothing() {
    let mut patch = steady(Lfo {
        shape: LfoShape::Square,
        rate: LfoRate::Free { hz: 0.02 },
        target: Target::None,
        second: to(Target::Volume, 0.0),
        ..Lfo::default()
    });
    patch.matrix.0[MatrixSource::ModWheel as usize][0] = to(Target::LfoAmount, 0.1);
    let mut engine = Engine::new(SR);
    engine.set_patch(&patch);
    engine.note_on(57, 1.0);
    let mut sound = vec![0.0; 4800];
    engine.render(&mut sound);
    engine.mod_wheel(1.0);
    engine.render(&mut sound);
    assert!((sound[4799] - 0.7).abs() < 1e-4, "{}", sound[4799]);
}

#[test]
fn it_fades_in_with_the_first() {
    let lfo = Lfo {
        shape: LfoShape::Square,
        rate: LfoRate::Free { hz: 0.02 },
        fade_in_s: 0.4,
        target: Target::None,
        second: to(Target::Volume, 0.4),
        ..Lfo::default()
    };
    let sound = note(&steady(lfo), 24_000);
    for n in (0..24_000).step_by(480) {
        let expected = 0.5 + 0.4 * (n as f32 / 19_200.0).min(1.0);
        assert!((sound[n] - expected).abs() < 1e-3, "{n}: {}", sound[n]);
    }
}

#[test]
fn nothing_that_is_changed_of_it_under_a_note_clicks() {
    let low_note = |second: Route, wave: Lfo| {
        let mut patch = steady(Lfo {
            target: Target::PitchB,
            amount: 0.5,
            second,
            ..wave
        });
        patch.ops[OP_A].ratio = 1.0;
        patch
    };
    let without_a_click = std::f32::consts::TAU * key_to_hz(24) / SR + 1.0 / (0.002 * SR) + 1e-3;
    for wave in waves() {
        for (before, after) in [
            (to(Target::None, 0.5), to(Target::Volume, 0.5)),
            (to(Target::Volume, 0.0), to(Target::Volume, 0.5)),
            (to(Target::Volume, 0.5), to(Target::Volume, -0.5)),
            (to(Target::Volume, 0.5), to(Target::RatioB, 0.5)),
            (to(Target::RatioB, 0.5), to(Target::Volume, -0.5)),
        ] {
            let mut largest = 0.0f32;
            let mut changed = false;
            for wait in (4800..6400).step_by(100) {
                let play = |after: Route| {
                    let mut engine = Engine::new(SR);
                    engine.set_patch(&low_note(before, wave));
                    engine.note_on(24, 1.0);
                    let mut sound = vec![0.0; wait];
                    engine.render(&mut sound);
                    engine.set_patch(&low_note(after, wave));
                    let mut rest = vec![0.0; 1500];
                    rest.chunks_mut(77).for_each(|block| engine.render(block));
                    sound.extend(rest);
                    sound
                };
                let sound = play(after);
                changed |= sound != play(before);
                let steps = sound.windows(2).map(|pair| (pair[1] - pair[0]).abs());
                largest = steps.fold(largest, f32::max);
            }
            assert!(changed, "{before:?} to {after:?} makes no difference");
            assert!(
                largest <= without_a_click,
                "{before:?} to {after:?}: {largest}"
            );
        }
    }
}

const FIRST: Mover = Mover::Lfo;
const SECOND: Mover = Mover::LfoSecond;

/// Compares what is said about each target with what its amount does.
#[track_caller]
fn assert_said(patch: &Patch, expected: [Option<Obstacle>; 2]) {
    let heard = Heard::of(patch);
    let mut without = [*patch; 2];
    without[0].lfo.amount = 0.0;
    without[1].lfo.second.amount = 0.0;
    for ((mover, without), expected) in [FIRST, SECOND].into_iter().zip(without).zip(expected) {
        assert_eq!(heard.obstacle(mover), expected, "{mover:?}");
        let differs = note(patch, 6000) != note(&without, 6000);
        assert_eq!(heard.moves(mover), differs, "{mover:?} {:?}", patch.lfo);
    }
}

#[test]
fn the_screen_says_of_each_target_whether_it_is_heard() {
    let with = |first: Route, second: Route| {
        let mut patch = Patch::default();
        patch.lfo.target = first.target;
        patch.lfo.amount = first.amount;
        patch.lfo.second = second;
        patch
    };
    let pitch = to(Target::Pitch, 0.3);
    let off = Some(Obstacle::Off);
    let unheard = Some(Obstacle::Unheard);
    assert_said(&with(pitch, to(Target::None, 0.0)), [None, None]);
    assert_said(&with(pitch, to(Target::Volume, 0.3)), [None, None]);
    assert_said(&with(pitch, to(Target::Volume, 0.0)), [None, None]);
    assert_said(&with(pitch, to(Target::Resonance, 0.3)), [None, off]);
    assert_said(&with(to(Target::Resonance, 0.3), pitch), [off, None]);
    assert_said(&with(pitch, to(Target::LfoAmount, 0.3)), [None, unheard]);
    assert_said(&with(to(Target::LfoRate, 0.3), pitch), [unheard, None]);
    // Too little for the next ratio by itself, and enough together.
    let little = to(Target::RatioB, 0.02);
    let too_little = Some(Obstacle::TooLittle);
    assert_said(&with(pitch, little), [None, too_little]);
    assert_said(&with(little, little), [None, None]);
}

/// Steps that are all alike move nothing up and down, but they do move the target away.
#[test]
fn steps_at_one_level_are_heard() {
    let mut patch = Patch::default();
    patch.lfo.steps.on = true;
    patch.lfo.steps.levels = [0.5; 16];
    patch.lfo.amount = 0.3;
    patch.lfo.second = to(Target::LevelB, 0.4);
    assert_said(&patch, [None, None]);
}

#[test]
fn a_silent_operator_is_heard_if_the_second_target_raises_it() {
    let mut patch = Patch::default();
    patch.lfo.second = to(Target::LevelC, 0.5);
    let heard = Heard::of(&patch);
    assert!(heard.operator(2) && heard.moves(SECOND) && !heard.moves(FIRST));
}

#[test]
fn moving_the_lfo_is_heard_while_either_target_is() {
    let wheel = Mover::Matrix(MatrixSource::ModWheel, 0);
    for own in OWN {
        let mut patch = Patch::default();
        patch.lfo.target = Target::None;
        patch.lfo.amount = 0.0;
        patch.matrix.0[MatrixSource::ModWheel as usize][0] = to(own, 0.2);
        assert_eq!(Heard::of(&patch).obstacle(wheel), Some(Obstacle::Unheard));
        patch.lfo.second = to(Target::Pitch, 0.3);
        assert_eq!(Heard::of(&patch).obstacle(wheel), None, "{own:?}");
    }
    // At the end of the first amount there is still the second, and the other way round.
    let mut patch = Patch::default();
    patch.lfo.amount = 1.0;
    patch.matrix.0[MatrixSource::ModWheel as usize][0] = to(Target::LfoAmount, 0.2);
    assert_eq!(Heard::of(&patch).obstacle(wheel), Some(Obstacle::AtLimit));
    patch.lfo.second = to(Target::Volume, 0.3);
    assert_eq!(Heard::of(&patch).obstacle(wheel), None);
    patch.lfo.second.amount = 1.0;
    assert_eq!(Heard::of(&patch).obstacle(wheel), Some(Obstacle::AtLimit));
}

#[test]
fn both_have_a_reach_of_their_own_and_one_together() {
    let resonance = f64::from(Target::Resonance.number());
    let patch = |first: f64, second: f64| {
        patch_of(|id| match param(id).name {
            "LFO Target" | "LFO Target 2" => resonance,
            "LFO Amount" => first,
            "LFO Amount 2" => second,
            _ => param(id).default,
        })
    };
    let movers: Vec<_> = reach::movers(FILTER_RESONANCE, &patch(0.2, -0.1)).collect();
    assert_eq!(movers, [(FIRST, 0.2), (SECOND, -0.1)]);
    assert_eq!(FIRST.amount_param(), LFO_AMOUNT);
    assert_eq!(SECOND.amount_param(), LFO_AMOUNT_2);
    assert!(SECOND.has_source_of(FIRST) && FIRST.has_source_of(SECOND));
    assert!(!SECOND.has_source_of(Mover::Matrix(MatrixSource::Key, 0)));
    for (first, second, way) in [(0.2, -0.1, 0.1), (0.2, 0.2, 0.4), (0.3, -0.3, 0.0)] {
        let whole = reach::whole(FILTER_RESONANCE, 0.5, &patch(first, second)).unwrap();
        assert!((whole.0 - (0.5 - way)).abs() < 1e-6, "{whole:?}");
        assert!((whole.1 - (0.5 + way)).abs() < 1e-6, "{whole:?}");
    }
    // What moves the amount moves both knobs.
    let mut wheel = patch(0.2, -0.1);
    wheel.matrix.0[MatrixSource::ModWheel as usize][0] = to(Target::LfoAmount, 0.1);
    for (id, at) in [(LFO_AMOUNT, 0.2), (LFO_AMOUNT_2, -0.1)] {
        let (low, high) = reach::whole(id, at, &wheel).unwrap();
        assert!((low - at).abs() < 1e-6 && (high - at - 0.2).abs() < 1e-6);
    }
    let mut own = wheel;
    own.lfo.second.target = Target::LfoRate;
    assert_eq!(reach::movers(LFO_RATE, &own).count(), 0);
}
