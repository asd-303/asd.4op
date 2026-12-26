//! How fast modulation lets the phase of a wave go, and how many partials the wave may have then.
//!
//! Partial n of a wave goes n times as fast as the wave's phase. Modulation makes the phase go
//! faster at times than the operator's pitch, so the table for the pitch alone has partials that
//! would then come back from above half the sample rate as tones that belong to no note.

use std::f64::consts::TAU;

/// What an operator does at most to the phase of those it modulates, or to their frequency.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Pull {
    /// How high its wave gets, as far as it is not too steep.
    height: f64,
    /// The frequency of the sine that is as steep as its wave at its steepest, in cycles per
    /// sample.
    steepness: f64,
    /// How high its wave gets, however steep it is. A frequency that jumps throws no phase.
    loudness: f64,
    /// How fast its own phase goes, in cycles per sample.
    rate: f64,
}

impl Pull {
    /// Of an operator as loud as `height`, whose phase goes `rate` cycles per sample and whose
    /// table changes by up to `slope` in a cycle. `feedback` is how far it moves its own phase, in
    /// radians.
    pub(crate) fn new(height: f64, rate: f64, slope: f64, feedback: f64) -> Self {
        // As a multiple of a sine's. Feedback makes the steep part of a wave steeper, until it
        // is a jump.
        let partial = slope / TAU;
        let left = 1.0 - feedback * partial;
        let partial = if left > 0.0 {
            partial / left
        } else {
            f64::INFINITY
        };
        // A saw or a square with all its partials throws the phase from one sample to the next.
        // That folds with any table, and the only one that does so less has a single partial. So
        // the table is left as it is, rather than take the wave away and still not be clean.
        let beyond_a_sine = (partial - 1.0).max(0.0) * rate;
        let share = (2.0 - 8.0 * beyond_a_sine).clamp(0.0, 1.0);
        if share == 0.0 {
            return Self {
                loudness: height,
                rate,
                ..Self::default()
            };
        }
        Self {
            height: height * share,
            steepness: partial * rate,
            loudness: height,
            rate,
        }
    }
}

/// The phase of one operator.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PhaseRate {
    /// Of its pitch alone, in cycles per sample.
    pitch: f64,
    /// The highest rate it reaches, in cycles per sample.
    highest: f64,
    /// Whether anything modulates it.
    is_moved: bool,
    /// How far it is moved at most, in radians.
    moved: f64,
    /// The steepest of what moves it, as a frequency.
    steepest: f64,
}

impl PhaseRate {
    /// Of an operator alone whose pitch is so many cycles per sample.
    pub(crate) fn of_pitch(increment: f64) -> Self {
        Self {
            pitch: increment,
            highest: increment,
            is_moved: false,
            moved: 0.0,
            steepest: 0.0,
        }
    }

    /// Adds an operator that moves this one by `depth` radians at full height.
    pub(crate) fn add(&mut self, pull: &Pull, depth: f64) {
        let moved = pull.height * depth;
        if moved > 0.0 {
            // A sine that moves the phase by `moved` radians is that many cycles of its own
            // ahead of the pitch where it is steepest.
            self.highest += moved * pull.steepness;
            self.is_moved = true;
            self.moved += moved;
            self.steepest = self.steepest.max(pull.steepness);
        }
    }

    /// Adds an operator that raises the frequency of this one by up to so many times its pitch at full
    /// height.
    pub(crate) fn add_raising(&mut self, pull: &Pull, times: f64) {
        let raised = pull.loudness * times * self.pitch;
        if raised > 0.0 {
            self.highest += raised;
            self.is_moved = true;
            if pull.rate > 0.0 {
                // Around its mean the frequency goes half of that up and down, which moves the phase
                // as much as this.
                self.moved += 0.5 * raised / pull.rate;
                self.steepest = self.steepest.max(pull.rate);
            }
        }
    }

    pub(crate) fn highest(&self) -> f64 {
        self.highest
    }

    /// The most partials that stay below `limit`, in cycles per sample, or `None` if nothing moves the
    /// phase. At least one.
    pub(crate) fn most_partials(&self, limit: f64) -> Option<usize> {
        if !self.is_moved {
            return None;
        }
        Some(((self.room(limit) / self.highest).max(1.0)) as usize)
    }

    /// How much faster than its pitch it goes at most.
    pub(crate) fn extra(&self) -> f64 {
        self.highest - self.pitch
    }

    /// How fast a partial may go at the highest rate, so that none of what is around it goes beyond
    /// `limit`.
    pub(crate) fn room(&self, limit: f64) -> f64 {
        if !self.is_moved {
            return limit;
        }
        // The partials around a partial go on for a little beyond the highest rate, which only
        // holds for a moment. They fall away faster than any power there, and are 70 dB down after
        // so many steps of the modulator's frequency, by the size of Bessel functions.
        let turned = limit / self.highest * self.moved;
        let steps = (20.0 * turned).min(2.0) + 2.0 * turned.cbrt();
        limit - steps * self.steepest
    }
}
