//! What each operator plays: its shape, and how many and which partials.

use super::{Kind, ParamDef};
use crate::NUM_OPS;
use crate::wave::{DRAWN_COUNTS, PARTIAL_COUNTS, Series, Shape, Wave};

// Ids.
/// First of each operator's [`OP_WAVE_PARAMS`] parameters, in this order: shape, harmonics,
/// partials, series.
pub const OP_WAVE_BASE: [usize; NUM_OPS] = [270, 274, 278, 282];
pub const OP_WAVE_PARAMS: usize = 4;

/// The place of the highest count of [`PARTIAL_COUNTS`], which classic waves have at first.
const ALL_HARMONICS: f64 = (PARTIAL_COUNTS.len() - 1) as f64;
const LAST_DRAWN_COUNT: f64 = (DRAWN_COUNTS.len() - 1) as f64;

// A sine, as before there were other waves, so projects from before sound the same.
pub(super) const PARAMS: &[ParamDef] = &[
    p!(270, "A Shape", "Operator A", 0.0, 5.0, 0.0, Shape),
    p!(
        271,
        "A Harmonics",
        "Operator A",
        0.0,
        ALL_HARMONICS,
        ALL_HARMONICS,
        Harmonics
    ),
    p!(
        272,
        "A Partials",
        "Operator A",
        0.0,
        LAST_DRAWN_COUNT,
        LAST_DRAWN_COUNT,
        Partials
    ),
    p!(273, "A Series", "Operator A", 0.0, 2.0, 0.0, Series),
    p!(274, "B Shape", "Operator B", 0.0, 5.0, 0.0, Shape),
    p!(
        275,
        "B Harmonics",
        "Operator B",
        0.0,
        ALL_HARMONICS,
        ALL_HARMONICS,
        Harmonics
    ),
    p!(
        276,
        "B Partials",
        "Operator B",
        0.0,
        LAST_DRAWN_COUNT,
        LAST_DRAWN_COUNT,
        Partials
    ),
    p!(277, "B Series", "Operator B", 0.0, 2.0, 0.0, Series),
    p!(278, "C Shape", "Operator C", 0.0, 5.0, 0.0, Shape),
    p!(
        279,
        "C Harmonics",
        "Operator C",
        0.0,
        ALL_HARMONICS,
        ALL_HARMONICS,
        Harmonics
    ),
    p!(
        280,
        "C Partials",
        "Operator C",
        0.0,
        LAST_DRAWN_COUNT,
        LAST_DRAWN_COUNT,
        Partials
    ),
    p!(281, "C Series", "Operator C", 0.0, 2.0, 0.0, Series),
    p!(282, "D Shape", "Operator D", 0.0, 5.0, 0.0, Shape),
    p!(
        283,
        "D Harmonics",
        "Operator D",
        0.0,
        ALL_HARMONICS,
        ALL_HARMONICS,
        Harmonics
    ),
    p!(
        284,
        "D Partials",
        "Operator D",
        0.0,
        LAST_DRAWN_COUNT,
        LAST_DRAWN_COUNT,
        Partials
    ),
    p!(285, "D Series", "Operator D", 0.0, 2.0, 0.0, Series),
];

/// The count of partials that a Harmonics value stands for.
pub fn harmonics_count(step: f64) -> u16 {
    PARTIAL_COUNTS[place(step, PARTIAL_COUNTS.len())]
}

/// The count of partials that a Partials value stands for.
pub fn partials_count(step: f64) -> u16 {
    DRAWN_COUNTS[place(step, DRAWN_COUNTS.len())]
}

/// The Harmonics or Partials value of the count in `counts` nearest to a number.
pub(super) fn nearest_count(counts: &[u16], number: f64) -> Option<f64> {
    if !number.is_finite() || number < 0.5 {
        return None;
    }
    let distance = |count: &u16| (f64::from(*count) - number).abs();
    let nearest =
        (0..counts.len()).min_by(|a, b| distance(&counts[*a]).total_cmp(&distance(&counts[*b])));
    nearest.map(|place| place as f64)
}

fn place(step: f64, len: usize) -> usize {
    if step.is_nan() {
        len - 1
    } else {
        (step.round().max(0.0) as usize).min(len - 1)
    }
}

/// An operator's wave for its parameter values.
pub(super) fn wave(value: impl Fn(usize) -> f64, operator: usize) -> Wave {
    let base = OP_WAVE_BASE[operator];
    Wave {
        shape: Shape::from_step(value(base)),
        harmonics: harmonics_count(value(base + 1)),
        partials: partials_count(value(base + 2)),
        series: Series::from_step(value(base + 3)),
    }
}
