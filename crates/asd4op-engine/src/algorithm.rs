//! Routing algorithms: which operator modulates which, and which ones are heard.

use crate::{FmKind, NUM_OPS, OP_A, OP_B, OP_C, OP_D, Patch};

/// One routing algorithm. Operator X is bit `1 << X` (A = bit 0).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Algorithm {
    /// For each destination operator, the bitmask of the operators that modulate it.
    pub mods: [u8; NUM_OPS],
    /// Bitmask of the operators that are heard.
    pub carriers: u8,
}

const A: u8 = 1 << OP_A;
const B: u8 = 1 << OP_B;
const C: u8 = 1 << OP_C;
const D: u8 = 1 << OP_D;

const fn alg(mods: [u8; NUM_OPS], carriers: u8) -> Algorithm {
    Algorithm { mods, carriers }
}

pub const NUM_ALGORITHMS: usize = 12;

/// Algorithm numbers are 1-based. 4 is "D, C and B into A": with C and D at level 0 it is
/// the prototype's "B modulates A", so old projects sound the same.
pub const DEFAULT_ALGORITHM: u8 = 4;

/// asd.4op's algorithm set, the first eleven from most stacked to most parallel. The number is
/// saved in projects, so the order is frozen: never reorder or change a row; append new ones.
/// Edges only run from a later letter to an earlier one, so D, C, B, A is a valid order.
pub static ALGORITHMS: [Algorithm; NUM_ALGORITHMS] = [
    alg([B, C, D, 0], A),             // 1: D>C>B>A, one stack of four
    alg([B, C | D, 0, 0], A),         // 2: D and C into B, B into A
    alg([B | C, 0, D, 0], A),         // 3: D>C>A and B>A
    alg([B | C | D, 0, 0, 0], A),     // 4: D, C and B into A
    alg([C, C, D, 0], A | B),         // 5: D>C, C into A and B
    alg([B, 0, D, 0], A | C),         // 6: two pairs, B>A and D>C
    alg([0, C, D, 0], A | B),         // 7: D>C>B, and A
    alg([0, C | D, 0, 0], A | B),     // 8: D and C into B, and A
    alg([D, D, D, 0], A | B | C),     // 9: D into A, B and C
    alg([0, 0, D, 0], A | B | C),     // 10: D>C, and A, B
    alg([0, 0, 0, 0], A | B | C | D), // 11: all parallel
    alg([B | C, D, D, 0], A),         // 12: D into B and C, both into A
];

/// The algorithm with the given 1-based number. Out-of-range numbers are clamped into the
/// table, so no value from a host or a saved state can index outside it.
pub fn algorithm(number: u8) -> &'static Algorithm {
    let index = (number as usize).clamp(1, NUM_ALGORITHMS) - 1;
    &ALGORITHMS[index]
}

/// `edges[src][dst]`: how much of `src` goes to `dst`.
type Edges = [[f32; NUM_OPS]; NUM_OPS];

/// The routing as gains (0 = absent, 1 = present), so a change can morph instead of jump.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Routing {
    /// How much each operator moves the phase of each other.
    pub(crate) edge: Edges,
    /// How much each operator raises the frequency of each other, see [`FmKind::Up`]. An edge goes from
    /// one to the other as from one algorithm to another, so another kind of FM does not click.
    pub(crate) raising: Edges,
    pub(crate) carrier: [f32; NUM_OPS],
    /// How much each operator modulates itself, 0..=1. It is an edge from an operator to itself,
    /// so it glides like the others, and a turn of its knob does not click.
    pub(crate) feedback: [f32; NUM_OPS],
    pub(crate) on: [f32; NUM_OPS],
}

fn gain(present: bool) -> f32 {
    if present { 1.0 } else { 0.0 }
}

fn approach(cur: &mut [f32; NUM_OPS], target: &[f32; NUM_OPS], max_step: f32) {
    for (c, t) in cur.iter_mut().zip(target) {
        *c += (t - *c).clamp(-max_step, max_step);
    }
}

impl Routing {
    pub(crate) fn of(p: &Patch) -> Self {
        let a = algorithm(p.algorithm);
        let edges = |kind: FmKind| {
            std::array::from_fn(|src| {
                std::array::from_fn(|dst| {
                    gain(a.mods[dst] & (1 << src) != 0 && p.ops[src].fm == kind)
                })
            })
        };
        Self {
            edge: edges(FmKind::Phase),
            raising: edges(FmKind::Up),
            carrier: std::array::from_fn(|x| gain(a.carriers & (1 << x) != 0)),
            feedback: p.ops.map(|o| o.feedback.clamp(0.0, 1.0)),
            on: p.ops.map(|o| gain(o.on)),
        }
    }

    /// Move the gains one sample towards `target`, each by at most `max_step`.
    ///
    /// Edges go in two phases: edges that are going away fade out first, and only then do
    /// new edges fade in. Cross-fading both at once would briefly build a deeper chain than
    /// either routing has (for example C>B and B>A at half strength), which sounds as a
    /// burst of brightness in the middle of the switch.
    pub(crate) fn step(&mut self, target: &Self, max_step: f32) {
        let target_edges = || target.edge.iter().chain(&target.raising).flatten();
        let edges = self.edge.iter().chain(&self.raising).flatten();
        let removing = edges.zip(target_edges()).any(|(c, t)| c > t);
        let edges = self.edge.iter_mut().chain(&mut self.raising).flatten();
        for (c, t) in edges.zip(target_edges()) {
            if !removing || *c > *t {
                *c += (t - *c).clamp(-max_step, max_step);
            }
        }
        approach(&mut self.carrier, &target.carrier, max_step);
        approach(&mut self.feedback, &target.feedback, max_step);
        approach(&mut self.on, &target.on, max_step);
    }

    /// Whether an operator raises the frequency of another one.
    pub(crate) fn raises(&self) -> bool {
        self.raising.as_flattened().iter().any(|edge| *edge > 0.0)
    }
}
