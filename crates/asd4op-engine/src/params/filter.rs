//! The filter and its envelope.

use super::{ENV_BASE, FILTER_ENV, Kind, ParamDef, cutoff_hz, envelope, switch};
use crate::Rules;
use crate::filter::{FilterPatch, FilterType};
use crate::saturation::SaturationCurve;

// Ids.
pub const FILTER_ON: usize = 150;
pub const FILTER_TYPE: usize = 151;
pub const FILTER_FREQUENCY: usize = 152;
pub const FILTER_RESONANCE: usize = 153;
pub const FILTER_DRIVE: usize = 154;
/// How far the envelope moves the frequency.
pub const FILTER_ENVELOPE: usize = 155;
pub const FILTER_ATTACK: usize = 156;
pub const FILTER_DECAY: usize = 157;
pub const FILTER_SUSTAIN: usize = 158;
pub const FILTER_RELEASE: usize = 159;
/// Falls off by 24 dB for each octave instead of 12.
pub const FILTER_STEEP: usize = 160;
/// The ladder in place of the type and the slope: off (0) or its poles.
pub const FILTER_LADDER: usize = 161;
/// How much each note is bent after the filter, whether that is on or not.
pub const FILTER_SATURATION: usize = 162;
pub const FILTER_SATURATION_CURVE: usize = 163;

/// The ends of the ranges of the ladder and of the curve. They can never change, so the numbers without a
/// meaning yet are room for those lists to grow, as with [`LAST_TARGET`](super::LAST_TARGET).
pub const LAST_LADDER: f64 = 15.0;
pub const LAST_SATURATION_CURVE: f64 = 15.0;
const _: () = assert!(SaturationCurve::ALL.len() <= LAST_SATURATION_CURVE as usize + 1);

/// The most poles of the ladder.
const MOST_POLES: f64 = 4.0;

/// The poles of the ladder that a value stands for, 0 for off, or `None` for a number that this asd.4op
/// does not know. The parameter keeps such a number, and the filter is not a ladder.
pub(super) fn poles(value: f64) -> Option<u8> {
    let number = value.round();
    (0.0..=MOST_POLES).contains(&number).then_some(number as u8)
}

/// What a number of poles is called.
pub(super) fn ladder_name(poles: u8) -> &'static str {
    ["off", "1 pole", "2 poles", "3 poles", "4 poles"][usize::from(poles).min(MOST_POLES as usize)]
}

/// The curve that a value stands for, or `None` for a number that this asd.4op does not know. The
/// parameter keeps such a number, and bends as a new sound does.
pub(super) fn saturation_curve(value: f64) -> Option<SaturationCurve> {
    SaturationCurve::from_number(value.round() as u8)
}

/// ln 50 / ln 1000, which is 1 kHz.
const FREQUENCY_1_KHZ: f64 = 0.566_323_334_778_673;

pub(super) const PARAMS: &[ParamDef] = &[
    // Off, so projects from before the filter sound the same.
    p!(150, "Filter On", "Filter", 0.0, 1.0, 0.0, Switch),
    p!(151, "Filter Type", "Filter", 0.0, 3.0, 0.0, FilterType),
    p!(
        152,
        "Filter Frequency",
        "Filter",
        0.0,
        1.0,
        FREQUENCY_1_KHZ,
        Cutoff
    ),
    p!(153, "Filter Resonance", "Filter", 0.0, 1.0, 0.0, Percent),
    p!(154, "Filter Drive", "Filter", 0.0, 1.0, 0.0, Percent),
    p!(
        155,
        "Filter Envelope",
        "Filter",
        -1.0,
        1.0,
        0.0,
        SignedPercent
    ),
    // The times and the level that an operator's envelope starts with.
    p!(156, "Filter Attack", "Filter", 0.0, 1.0, 0.1, Time), // 2 ms
    p!(157, "Filter Decay", "Filter", 0.0, 1.0, 0.416, Time), // 600 ms
    p!(158, "Filter Sustain", "Filter", 0.0, 1.0, 0.6, Percent),
    p!(159, "Filter Release", "Filter", 0.0, 1.0, 0.35, Time), // 300 ms
    p!(160, "Filter 24 dB", "Filter", 0.0, 1.0, 0.0, Switch),
    // Off, so sounds from before these came are as they were.
    p!(
        161,
        "Filter Ladder",
        "Filter",
        0.0,
        LAST_LADDER,
        0.0,
        Ladder
    ),
    p!(162, "Filter Saturation", "Filter", 0.0, 1.0, 0.0, Percent),
    p!(
        163,
        "Filter Saturation Curve",
        "Filter",
        0.0,
        LAST_SATURATION_CURVE,
        1.0,
        SaturationCurve
    ),
];

pub(super) fn patch(rules: Rules, value: impl Fn(usize) -> f64) -> FilterPatch {
    let env = [FILTER_ATTACK, FILTER_DECAY, FILTER_SUSTAIN, FILTER_RELEASE];
    FilterPatch {
        on: switch(value(FILTER_ON)),
        filter_type: FilterType::from_step(value(FILTER_TYPE)),
        steep: switch(value(FILTER_STEEP)),
        ladder: poles(value(FILTER_LADDER)).unwrap_or(0),
        hz: cutoff_hz(value(FILTER_FREQUENCY)) as f32,
        resonance: value(FILTER_RESONANCE) as f32,
        drive: value(FILTER_DRIVE) as f32,
        envelope: value(FILTER_ENVELOPE) as f32,
        env: envelope(rules, env.map(&value)),
        env_shape: super::envelope::shape(&value, ENV_BASE[FILTER_ENV]),
        saturation: value(FILTER_SATURATION) as f32,
        saturation_curve: saturation_curve(value(FILTER_SATURATION_CURVE)).unwrap_or_default(),
    }
}
