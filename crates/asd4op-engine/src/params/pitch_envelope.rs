//! The pitch envelope.

use super::envelope::{LOOP_ONE_BEAT, QUARTER_NOTE, looping};
use super::{Kind, ParamDef, switch};
use crate::{PitchEnvelope, Rules, Target};

// Ids.
pub const PITCH_ON: usize = 100;
pub const PITCH_AMOUNT: usize = 101;
pub const PITCH_ATTACK: usize = 102;
pub const PITCH_DECAY: usize = 103;
pub const PITCH_TARGET: usize = 104;
pub const PITCH_INITIAL: usize = 105;
pub const PITCH_SUSTAIN: usize = 106;
pub const PITCH_END: usize = 107;
pub const PITCH_RELEASE: usize = 108;
pub const PITCH_ATTACK_CURVE: usize = 109;
pub const PITCH_DECAY_CURVE: usize = 110;
pub const PITCH_RELEASE_CURVE: usize = 111;
/// How it loops. The next two are how long a loop is, in beats and in steps of the song.
pub const PITCH_LOOP: usize = 112;
pub const PITCH_LOOP_BEATS: usize = 113;
pub const PITCH_LOOP_STEP: usize = 114;
pub const PITCH_TIME_BY_VELOCITY: usize = 115;
pub const PITCH_TIME_BY_KEY: usize = 116;

/// The place of one shot among the ways to loop.
const ONE_SHOT: f64 = 4.0;

/// The defaults are the envelope asd.4op always had, so old projects sound the same: with no amount
/// it does nothing, and as a one shot it runs on when the key is let go.
pub(super) const PARAMS: &[ParamDef] = &[
    p!(100, "Pitch On", "Pitch", 0.0, 1.0, 1.0, Switch),
    p!(101, "Pitch Amount", "Pitch", -60.0, 60.0, 0.0, Semitones),
    p!(102, "Pitch Attack", "Pitch", 0.0, 1.0, 0.0, Time),
    p!(103, "Pitch Decay", "Pitch", 0.0, 1.0, 0.266, Time), // 100 ms
    p!(104, "Pitch Target", "Pitch", 1.0, 5.0, 1.0, Pitches),
    p!(105, "Pitch Initial", "Pitch", -96.0, 96.0, 0.0, Semitones),
    p!(106, "Pitch Sustain", "Pitch", -96.0, 96.0, 0.0, Semitones),
    p!(107, "Pitch End", "Pitch", -96.0, 96.0, 0.0, Semitones),
    p!(108, "Pitch Release", "Pitch", 0.0, 1.0, 0.266, Time),
    p!(
        109,
        "Pitch Attack Curve",
        "Pitch",
        -1.0,
        1.0,
        0.0,
        SignedPercent
    ),
    p!(
        110,
        "Pitch Decay Curve",
        "Pitch",
        -1.0,
        1.0,
        1.0,
        SignedPercent
    ),
    p!(
        111,
        "Pitch Release Curve",
        "Pitch",
        -1.0,
        1.0,
        1.0,
        SignedPercent
    ),
    p!(112, "Pitch Loop", "Pitch", 0.0, 4.0, ONE_SHOT, Loop),
    p!(
        113,
        "Pitch Loop Beats",
        "Pitch",
        0.0,
        1.0,
        LOOP_ONE_BEAT,
        Beats
    ),
    p!(
        114,
        "Pitch Loop Step",
        "Pitch",
        0.0,
        21.0,
        QUARTER_NOTE,
        NoteLength
    ),
    p!(
        115,
        "Pitch Time by Velocity",
        "Pitch",
        -1.0,
        1.0,
        0.0,
        SignedPercent
    ),
    p!(
        116,
        "Pitch Time by Key",
        "Pitch",
        -1.0,
        1.0,
        0.0,
        SignedPercent
    ),
];

pub(super) fn pitch_envelope(rules: Rules, value: impl Fn(usize) -> f64) -> PitchEnvelope {
    let seconds = |id: usize| (rules.time_to_ms(value(id)) / 1000.0) as f32;
    let number = |id: usize| value(id) as f32;
    PitchEnvelope {
        on: switch(value(PITCH_ON)),
        initial: number(PITCH_INITIAL),
        amount: number(PITCH_AMOUNT),
        sustain: number(PITCH_SUSTAIN),
        end: number(PITCH_END),
        attack_s: seconds(PITCH_ATTACK),
        decay_s: seconds(PITCH_DECAY),
        release_s: seconds(PITCH_RELEASE),
        attack_curve: number(PITCH_ATTACK_CURVE),
        decay_curve: number(PITCH_DECAY_CURVE),
        release_curve: number(PITCH_RELEASE_CURVE),
        looping: looping(
            value(PITCH_LOOP),
            value(PITCH_LOOP_BEATS),
            value(PITCH_LOOP_STEP),
        ),
        time_by_velocity: number(PITCH_TIME_BY_VELOCITY),
        time_by_key: number(PITCH_TIME_BY_KEY),
        target: Target::from_number(value(PITCH_TARGET).round() as u8),
    }
}
