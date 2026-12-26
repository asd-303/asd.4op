//! A way through something that makes a sound a little late, and past it.
//!
//! A note that starts on it runs ahead by as many samples, so that it is heard when it is played. One
//! that is led there while it sounds blends in, and out again, and a sound that does not go there is
//! not changed.

use crate::unison::MAX_UNISON;

/// The way of one voice, which makes it late by `DELAY` samples.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Detour<const DELAY: usize> {
    /// How much of the sound comes that way, 0..=1, and the step per sample.
    share: f32,
    step: f32,
    /// The share at the end of the next few samples.
    end: f32,
    /// Whether the note runs ahead of when it is heard by `DELAY`, because it started on the way. Then
    /// the sound has to wait for as long where it does not go there.
    runs_ahead: bool,
    /// What waits, and the place of the oldest of it.
    waiting: [[f32; MAX_UNISON]; DELAY],
    oldest: usize,
}

impl<const DELAY: usize> Default for Detour<DELAY> {
    fn default() -> Self {
        Self::new(false)
    }
}

impl<const DELAY: usize> Detour<DELAY> {
    /// Of a note that starts there, or past it, so there is nothing to blend from.
    pub(crate) fn new(is_on: bool) -> Self {
        let share = if is_on { 1.0 } else { 0.0 };
        Self {
            share,
            step: 0.0,
            end: share,
            runs_ahead: is_on,
            waiting: [[0.0; MAX_UNISON]; DELAY],
            oldest: 0,
        }
    }

    /// Whether the sound is the same without it.
    pub(crate) fn is_out(&self) -> bool {
        self.end == 0.0 && !self.runs_ahead
    }

    /// By how many samples the note has to run ahead to be heard when it is played.
    pub(crate) fn ahead(&self) -> usize {
        if self.runs_ahead { DELAY } else { 0 }
    }

    pub(crate) fn runs_ahead(&self) -> bool {
        self.runs_ahead
    }

    /// Gets ready for the next `samples`, in which the sound is led there or not and goes at most
    /// `most` of the way in or out. Returns whether any of it goes there.
    pub(crate) fn sweep(&mut self, is_on: bool, most: f32, samples: usize) -> bool {
        self.share = self.end;
        let goal = if is_on { 1.0 } else { 0.0 };
        self.end += (goal - self.end).clamp(-most, most);
        self.step = (self.end - self.share) / samples as f32;
        self.share != 0.0 || self.step != 0.0
    }

    /// The next sample of the sound past it, as late as the note needs it.
    #[inline]
    pub(crate) fn wait<const N: usize>(&mut self, mut past: [f32; N]) -> [f32; N] {
        if self.runs_ahead {
            let waiting = &mut self.waiting[self.oldest];
            past.swap_with_slice(&mut waiting[..N]);
            self.oldest = (self.oldest + 1) % DELAY;
        }
        past
    }

    /// How much of the next sample comes that way.
    #[inline]
    pub(crate) fn share(&self) -> f32 {
        self.share
    }

    /// Whether nothing comes that way in the next samples.
    #[inline]
    pub(crate) fn is_empty(&self) -> bool {
        self.share == 0.0 && self.step == 0.0
    }

    /// Whether the share does not move in the next samples.
    pub(crate) fn is_still(&self) -> bool {
        self.step == 0.0
    }

    #[inline]
    pub(crate) fn advance(&mut self) {
        self.share += self.step;
    }

    /// Lets the second copy of the note go on from where the first one is.
    pub(crate) fn split(&mut self) {
        for waiting in &mut self.waiting {
            waiting[1] = waiting[0];
        }
    }
}
