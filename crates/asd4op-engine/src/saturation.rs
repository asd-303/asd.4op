//! The saturation of a note: a curve that its sound is bent along after the filter, each note for
//! itself, so that the notes of a chord make no tones with each other.
//!
//! Each sample is the average of the curve between the input before and the input now, as in the shaper,
//! at twice the sample rate. That leaves out most of what would fold.

use crate::laws::{LOPSIDED, into_the_curve};
use crate::sine::sine_of_copy;
use crate::unison::MAX_UNISON;

/// The curve that the saturation bends along.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SaturationCurve {
    /// Rounds both sides off alike: only odd partials come in.
    Soft,
    /// Rounds one side off much sooner than the other, which brings even partials in too.
    #[default]
    Warm,
    /// Cuts both sides off.
    Hard,
    /// Folds what is too high back down, again and again.
    Fold,
}

impl SaturationCurve {
    /// In the order of their numbers, which are saved: append new ones, up to
    /// [`LAST_SATURATION_CURVE`](crate::params::LAST_SATURATION_CURVE).
    pub const ALL: [SaturationCurve; 4] = [
        SaturationCurve::Soft,
        SaturationCurve::Warm,
        SaturationCurve::Hard,
        SaturationCurve::Fold,
    ];

    /// The curve with a number, or `None` for one that this asd.4op does not know.
    pub fn from_number(number: u8) -> Option<SaturationCurve> {
        Self::ALL.get(usize::from(number)).copied()
    }

    pub fn name(self) -> &'static str {
        match self {
            SaturationCurve::Soft => "soft",
            SaturationCurve::Warm => "warm",
            SaturationCurve::Hard => "hard",
            SaturationCurve::Fold => "fold",
        }
    }

    /// Where the curve takes an input. All of them leave a small one as it is.
    pub fn shape(self, x: f32) -> f32 {
        match self {
            SaturationCurve::Soft => x / (1.0 + x * x).sqrt(),
            SaturationCurve::Warm => x / root(x),
            SaturationCurve::Hard => x.clamp(-1.0, 1.0),
            SaturationCurve::Fold => x.sin(),
        }
    }

    /// What the bent sound is multiplied by, so that a wave of height 1 is as high as it was when it
    /// went in `gain` times higher.
    pub(crate) fn makes_up(self, gain: f32) -> f32 {
        // The fold is as high as it gets at a quarter of a turn, and the others at the end.
        let top = match self {
            SaturationCurve::Fold => gain.min(std::f32::consts::FRAC_PI_2),
            _ => gain,
        };
        2.0 / (self.shape(top) - self.shape(-top))
    }

    /// The average of the curve between two inputs, for each copy.
    #[inline]
    fn between<const N: usize>(self, from: [f32; N], to: [f32; N]) -> [f32; N] {
        let each = |average: fn(f32, f32) -> f32| {
            std::array::from_fn(|copy| average(from[copy], to[copy]))
        };
        match self {
            SaturationCurve::Soft => {
                each(|a, b| (a + b) / ((1.0 + a * a).sqrt() + (1.0 + b * b).sqrt()))
            }
            SaturationCurve::Warm => each(between_warm),
            SaturationCurve::Hard => each(between_hard),
            SaturationCurve::Fold => each(|a, b| {
                let half = 0.5 * (b - a);
                let share = if half.abs() < 1e-3 {
                    1.0
                } else {
                    sine_of_copy::<N>(half) / half
                };
                sine_of_copy::<N>(0.5 * (a + b)) * share
            }),
        }
    }
}

/// √(1 + (x / c)²), where c is the height that the lopsided curve holds the side of `x` at.
#[inline]
fn root(x: f32) -> f32 {
    let height = if x < 0.0 { 1.0 } else { LOPSIDED };
    let part = x / height;
    (1.0 + part * part).sqrt()
}

#[inline]
fn between_warm(a: f32, b: f32) -> f32 {
    let (root_a, root_b) = (root(a), root(b));
    if (a < 0.0) == (b < 0.0) {
        (a + b) / (root_a + root_b)
    } else {
        // Through 0: the areas under the two sides, each c² (√(1 + (x / c)²) - 1).
        let area = |x: f32, root: f32| x * x / (root + 1.0);
        (area(b, root_b) - area(a, root_a)) / (b - a)
    }
}

/// The areas below -1, between and above 1, each from the way that goes through it, so that no digits
/// are lost where the inputs are near each other.
#[inline]
fn between_hard(a: f32, b: f32) -> f32 {
    if a == b {
        return a.clamp(-1.0, 1.0);
    }
    let (low_a, low_b) = (a.min(-1.0), b.min(-1.0));
    let (high_a, high_b) = (a.max(1.0), b.max(1.0));
    let (middle_a, middle_b) = (a.clamp(-1.0, 1.0), b.clamp(-1.0, 1.0));
    let middle = 0.5 * (middle_b - middle_a) * (middle_b + middle_a);
    (middle + (high_b - high_a) - (low_b - low_a)) / (b - a)
}

/// How much higher a sound goes into a curve, and how much louder a quiet one comes out. Both go up together
/// and evenly enough to go on a line from one to the other, which the level after the curve does not.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Bent {
    pub(crate) gain: f32,
    pub(crate) through: f32,
}

impl Bent {
    pub(crate) fn of(curve: SaturationCurve, amount: f32) -> Self {
        let gain = into_the_curve(amount);
        Self {
            gain,
            through: gain * curve.makes_up(gain),
        }
    }
}

/// What the saturation holds of each copy: the input before.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Saturation([f32; MAX_UNISON]);

impl Saturation {
    /// The next sample of the first `N` copies along a curve.
    #[inline]
    pub(crate) fn next<const N: usize>(
        &self,
        input: [f32; N],
        curve: SaturationCurve,
        how: &Bent,
    ) -> [f32; N] {
        let [from, to] =
            [&self.0[..N], &input[..]].map(|of| std::array::from_fn(|copy| of[copy] * how.gain));
        let level = how.through / how.gain;
        curve.between(from, to).map(|bent| bent * level)
    }

    /// Goes on to the next sample.
    #[inline]
    pub(crate) fn hold<const N: usize>(&mut self, input: [f32; N]) {
        self.0[..N].copy_from_slice(&input);
    }

    pub(crate) fn split(&mut self) {
        self.0[1] = self.0[0];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn between_two_inputs_it_is_the_average_of_the_curve() {
        let places = [
            -20.0f32, -3.0, -1.0, -0.4, -1e-4, 0.0, 2e-4, 0.7, 1.0, 1.001, 9.0,
        ];
        for curve in SaturationCurve::ALL {
            for from in places {
                for to in places {
                    const PARTS: usize = 20_000;
                    let way = f64::from(to) - f64::from(from);
                    let sum: f64 = (0..PARTS)
                        .map(|n| f64::from(from) + way * (n as f64 + 0.5) / PARTS as f64)
                        .map(|x| f64::from(curve.shape(x as f32)))
                        .sum();
                    let [bent] = curve.between([from], [to]);
                    let off = (f64::from(bent) - sum / PARTS as f64).abs();
                    assert!(off < 2e-5, "{curve:?}, {from} to {to}: {off}");
                }
            }
        }
    }

    #[test]
    fn a_wave_of_full_height_keeps_it() {
        for curve in SaturationCurve::ALL {
            for amount in [0.0, 0.01, 0.2, 0.5, 1.0] {
                let how = Bent::of(curve, amount);
                let bent = (0..=2000).map(|n| {
                    let x = n as f32 / 1000.0 - 1.0;
                    curve.shape(x * how.gain) * how.through / how.gain
                });
                let (low, high) =
                    bent.fold((0.0f32, 0.0f32), |(low, high), y| (low.min(y), high.max(y)));
                let height = 0.5 * (high - low);
                assert!((height - 1.0).abs() < 1e-3, "{curve:?}, {amount}: {height}");
            }
        }
    }
}
