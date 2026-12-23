//! The levels, curves, loops and time scaling of the five envelopes, those of operators A to D and
//! the filter's, and the time of all envelopes together.

use super::{Kind, ParamDef, note_beats};
use crate::env::{EnvShape, Looping};

// Ids.
/// Multiplies the times of every envelope.
pub const ENVELOPE_TIME: usize = 300;
/// First of each envelope's [`ENV_PARAMS`] parameters: those of operators A to D, then the
/// filter's, at [`FILTER_ENV`]. In this order: initial, peak and end level; attack, decay and
/// release curve; loop, loop beats, loop step; time by velocity, time by key.
pub const ENV_BASE: [usize; 5] = [304, 320, 336, 352, 368];
pub const ENV_PARAMS: usize = 11;
/// The place of the filter's envelope in [`ENV_BASE`].
pub const FILTER_ENV: usize = 4;

/// 10^(3 × 2/3 - 2) = 100 %.
const TIME_100_PERCENT: f64 = 2.0 / 3.0;
/// One beat.
pub(super) const LOOP_ONE_BEAT: f64 = 0.5;
/// The place of 1/4 among the note lengths.
pub(super) const QUARTER_NOTE: f64 = 12.0;

const fn def(
    id: usize,
    name: &'static str,
    module: &'static str,
    (min, max, default): (f64, f64, f64),
    kind: Kind,
) -> ParamDef {
    ParamDef {
        id,
        name,
        module,
        min,
        max,
        default,
        kind,
        shown_as: kind,
    }
}

/// The defaults are the envelope asd.4op always had, so projects from before sound the same.
macro_rules! envelope {
    ($base:literal, $who:literal, $module:literal) => {
        [
            def(
                $base,
                concat!($who, " Initial"),
                $module,
                (0.0, 1.0, 0.0),
                Kind::Percent,
            ),
            def(
                $base + 1,
                concat!($who, " Peak"),
                $module,
                (0.0, 1.0, 1.0),
                Kind::Percent,
            ),
            def(
                $base + 2,
                concat!($who, " End"),
                $module,
                (0.0, 1.0, 0.0),
                Kind::Percent,
            ),
            def(
                $base + 3,
                concat!($who, " Attack Curve"),
                $module,
                (-1.0, 1.0, 0.0),
                Kind::SignedPercent,
            ),
            def(
                $base + 4,
                concat!($who, " Decay Curve"),
                $module,
                (-1.0, 1.0, 1.0),
                Kind::SignedPercent,
            ),
            def(
                $base + 5,
                concat!($who, " Release Curve"),
                $module,
                (-1.0, 1.0, 1.0),
                Kind::SignedPercent,
            ),
            def(
                $base + 6,
                concat!($who, " Loop"),
                $module,
                (0.0, 4.0, 0.0),
                Kind::Loop,
            ),
            def(
                $base + 7,
                concat!($who, " Loop Beats"),
                $module,
                (0.0, 1.0, LOOP_ONE_BEAT),
                Kind::Beats,
            ),
            def(
                $base + 8,
                concat!($who, " Loop Step"),
                $module,
                (0.0, 21.0, QUARTER_NOTE),
                Kind::NoteLength,
            ),
            def(
                $base + 9,
                concat!($who, " Time by Velocity"),
                $module,
                (-1.0, 1.0, 0.0),
                Kind::SignedPercent,
            ),
            def(
                $base + 10,
                concat!($who, " Time by Key"),
                $module,
                (-1.0, 1.0, 0.0),
                Kind::SignedPercent,
            ),
        ]
    };
}

const ENVELOPES: [[ParamDef; ENV_PARAMS]; 5] = [
    envelope!(304, "A", "Operator A"),
    envelope!(320, "B", "Operator B"),
    envelope!(336, "C", "Operator C"),
    envelope!(352, "D", "Operator D"),
    envelope!(368, "Filter", "Filter"),
];

const TIME: ParamDef = def(
    ENVELOPE_TIME,
    "Envelope Time",
    "",
    (0.0, 1.0, TIME_100_PERCENT),
    Kind::EnvelopeTime,
);

pub(super) const PARAMS: &[ParamDef] = &{
    let mut table = [TIME; 1 + ENVELOPES.len() * ENV_PARAMS];
    let mut n = 0;
    while n < ENVELOPES.len() * ENV_PARAMS {
        let (envelope, place) = (n / ENV_PARAMS, n % ENV_PARAMS);
        let def = ENVELOPES[envelope][place];
        assert!(def.id == ENV_BASE[envelope] + place);
        table[1 + n] = def;
        n += 1;
    }
    table
};

const SHORTEST_LOOP_BEATS: f64 = 1.0 / 16.0;
const LONGEST_LOOP_BEATS: f64 = 16.0;

/// Loop Beats knob position (0..=1) to beats, on a log curve so each halving gets as much of
/// the knob.
pub fn loop_beats(v: f64) -> f64 {
    let range = LONGEST_LOOP_BEATS / SHORTEST_LOOP_BEATS;
    SHORTEST_LOOP_BEATS * range.powf(v.clamp(0.0, 1.0))
}

/// Beats to Loop Beats knob position (0..=1).
pub fn beats_to_loop(beats: f64) -> f64 {
    let range = LONGEST_LOOP_BEATS / SHORTEST_LOOP_BEATS;
    ((beats / SHORTEST_LOOP_BEATS).ln() / range.ln()).clamp(0.0, 1.0)
}

/// Envelope Time knob position (0..=1) to the factor of the times, 0.01..=10, on a log curve
/// so each decade gets a third of the knob.
pub fn time_factor(v: f64) -> f64 {
    10f64.powf(3.0 * v.clamp(0.0, 1.0) - 2.0)
}

/// The factor of the times to Envelope Time knob position (0..=1).
pub fn factor_to_time(factor: f64) -> f64 {
    ((factor.log10() + 2.0) / 3.0).clamp(0.0, 1.0)
}

/// How an envelope loops, from its three parameters: the way, the beats and the step.
pub(super) fn looping(way: f64, beats: f64, step: f64) -> Looping {
    // Hosts may send fractional values to a stepped parameter.
    match way.round() as i32 {
        1 => Looping::Free,
        2 => Looping::Beats(loop_beats(beats) as f32),
        3 => Looping::Synced(note_beats(step) as f32),
        4 => Looping::OneShot,
        _ => Looping::Off,
    }
}

/// The envelope whose parameters start at `base`.
pub(super) fn shape(value: impl Fn(usize) -> f64, base: usize) -> EnvShape {
    let [
        initial,
        peak,
        end,
        attack,
        decay,
        release,
        way,
        beats,
        step,
        velocity,
        key,
    ] = std::array::from_fn(|n| value(base + n) as f32);
    EnvShape {
        initial,
        peak,
        end,
        attack_curve: attack,
        decay_curve: decay,
        release_curve: release,
        looping: looping(way.into(), beats.into(), step.into()),
        time_by_velocity: velocity,
        time_by_key: key,
    }
}
