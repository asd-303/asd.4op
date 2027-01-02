//! Sounds come from anywhere. One that cannot be read changes nothing, and none does any harm.

use asd4op_engine::wave::starting_levels;
use asd4op_engine::{NUM_OPS, Shape};
use asd4op_instrument::params::{GAIN, PARAMS, Params};

fn sound() -> Params {
    let params = Params::default();
    params.set(GAIN, -30.0);
    let mut phases = [0.0; 64];
    phases[2] = 90.0;
    let levels = starting_levels(Shape::Square);
    params.drawn_waves().set_partials(1, &levels, &phases);
    params
}

/// Loads it into a sound, which has to stay as it is if that fails.
fn check(into: &Params, bytes: &[u8]) {
    let before = into.save();
    if into.load(bytes).is_err() {
        assert!(into.save() == before, "{} bytes", bytes.len());
        return;
    }
    for def in PARAMS {
        assert!(
            (def.min..=def.max).contains(&into.get(def.id)),
            "{}",
            def.name
        );
    }
    for operator in 0..NUM_OPS {
        let levels = into.drawn_waves().levels(operator);
        assert!(levels.iter().all(|level| (0.0..=1.0).contains(level)));
    }
}

#[test]
fn cut_and_changed_sounds_are_read_or_change_nothing() {
    let into = sound();
    let other = Params::default();
    let levels = starting_levels(Shape::Saw);
    other.drawn_waves().set_partials(3, &levels, &[45.0; 64]);
    let whole = other.save();
    // The values are all alike, and `plug-core` tests them, so two of them are enough here.
    let places = || (0..12 + 2 * 8).chain(12 + 8 * PARAMS.len()..whole.len());
    for end in places() {
        check(&into, &whole[..end]);
    }
    for place in places() {
        for change in [0x01, 0x40, 0xFF] {
            let mut changed = whole.clone();
            changed[place] ^= change;
            check(&into, &changed);
        }
    }
}
