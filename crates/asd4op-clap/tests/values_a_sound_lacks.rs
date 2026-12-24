//! A saved sound without a value, because the parameter came later, plays as it did. That value is the
//! parameter's default, which need not be the one that a new sound has.

use asd4op_clap::params::{PARAMS, Params};

/// A saved sound with only these values, as `Params::save` writes one.
fn state(values: &[(usize, f64)]) -> Vec<u8> {
    let mut state = b"OPAL".to_vec();
    state.extend(1u32.to_le_bytes());
    state.extend((values.len() as u32).to_le_bytes());
    for (id, value) in values {
        state.extend((*id as u32).to_le_bytes());
        state.extend((*value as f32).to_le_bytes());
    }
    state
}

fn kept(value: f64) -> f64 {
    f64::from(value as f32)
}

#[test]
fn every_value_that_a_sound_lacks_is_its_default() {
    for missing in PARAMS {
        // Something else than the default and than what a new sound has.
        let other = |def: &asd4op_clap::params::ParamDef| {
            let values = [def.max, def.min, 0.5 * (def.min + def.max)];
            let taken = [def.default, def.in_new_sound()];
            let mut free = values.into_iter().filter(|value| !taken.contains(value));
            free.next().unwrap()
        };
        let there = PARAMS.iter().filter(|def| def.id != missing.id);
        let values: Vec<(usize, f64)> = there.map(|def| (def.id, other(def))).collect();
        let params = Params::default();
        params.load(&state(&values)).unwrap();
        assert_eq!(
            params.get(missing.id),
            kept(missing.default),
            "{}",
            missing.name
        );
        for (id, value) in values {
            assert_eq!(params.get(id), kept(value), "{id}");
        }
    }
}

#[test]
fn a_value_that_is_no_number_counts_as_missing() {
    for def in PARAMS {
        let params = Params::default();
        params.load(&state(&[(def.id, f64::NAN)])).unwrap();
        assert_eq!(params.get(def.id), kept(def.default), "{}", def.name);
    }
}

#[test]
fn a_new_sound_is_saved_whole_and_comes_back() {
    let new = Params::default();
    for def in PARAMS {
        assert_eq!(
            kept(new.get(def.id)),
            kept(def.in_new_sound()),
            "{}",
            def.name
        );
    }
    let loaded = Params::default();
    loaded.load(&state(&[])).unwrap();
    loaded.load(&new.save()).unwrap();
    for def in PARAMS {
        let value = kept(def.in_new_sound());
        assert_eq!(loaded.get(def.id), value, "{}", def.name);
    }
}
