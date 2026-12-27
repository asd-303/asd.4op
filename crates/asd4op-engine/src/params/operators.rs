//! The gain, the operators and the algorithm.

use super::{FILTER_LADDER, FILTER_SATURATION_CURVE, Kind, LFO_RANDOM, ParamDef};
use crate::{FmKind, NUM_OPS};

// Ids.
pub const GAIN: usize = 0;
pub const ALGORITHM: usize = 16;
/// First parameter of operators A to D. Each has [`OP_PARAMS`] parameters in this order:
/// coarse, fine, level, attack, decay, sustain, release.
pub const OP_BASE: [usize; NUM_OPS] = [1, 8, 17, 24];
pub const OP_PARAMS: usize = 7;
/// First of each operator's [`OP_EXTRA_PARAMS`] further parameters, in this order: on, fixed,
/// fixed freq, fixed multi, phase, retrigger.
pub const OP_EXTRA_BASE: [usize; NUM_OPS] = [31, 37, 43, 49];
pub const OP_EXTRA_PARAMS: usize = 6;
/// Each operator's feedback. B's is the prototype's id 15, hence the order.
pub const OP_FEEDBACK: [usize; NUM_OPS] = [55, 15, 56, 57];
/// How far the velocity of a note lowers each operator's level, see [`OpPatch::level_by_velocity`].
///
/// [`OpPatch::level_by_velocity`]: crate::OpPatch::level_by_velocity
pub const OP_LEVEL_BY_VELOCITY: [usize; NUM_OPS] = [58, 60, 62, 64];
/// How far the key moves it, see [`OpPatch::level_by_key`].
///
/// [`OpPatch::level_by_key`]: crate::OpPatch::level_by_key
pub const OP_LEVEL_BY_KEY: [usize; NUM_OPS] = [59, 61, 63, 65];
/// Which operator restarts each of them, see [`OpPatch::sync`](crate::OpPatch::sync).
pub const OP_SYNC: [usize; NUM_OPS] = [66, 67, 68, 69];
/// How each of them acts on those it modulates, see [`OpPatch::fm`](crate::OpPatch::fm).
pub const OP_FM: [usize; NUM_OPS] = [70, 71, 72, 73];

/// 1000^(2/3) = 100 Hz exactly.
const FIXED_FREQ_100_HZ: f64 = 2.0 / 3.0;

pub(super) const PARAMS: &[ParamDef] = &[
    p!(0, "Gain", "", -48.0, 6.0, -12.0, Db),
    // Operator A: a carrier in every algorithm.
    p!(1, "A Coarse", "Operator A", 0.0, 48.0, 1.0, Coarse),
    p!(2, "A Fine", "Operator A", 0.0, 1000.0, 0.0, Fine),
    p!(3, "A Level", "Operator A", 0.0, 1.0, 1.0, Percent as Level),
    p!(4, "A Attack", "Operator A", 0.0, 1.0, 0.1, Time), // 2 ms
    p!(5, "A Decay", "Operator A", 0.0, 1.0, 0.416, Time), // 600 ms
    p!(6, "A Sustain", "Operator A", 0.0, 1.0, 0.6, Percent),
    p!(7, "A Release", "Operator A", 0.0, 1.0, 0.35, Time), // 300 ms
    // Operator B: modulates A in the default algorithm.
    p!(8, "B Coarse", "Operator B", 0.0, 48.0, 2.0, Coarse),
    p!(9, "B Fine", "Operator B", 0.0, 1000.0, 0.0, Fine),
    p!(
        10,
        "B Level",
        "Operator B",
        0.0,
        1.0,
        0.35,
        Percent as Level
    ),
    p!(11, "B Attack", "Operator B", 0.0, 1.0, 0.1, Time),
    p!(12, "B Decay", "Operator B", 0.0, 1.0, 0.448, Time), // 800 ms
    p!(13, "B Sustain", "Operator B", 0.0, 1.0, 0.2, Percent),
    p!(14, "B Release", "Operator B", 0.0, 1.0, 0.35, Time),
    p!(15, "B Feedback", "Operator B", 0.0, 1.0, 0.0, Percent),
    // Algorithm 4 contains the prototype's "B modulates A", so old projects sound the same.
    p!(16, "Algorithm", "", 1.0, 12.0, 4.0, Algorithm),
    // Operators C and D start at level 0, so they are silent until turned up.
    p!(17, "C Coarse", "Operator C", 0.0, 48.0, 1.0, Coarse),
    p!(18, "C Fine", "Operator C", 0.0, 1000.0, 0.0, Fine),
    p!(19, "C Level", "Operator C", 0.0, 1.0, 0.0, Percent as Level),
    p!(20, "C Attack", "Operator C", 0.0, 1.0, 0.1, Time),
    p!(21, "C Decay", "Operator C", 0.0, 1.0, 0.416, Time),
    p!(22, "C Sustain", "Operator C", 0.0, 1.0, 0.6, Percent),
    p!(23, "C Release", "Operator C", 0.0, 1.0, 0.35, Time),
    p!(24, "D Coarse", "Operator D", 0.0, 48.0, 1.0, Coarse),
    p!(25, "D Fine", "Operator D", 0.0, 1000.0, 0.0, Fine),
    p!(26, "D Level", "Operator D", 0.0, 1.0, 0.0, Percent as Level),
    p!(27, "D Attack", "Operator D", 0.0, 1.0, 0.1, Time),
    p!(28, "D Decay", "Operator D", 0.0, 1.0, 0.416, Time),
    p!(29, "D Sustain", "Operator D", 0.0, 1.0, 0.6, Percent),
    p!(30, "D Release", "Operator D", 0.0, 1.0, 0.35, Time),
    // Fixed: 1 = fixed frequency, 0 = ratio. Retrigger: 1 = restart the phase on each note,
    // 0 = free-running. The defaults (on, ratio, phase 0, retrigger) are the prototype's.
    p!(31, "A On", "Operator A", 0.0, 1.0, 1.0, Switch),
    p!(32, "A Fixed", "Operator A", 0.0, 1.0, 0.0, Switch),
    p!(
        33,
        "A Fixed Freq",
        "Operator A",
        0.0,
        1.0,
        FIXED_FREQ_100_HZ,
        Hz
    ),
    p!(34, "A Fixed Multi", "Operator A", 0.0, 4.0, 1.0, Multiplier),
    p!(35, "A Phase", "Operator A", 0.0, 360.0, 0.0, Degrees),
    p!(36, "A Retrigger", "Operator A", 0.0, 1.0, 1.0, Switch),
    p!(37, "B On", "Operator B", 0.0, 1.0, 1.0, Switch),
    p!(38, "B Fixed", "Operator B", 0.0, 1.0, 0.0, Switch),
    p!(
        39,
        "B Fixed Freq",
        "Operator B",
        0.0,
        1.0,
        FIXED_FREQ_100_HZ,
        Hz
    ),
    p!(40, "B Fixed Multi", "Operator B", 0.0, 4.0, 1.0, Multiplier),
    p!(41, "B Phase", "Operator B", 0.0, 360.0, 0.0, Degrees),
    p!(42, "B Retrigger", "Operator B", 0.0, 1.0, 1.0, Switch),
    p!(43, "C On", "Operator C", 0.0, 1.0, 1.0, Switch),
    p!(44, "C Fixed", "Operator C", 0.0, 1.0, 0.0, Switch),
    p!(
        45,
        "C Fixed Freq",
        "Operator C",
        0.0,
        1.0,
        FIXED_FREQ_100_HZ,
        Hz
    ),
    p!(46, "C Fixed Multi", "Operator C", 0.0, 4.0, 1.0, Multiplier),
    p!(47, "C Phase", "Operator C", 0.0, 360.0, 0.0, Degrees),
    p!(48, "C Retrigger", "Operator C", 0.0, 1.0, 1.0, Switch),
    p!(49, "D On", "Operator D", 0.0, 1.0, 1.0, Switch),
    p!(50, "D Fixed", "Operator D", 0.0, 1.0, 0.0, Switch),
    p!(
        51,
        "D Fixed Freq",
        "Operator D",
        0.0,
        1.0,
        FIXED_FREQ_100_HZ,
        Hz
    ),
    p!(52, "D Fixed Multi", "Operator D", 0.0, 4.0, 1.0, Multiplier),
    p!(53, "D Phase", "Operator D", 0.0, 360.0, 0.0, Degrees),
    p!(54, "D Retrigger", "Operator D", 0.0, 1.0, 1.0, Switch),
    // Feedback works on every operator, in every algorithm. B's is id 15, further up.
    p!(55, "A Feedback", "Operator A", 0.0, 1.0, 0.0, Percent),
    p!(56, "C Feedback", "Operator C", 0.0, 1.0, 0.0, Percent),
    p!(57, "D Feedback", "Operator D", 0.0, 1.0, 0.0, Percent),
    // At 0 a level is the same for every note, as it was before these came.
    by_note(58, "A Level by Velocity", "Operator A"),
    by_note(59, "A Level by Key", "Operator A"),
    by_note(60, "B Level by Velocity", "Operator B"),
    by_note(61, "B Level by Key", "Operator B"),
    by_note(62, "C Level by Velocity", "Operator C"),
    by_note(63, "C Level by Key", "Operator C"),
    by_note(64, "D Level by Velocity", "Operator D"),
    by_note(65, "D Level by Key", "Operator D"),
    // All letters have a number, also those that cannot lead, which leave the operator as it is: the
    // range can never change. So D has one too.
    p!(66, "A Sync", "Operator A", 0.0, 4.0, 0.0, Sync),
    p!(67, "B Sync", "Operator B", 0.0, 4.0, 0.0, Sync),
    p!(68, "C Sync", "Operator C", 0.0, 4.0, 0.0, Sync),
    p!(69, "D Sync", "Operator D", 0.0, 4.0, 0.0, Sync),
    // At 0 a modulator moves the phase, as all did before these came. A modulates nothing in any
    // algorithm, and has one for those that may come.
    p!(70, "A FM", "Operator A", 0.0, LAST_FM_KIND, 0.0, Fm),
    p!(71, "B FM", "Operator B", 0.0, LAST_FM_KIND, 0.0, Fm),
    p!(72, "C FM", "Operator C", 0.0, LAST_FM_KIND, 0.0, Fm),
    p!(73, "D FM", "Operator D", 0.0, LAST_FM_KIND, 0.0, Fm),
];

/// The end of the range of the parameters that hold a kind of FM. It can never change, so the numbers
/// without a kind yet are room for that list to grow, as with [`LAST_TARGET`](super::LAST_TARGET).
pub const LAST_FM_KIND: f64 = 7.0;
const _: () = assert!(FmKind::ALL.len() <= LAST_FM_KIND as usize + 1);

/// The kind of FM that a value stands for, or `None` for a number that this asd.4op does not know. The
/// parameter keeps such a number, and plays as phase modulation.
pub(super) fn fm_kind(value: f64) -> Option<FmKind> {
    FmKind::from_number(value.round() as u8)
}

/// What a value of Sync is called, from 0 on.
pub(super) const SYNCS: [&str; NUM_OPS + 1] = ["off", "A", "B", "C", "D"];

/// The values that a parameter can be set to if its range has others too, which do nothing: for an
/// operator's Sync off and the operators after it, for its FM the kinds there are, if it modulates any,
/// and for the ladder, the curve of the saturation and the LFO's random levels those there are.
pub fn choices(id: usize) -> Option<&'static [f64]> {
    const SYNC: [&[f64]; NUM_OPS] = [&[0.0, 2.0, 3.0, 4.0], &[0.0, 3.0, 4.0], &[0.0, 4.0], &[0.0]];
    const FM: [&[f64]; NUM_OPS] = [&[0.0], &[0.0, 1.0], &[0.0, 1.0], &[0.0, 1.0]];
    const OTHERS: [(&usize, &[f64]); 3] = [
        (&LFO_RANDOM, &[0.0, 1.0, 2.0]),
        (&FILTER_LADDER, &[0.0, 1.0, 2.0, 3.0, 4.0]),
        (&FILTER_SATURATION_CURVE, &[0.0, 1.0, 2.0, 3.0]),
    ];
    let operators = OP_SYNC.iter().zip(SYNC).chain(OP_FM.iter().zip(FM));
    let mut all = operators.chain(OTHERS);
    let (_, choices) = all.find(|(own, _)| **own == id)?;
    Some(choices)
}

/// The operator that a value of Sync stands for.
pub(super) fn leader(value: f64) -> Option<usize> {
    let place = (value.round().max(0.0) as usize).min(NUM_OPS);
    place.checked_sub(1)
}

const fn by_note(id: usize, name: &'static str, module: &'static str) -> ParamDef {
    ParamDef {
        id,
        name,
        module,
        min: -1.0,
        max: 1.0,
        default: 0.0,
        kind: Kind::SignedPercent,
        shown_as: Kind::SignedPercent,
    }
}
