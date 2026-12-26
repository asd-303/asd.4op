//! Hard sync: an operator, the follower, starts its wave again in every cycle of another one, the
//! leader. What is heard then has the pitch of the leader, and the follower's own frequency decides
//! which of its partials are loud.
//!
//! A restart lies between two samples, and the wave jumps there, with a corner after it. Both have
//! partials without end, which would fold. So the wave before a restart goes on for a little, and the
//! one after it begins a little earlier, and the second fades in over the first: by the step that a
//! low-pass makes of a jump, with its middle at the exact moment of the restart. That is the wave with
//! the jump, less the partials that have no room, whatever the wave, what modulates it and how it
//! goes on after the jump, and it is not late.
//!
//! All of it is played at twice the sample rate. There the fade can be short, as what lies between the
//! end of the band and three times that folds to above the band, and goes on the way back.

use crate::band_edge::BandEdge;
use crate::fm::Raise;
use crate::unison::MAX_UNISON;
use crate::{NUM_OPS, OpPatch, Patch, Shape};
use std::f64::consts::{PI, TAU};
use std::sync::LazyLock;

/// How long the fade is, in samples at twice the rate.
const FADE: usize = 12;
/// How long before its restart a wave begins to fade in.
const AHEAD: f64 = FADE as f64 / 2.0;

/// The low-pass, as shares of the cosines with 1, 2 and more cycles in the length of the fade.
/// Least squares: flat within 0.06 dB up to 0.227 of the doubled rate, which is 20 kHz at 88.2 kHz,
/// and 60 dB down from 0.5 on.
const COSINES: [f64; 5] = [
    1.004_029_724_152_904_4,
    0.996_583_487_642_299,
    0.980_931_007_692_794_6,
    0.605_116_632_567_965_8,
    0.122_909_529_006_855_7,
];

/// So many places of the fade between two samples are worked out before, and those between them lie on
/// lines, which are off by less than -90 dB.
const PLACES: usize = 128;

/// How much of the wave after a restart is heard, by the time since its fade began.
static SHARES: LazyLock<Vec<f32>> = LazyLock::new(|| {
    (0..=FADE * PLACES)
        .map(|place| {
            let share = place as f64 / (FADE * PLACES) as f64;
            let ripples = COSINES.iter().zip(1..).map(|(height, cycles)| {
                let cycles = f64::from(cycles);
                height / (PI * cycles) * (TAU * cycles * (share - 0.5)).sin()
            });
            (share + ripples.sum::<f64>()) as f32
        })
        .collect()
});

/// Makes the table that is made once, so that the audio thread does not have to.
pub(crate) fn prepare() {
    LazyLock::force(&SHARES);
}

fn share_after(age: f32) -> f32 {
    let place = age * PLACES as f32;
    let before = place as usize;
    match SHARES.get(before..before + 2) {
        Some(&[from, to]) => from + (to - from) * (place - before as f32),
        _ => 1.0,
    }
}

/// What an operator's wave does from one restart to the next.
#[derive(Clone, Copy, Debug, Default)]
struct Run {
    /// In cycles, 0..1.
    phase: f64,
    /// Samples since it began to fade in.
    age: f32,
    raise: Raise,
}

/// A leader restarts others at most once in four samples, as its frequency is below a quarter of the
/// doubled rate. So three may fade in over a fourth, and one more has room for a leader that has just
/// become faster or slower. The newest is not among these.
const MOST_OLDER: usize = 4;
/// All runs that a copy can have, the newest first.
pub(crate) const MOST_RUNS: usize = 1 + MOST_OLDER;

/// What is left of the runs of one copy before the newest one, while that fades in.
#[derive(Clone, Copy, Debug, Default)]
struct Older {
    /// The latest first. The last is what all the others fade in over.
    runs: [Run; MOST_OLDER],
    count: usize,
    /// Of the newest one.
    age: f32,
}

/// The runs of an operator, for each copy of the note.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Runs {
    /// Where the newest one is, in cycles, 0..1.
    pub(crate) phase: [f64; MAX_UNISON],
    /// What upward FM does to the newest one.
    raise: [Raise; MAX_UNISON],
    /// How many of the leader's cycles to come have their restart begun already: a whole number.
    ahead: [f64; MAX_UNISON],
    older: [Older; MAX_UNISON],
}

/// Where the copies of a leader have got to.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Cycles<const N: usize> {
    /// In cycles, 0..1.
    pub(crate) phase: [f64; N],
    /// Cycles per sample.
    pub(crate) increment: [f64; N],
    /// Whether one has begun with this sample.
    pub(crate) are_new: [bool; N],
}

impl<const N: usize> Default for Cycles<N> {
    fn default() -> Self {
        Self {
            phase: [0.0; N],
            increment: [0.0; N],
            are_new: [false; N],
        }
    }
}

impl Runs {
    fn starting_at(phase: [f64; MAX_UNISON]) -> Self {
        Self {
            phase,
            ..Self::default()
        }
    }

    /// All runs of a copy together, given what the wave is at the newest one's phase, and at that of any
    /// other by its place after the newest.
    #[inline]
    pub(crate) fn heard(
        &self,
        copy: usize,
        newest: f32,
        mut wave: impl FnMut(usize, f64) -> f32,
    ) -> f32 {
        let older = &self.older[copy];
        let Some((last, between)) = older.runs[..older.count].split_last() else {
            return newest;
        };
        let mut covered = share_after(older.age);
        let mut sum = covered * newest;
        for (place, run) in between.iter().enumerate() {
            let share = share_after(run.age);
            sum += (share - covered) * wave(place + 1, run.phase);
            covered = share;
        }
        sum + (1.0 - covered) * wave(older.count, last.phase)
    }

    /// How many runs a copy has.
    pub(crate) fn count(&self, copy: usize) -> usize {
        1 + self.older[copy].count
    }

    /// How many samples the newest run of a copy has to the start of its wave, if it has just begun.
    pub(crate) fn samples_to_start(&self, copy: usize) -> Option<f64> {
        self.raise[copy].samples_to_start()
    }

    /// Lets upward FM lead each run of a copy on to this sample, at which it raises their frequencies by
    /// so many cycles per sample, the newest first. Until the newest is at the start of its wave it
    /// raises it by `until_start` on the mean.
    pub(crate) fn lead(&mut self, copy: usize, raised: [f64; MOST_RUNS], until_start: f64) {
        let [newest, others @ ..] = raised;
        let step = self.raise[copy].go_on(newest, until_start);
        self.phase[copy] = wrapped(self.phase[copy] + step);
        let older = &mut self.older[copy];
        for (run, raised) in older.runs[..older.count].iter_mut().zip(others) {
            run.phase = wrapped(run.phase + run.raise.go_on(raised, raised));
        }
    }

    /// Goes on by a sample, in which the wave of each copy goes on by `increment` cycles, to where the
    /// leader is at `cycles`. Restarts lead to the phase `start`.
    #[inline]
    pub(crate) fn advance<const N: usize>(
        &mut self,
        increment: &[f64; N],
        start: f64,
        cycles: Option<&Cycles<N>>,
    ) {
        // Most of the time this is all there is to do.
        for (phase, increment) in self.phase.iter_mut().zip(increment) {
            let next = *phase + increment;
            *phase = if next >= 1.0 { next - 1.0 } else { next };
        }
        for (older, increment) in self.older.iter_mut().zip(increment) {
            if older.count > 0 {
                older.advance(*increment);
            }
        }
        let Some(cycles) = cycles else {
            return;
        };
        for (copy, increment) in increment.iter().enumerate() {
            let (phase, own) = (cycles.phase[copy], cycles.increment[copy]);
            let (left, is_new) = (self.ahead[copy] + 1.0 - phase, cycles.are_new[copy]);
            if is_new || left < AHEAD * own {
                self.follow(copy, start, *increment, (phase, own, is_new));
            }
        }
    }

    /// Begins the restarts of a copy that are near, for a leader at a phase that goes on by its own
    /// increment and may have begun a new cycle.
    #[inline(never)]
    fn follow(
        &mut self,
        copy: usize,
        start: f64,
        increment: f64,
        (phase, own, is_new): (f64, f64, bool),
    ) {
        if is_new {
            if self.ahead[copy] == 0.0 {
                // The leader got here so fast that nobody saw it coming.
                self.restart(copy, -phase / own, start, increment);
            } else {
                self.ahead[copy] -= 1.0;
            }
        }
        loop {
            let left = self.ahead[copy] + 1.0 - phase;
            if left >= AHEAD * own || left.is_nan() {
                break;
            }
            self.restart(copy, left / own, start, increment);
            self.ahead[copy] += 1.0;
        }
    }

    /// Begins the run of a copy that is at `start` in so many samples.
    fn restart(&mut self, copy: usize, samples: f64, start: f64, increment: f64) {
        let older = &mut self.older[copy];
        older.runs.rotate_right(1);
        older.runs[0] = Run {
            phase: self.phase[copy],
            age: older.age,
            raise: self.raise[copy],
        };
        older.count = (older.count + 1).min(MOST_OLDER);
        // From the start of its fade, even if that is late.
        older.age = (AHEAD - samples).min(1.0) as f32;
        let phase = start - samples * increment;
        self.phase[copy] = phase - phase.floor();
        self.raise[copy] = Raise::from_restart(samples);
    }
}

fn wrapped(cycles: f64) -> f64 {
    cycles - cycles.floor()
}

impl Older {
    /// Goes on by a sample, and leaves out what is covered by now.
    fn advance(&mut self, increment: f64) {
        self.age += 1.0;
        for run in &mut self.runs[..self.count] {
            let next = run.phase + increment;
            run.phase = if next >= 1.0 { next - 1.0 } else { next };
            run.age += 1.0;
        }
        let covering = self.runs[..self.count].iter().map(|run| run.age);
        let covering = std::iter::once(self.age).chain(covering);
        // Under the first that has faded in nothing is heard.
        if let Some(count) = covering.take(self.count).position(|age| age >= FADE as f32) {
            self.count = count;
        }
    }
}

/// What a voice needs beside the rest of it for operators that others restart.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct HardSync {
    /// Whether the voice can do so, from when it first had to.
    pub(crate) is_on: bool,
    /// Those of the voice. While it goes over from one to another it may differ from the sound.
    pub(crate) leaders: [Option<usize>; NUM_OPS],
    /// The operators that are to begin as if their leader had always led them.
    joining: [bool; NUM_OPS],
    /// The operators that have been restarted, and play what is in `runs` from then on. Their own phase
    /// goes on beside that for those that they lead.
    pub(crate) has_runs: [bool; NUM_OPS],
    pub(crate) runs: [Runs; NUM_OPS],
    /// The phase after a restart, in cycles.
    pub(crate) starts: [f64; NUM_OPS],
    pub(crate) edge: BandEdge,
}

impl HardSync {
    /// Whether one of these is a leader that the voice does not have yet.
    pub(crate) fn lacks(&self, leaders: &[Option<usize>; NUM_OPS]) -> bool {
        let mut pairs = leaders.iter().zip(&self.leaders);
        pairs.any(|(new, own)| new.is_some() && new != own)
    }

    /// Lets these lead from now on. An operator with another leader than before begins where it would be
    /// if that had always led it, unless it `starts` with the note. One that loses its leader goes on
    /// from where it is.
    pub(crate) fn follow(
        &mut self,
        leaders: &[Option<usize>; NUM_OPS],
        starts: impl Fn(usize) -> bool,
    ) {
        for (x, leader) in leaders.iter().enumerate() {
            if leader.is_some() && *leader != self.leaders[x] {
                self.is_on = true;
                self.has_runs[x] = false;
                self.joining[x] = !starts(x);
            }
        }
        self.leaders = *leaders;
    }

    /// Gets ready for a block of operators, whose own phases are at `phase` and go on by `increment`.
    pub(crate) fn begin(
        &mut self,
        ops: &[OpPatch; NUM_OPS],
        phase: &[[f64; MAX_UNISON]; NUM_OPS],
        increment: &[f64; NUM_OPS],
    ) {
        self.edge.settle();
        self.starts = ops.map(|op| op.start());
        for x in 0..NUM_OPS {
            let Some(leader) = self.leaders[x].filter(|_| !self.has_runs[x]) else {
                continue;
            };
            let cycles = increment[x] / increment[leader];
            self.runs[x] = Runs::starting_at(std::array::from_fn(|copy| {
                // Where it has got to since the leader last came round.
                let since = self.starts[x] + phase[leader][copy] * cycles;
                if self.joining[x] && since.is_finite() {
                    since - since.floor()
                } else {
                    phase[x][copy]
                }
            }));
            self.has_runs[x] = true;
        }
    }

    /// Gives the second copy of a note what the first one has.
    pub(crate) fn split(&mut self) {
        for runs in &mut self.runs {
            runs.phase[1] = runs.phase[0];
            runs.raise[1] = runs.raise[0];
            runs.ahead[1] = runs.ahead[0];
            runs.older[1] = runs.older[0];
        }
        self.edge.split();
    }
}

impl Patch {
    /// The operator that restarts each of them, if one does. Only a later letter leads, as in the
    /// algorithms, so none leads itself in a circle. It leads whatever its level is, but not when it is
    /// off. Noise has nothing to restart.
    pub fn leaders(&self) -> [Option<usize>; NUM_OPS] {
        std::array::from_fn(|x| {
            let op = &self.ops[x];
            let leader = op.sync.filter(|_| op.wave.shape != Shape::Noise)?;
            (leader > x && self.ops.get(leader)?.on).then_some(leader)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fade_goes_from_nothing_to_all_and_is_even_on_both_sides() {
        assert!(share_after(0.0).abs() < 1e-6);
        assert!((share_after(FADE as f32 / 2.0) - 0.5).abs() < 1e-6);
        assert_eq!(share_after(FADE as f32), 1.0);
        for place in 0..=60 {
            let age = place as f32 / 10.0;
            let both = share_after(age) + share_after(FADE as f32 - age);
            assert!((both - 1.0).abs() < 1e-5, "{age}: {both}");
        }
    }

    /// A leader that jumps between the slowest and the fastest there is.
    #[test]
    fn the_runs_add_up_to_one_wave_however_fast_the_leader_is() {
        let mut runs = Runs::starting_at([0.0; MAX_UNISON]);
        let mut phase = 0.0;
        for n in 0..100_000 {
            let increment = match n / 37 % 3 {
                0 => 0.249_999,
                1 => 0.0,
                _ => 0.013,
            };
            phase += increment;
            let is_new = phase >= 1.0;
            phase -= f64::from(u8::from(is_new));
            let cycles = Cycles {
                phase: [phase],
                increment: [increment],
                are_new: [is_new],
            };
            runs.advance(&[0.2], 0.3, Some(&cycles));
            assert!(runs.older[0].count <= MOST_OLDER);
            assert!((0.0..1.0).contains(&runs.phase[0]));
            let heard = runs.heard(0, 1.0, |_, _| 1.0);
            assert!((heard - 1.0).abs() < 1e-5, "{heard}");
        }
    }
}
