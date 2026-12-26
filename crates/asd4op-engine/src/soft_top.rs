//! The soft top: rounds off the highest partials of a voice's waves before they reach the filter. It
//! does nothing up to 10 kHz, and falls from there by 6 dB up to 18.6 kHz and on by more and more.
//!
//! It belongs to the waves. Noise has no partials that could be too sharp, and passes as it is.

use crate::unison::MAX_UNISON;
use std::f64::consts::TAU;

/// The curve is that of three poles: two together at this frequency, in hertz, with this resonance,
const PAIR_HZ: f64 = 15_380.0;
const PAIR_Q: f64 = 1.078;
/// and one alone at this one.
const SINGLE_HZ: f64 = 14_220.0;

/// Where a curve for a sample rate is exactly as high as it should be, beside at 0 Hz: in hertz, but
/// no more than this share of the sample rate. Between them it is within 0.5 dB up to 22 kHz at
/// 44.1 kHz, and much nearer at higher rates.
const EXACT_AT: [(f64, f64); 2] = [(17_000.0, 0.385), (21_500.0, 0.4875)];

/// How long it takes to come in and to go out, so that switching it does not click.
const FADE_S: f64 = 0.01;
/// How much of that time it runs before it is heard, to get over its start.
const RUN_IN: f32 = 0.05;

/// The most samples that a note runs ahead for it. More are only missing far above 192 kHz.
const MOST_AHEAD: usize = 8;

/// Below this what is held is far below hearing, and numbers that small are slow to calculate with.
const SILENT: f32 = 1e-20;

/// How much is left of the power of a frequency.
fn power_left(hz: f64) -> f64 {
    let (pair, single) = ((hz / PAIR_HZ).powi(2), (hz / SINGLE_HZ).powi(2));
    1.0 / (((1.0 - pair).powi(2) + pair / (PAIR_Q * PAIR_Q)) * (1.0 + single))
}

/// The power of a frequency, in radians per sample, after weights for a sample and those before it.
fn power(weights: &[f64], turn: f64) -> f64 {
    let sum = |of: fn(f64) -> f64| {
        let parts = weights.iter().enumerate();
        parts.map(|(n, w)| w * of(n as f64 * turn)).sum::<f64>()
    };
    sum(f64::sin).powi(2) + sum(f64::cos).powi(2)
}

/// The curve at one sample rate.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Curve {
    /// The weights of the input and of the two before it, and of the last three outputs.
    input: [f32; 3],
    output: [f32; 3],
    /// How much of the way in or out it goes with each sample.
    step: f32,
    /// How many samples at the rate of the host it makes a sound late.
    pub(crate) delay: usize,
}

impl Curve {
    /// For voices that run at so many `times` the sample rate of the host.
    pub(crate) fn new(host_rate: f32, times: f64) -> Self {
        let rate = f64::from(host_rate) * times;
        // The poles stand where they are in time. Zeros make up for what the sample rate does to the
        // end of the band, which would otherwise fall too much or too little.
        let pair = TAU * PAIR_HZ / rate;
        let damping = 0.5 / PAIR_Q;
        let [near, far] = [
            -2.0 * (-damping * pair).exp() * (pair * (1.0 - damping * damping).sqrt()).cos(),
            (-2.0 * damping * pair).exp(),
        ];
        let single = -(-TAU * SINGLE_HZ / rate).exp();
        let output = [1.0, near + single, far + single * near, single * far];

        // The power of the zeros is `at_0` (1 - s) + `at_end` s + `between` 4 s (1 - s), where s is the
        // square of the sine of half the turn. The first is known, and two frequencies give the others.
        let sum: f64 = output.iter().sum();
        let at_0 = sum * sum;
        let [(end, middle, rest), (end_2, middle_2, rest_2)] = EXACT_AT.map(|(hz, share)| {
            let hz = hz.min(share * rate);
            let turn = TAU * hz / rate;
            let s = (0.5 * turn).sin().powi(2);
            let wanted = power_left(hz) * power(&output, turn);
            (s, 4.0 * s * (1.0 - s), wanted - at_0 * (1.0 - s))
        });
        let shared = end * middle_2 - middle * end_2;
        let at_end = (rest * middle_2 - middle * rest_2) / shared;
        let between = (end * rest_2 - rest * end_2) / shared;
        let root = at_end.max(0.0).sqrt();
        let outer = 0.5 * (sum + root);
        let first = 0.5 * (outer + (outer * outer + between).max(0.0).sqrt());
        let input = [first, 0.5 * (sum - root), outer - first];

        let centre = |weights: &[f64]| {
            let parts = weights.iter().enumerate();
            parts.map(|(n, w)| n as f64 * w).sum::<f64>() / weights.iter().sum::<f64>()
        };
        let delay = (centre(&input) - centre(&output)) / times;
        Self {
            input: input.map(|weight| weight as f32),
            output: [output[1], output[2], output[3]].map(|weight| weight as f32),
            step: (1.0 / (FADE_S * rate).max(1.0)) as f32,
            delay: (delay.round().max(0.0) as usize).min(MOST_AHEAD),
        }
    }
}

/// The soft top of one voice.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct SoftTop {
    is_on: bool,
    /// How much of the sound goes through it, up to 1, or `None` while it does nothing.
    share: Option<f32>,
    held: [[f32; MAX_UNISON]; 3],
}

impl SoftTop {
    /// Gets ready for a block in which it is on or not. A note that `is_new` begins with it as it is.
    pub(crate) fn begin(&mut self, is_on: bool, is_new: bool) {
        self.is_on = is_on;
        if is_new {
            self.share = is_on.then_some(1.0);
        } else if is_on && self.share.is_none() {
            self.share = Some(-RUN_IN);
        }
        if self.is_in_use() {
            for held in self.held.as_flattened_mut() {
                if held.abs() < SILENT {
                    *held = 0.0;
                }
            }
        }
    }

    /// Whether anything goes through it.
    #[inline]
    pub(crate) fn is_in_use(&self) -> bool {
        self.share.is_some()
    }

    /// The next sample of the first `N` copies.
    #[inline]
    pub(crate) fn next<const N: usize>(&mut self, curve: &Curve, input: [f32; N]) -> [f32; N] {
        let Some(before) = self.share else {
            return input;
        };
        let share = if self.is_on {
            (before + curve.step).min(1.0)
        } else {
            before - curve.step
        };
        if !self.is_on && share <= 0.0 {
            *self = Self::default();
            return input;
        }
        self.share = Some(share);
        let share = share.max(0.0);
        let [first, second, third] = &mut self.held;
        std::array::from_fn(|copy| {
            let x = input[copy];
            let y = curve.input[0] * x + first[copy];
            first[copy] = curve.input[1] * x - curve.output[0] * y + second[copy];
            second[copy] = curve.input[2] * x - curve.output[1] * y + third[copy];
            third[copy] = -curve.output[2] * y;
            x + (y - x) * share
        })
    }

    /// Gives the second copy what the first one holds.
    pub(crate) fn split(&mut self) {
        for held in &mut self.held {
            held[1] = held[0];
        }
    }
}
