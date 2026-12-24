//! Routing algorithms: carriers, modulation edges and smooth switching.
//!
//! The expected routing is written out here from the spec table, not read from the engine's
//! table, so a wrong row in the engine fails these tests.

use asd4op_engine::env::EnvParams;
use asd4op_engine::{
    ALGORITHMS, DEFAULT_ALGORITHM, Engine, NUM_ALGORITHMS, NUM_OPS, Patch, Tap, algorithm,
};

const SR: f32 = 48_000.0;

/// Common setup: attack 0, sustain 1.
const FLAT: EnvParams = EnvParams {
    attack_s: 0.0,
    decay_s: 0.1,
    sustain: 1.0,
    release_s: 0.05,
};

/// asd.4op's algorithm set as specified: (edges, carriers). `DC` means D modulates C.
const SPEC: [(&str, &str); 12] = [
    ("DC CB BA", "A"),
    ("DB CB BA", "A"),
    ("DC CA BA", "A"),
    ("DA CA BA", "A"),
    ("DC CB CA", "AB"),
    ("DC BA", "AC"),
    ("DC CB", "AB"),
    ("DB CB", "AB"),
    ("DC DB DA", "ABC"),
    ("DC", "ABC"),
    ("", "ABCD"),
    ("DC DB CA BA", "A"),
];

fn op(letter: char) -> usize {
    (letter as u8 - b'A') as usize
}

fn spec_edge(alg: usize, from: usize, to: usize) -> bool {
    SPEC[alg - 1].0.split_whitespace().any(|e| {
        let mut c = e.chars();
        (op(c.next().unwrap()), op(c.next().unwrap())) == (from, to)
    })
}

fn spec_carrier(alg: usize, x: usize) -> bool {
    SPEC[alg - 1].1.chars().any(|c| op(c) == x)
}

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

fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |m, s| m.max(s.abs()))
}

fn max_diff(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).fold(0.0, |m, (x, y)| m.max((x - y).abs()))
}

fn max_step(x: &[f32]) -> f32 {
    x.windows(2).fold(0.0, |m, w| m.max((w[1] - w[0]).abs()))
}

// AC1
#[test]
fn algorithms_table_is_well_formed() {
    assert_eq!(ALGORITHMS.len(), NUM_ALGORITHMS);
    assert_eq!(NUM_ALGORITHMS, 12);
    assert_eq!(DEFAULT_ALGORITHM, 4);
    for (i, a) in ALGORITHMS.iter().enumerate() {
        for b in &ALGORITHMS[..i] {
            assert!(a != b, "algorithm {} is a duplicate", i + 1);
        }
        assert!(a.carriers != 0, "algorithm {} has no carrier", i + 1);
        let mut modulators = 0u8;
        for (dst, &srcs) in a.mods.iter().enumerate() {
            for src in 0..NUM_OPS {
                if srcs & (1 << src) != 0 {
                    assert!(
                        src > dst,
                        "algorithm {}: {}>{}",
                        i + 1,
                        name(src),
                        name(dst)
                    );
                    modulators |= 1 << src;
                }
            }
        }
        assert_eq!(a.carriers & modulators, 0, "algorithm {}", i + 1);
        // Every operator is a carrier or reaches one: grow the set of operators that reach a
        // carrier until nothing changes.
        let mut reaches = a.carriers;
        loop {
            let before = reaches;
            for (dst, &srcs) in a.mods.iter().enumerate() {
                if reaches & (1 << dst) != 0 {
                    reaches |= srcs;
                }
            }
            if reaches == before {
                break;
            }
        }
        assert_eq!(reaches, 0b1111, "algorithm {}", i + 1);
    }
}

// AC2
#[test]
fn each_algorithm_hears_exactly_its_carriers() {
    for alg in 1..=NUM_ALGORITHMS {
        for x in 0..NUM_OPS {
            let mut p = base(alg);
            for (i, o) in p.ops.iter_mut().enumerate() {
                o.on = i == x;
            }
            let heard = peak(&play(&p, 60, 4800, Tap::Mix)) > 0.01;
            assert_eq!(heard, spec_carrier(alg, x), "algorithm {alg}, {}", name(x));
        }
    }
}

// AC3
#[test]
fn each_algorithm_modulates_exactly_its_edges() {
    for alg in 1..=NUM_ALGORITHMS {
        for x in 0..NUM_OPS {
            for y in (0..NUM_OPS).filter(|&y| y != x) {
                let mut p = base(alg);
                for (i, o) in p.ops.iter_mut().enumerate() {
                    o.on = i == x || i == y;
                }
                p.ops[x].level = 0.0;
                let without = play(&p, 60, 4800, Tap::Op(y));
                p.ops[x].level = 1.0;
                let with = play(&p, 60, 4800, Tap::Op(y));
                let case = format!("algorithm {alg}, {}>{}", name(x), name(y));
                if spec_edge(alg, x, y) {
                    assert!(max_diff(&without, &with) > 1e-3, "{case}: no modulation");
                } else {
                    assert_eq!(without, with, "{case}: unexpected modulation");
                }
            }
        }
    }
}

// AC4
#[test]
fn modulators_into_one_operator_sum() {
    let mut p = base(4);
    p.ops[3].on = false;
    let modulation = |b: f32, c: f32| {
        let mut q = p;
        q.ops[1].level = b;
        q.ops[2].level = c;
        play(&q, 60, 4800, Tap::Mod(0))
    };
    let (b, c, both) = (
        modulation(0.2, 0.0),
        modulation(0.0, 0.2),
        modulation(0.2, 0.2),
    );
    assert!(peak(&b) > 0.1 && peak(&c) > 0.1);
    let sum: Vec<f32> = b.iter().zip(&c).map(|(x, y)| x + y).collect();
    assert!(max_diff(&both, &sum) < 1e-5, "{}", max_diff(&both, &sum));
}

// AC12
#[test]
fn algorithm_switch_stays_finite() {
    let chord = [48, 52, 55, 60];
    for from in 1..=NUM_ALGORITHMS {
        for to in (1..=NUM_ALGORITHMS).filter(|&t| t != from) {
            let mut p = base(from);
            p.gain = 0.25;
            for o in &mut p.ops {
                o.level = 1.0;
                o.feedback = 0.5;
            }
            let mut e = Engine::new(SR);
            e.set_patch(&p);
            for k in chord {
                e.note_on(k, 1.0);
            }
            let mut buf = vec![0.0; 4800];
            e.render(&mut buf);
            p.algorithm = to as u8;
            e.set_patch(&p);
            e.render(&mut buf);
            assert!(buf.iter().all(|s| s.is_finite()), "{from} -> {to}");
            let limit = chord.len() as f32 * 4.0 * p.gain;
            assert!(peak(&buf) <= limit + 1e-4, "{from} -> {to}: {}", peak(&buf));
        }
    }
}

const OFFSETS: [usize; 4] = [1, 113, 1201, 3307];

/// Holds A2 on `before`, switches to `after`, and checks the jump at the switch is no bigger
/// than twice the steepest slope of the steady signal on either side.
fn assert_no_click(before: &Patch, after: &Patch, offset: usize, case: &str) {
    let mut e = Engine::new(SR);
    e.set_patch(before);
    e.note_on(45, 1.0);
    let mut pre = vec![0.0; 4800 + offset];
    e.render(&mut pre);
    e.set_patch(after);
    let mut post = vec![0.0; 9600];
    e.render(&mut post);

    let steady_before = max_step(&pre[pre.len() - 4800..]);
    let steady_after = max_step(&post[4800..]);
    let mut around = vec![pre[pre.len() - 1]];
    around.extend_from_slice(&post[..2048]);
    let at_switch = max_step(&around);
    let limit = 2.0 * steady_before.max(steady_after);
    assert!(
        at_switch <= limit,
        "{case}, offset {offset}: {at_switch} > {limit}"
    );
}

fn click_patch(alg: usize) -> Patch {
    base(alg) // ratios A1 B2 C3 D4, levels 0.5, feedback 0, gain 0 dB
}

// AC13
#[test]
fn algorithm_switch_has_no_discontinuity() {
    for from in 1..=NUM_ALGORITHMS {
        for to in (1..=NUM_ALGORITHMS).filter(|&t| t != from) {
            for offset in OFFSETS {
                let case = format!("{from} -> {to}");
                assert_no_click(&click_patch(from), &click_patch(to), offset, &case);
            }
        }
    }
}

// AC13
#[test]
fn on_off_toggle_has_no_discontinuity() {
    for alg in 1..=NUM_ALGORITHMS {
        for x in 0..NUM_OPS {
            let on = click_patch(alg);
            let mut off = on;
            off.ops[x].on = false;
            for offset in OFFSETS {
                let case = format!("algorithm {alg}, {} off", name(x));
                assert_no_click(&on, &off, offset, &case);
                let case = format!("algorithm {alg}, {} on", name(x));
                assert_no_click(&off, &on, offset, &case);
            }
        }
    }
}

// AC15 (engine part)
#[test]
fn algorithm_index_is_clamped() {
    assert_eq!(algorithm(0), &ALGORITHMS[0]);
    assert_eq!(algorithm(1), &ALGORITHMS[0]);
    assert_eq!(algorithm(12), &ALGORITHMS[11]);
    assert_eq!(algorithm(13), &ALGORITHMS[11]);
    assert_eq!(algorithm(u8::MAX), &ALGORITHMS[11]);
    for (wild, tame) in [(0u8, 1u8), (13, 12), (u8::MAX, 12)] {
        let mut p = base(wild as usize);
        p.algorithm = wild;
        let a = play(&p, 60, 2400, Tap::Mix);
        p.algorithm = tame;
        assert_eq!(a, play(&p, 60, 2400, Tap::Mix), "algorithm {wild}");
    }
}

#[test]
fn default_patch_is_the_prototype_routing() {
    let p = Patch::default();
    assert_eq!(p.algorithm, DEFAULT_ALGORITHM);
    assert_eq!(p.ops.len(), 4);
    assert!(p.ops.iter().all(|o| o.on && o.retrigger && !o.fixed));
    assert!(p.ops.iter().all(|o| o.phase == 0.0 && o.feedback == 0.0));
    assert_eq!((p.ops[2].level, p.ops[3].level), (0.0, 0.0));
}
