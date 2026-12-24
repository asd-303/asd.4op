//! What a new sound has, apart from what a saved one gets for a value that it lacks.

use asd4op_engine::params::*;
use asd4op_engine::{Engine, Matrix, MatrixSource, OP_A, OP_B, Patch, Route, Target};

const SR: f32 = 48_000.0;

fn new_sound() -> Patch {
    patch(|id| param(id).in_new_sound())
}

#[test]
fn a_new_sound_has_the_defaults_but_for_the_route_of_the_bend_wheel() {
    let bend = [
        (matrix_target(MatrixSource::Bend, 0), 1.0),
        (matrix_amount(MatrixSource::Bend, 0), 2.0 / 12.0),
    ];
    for def in PARAMS {
        let own = bend.iter().find(|(id, _)| *id == def.id);
        let expected = own.map_or(def.default, |(_, value)| *value);
        assert_eq!(def.in_new_sound(), expected, "{}", def.name);
        let range = def.min..=def.max;
        assert!(range.contains(&def.in_new_sound()), "{}", def.name);
    }
    let mut matrix = Matrix::default();
    matrix.0[MatrixSource::Bend as usize][0] = Route {
        target: Target::Pitch,
        amount: 2.0 / 12.0,
    };
    let without = patch(|id| param(id).default);
    assert_eq!(without.matrix, Matrix::default());
    assert_eq!(new_sound(), Patch { matrix, ..without });
}

/// The frequency of a note of operator A alone.
fn hz(patch: &Patch, bend: f32) -> f64 {
    let mut patch = *patch;
    patch.ops[OP_B].level = 0.0;
    let mut engine = Engine::new(SR);
    engine.set_patch(&patch);
    engine.bend(bend);
    engine.note_on(69, 1.0);
    let mut sound = vec![0.0; 2 * SR as usize];
    engine.render(&mut sound);
    assert_eq!(patch.ops[OP_A].ratio, 1.0);
    let crossings: Vec<f64> = (1..sound.len())
        .filter(|&n| sound[n - 1] <= 0.0 && sound[n] > 0.0)
        .map(|n| n as f64 - f64::from(sound[n]) / f64::from(sound[n] - sound[n - 1]))
        .collect();
    let cycles = (crossings.len() - 1) as f64;
    cycles * f64::from(SR) / (crossings[crossings.len() - 1] - crossings[0])
}

#[test]
fn the_bend_wheel_moves_a_new_sound_by_two_semitones() {
    for (bend, semitones) in [(1.0, 2.0), (0.5, 1.0), (0.0, 0.0), (-1.0, -2.0)] {
        let moved = 12.0 * (hz(&new_sound(), bend) / 440.0).log2();
        assert!((moved - semitones).abs() < 0.001, "{bend}: {moved}");
    }
}

#[test]
fn while_the_wheel_rests_the_route_changes_no_sample() {
    let plays = |patch: &Patch| {
        let mut engine = Engine::new(SR);
        engine.set_patch(patch);
        engine.note_on(60, 0.8);
        let mut sound = vec![0.0; 9_600];
        for block in sound.chunks_mut(200) {
            engine.render(block);
        }
        sound
    };
    assert_eq!(plays(&new_sound()), plays(&patch(|id| param(id).default)));
}
