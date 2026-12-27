//! The LFO.

use super::{Kind, LAST_TARGET, ParamDef, lfo_hz, note_beats, switch, target};
use crate::{Lfo, LfoRate, LfoShape, MAX_STEPS, Random, Route, Rules, Steps, Target};

// Ids.
pub const LFO_ON: usize = 120;
pub const LFO_SHAPE: usize = 121;
pub const LFO_RATE: usize = 122;
pub const LFO_SYNC: usize = 123;
/// Takes the place of [`LFO_RATE`] while [`LFO_SYNC`] is on.
pub const LFO_SYNCED_RATE: usize = 124;
pub const LFO_AMOUNT: usize = 125;
pub const LFO_PHASE: usize = 126;
pub const LFO_FADE_IN: usize = 127;
pub const LFO_TARGET: usize = 128;
/// While it is on, the steps take the place of [`LFO_SHAPE`]. They are not one of its numbers:
/// hosts may record automation as a share of the range, so a longer range would turn recorded
/// shapes into others.
pub const LFO_STEPS_ON: usize = 129;
pub const LFO_STEP_COUNT: usize = 130;
/// The level of the first of [`MAX_STEPS`] steps. The others follow it.
pub const LFO_STEP_BASE: usize = 131;
/// While it is not off, random levels take the place of [`LFO_SHAPE`], and of the steps too. A
/// parameter of its own for the same reason as [`LFO_STEPS_ON`]. It keeps a number that this asd.4op does
/// not know, which plays as off.
pub const LFO_RANDOM: usize = 147;
/// What the LFO moves beside [`LFO_TARGET`], and how far.
pub const LFO_TARGET_2: usize = 148;
pub const LFO_AMOUNT_2: usize = 149;

/// log(250) / log(1000).
const RATE_5_HZ: f64 = 0.799_313_336_224_012_5;
const LAST_SHAPE: f64 = (LfoShape::ALL.len() - 1) as f64;
/// The end of the range of [`LFO_RANDOM`]. It can never change, so the numbers without random levels yet are
/// room for that list to grow, as with [`LAST_TARGET`].
pub const LAST_RANDOM: f64 = 15.0;
const _: () = assert!(Random::ALL.len() <= LAST_RANDOM as usize);
const LAST_NOTE_LENGTH: f64 = (super::NOTE_LENGTHS.len() - 1) as f64;
const QUARTER_NOTE: f64 = 12.0;
const PITCH: f64 = Target::Pitch as u8 as f64;
const MOST_STEPS: f64 = MAX_STEPS as f64;

pub(super) const PARAMS: &[ParamDef] = &[
    p!(120, "LFO On", "LFO", 0.0, 1.0, 1.0, Switch),
    p!(121, "LFO Shape", "LFO", 0.0, LAST_SHAPE, 0.0, LfoShape),
    p!(122, "LFO Rate", "LFO", 0.0, 1.0, RATE_5_HZ, LfoRate),
    p!(123, "LFO Sync", "LFO", 0.0, 1.0, 0.0, Switch),
    p!(
        124,
        "LFO Synced Rate",
        "LFO",
        0.0,
        LAST_NOTE_LENGTH,
        QUARTER_NOTE,
        NoteLength
    ),
    // At 0 it moves nothing, so projects from before the LFO sound the same.
    p!(125, "LFO Amount", "LFO", -1.0, 1.0, 0.0, SignedPercent),
    p!(126, "LFO Phase", "LFO", 0.0, 360.0, 0.0, Degrees),
    p!(127, "LFO Fade In", "LFO", 0.0, 1.0, 0.0, Time),
    p!(128, "LFO Target", "LFO", 0.0, LAST_TARGET, PITCH, Target),
    p!(129, "LFO Steps On", "LFO", 0.0, 1.0, 0.0, Switch),
    p!(
        130,
        "LFO Step Count",
        "LFO",
        1.0,
        MOST_STEPS,
        MOST_STEPS,
        Voices
    ),
    p!(131, "LFO Step 1", "LFO", -1.0, 1.0, 0.0, SignedPercent),
    p!(132, "LFO Step 2", "LFO", -1.0, 1.0, 0.0, SignedPercent),
    p!(133, "LFO Step 3", "LFO", -1.0, 1.0, 0.0, SignedPercent),
    p!(134, "LFO Step 4", "LFO", -1.0, 1.0, 0.0, SignedPercent),
    p!(135, "LFO Step 5", "LFO", -1.0, 1.0, 0.0, SignedPercent),
    p!(136, "LFO Step 6", "LFO", -1.0, 1.0, 0.0, SignedPercent),
    p!(137, "LFO Step 7", "LFO", -1.0, 1.0, 0.0, SignedPercent),
    p!(138, "LFO Step 8", "LFO", -1.0, 1.0, 0.0, SignedPercent),
    p!(139, "LFO Step 9", "LFO", -1.0, 1.0, 0.0, SignedPercent),
    p!(140, "LFO Step 10", "LFO", -1.0, 1.0, 0.0, SignedPercent),
    p!(141, "LFO Step 11", "LFO", -1.0, 1.0, 0.0, SignedPercent),
    p!(142, "LFO Step 12", "LFO", -1.0, 1.0, 0.0, SignedPercent),
    p!(143, "LFO Step 13", "LFO", -1.0, 1.0, 0.0, SignedPercent),
    p!(144, "LFO Step 14", "LFO", -1.0, 1.0, 0.0, SignedPercent),
    p!(145, "LFO Step 15", "LFO", -1.0, 1.0, 0.0, SignedPercent),
    p!(146, "LFO Step 16", "LFO", -1.0, 1.0, 0.0, SignedPercent),
    p!(147, "LFO Random", "LFO", 0.0, LAST_RANDOM, 0.0, Random),
    p!(148, "LFO Target 2", "LFO", 0.0, LAST_TARGET, 0.0, Target),
    p!(149, "LFO Amount 2", "LFO", -1.0, 1.0, 0.0, SignedPercent),
];

/// The LFO for a set of parameter values, looked up by id.
pub(super) fn lfo(rules: Rules, value: impl Fn(usize) -> f64) -> Lfo {
    Lfo {
        on: switch(value(LFO_ON)),
        shape: LfoShape::from_number(value(LFO_SHAPE).round() as u8),
        steps: Steps {
            on: switch(value(LFO_STEPS_ON)),
            count: value(LFO_STEP_COUNT).round() as u8,
            levels: std::array::from_fn(|step| value(LFO_STEP_BASE + step) as f32),
        },
        random: Random::from_number(value(LFO_RANDOM).round() as u8),
        rate: if switch(value(LFO_SYNC)) {
            LfoRate::Synced {
                beats: note_beats(value(LFO_SYNCED_RATE)),
            }
        } else {
            LfoRate::Free {
                hz: lfo_hz(value(LFO_RATE)) as f32,
            }
        },
        amount: value(LFO_AMOUNT) as f32,
        phase: value(LFO_PHASE) as f32,
        fade_in_s: (rules.time_to_ms(value(LFO_FADE_IN)) / 1000.0) as f32,
        target: target(value(LFO_TARGET)),
        second: Route {
            target: target(value(LFO_TARGET_2)),
            amount: value(LFO_AMOUNT_2) as f32,
        },
    }
}
