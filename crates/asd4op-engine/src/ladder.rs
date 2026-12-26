//! The ladder: four low-pass filters of one pole in a loop, with a soft limit after the first of them.
//! It is heard after one of the four, so it falls off by 6, 12, 18 or 24 dB for each octave.
//!
//! The limit bends already at normal level. Because it is inside the loop, drive makes the resonance give
//! way, and the bass that the loop takes away comes back. From a loop gain of 4 on it sounds by itself.
//!
//! The integrators have no delay in the loop (V. Zavalishin, "The Art of VA Filter Design"), so each
//! sample has to solve it. The limit is a parabola that goes over into a straight line, which leaves a
//! quadratic equation: it is solved exactly, and nothing is iterated.

use crate::laws::{LIMIT, LOSS_S};
use crate::unison::MAX_UNISON;
use std::f64::consts::TAU;

/// The stages, and with them the most poles.
pub(crate) const STAGES: usize = 4;

/// The tuning for a cutoff at a sample rate, see [`Stages::new`].
pub(crate) fn tuning(hz: f32, rate: f32) -> f32 {
    (std::f32::consts::PI * hz / rate).tan()
}

/// By how much of a sample the stages are held later than trapezoids.
pub(crate) fn lateness(rate: f32) -> f32 {
    (LOSS_S * f64::from(rate)) as f32
}

/// What the stages calculate a sample with, the same for all copies.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Stages {
    feedback: f32,
    /// How much of its input a stage puts out at once, and of what it holds.
    of_input: f32,
    of_held: f32,
    /// How far what it holds goes past its output.
    past: f32,
    /// The gain once around the loop at once.
    around: f32,
}

impl Stages {
    /// The integrators are between the trapezoid and the backward rule, `lateness` samples from the first.
    /// In time that is an integrator with so many seconds of its input beside it: a stage passes a little
    /// less than 1 / √2 at the cutoff. It is tuned so that it still turns the phase there by an eighth, and
    /// the loop sounds at the cutoff.
    #[inline]
    pub(crate) fn new(tuning: f32, lateness: f32, feedback: f32) -> Self {
        let lost = 2.0 * lateness * tuning;
        let share = 0.5 + lateness;
        let gain = 2.0 * share * tuning * (1.0 - lost) / (1.0 + lost * lost);
        let of_held = 1.0 / (1.0 + gain);
        let of_input = gain * of_held;
        Self {
            feedback,
            of_input,
            of_held,
            past: (1.0 - share) / share,
            around: feedback * (of_input * of_input) * (of_input * of_input),
        }
    }
}

/// What the limit makes of a height: L u (2 - u) with u = height / 2L, and L from 2L on.
#[inline]
fn limited(height: f32) -> f32 {
    let share = (height * (0.5 / LIMIT)).min(1.0);
    LIMIT * share * (2.0 - share)
}

/// The height x with x + `around` × limited(x) = `height`.
#[inline]
fn before_the_limit(height: f32, around: f32) -> f32 {
    let steepest = 1.0 + around;
    // Not below 1, which it is where the limit begins.
    let root = (steepest * steepest - around * height * (1.0 / LIMIT))
        .max(1.0)
        .sqrt();
    let bent = 2.0 * height / (steepest + root);
    if bent < 2.0 * LIMIT {
        bent
    } else {
        height - around * LIMIT
    }
}

/// What the stages hold of each copy of a note.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Ladder([[f32; MAX_UNISON]; STAGES]);

impl Ladder {
    /// The next sample of the first `N` copies, as the sum of the stages by the weights of `heard`.
    #[inline]
    pub(crate) fn next<const N: usize>(
        &mut self,
        input: [f32; N],
        how: &Stages,
        heard: &[f32; STAGES],
    ) -> [f32; N] {
        let Self([first, second, third, fourth]) = self;
        let mut out = [0.0; N];
        for copy in 0..N {
            let holds = [first[copy], second[copy], third[copy], fourth[copy]];
            let own = holds.map(|held| held * how.of_held);
            // What the last stage puts out if nothing comes from the first one.
            let rest = how.of_input * (how.of_input * own[1] + own[2]) + own[3];
            let open = how.of_input * (input[copy] - how.feedback * rest) + own[0];
            let height = before_the_limit(open.abs(), how.around);
            let one = height.copysign(open);
            let two_in = limited(height).copysign(open);
            let two = how.of_input * two_in + own[1];
            let three = how.of_input * two + own[2];
            let four = how.of_input * three + own[3];
            let past = |out: f32, held: f32| out + how.past * (out - held);
            // The first stage holds what it had before the limit.
            first[copy] = past(one, holds[0]);
            second[copy] = past(two, holds[1]);
            third[copy] = past(three, holds[2]);
            fourth[copy] = past(four, holds[3]);
            out[copy] = heard[0] * two_in + heard[1] * two + heard[2] * three + heard[3] * four;
        }
        out
    }

    /// Ends what has faded far below hearing. Numbers that small are slow to calculate with.
    pub(crate) fn settle(&mut self) {
        for held in self.0.as_flattened_mut() {
            if held.abs() < 1e-20 {
                *held = 0.0;
            }
        }
    }

    pub(crate) fn split(&mut self) {
        for held in &mut self.0 {
            held[1] = held[0];
        }
    }
}

/// How much louder or quieter the ladder makes a quiet sine of `hz`, heard after so many `poles`. Without
/// what a sample rate does to frequencies close to half of it.
pub(crate) fn response(hz: f64, cutoff: f64, feedback: f64, poles: usize) -> f64 {
    let times = |(a, b): (f64, f64), (c, d): (f64, f64)| (a * c - b * d, a * d + b * c);
    let size = |(re, im): (f64, f64)| re.hypot(im);
    let lost = TAU * cutoff * LOSS_S;
    let own = (1.0 - lost) / (1.0 + lost * lost);
    // A stage is i / (1 + i), where i is its integrator: own × (cutoff / (j hz) + lost).
    let integrator = (own * lost, -own * cutoff / hz);
    let below = (1.0 + integrator.0, integrator.1);
    let over = size(below).powi(2);
    let stage = times(integrator, (below.0 / over, -below.1 / over));
    let two = times(stage, stage);
    let four = times(two, two);
    size(stage).powi(poles as i32) / size((1.0 + feedback * four.0, feedback * four.1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_loop_is_solved_exactly() {
        for around in [0.0f32, 0.01, 0.5, 4.0, 16.0] {
            for n in 0..4000 {
                let height = 0.005 * n as f32;
                let x = before_the_limit(height, around);
                let back = x + around * limited(x);
                let off = (back - height).abs();
                assert!(off <= 1e-6 * (1.0 + height), "{height}, {around}: {off}");
            }
        }
    }

    #[test]
    fn the_limit_begins_softly_and_holds() {
        assert!((limited(1e-4) / 1e-4 - 1.0).abs() < 1e-3);
        assert!((limited(2.0 * LIMIT) - LIMIT).abs() < 1e-6);
        assert!((limited(50.0) - LIMIT).abs() < 1e-6);
        let heights = (0..3000).map(|n| limited(0.001 * n as f32));
        assert!(heights.is_sorted());
    }
}
