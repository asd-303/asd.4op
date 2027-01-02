//! Random bytes in the place of a sound, or of a part of one, as a file from a stranger may have them.

use asd4op_engine::wave::starting_levels;
use asd4op_engine::{NUM_OPS, Shape};
use asd4op_instrument::params::{PARAMS, Params};
use asd4op_instrument::preset_folder::PresetFolder;
use plug_core::parts;
use std::fs;

/// The same numbers in every run.
fn next(random: &mut u64) -> u64 {
    *random ^= *random << 13;
    *random ^= *random >> 7;
    *random ^= *random << 17;
    *random
}

fn bytes(random: &mut u64) -> Vec<u8> {
    let length = next(random) % 400;
    (0..length).map(|_| (next(random) >> 32) as u8).collect()
}

/// Loads a preset's file into a sound, which stays as it is if that fails.
fn check(into: &Params, presets: &PresetFolder) {
    let before = into.save();
    if into.load(&presets.load("fog").unwrap()).is_err() {
        assert!(into.save() == before);
        return;
    }
    for def in PARAMS {
        let value = into.get(def.id);
        assert!((def.min..=def.max).contains(&value), "{}", def.name);
    }
    for operator in 0..NUM_OPS {
        let levels = into.drawn_waves().levels(operator);
        assert!(levels.iter().all(|level| (0.0..=1.0).contains(level)));
        let phases = into.drawn_waves().phases(operator);
        assert!(phases.iter().all(|phase| phase.is_finite()));
    }
}

#[test]
fn random_bytes_make_a_possible_sound_or_change_nothing() {
    let folder = std::env::temp_dir().join(format!("asd4op-random-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let presets = PresetFolder::at(&folder);

    let into = Params::default();
    let levels = starting_levels(Shape::Saw);
    into.drawn_waves().set_partials(3, &levels, &[45.0; 64]);
    let whole = into.save();
    let values = 12 + 8 * PARAMS.len();
    let mut random = 0x2545_F491_4F6C_DD1D;
    for _ in 0..100 {
        let random = bytes(&mut random);
        let of_values = [&whole[..12], &random.repeat(20)].concat();
        let part = |name| [&whole[..values], &parts::part(name, &random)].concat();
        let after_values = [&whole[..values], &random].concat();
        for sound in [
            random.clone(),
            of_values,
            after_values,
            part(b"DRAW"),
            part(b"PHAS"),
            part(b"RULE"),
        ] {
            fs::write(folder.join("fog.4op"), sound).unwrap();
            check(&into, &presets);
        }
    }
    fs::remove_dir_all(folder).unwrap();
}
