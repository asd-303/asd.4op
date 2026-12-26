//! How loud the ladder leaves each frequency, for the screen: what it does to a sine too quiet to bend it.
//!
//! While the ladder sounds by itself, its own tone keeps going up and down the bend of the limit. A quiet
//! sine beside it then gets through the limit by the slope that this has at each moment. Over a cycle that
//! is less than 1 on average, and it swings at twice the frequency of the tone, which gives the sine a
//! mirror image on the other side of the tone. Both go around the loop. At the tone itself they add up
//! without end, so the response has its peak there, however strong the loop is.
//!
//! Further images, around the third partial of the tone and above, are left out: up to 5 dB there, where
//! little is left of the sine.

use crate::laws::LOSS_S;
use std::f64::consts::{FRAC_2_PI, PI, TAU};

type Complex = (f64, f64);

fn times((a, b): Complex, (c, d): Complex) -> Complex {
    (a * c - b * d, a * d + b * c)
}

fn over(a: Complex, (c, d): Complex) -> Complex {
    let size = c * c + d * d;
    times(a, (c / size, -d / size))
}

/// `scale` × `a` + `b`.
fn scaled_and(scale: f64, a: Complex, b: Complex) -> Complex {
    (scale * a.0 + b.0, scale * a.1 + b.1)
}

const ONE: Complex = (1.0, 0.0);

/// What the limit lets through of a quiet sine.
#[derive(Clone, Copy, Debug)]
struct Through {
    /// Of the sine itself.
    own: f64,
    /// Of its mirror image.
    mirrored: f64,
}

/// The share of a sine that comes through the limit, as a sine of the same frequency, and the mean slope of
/// the limit along it. `height` is in units of what the limit holds a sound at.
fn along_the_limit(height: f64) -> (f64, f64) {
    // The part of a quarter of a cycle before the limit holds, which it does from 2 on.
    let bent = (2.0 / height).min(1.0).asin();
    let cos = bent.cos();
    let quarter = 0.5 * bent
        - 0.25 * (2.0 * bent).sin()
        - 0.25 * height * (2.0 / 3.0 - cos + cos * cos * cos / 3.0)
        + cos / height;
    let slope = FRAC_2_PI * (bent - 0.5 * height * (1.0 - cos));
    (4.0 / PI * quarter, slope)
}

impl Through {
    /// `around` is the gain of the loop at the cutoff. Above 1 the tone grows until the limit leaves just as
    /// much of it as the loop needs.
    fn at(around: f64) -> Self {
        let left = 1.0 / around;
        if around.is_nan() || left >= 1.0 {
            return Self {
                own: 1.0,
                mirrored: 0.0,
            };
        }
        // Less is left the higher the tone is, and never less than of a square wave.
        let (mut low, mut high) = (f64::MIN_POSITIVE, 4.0 / PI * around);
        for _ in 0..50 {
            let middle = 0.5 * (low + high);
            if along_the_limit(middle).0 > left {
                low = middle;
            } else {
                high = middle;
            }
        }
        let (_, slope) = along_the_limit(low);
        // Together they leave a sine that only shifts the tone as it is: that is the tone itself.
        Self {
            own: slope,
            mirrored: slope - left,
        }
    }
}

/// A ladder with its cutoff in hertz, its loop gain, and the poles it is heard after. Without what a sample
/// rate does to frequencies close to half of it.
pub(crate) struct Response {
    cutoff: f64,
    feedback: f64,
    poles: usize,
    through: Through,
}

impl Response {
    pub(crate) fn new(cutoff: f64, feedback: f64, poles: usize) -> Self {
        let mut response = Self {
            cutoff,
            feedback,
            poles,
            through: Through::at(0.0),
        };
        let (re, im) = response.stages(cutoff, 4);
        response.through = Through::at(feedback * re.hypot(im));
        response
    }

    /// So many stages in a row, without the loop.
    fn stages(&self, hz: f64, count: usize) -> Complex {
        let lost = TAU * self.cutoff * LOSS_S;
        let own = (1.0 - lost) / (1.0 + lost * lost);
        // A stage is i / (1 + i), where i is its integrator: own × (cutoff / (j hz) + lost). Times j hz,
        // so that it has a value at 0 Hz.
        let integrator = (own * self.cutoff, own * lost * hz);
        let stage = over(integrator, (integrator.0, integrator.1 + hz));
        (0..count).fold(ONE, |all, _| times(all, stage))
    }

    /// How much louder or quieter it makes a quiet sine of `hz`.
    pub(crate) fn at(&self, hz: f64) -> f64 {
        let Through { own, mirrored } = self.through;
        let around = |hz: f64| {
            let (re, im) = self.stages(hz, 4);
            (self.feedback * re, self.feedback * im)
        };
        // The mirror image turns the other way, which is how a frequency below 0 does.
        let here = around(hz);
        let there = around(hz - 2.0 * self.cutoff);
        // The sine before the limit is 1, and its image is what comes of that.
        let image = over(
            (-mirrored * there.0, -mirrored * there.1),
            scaled_and(own, there, ONE),
        );
        let limited = scaled_and(mirrored, image, (own, 0.0));
        let input = scaled_and(1.0, times(here, limited), ONE);
        let out = times(self.stages(hz, self.poles), limited);
        // Without end at the tone.
        out.0.hypot(out.1) / input.0.hypot(input.1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::FRAC_PI_2;

    /// Against the limit itself, summed up over a cycle.
    #[test]
    fn the_share_and_the_slope_are_those_of_the_limit() {
        const STEPS: usize = 20_000;
        for height in [0.01, 0.7, 1.9, 2.0, 2.1, 5.0, 40.0] {
            let (mut share, mut slope) = (0.0, 0.0);
            for step in 0..STEPS {
                let sine = (FRAC_PI_2 * (step as f64 + 0.5) / STEPS as f64).sin();
                let u = (0.5 * height * sine).min(1.0);
                share += 2.0 * u * (2.0 - u) * sine / height / STEPS as f64;
                slope += (1.0 - u) / STEPS as f64;
            }
            let (own_share, own_slope) = along_the_limit(height);
            assert!(
                (own_share - share).abs() < 1e-4,
                "{height}: {own_share}, {share}"
            );
            assert!(
                (own_slope - slope).abs() < 1e-4,
                "{height}: {own_slope}, {slope}"
            );
        }
    }
}
