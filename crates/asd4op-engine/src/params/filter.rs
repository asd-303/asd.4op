//! The filter and its envelope.

use super::{ENV_BASE, FILTER_ENV, Kind, ParamDef, cutoff_hz, envelope, switch};
use crate::Rules;
use crate::filter::{FilterPatch, FilterType};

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
];

pub(super) fn patch(rules: Rules, value: impl Fn(usize) -> f64) -> FilterPatch {
    let env = [FILTER_ATTACK, FILTER_DECAY, FILTER_SUSTAIN, FILTER_RELEASE];
    FilterPatch {
        on: switch(value(FILTER_ON)),
        filter_type: FilterType::from_step(value(FILTER_TYPE)),
        steep: switch(value(FILTER_STEEP)),
        hz: cutoff_hz(value(FILTER_FREQUENCY)) as f32,
        resonance: value(FILTER_RESONANCE) as f32,
        drive: value(FILTER_DRIVE) as f32,
        envelope: value(FILTER_ENVELOPE) as f32,
        env: envelope(rules, env.map(&value)),
        env_shape: super::envelope::shape(&value, ENV_BASE[FILTER_ENV]),
    }
}
