//! The phases of drawn waves in a saved sound: a part of their own, `PHAS`, beside that of the levels,
//! which stays as it was.

use asd4op_clap::params::{GAIN, OP_WAVE_BASE, Params};
use asd4op_engine::wave::{MAX_PARTIALS, starting_levels};
use asd4op_engine::{Engine, OP_A, OP_C, Phases, Shape};
use std::path::Path;
use std::sync::Arc;

const NO_PHASES: Phases = [0.0; MAX_PARTIALS];

fn phases() -> Phases {
    std::array::from_fn(|place| ((place * 131) % 360) as f32 + 0.1)
}

/// A drawn saw on A, whose partials have these phases.
fn sound(phases: &Phases) -> Params {
    let params = Params::default();
    params.set(OP_WAVE_BASE[OP_A], Shape::Drawn.number().into());
    let saw = starting_levels(Shape::Saw);
    params.drawn_waves().set_partials(OP_A, &saw, phases);
    params
}

fn loaded(state: &[u8]) -> Params {
    let params = Params::default();
    // What the state lacks has to go.
    params.drawn_waves().set_partials(OP_C, &[0.5], &phases());
    params.load(state).unwrap();
    params
}

fn played(params: &Params) -> Vec<u32> {
    let mut engine = Engine::with_drawn_waves(48_000.0, Arc::clone(params.drawn_waves()));
    engine.set_patch(&params.patch());
    engine.note_on(43, 0.8);
    let mut sound = vec![0.0; 4800];
    engine.render(&mut sound);
    sound.iter().map(|sample| sample.to_bits()).collect()
}

/// The parts after the values, each with its name.
fn parts(state: &[u8]) -> Vec<(String, &[u8])> {
    let word = |at: usize| u32::from_le_bytes(state[at..at + 4].try_into().unwrap()) as usize;
    let mut at = 12 + 8 * word(8);
    let mut parts = Vec::new();
    while at < state.len() {
        let end = at + 8 + word(at + 4);
        let name = String::from_utf8(state[at..at + 4].to_vec()).unwrap();
        parts.push((name, &state[at..end]));
        at = end;
    }
    parts
}

/// The state with something else in place of the part with the phases.
fn with_phases_part(state: &[u8], part: &[u8]) -> Vec<u8> {
    let own = parts(state);
    let own = own.iter().find(|(name, _)| name == "PHAS").unwrap().1;
    let at = own.as_ptr() as usize - state.as_ptr() as usize;
    [&state[..at], part, &state[at + own.len()..]].concat()
}

#[test]
fn a_saved_sound_comes_back_with_its_phases() {
    let own = sound(&phases());
    let state = own.save();
    let again = loaded(&state);
    assert_eq!(again.drawn_waves().phases(OP_A), phases());
    assert_eq!(again.drawn_waves().phases(OP_C), NO_PHASES);
    assert_eq!(again.save(), state);
    assert_eq!(played(&again), played(&own));
    assert_ne!(played(&again), played(&sound(&NO_PHASES)));
}

#[test]
fn they_are_added_beside_all_that_was_there() {
    let without = sound(&NO_PHASES).save();
    let names = |state: &[u8]| -> Vec<String> {
        let parts = parts(state).into_iter();
        parts.map(|(name, _)| name).collect()
    };
    assert_eq!(names(&without), ["DRAW", "RULE"]);
    let with = sound(&phases()).save();
    assert_eq!(names(&with), ["DRAW", "PHAS", "RULE"]);
    assert_eq!(with_phases_part(&with, b""), without);
    // A's 64 phases, and none of the others.
    let numbers = phases().map(f32::to_le_bytes).concat();
    let part = [&b"PHAS\x04\x01\0\0\x40"[..], &numbers, &[0, 0, 0]].concat();
    assert_eq!(parts(&with)[1].1, part);
}

/// A version before this one finds the parts that it knows by their names, and steps over any other by
/// its length. So does this one with a name that it does not know.
#[test]
fn a_version_that_does_not_know_them_plays_the_levels_alone() {
    let plain = sound(&NO_PHASES);
    let state = sound(&phases()).save();
    let own = parts(&state)[1].1;
    let unknown = [b"????", &own[4..]].concat();
    let as_before = loaded(&with_phases_part(&state, &unknown));
    assert_eq!(as_before.drawn_waves().phases(OP_A), NO_PHASES);
    assert_eq!(as_before.rules(), plain.rules());
    assert_eq!(as_before.save(), plain.save());
    assert_eq!(played(&as_before), played(&plain));
}

#[test]
fn an_older_sound_has_none() {
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    for file in [
        "fixtures/waves.state",
        "fixtures/prototype-moved.state",
        "releases/0.1.0/bass acid saw.4op",
    ] {
        let state = std::fs::read(tests.join(file)).unwrap();
        let params = loaded(&state);
        for operator in 0..4 {
            assert_eq!(params.drawn_waves().phases(operator), NO_PHASES, "{file}");
        }
        let saved = params.save();
        let saved = parts(&saved);
        assert!(saved.iter().all(|(name, _)| name != "PHAS"), "{file}");
        for part in parts(&state).iter().filter(|(name, _)| name == "DRAW") {
            assert!(saved.contains(part), "{file}");
        }
    }
}

#[test]
fn a_damaged_part_changes_nothing() {
    let state = sound(&phases()).save();
    let part = |content: &[u8]| {
        let length = (content.len() as u32).to_le_bytes();
        [b"PHAS", &length[..], content].concat()
    };
    let too_many = [&[65][..], &[0; 4 * 65 + 3]].concat();
    for damaged in [&too_many[..], &[2, 0, 0, 0, 0], &[0, 0, 0], b""] {
        let params = sound(&phases());
        params.set(GAIN, -30.0);
        let before = params.save();
        let state = with_phases_part(&state, &part(damaged));
        assert!(params.load(&state).is_err(), "{damaged:?}");
        assert_eq!(params.save(), before);
    }
}

#[test]
fn phases_from_outside_are_brought_into_a_turn() {
    let numbers = [f32::NAN, -90.0, 720.5, f32::NEG_INFINITY].map(f32::to_le_bytes);
    let part = [&b"PHAS\x14\0\0\0\x04"[..], &numbers.concat(), &[0, 0, 0]].concat();
    let state = with_phases_part(&sound(&phases()).save(), &part);
    let params = loaded(&state);
    let read = params.drawn_waves().phases(OP_A);
    assert_eq!(read[..5], [0.0, 270.0, 0.5, 0.0, 0.0]);
}
