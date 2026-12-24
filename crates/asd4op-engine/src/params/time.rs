//! The times of the envelopes, and of the LFO's fade in, on their knobs.

use crate::Rules;
use std::f64::consts::LN_2;

/// The most that the first rules know.
const FIRST_LONGEST_MS: f64 = 20_000.0;
/// By how much the newest go further.
const FURTHER: f64 = 3.0;
/// Up to here, which is 1.25 s, the knob has the same times by all rules. So short times are as easy
/// to set as ever, and a default, which is a place of the knob, is the same time in every sound:
/// `tests/envelope_times.rs` makes sure that none is above.
const SAME_UP_TO: f64 = 0.5;

impl Rules {
    /// Knob position (0..=1) to milliseconds.
    pub fn time_to_ms(self, v: f64) -> f64 {
        let v = v.clamp(0.0, 1.0);
        let first = FIRST_LONGEST_MS * v.powi(4);
        if v <= SAME_UP_TO || !self.envelopes_take_a_minute() {
            return first;
        }
        // 0 in the middle of the knob and 1 at its end. Squared, the way out of the first curve is
        // smooth.
        let beyond = (v / SAME_UP_TO).log2();
        first * FURTHER.powf(beyond * beyond)
    }

    /// Milliseconds to knob position (0..=1).
    pub fn ms_to_time(self, ms: f64) -> f64 {
        let share = ms.max(0.0) / FIRST_LONGEST_MS;
        let first = share.min(1.0).powf(0.25);
        if first <= SAME_UP_TO || !self.envelopes_take_a_minute() {
            return first;
        }
        // The other way of the above: ln(share) = 4 ln(v) + ln(FURTHER) beyond², and
        // ln(v) = (beyond - 1) ln(2).
        let (half, further) = (2.0 * LN_2, FURTHER.ln());
        let from_the_middle = share.min(FURTHER).ln() + 4.0 * LN_2;
        let beyond = ((half * half + further * from_the_middle).sqrt() - half) / further;
        (SAME_UP_TO * beyond.exp2()).min(1.0)
    }
}

/// Knob position (0..=1) to milliseconds, by the rules of a new sound.
pub fn time_to_ms(v: f64) -> f64 {
    Rules::NEWEST.time_to_ms(v)
}

/// Milliseconds to knob position (0..=1), by the rules of a new sound.
pub fn ms_to_time(ms: f64) -> f64 {
    Rules::NEWEST.ms_to_time(ms)
}
