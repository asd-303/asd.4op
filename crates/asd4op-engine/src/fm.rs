//! How a modulator acts on the operators it modulates, and the second way of it: upward FM.
//!
//! Phase modulation, which is what "FM" mostly is, moves where in its wave an operator is. Upward FM
//! moves how fast it goes there: its frequency is multiplied by 1 + [`DEPTH`] × level × envelope ×
//! (1 + wave) / 2. So one amount takes the depth and the mean pitch along together. Several of them on
//! one operator add up what they raise its frequency by.
//!
//! What the frequency is raised by is added up here to a way ahead in the wave, beside the operator's
//! own phase, which goes on as if there was no FM: those that it restarts go by that one.

use crate::NUM_OPS;
use crate::unison::MAX_UNISON;

/// How an operator acts on those it modulates.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FmKind {
    /// It moves their phase, both ways.
    #[default]
    Phase,
    /// It raises their frequency, by up to 16 times what that is. Only where a wave goes below -1, as a
    /// drawn one can, is it lowered.
    Up,
}

impl FmKind {
    /// In the order of their numbers, which are saved: append new ones, up to
    /// [`LAST_FM_KIND`](crate::params::LAST_FM_KIND).
    pub const ALL: [FmKind; 2] = [FmKind::Phase, FmKind::Up];

    /// The kind with a number, or `None` for one that this asd.4op does not know.
    pub fn from_number(number: u8) -> Option<FmKind> {
        Self::ALL.get(usize::from(number)).copied()
    }

    pub fn name(self) -> &'static str {
        match self {
            FmKind::Phase => "phase",
            FmKind::Up => "up",
        }
    }
}

/// By how many times itself a modulator at full level raises a frequency at the top of its wave.
pub(crate) const DEPTH: f64 = 16.0;

/// What upward FM has made of the operators of a voice.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Upward {
    /// Whether the voice has any, from when it first had some to its end: where it has led the waves is
    /// where they go on from.
    pub(crate) is_on: bool,
    /// Whether a sample has been played with it. The first is where the wave starts.
    has_begun: bool,
    /// How far each copy of an operator is ahead of its own phase, in cycles, 0..1.
    ahead: [[f64; MAX_UNISON]; NUM_OPS],
    /// The half of the last sample's step that belongs to the time after it. The frequency goes on a
    /// line from one sample to the next, so each of them counts half before and half after.
    left: [[f64; MAX_UNISON]; NUM_OPS],
}

impl Upward {
    /// Goes on to the next sample of operator `x`, at which modulators raise the frequency of each copy
    /// by so many cycles per sample. Returns how far they have led it since the one before.
    #[inline]
    pub(crate) fn go_on<const N: usize>(&mut self, x: usize, raised: &[f64; N]) -> [f64; N] {
        let (ahead, left) = (&mut self.ahead[x], &mut self.left[x]);
        std::array::from_fn(|copy| {
            let half = 0.5 * raised[copy];
            let step = if self.has_begun {
                left[copy] + half
            } else {
                0.0
            };
            left[copy] = half;
            let next = ahead[copy] + step;
            ahead[copy] = next - next.floor();
            step
        })
    }

    /// Where a copy of operator `x` is in its wave, in cycles, when its own phase is at `phase`.
    #[inline]
    pub(crate) fn lead(&self, x: usize, copy: usize, phase: f64) -> f64 {
        let led = phase + self.ahead[x][copy];
        if led >= 1.0 { led - 1.0 } else { led }
    }

    /// Says that all operators have gone on to a sample.
    #[inline]
    pub(crate) fn end_sample(&mut self) {
        self.has_begun = true;
    }

    /// Gives the second copy of a note what the first one has.
    pub(crate) fn split(&mut self) {
        for copies in self.ahead.iter_mut().chain(&mut self.left) {
            copies[1] = copies[0];
        }
    }
}
