//! The filter's drive: bends what goes into the filter, harder with more drive.
//!
//! Bending makes partials above the highest one that a sample rate holds, and they would come
//! back as tones that belong to no note. So it happens at twice the sample rate, with each sample
//! the average of the curve between the input before and the input now, as in the shaper.

use crate::detour::Detour;
use crate::half_band::{DELAY_DOWN, DELAY_UP, Rest, Rows};
use crate::unison::MAX_UNISON;

/// Averaging two samples at twice the rate turns the highs down, by 2.4 dB at 20 kHz. So much of
/// the sample before is taken off again that they stay within 0.4 dB.
const HIGHS: f32 = 0.12;

/// How late the bent sound is, in samples: the way there and back, half of the way between two
/// samples at twice the rate, the sample that the way back is behind, and less what [`HIGHS`]
/// brings forward.
const LATE: f64 = DELAY_UP + DELAY_DOWN + 0.25 + 1.0 - HIGHS as f64 / (1.0 + HIGHS as f64);
const REST: f32 = Rest::share(LATE);

/// The drive of sounds from before it was clean: the same curve as [`Bending::bend`], for each sample
/// on its own.
#[inline]
pub(crate) fn bend_at_once<const N: usize>(input: [f32; N], drive: f32) -> [f32; N] {
    input.map(|x| {
        let bend = (1.0 + drive) / (1.0 + drive * x * x);
        x * bend.sqrt()
    })
}

/// What the drive holds of one copy of a note.
#[derive(Clone, Copy, Debug, Default)]
struct Bending {
    /// The two rows of the way to twice the rate and those of the way back.
    rows: Rows<4>,
    /// The input of the curve before, and √(1 + d x²) there.
    before: [f32; 2],
    /// The last two samples that were bent, at twice the rate.
    bent: [f32; 2],
    /// The last output.
    out: f32,
    rest: Rest,
}

impl Bending {
    #[inline]
    fn next(&mut self, input: f32, drive: f32, gain: f32) -> f32 {
        // The way back is a sample behind. So it need not wait for the way there, and both together
        // cost hardly more than one.
        let [first, second] = self.bent;
        let [early, late, back_late, back_early] = self.rows.next([input, input, second, first]);
        self.bent = [early, late].map(|x| self.bend(x, drive, gain));
        self.out = (1.0 + HIGHS) * 0.5 * (back_late + back_early) - HIGHS * self.out;
        self.rest.next(self.out, REST)
    }

    /// Bends the loud parts back to where they would be, and leaves a wave of height 1 at it: the
    /// curve is x √((1 + d) / (1 + d x²)), whose antiderivative is √(1 + d) √(1 + d x²) / d.
    /// Between two inputs it goes up by the average of the curve times their distance, and written
    /// this way there is no need to divide by the distance or by `d`, which may be 0.
    #[inline]
    fn bend(&mut self, x: f32, drive: f32, gain: f32) -> f32 {
        let [before, root_before] = self.before;
        let root = (1.0 + drive * x * x).sqrt();
        self.before = [x, root];
        // Nothing came before the first sample, whose root is that of 0.
        gain * (x + before) / (root + root_before.max(1.0))
    }
}

/// The drive of one voice. It makes the sound a little late, so it is a [`Detour`].
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Drive {
    copies: [Bending; MAX_UNISON],
    /// How many copies the last sample had.
    used: usize,
    detour: Detour<{ Self::DELAY }>,
}

impl Drive {
    /// How many samples late the sound comes out of it.
    const DELAY: usize = Rest::whole(LATE);

    /// Of a note that starts, with drive or without, so there is nothing to blend from.
    pub(crate) fn new(is_on: bool) -> Self {
        Self {
            detour: Detour::new(is_on),
            ..Self::default()
        }
    }

    /// Whether the sound is the same without it.
    pub(crate) fn is_out(&self) -> bool {
        self.detour.is_out()
    }

    /// By how many samples the note has to run ahead to be heard when it is played.
    pub(crate) fn ahead(&self) -> usize {
        self.detour.ahead()
    }

    /// Gets ready for the next `samples`, in which it is on or not and goes at most `most` of the
    /// way in or out. Returns whether [`Self::next`] has to be called for them.
    pub(crate) fn sweep(&mut self, is_on: bool, most: f32, samples: usize) -> bool {
        if !self.detour.sweep(is_on, most, samples) {
            // Once it has gone out there is nothing left to forget.
            if self.used > 0 {
                self.copies = Default::default();
                self.used = 0;
            }
            return self.detour.runs_ahead();
        }
        for copy in &mut self.copies[..self.used] {
            copy.rows.settle();
            copy.rest.settle();
        }
        true
    }

    /// The next sample of the first `N` copies, whose quiet parts gain `drive` of energy.
    // Not inlined: it is large, and the many voices without drive would have to step around it.
    #[inline(never)]
    pub(crate) fn next<const N: usize>(&mut self, input: [f32; N], drive: f32) -> [f32; N] {
        let mut plain = self.detour.wait(input);
        let share = self.detour.share();
        if share != 1.0 {
            plain = bend_at_once(plain, drive);
        }
        if self.detour.is_empty() {
            return plain;
        }
        self.used = N;
        self.detour.advance();
        let gain = (1.0 + drive).sqrt();
        std::array::from_fn(|copy| {
            let bent = self.copies[copy].next(input[copy], drive, gain);
            plain[copy] + share * (bent - plain[copy])
        })
    }

    /// Lets the second copy of the note go on from where the first one is.
    pub(crate) fn split(&mut self) {
        self.copies[1] = self.copies[0];
        self.detour.split();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quiet_sound_gets_louder_by_the_drive() {
        for drive in [0.0f32, 3.0, 250.0] {
            let mut bending = Drive::new(true);
            let mut out = 0.0;
            for _ in 0..4000 {
                [out] = bending.next([1e-6], drive);
            }
            let gain = out / 1e-6 / (1.0 + drive).sqrt();
            assert!((gain - 1.0).abs() < 1e-3, "{drive}: {gain}");
        }
    }
}
