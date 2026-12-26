//! The volume of a note after a filter that sounds on by itself, or after its saturation.
//!
//! The envelopes of the operators act before the filter. One that rings then sounds on when they are
//! through, and would be cut off in the middle of a wave. So what the envelopes have in common, the
//! volume, is taken out before the filter and put on behind it, and the filter fades with the note.
//!
//! Of several carriers the volume is the mean of their envelopes, by how loud each of them is. How they
//! differ from it stays in front of the filter, and so does what an envelope does faster than a volume may
//! move without a click: the two together are always what the envelopes say.

use crate::NUM_OPS;

/// How long the volume takes at the least to half of what it was, and in a note that goes on from silence to
/// full.
const HALVES_S: f32 = 0.001;
const RISE_S: f32 = 0.001;
/// Below this, which is -60 dB, no more is taken out in front of the filter.
const LEAST: f32 = 1e-3;
/// Below this, which is -80 dB, all carriers together are as good as silent and all count the same, and a
/// volume on its way to nothing is there.
const SILENT: f32 = 1e-4;

/// The most samples that the operators or the way after them may be late.
const WAITING: usize = 32;

/// How much the envelope of each operator counts.
pub(crate) type Weights = [f32; NUM_OPS];

/// How much each of the operators counts whose levels are these. Only those that are `heard` count
/// together as one whole. Others may be on their way out.
pub(crate) fn weights(levels: &Weights, heard: &Weights) -> Weights {
    let pairs = || levels.iter().zip(heard);
    let whole: f32 = pairs().map(|(level, heard)| level * heard).sum();
    if whole < SILENT {
        let count: f32 = heard.iter().sum();
        return [1.0 / count.max(1.0); NUM_OPS];
    }
    levels.map(|level| (level / whole).min(1.0))
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct NoteVolume {
    weights: Weights,
    /// Per sample, and where they are at the end of the next few.
    step: Weights,
    end: Weights,
    now: f32,
    /// Whether it has only risen since the note began: there is nothing yet that could click.
    is_new: bool,
    /// By how much of it the filter goes: 0 while the envelopes act before the filter, and 1 when the
    /// volume acts behind it.
    share: f32,
    share_step: f32,
    share_end: f32,
    has_begun: bool,
    /// The last volumes that the envelopes asked for, and the last ones there were, at places that go
    /// round.
    asked: [f32; WAITING],
    given: [f32; WAITING],
    at: usize,
    /// For how many samples what is given has been silent.
    silent_for: usize,
}

impl Default for NoteVolume {
    fn default() -> Self {
        Self {
            weights: [0.0; NUM_OPS],
            step: [0.0; NUM_OPS],
            end: [0.0; NUM_OPS],
            now: 0.0,
            is_new: true,
            has_begun: false,
            share: 0.0,
            share_step: 0.0,
            share_end: 0.0,
            asked: [0.0; WAITING],
            given: [1.0; WAITING],
            at: 0,
            silent_for: 0,
        }
    }
}

/// How fast the volume may move with each sample: by a step up, and by a factor down.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Limits {
    rise: f32,
    fall: f32,
}

impl Limits {
    pub(crate) fn new(sample_rate: f32) -> Self {
        let step = |seconds: f32| 1.0 / (seconds * sample_rate).max(1.0);
        Self {
            rise: step(RISE_S),
            fall: (-1.0 / (HALVES_S * sample_rate).max(1.0)).exp2(),
        }
    }
}

impl NoteVolume {
    /// Of a note that starts with these weights, and with the volume behind the filter if it `is_behind`.
    pub(crate) fn new(weights: Weights, is_behind: bool) -> Self {
        let share = if is_behind { 1.0 } else { 0.0 };
        Self {
            weights,
            end: weights,
            share,
            share_end: share,
            ..Self::default()
        }
    }

    /// Whether all of it acts before the filter, and on from now.
    pub(crate) fn is_before(&self) -> bool {
        self.share_end == 0.0
    }

    /// Gets ready for the next `samples`, in which the weights go the share `most` of the way to `goal`,
    /// and the volume as much of the way behind the filter, or before it.
    pub(crate) fn sweep(&mut self, goal: &Weights, is_behind: bool, most: f32, samples: usize) {
        let per_sample = 1.0 / samples as f32;
        self.weights = self.end;
        for (end, goal) in self.end.iter_mut().zip(goal) {
            *end += (goal - *end) * most;
        }
        self.step = std::array::from_fn(|x| (self.end[x] - self.weights[x]) * per_sample);
        self.share = self.share_end;
        // A note that has ended fades with it in any case, and not with what may ring in the filter.
        let goal = if is_behind || self.now == 0.0 {
            1.0
        } else {
            0.0
        };
        self.share_end += (goal - self.share_end).clamp(-most, most);
        self.share_step = (self.share_end - self.share) * per_sample;
    }

    /// Goes on by a sample in which the envelopes are at these levels and the operators are `heard` by so
    /// much. Returns what the sound that comes in is multiplied by, if the operators bring it `late` by so
    /// many samples, and what comes out of the filter is multiplied by at once.
    #[inline]
    pub(crate) fn next(
        &mut self,
        envelopes: &Weights,
        heard: &Weights,
        late: usize,
        limits: Limits,
    ) -> [f32; 2] {
        let mut asked = 0.0;
        for x in 0..NUM_OPS {
            asked += self.weights[x] * heard[x] * envelopes[x];
            self.weights[x] += self.step[x];
        }
        if !self.has_begun {
            // As if they had always been there.
            (self.asked, self.has_begun) = ([asked; WAITING], true);
        }
        self.at = (self.at + 1) % WAITING;
        self.asked[self.at] = asked;
        let asked = self.asked[(self.at + WAITING - late) % WAITING];
        if asked < self.now {
            self.is_new = false;
            let fallen = self.now * limits.fall;
            self.now = if asked == 0.0 && fallen < SILENT {
                0.0
            } else {
                asked.max(fallen)
            };
        } else if self.is_new {
            self.now = asked;
        } else {
            self.now = asked.min(self.now + limits.rise);
        }
        let taken = self.now.max(asked).max(LEAST);
        let into = 1.0 / (1.0 + self.share * (taken - 1.0));
        let out = 1.0 + self.share * (self.now - 1.0);
        self.share += self.share_step;
        self.given[self.at] = out;
        self.silent_for = if out > 0.0 { 0 } else { self.silent_for + 1 };
        [into, out]
    }

    /// What the sound is multiplied by that comes out so many samples later than it went in.
    #[inline]
    pub(crate) fn of_late(&self, late: usize) -> f32 {
        self.given[(self.at + WAITING - late) % WAITING]
    }

    /// Whether something may still be heard that comes out so many samples later.
    pub(crate) fn sounds(&self, late: usize) -> bool {
        self.silent_for <= late
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALONE: Weights = [1.0, 0.0, 0.0, 0.0];

    #[test]
    fn a_volume_never_jumps_in_a_note_that_goes_on() {
        let limits = Limits::new(48_000.0);
        let mut volume = NoteVolume::new(ALONE, true);
        let mut before = None;
        for n in 0..4000 {
            let asked = if (n / 500) % 2 == 0 { 1.0 } else { 0.0 };
            let [into, out] = volume.next(&[asked, 0.0, 0.0, 0.0], &ALONE, 0, limits);
            if let Some(before) = before {
                assert!(out - before <= limits.rise * 1.001);
                assert!(out >= before * limits.fall * 0.999 || before < 2.0 * SILENT);
            }
            // What comes in never gets higher than the operators are.
            assert!(asked * into <= 1.0 + 1e-6);
            before = Some(out);
        }
    }

    #[test]
    fn before_and_behind_the_filter_together_are_the_envelope() {
        let limits = Limits::new(48_000.0);
        let mut volume = NoteVolume::new(ALONE, true);
        for n in 0..4800 {
            // Falls much faster than the volume may.
            let asked = (-(n as f32) / 40.0).exp();
            let [into, out] = volume.next(&[asked, 0.0, 0.0, 0.0], &ALONE, 0, limits);
            let expected = asked * out / out.max(LEAST);
            assert!((asked * into * out - expected).abs() < 1e-6, "{n}");
        }
    }

    #[test]
    fn carriers_count_by_how_loud_they_are() {
        let all = [1.0, 1.0, 0.0, 0.0];
        assert_eq!(weights(&[0.6, 0.2, 0.9, 0.0], &all)[..2], [0.75, 0.25]);
        // Silent ones all the same.
        assert_eq!(weights(&[0.0; NUM_OPS], &all)[..2], [0.5, 0.5]);
        // One on its way out never counts for more than all of a note.
        assert_eq!(
            weights(&[0.001, 0.0, 1.0, 0.0], &[1.0, 0.0, 0.0, 0.0])[2],
            1.0
        );
    }
}
