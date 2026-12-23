//! One operator: fixed frequency, start phase, retrigger and free-running phase, on/off.

use asd4op_engine::env::EnvParams;
use asd4op_engine::{Engine, Patch, Tap, key_to_hz};

const SR: f32 = 48_000.0;

/// Common setup: attack 0, sustain 1.
const FLAT: EnvParams = EnvParams {
    attack_s: 0.0,
    decay_s: 0.1,
    sustain: 1.0,
    release_s: 0.05,
};

fn name(x: usize) -> char {
    (b'A' + x as u8) as char
}

/// All four operators on, flat envelopes, ratios 1..4, levels 0.5, gain 0 dB.
fn base(alg: usize) -> Patch {
    let mut p = Patch::default();
    for (i, o) in p.ops.iter_mut().enumerate() {
        o.env = FLAT;
        o.ratio = (i + 1) as f32;
        o.level = 0.5;
        o.on = true;
        o.feedback = 0.0;
    }
    p.algorithm = alg as u8;
    p.gain = 1.0;
    p
}

fn play(p: &Patch, key: u8, n: usize, tap: Tap) -> Vec<f32> {
    let mut e = Engine::new(SR);
    e.set_patch(p);
    e.set_tap(tap);
    e.note_on(key, 1.0);
    let mut buf = vec![0.0; n];
    e.render(&mut buf);
    buf
}

fn max_diff(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).fold(0.0, |m, (x, y)| m.max((x - y).abs()))
}

fn upward_crossings(x: &[f32]) -> usize {
    x.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count()
}

/// Only A on, as a pure carrier.
fn lone_carrier() -> Patch {
    let mut p = base(4);
    for o in &mut p.ops[1..] {
        o.on = false;
    }
    p.ops[0].level = 1.0;
    p
}

// AC5
#[test]
fn fixed_mode_ignores_the_key() {
    let mut p = lone_carrier();
    p.ops[0].fixed = true;
    p.ops[0].fixed_hz = 100.0;
    p.ops[0].fixed_multi = 10.0;
    for key in [48, 72] {
        let hz = upward_crossings(&play(&p, key, SR as usize, Tap::Mix));
        assert!((999..=1001).contains(&hz), "key {key}: {hz} Hz");
    }
    p.ops[0].fixed = false;
    for key in [48, 72] {
        let hz = upward_crossings(&play(&p, key, SR as usize, Tap::Mix)) as f32;
        let expected = key_to_hz(key);
        assert!((hz - expected).abs() <= 1.5, "key {key}: {hz} Hz");
    }
}

// AC6
#[test]
fn fixed_mode_reaches_a_tenth_of_a_hertz() {
    let mut p = lone_carrier();
    p.ops[0].fixed = true;
    p.ops[0].fixed_hz = 1.0;
    p.ops[0].fixed_multi = 0.1;
    let x = play(&p, 60, 250_000, Tap::Mix);
    let down = (1..x.len())
        .find(|&n| x[n - 1] > 0.0 && x[n] <= 0.0)
        .expect("no downward crossing");
    assert!(down.abs_diff(240_000) <= 240, "crossed at sample {down}");
}

// AC7
#[test]
fn start_phase_sets_the_first_sample() {
    let mut p = lone_carrier();
    p.ops[0].retrigger = true;
    p.ops[0].phase = 90.0;
    let first = play(&p, 60, 1, Tap::Mix)[0];
    let carrier_peak = p.ops[0].level * p.gain;
    assert!((first - carrier_peak).abs() < 1e-3, "first sample {first}");
    p.ops[0].phase = 0.0;
    let first = play(&p, 60, 1, Tap::Mix)[0];
    assert!(first.abs() < 1e-6, "first sample {first}");
}

/// A carrier modulated by B, both with the given retrigger setting and a non-zero phase.
fn modulated(retrigger: bool) -> Patch {
    let mut p = base(4);
    p.ops[2].on = false;
    p.ops[3].on = false;
    for o in &mut p.ops[..2] {
        o.retrigger = retrigger;
        o.phase = 45.0;
    }
    p.ops[1].ratio = 3.0;
    p
}

fn note_after(p: &Patch, silence: usize, n: usize) -> Vec<f32> {
    let mut e = Engine::new(SR);
    e.set_patch(p);
    let mut buf = vec![0.0; silence];
    e.render(&mut buf);
    e.note_on(57, 1.0);
    let mut buf = vec![0.0; n];
    e.render(&mut buf);
    buf
}

// AC8
#[test]
fn retrigger_restarts_phase_on_each_note() {
    let p = modulated(true);
    assert_eq!(note_after(&p, 1000, 4800), note_after(&p, 0, 4800));
}

// AC9
#[test]
fn free_running_phase_ignores_note_start() {
    let p = modulated(false);
    let late = note_after(&p, 1000, 4800);
    let at_once = note_after(&p, 0, 5800);
    let d = max_diff(&late, &at_once[1000..]);
    assert!(d <= 1e-3, "max difference {d}");
    // And it really is not a restart.
    assert!(max_diff(&late, &at_once[..4800]) > 1e-2);
}

// AC10
#[test]
fn off_operator_is_silent_and_stops_modulating() {
    for (alg, x) in [(11, 1), (1, 2)] {
        let mut off = base(alg);
        off.ops[x].on = false;
        let mut zero = base(alg);
        zero.ops[x].level = 0.0;
        let (a, b) = (
            play(&off, 60, 4800, Tap::Mix),
            play(&zero, 60, 4800, Tap::Mix),
        );
        assert!(max_diff(&a, &b) <= 1e-6, "algorithm {alg}, {}", name(x));
        assert!(max_diff(&a, &play(&base(alg), 60, 4800, Tap::Mix)) > 1e-3);
    }
}
