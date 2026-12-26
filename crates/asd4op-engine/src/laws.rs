//! The laws and numbers of the ladder and of the saturation of a note, all in one place: how far their
//! knobs go, where they hold a sound, and how loud they leave it. The parts that go by them are in
//! [`crate::ladder`] and [`crate::saturation`].

use std::f32::consts::FRAC_1_SQRT_2;

/// The height that the limit after the first stage of the ladder holds a sound at.
pub(crate) const LIMIT: f32 = FRAC_1_SQRT_2;
/// How much louder a sound goes into the ladder without drive. It makes up for what the loop takes, and
/// has a wave of full height go past the limit.
const INTO_THE_LADDER: f32 = 1.98;

/// The stages of the ladder follow their input later than ideal ones, by so many seconds. So each of
/// them loses a little, more the higher the cutoff is, and the loop can no longer sound by itself where
/// that adds up to more than it gains.
pub(crate) const LOSS_S: f64 = 2.15e-6;

/// The loop gain with the resonance at 0 and at 100 %.
const LEAST_FEEDBACK: f32 = 0.35;
const MOST_FEEDBACK: f32 = 16.0;
/// Around here, where the ladder is about to sound by itself, the knob goes slowly: a resonance, and the
/// loop gain there and how fast that rises with it.
const TURNING: f32 = 0.6;
const TURNING_FEEDBACK: f32 = 4.1;
const TURNING_SLOPE: f32 = 3.0;
/// The loop gain never rises above this over the cutoff, both in hertz: high up a stronger loop would
/// only take away what is left of the sound.
const MOST_FEEDBACK_HZ: f32 = 86_000.0;

/// How often full drive doubles what goes into the ladder: 24 dB, as with the other kinds of filter.
const PUSH_OCTAVES: f32 = 4.0;
/// The level after the ladder goes down by this power of what drive adds before it, because the limit
/// makes a wave squarer, and so louder at the same height.
const PUSH_MADE_UP: f32 = 1.0 / 3.0;

/// How much of its input the ladder gives back, as the gain of the loop, for the resonance 0..=1.
pub(crate) fn feedback(resonance: f32, hz: f32) -> f32 {
    const DOWN: f32 =
        (TURNING_FEEDBACK - LEAST_FEEDBACK - TURNING_SLOPE * TURNING) / (TURNING * TURNING);
    const ABOVE: f32 = 1.0 - TURNING;
    const UP: f32 =
        (MOST_FEEDBACK - TURNING_FEEDBACK - TURNING_SLOPE * ABOVE) / (ABOVE * ABOVE * ABOVE);
    let away = resonance - TURNING;
    let bend = if away < 0.0 {
        -DOWN * away * away
    } else {
        UP * away * away * away
    };
    (TURNING_FEEDBACK + TURNING_SLOPE * away + bend).min(MOST_FEEDBACK_HZ / hz)
}

/// A loop that sounds by itself bends its own tone, which pulls it down, the more the stronger the loop is
/// beside the one that only just sounds: by nearly this many cents times the cube of what is over. The
/// numbers are measured. What the ladder is tuned up by, as a factor.
const PULLED_CENTS: f32 = 27.0;

pub(crate) fn kept_in_tune(feedback: f32, hz: f32) -> f32 {
    // What four stages leave of a tone at the cutoff beside ideal ones, which leave a quarter.
    let lost = std::f32::consts::TAU * hz * LOSS_S as f32;
    let left = (1.0 - lost).powi(4) / (1.0 + lost * lost).powi(2);
    let over = (1.0 - 4.0 / (feedback * left)).max(0.0);
    (over * over * over * (PULLED_CENTS / 1200.0)).exp2()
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

/// At the end of its way a note loses what is below this frequency, with one pole: that takes the middle
/// back to where it was after a lopsided curve, and has each cycle of a bass lean a little.
pub(crate) const LEAN_HZ: f32 = 14.65;

#[cfg(test)]
mod tests {
    use super::*;

    /// Where a squelch lives, just before and just after the loop sounds by itself, a hundredth of the knob
    /// is a small step.
    #[test]
    fn the_resonance_is_fine_where_it_begins_to_sound_by_itself() {
        let loop_gain = |resonance: f32| feedback(resonance, 1000.0);
        assert!((loop_gain(0.0) - 0.35).abs() < 1e-4);
        assert!((loop_gain(1.0) - 16.0).abs() < 1e-4);
        for step in 0..100 {
            let resonance = step as f32 / 100.0;
            let (from, to) = (loop_gain(resonance), loop_gain(resonance + 0.01));
            assert!(to > from, "{resonance}");
            if from > 3.7 && to < 5.0 {
                assert!(to - from < 0.13, "{resonance}: {from} to {to}");
            }
        }
    }
}
