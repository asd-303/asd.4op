//! The laws and numbers of the ladder and of the saturation of a note, all in one place: how far their
//! knobs go, where they hold a sound, and how loud they leave it. The parts that go by them are in
//! [`crate::ladder`] and [`crate::saturation`].

use std::f32::consts::FRAC_1_SQRT_2;

/// The height that the limit after the first stage of the ladder holds a sound at.
pub(crate) const LIMIT: f32 = FRAC_1_SQRT_2;
/// How much louder a sound goes into the ladder without drive. It makes up for what the loop takes, and
/// has a wave of full height reach the limit.
const INTO_THE_LADDER: f32 = 1.8;

/// The stages of the ladder follow their input later than ideal ones, by so many seconds. So each of
/// them loses a little, more the higher the cutoff is, and the loop can no longer sound by itself where
/// that adds up to more than it gains.
pub(crate) const LOSS_S: f64 = 2.15e-6;

/// The loop gain never rises above this over the cutoff, both in hertz: high up a stronger loop would
/// only take away what is left of the sound.
const MOST_FEEDBACK_HZ: f32 = 86_000.0;
/// The loop gain with the resonance at 0, and how often the knob doubles it on its way up: evenly at
/// first, and more towards the end. It is 4 at 70 %, where an ideal ladder begins to sound by itself, and
/// 16 at the end.
const LEAST_FEEDBACK: f32 = 0.35;
const FEEDBACK_OCTAVES: [f32; 2] = [3.87, 1.64];

/// How often full drive doubles what goes into the ladder: 24 dB, as with the other kinds of filter.
const PUSH_OCTAVES: f32 = 4.0;
/// The level after the ladder goes down by this power of what drive adds before it.
const PUSH_MADE_UP: f32 = 0.333;

/// How much of its input the ladder gives back, as the gain of the loop, for the resonance 0..=1.
pub(crate) fn feedback(resonance: f32, hz: f32) -> f32 {
    let [even, more] = FEEDBACK_OCTAVES;
    let octaves = (even + more * resonance) * resonance;
    (LEAST_FEEDBACK * octaves.exp2()).min(MOST_FEEDBACK_HZ / hz)
}

/// What a sound is multiplied by before the ladder and after it, for the drive 0..=1.
pub(crate) fn push(drive: f32) -> [f32; 2] {
    let push = (drive * PUSH_OCTAVES).exp2();
    [INTO_THE_LADDER * push, push.powf(-PUSH_MADE_UP)]
}

/// Full saturation bends a wave as if it was this many times higher, which is 24 dB.
const MOST_SATURATION: f32 = 16.0;
/// Less than this bends nothing that could be measured.
const LEAST_SATURATION: f32 = 1e-3;

/// How many times higher a sound goes into the curve of the saturation than it is, for an amount of
/// 0..=1. From next to nothing on, so that turning it up from 0 is no step.
pub(crate) fn into_the_curve(amount: f32) -> f32 {
    ((1.0 + MOST_SATURATION).powf(amount) - 1.0).max(LEAST_SATURATION)
}

/// How many times further up than down the lopsided curve goes.
pub(crate) const LOPSIDED: f32 = 7.0;

/// What a lopsided curve does to the middle of a wave is taken away again below this frequency.
pub(crate) const MIDDLE_HZ: f32 = 15.0;
/// All of it where a sound goes into the curve this many times higher, and less below.
pub(crate) const MIDDLE_FROM: f32 = 0.1;
