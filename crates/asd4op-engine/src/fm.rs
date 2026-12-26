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
use crate::sync::MOST_RUNS;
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

/// What upward FM does to the phase of one wave from sample to sample. The frequency goes on a line from
/// one to the next, so what it is raised by at each of them counts half before it and half after.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Raise {
    /// The half after the last sample, in cycles.
    left: f64,
    has_begun: bool,
    /// Before it has begun: how many samples there are to the start of the wave.
    samples_to_start: f64,
}

impl Raise {
    /// Of a wave that will be at its start in so many samples.
    pub(crate) fn from_restart(samples: f64) -> Self {
        Self {
            samples_to_start: samples,
            ..Self::default()
        }
    }

    pub(crate) fn samples_to_start(&self) -> Option<f64> {
        (!self.has_begun).then_some(self.samples_to_start)
    }

    /// Goes on to the next sample, at which the frequency is `raised` by so many cycles per sample.
    /// Returns how far that has led the wave since the one before. At its first sample it is instead
    /// taken back by what it will be led on to its start, where it is raised by `until_start` on the
    /// mean.
    #[inline]
    pub(crate) fn go_on(&mut self, raised: f64, until_start: f64) -> f64 {
        let half = 0.5 * raised;
        let step = if self.has_begun {
            self.left + half
        } else {
            -self.samples_to_start * until_start
        };
        self.left = half;
        self.has_begun = true;
        step
    }
}

/// What upward FM has made of the operators of a voice. Those that are restarted have it in their runs.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Upward {
    /// Whether the voice has any, from when it first had some to its end: where it has led the waves is
    /// where they go on from.
    pub(crate) is_on: bool,
    /// How far each copy of an operator is ahead of its own phase, in cycles, 0..1.
    ahead: [[f64; MAX_UNISON]; NUM_OPS],
    raise: [[Raise; MAX_UNISON]; NUM_OPS],
    /// How fast the wave goes that is asked for, in cycles per sample, for each copy asked for.
    pub(crate) speeds: [f64; MAX_UNISON],
    /// By how much modulators that do not restart with it raised each operator last.
    apart: [[f64; MAX_UNISON]; NUM_OPS],
}

/// The waves of the operators at one sample, without envelope and level.
pub(crate) struct Waves<const N: usize> {
    /// As they are heard.
    pub(crate) heard: [[f32; N]; NUM_OPS],
    /// Of each run of an operator that is restarted. Those it does not have are as the last it has.
    pub(crate) runs: [[[f32; N]; MOST_RUNS]; NUM_OPS],
    /// The mean of the newest run until its start, if it has just begun, or else what it is now.
    pub(crate) until_start: [[f32; N]; NUM_OPS],
}

impl<const N: usize> Default for Waves<N> {
    fn default() -> Self {
        Self {
            heard: [[0.0; N]; NUM_OPS],
            runs: [[[0.0; N]; MOST_RUNS]; NUM_OPS],
            until_start: [[0.0; N]; NUM_OPS],
        }
    }
}

/// By how much the frequency of each copy of an operator is raised at one sample, in cycles per sample.
pub(crate) struct Raised<const N: usize> {
    /// That of each run, the newest first. An operator that is not restarted has only the first.
    pub(crate) runs: [[f64; N]; MOST_RUNS],
    /// The mean until the newest run is at its start, if it has just begun.
    pub(crate) until_start: [f64; N],
}

impl<const N: usize> Default for Raised<N> {
    fn default() -> Self {
        Self {
            runs: [[0.0; N]; MOST_RUNS],
            until_start: [0.0; N],
        }
    }
}

impl Upward {
    /// By how much operator `x` is raised, whose copies go at the frequencies `own` by themselves.
    /// `most` says by how many times that each operator raises it at the top of its wave, and whether the
    /// same leader restarts both. Then each run is raised by the run of the modulator that began with
    /// it. Any other modulator raises all of them by its wave as it is heard. `to_start` is how many
    /// samples a run that has just begun has to its start.
    #[inline]
    pub(crate) fn raised<const N: usize>(
        &mut self,
        x: usize,
        own: &[f64; N],
        to_start: &[f64; N],
        waves: &Waves<N>,
        most: &[(f64, bool); NUM_OPS],
    ) -> Raised<N> {
        let mut raised = Raised::default();
        let (mut apart, mut most_apart) = ([0.0; N], 0.0);
        let share = |wave: f32| 0.5 * (1.0 + f64::from(wave));
        for (from, (most, is_together)) in most.iter().enumerate().skip(x + 1) {
            if *most == 0.0 {
                continue;
            }
            if *is_together {
                for (raised, wave) in raised.runs.iter_mut().zip(&waves.runs[from]) {
                    for copy in 0..N {
                        raised[copy] += most * share(wave[copy]);
                    }
                }
                for copy in 0..N {
                    raised.until_start[copy] += most * share(waves.until_start[from][copy]);
                }
            } else {
                most_apart += most;
                for (apart, wave) in apart.iter_mut().zip(&waves.heard[from]) {
                    *apart += most * share(*wave);
                }
            }
        }
        for copy in 0..N {
            // It goes on as from the last sample to this one, until the restart in the middle.
            let before = std::mem::replace(&mut self.apart[x][copy], apart[copy]);
            let soon = apart[copy] + (apart[copy] - before) * 0.5 * to_start[copy];
            raised.until_start[copy] += soon.clamp(0.0, most_apart);
            raised.until_start[copy] *= own[copy];
            for run in &mut raised.runs {
                run[copy] = (run[copy] + apart[copy]) * own[copy];
            }
        }
        raised
    }

    /// Lets each copy of operator `x`, which is not restarted, go on to this sample.
    #[inline]
    pub(crate) fn go_on<const N: usize>(&mut self, x: usize, raised: &[f64; N]) {
        let copies = self.ahead[x].iter_mut().zip(&mut self.raise[x]);
        for ((ahead, raise), raised) in copies.zip(raised) {
            let next = *ahead + raise.go_on(*raised, 0.0);
            *ahead = next - next.floor();
        }
    }

    /// Where a copy of operator `x` is in its wave, in cycles, when its own phase is at `phase`.
    #[inline]
    pub(crate) fn lead(&self, x: usize, copy: usize, phase: f64) -> f64 {
        let led = phase + self.ahead[x][copy];
        if led >= 1.0 { led - 1.0 } else { led }
    }

    /// Gives the second copy of a note what the first one has.
    pub(crate) fn split(&mut self) {
        for copies in self.ahead.iter_mut().chain(&mut self.apart) {
            copies[1] = copies[0];
        }
        for copies in &mut self.raise {
            copies[1] = copies[0];
        }
    }
}
