//! The LFO: a slow wave that moves one target, for each note by itself or with the song.

use crate::{Offsets, Steps, Target};
use std::f64::consts::TAU;
use std::ops::Range;

/// Its number is saved in projects, so the list is append-only.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LfoShape {
    #[default]
    Sine = 0,
    Triangle = 1,
    Square = 2,
    Saw = 3,
}

impl LfoShape {
    pub const ALL: [LfoShape; 4] = [
        LfoShape::Sine,
        LfoShape::Triangle,
        LfoShape::Square,
        LfoShape::Saw,
    ];

    /// The shape with a number, or the last one for a number that is too large.
    pub fn from_number(number: u8) -> Self {
        Self::ALL[usize::from(number).min(Self::ALL.len() - 1)]
    }

    pub fn number(self) -> u8 {
        self as u8
    }

    pub fn name(self) -> &'static str {
        match self {
            LfoShape::Sine => "sine",
            LfoShape::Triangle => "triangle",
            LfoShape::Square => "square",
            LfoShape::Saw => "saw",
        }
    }

    /// The wave after some cycles, -1..=1.
    pub fn at(self, cycles: f64) -> f32 {
        let place = cycles.rem_euclid(1.0);
        let value = match self {
            LfoShape::Sine => (TAU * place).sin(),
            LfoShape::Triangle => 1.0 - 4.0 * (place - 0.5).abs(),
            LfoShape::Square if place < 0.5 => 1.0,
            LfoShape::Square => -1.0,
            LfoShape::Saw => 1.0 - 2.0 * place,
        };
        value as f32
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LfoRate {
    /// Every note has an LFO of its own, which starts with it. With steps, so many of them a
    /// second.
    Free { hz: f32 },
    /// The LFOs of all notes follow the song, with one cycle, or one step, in so many beats. No
    /// source moves this rate, or the notes would leave the beat.
    Synced { beats: f64 },
}

/// Settings of the LFO.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lfo {
    pub on: bool,
    pub shape: LfoShape,
    /// Play in place of the shape while they are on.
    pub steps: Steps,
    pub rate: LfoRate,
    /// -1..=1. At 1 it moves the target by its full scale, up and down. Below 0 the shape is upside
    /// down.
    pub amount: f32,
    /// Where in the cycle a note starts, or how far ahead of the beat a synced LFO is, in
    /// degrees.
    pub phase: f32,
    /// How long each note takes to reach the whole amount.
    pub fade_in_s: f32,
    /// Its own rate and amount are targets for other sources. It does not move itself.
    pub target: Target,
}

impl Default for Lfo {
    fn default() -> Self {
        Self {
            on: true,
            shape: LfoShape::Sine,
            steps: Steps::default(),
            rate: LfoRate::Free { hz: 5.0 },
            amount: 0.0,
            phase: 0.0,
            fade_in_s: 0.0,
            target: Target::Pitch,
        }
    }
}

impl Lfo {
    /// The target it moves now, or [`Target::None`]: it is off, or set to a target of its own,
    /// which only other sources move.
    pub(crate) fn moved_target(&self) -> Target {
        match self.target {
            Target::LfoRate | Target::LfoAmount => Target::None,
            target if self.on => target,
            _ => Target::None,
        }
    }

    /// The lowest and the highest value it takes.
    pub(crate) fn extremes(&self) -> (f32, f32) {
        if self.steps.on {
            self.steps.extremes()
        } else {
            (-1.0, 1.0)
        }
    }

    /// How many cycles make up all of the wave: for steps, each is a cycle.
    fn length(&self) -> f64 {
        if self.steps.on {
            self.steps.played().len() as f64
        } else {
            1.0
        }
    }

    fn step_at(&self, cycles: f64) -> usize {
        let start = f64::from(self.phase) / 360.0 * self.length();
        self.steps.place(cycles + start)
    }
}

/// How long a jump takes from one end of the wave to the other, and any change of the amount
/// from nothing to everything. The fastest synced LFO at the highest tempo is still slower than
/// that everywhere else, so only jumps are rounded.
const ROUNDING_S: f64 = 0.002;

/// One voice's LFO.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct RunningLfo {
    /// Since the note began, at a rate of its own, or since the wave last began again.
    cycles: f64,
    seconds: f64,
    /// By how much sources moved the rate at the last look.
    rate_offset: f32,
    /// The amount at the last look, with what sources add to it.
    amount: f32,
    heard: Option<Heard>,
}

/// What the LFO gives, with its jumps rounded.
#[derive(Clone, Copy, Debug)]
struct Heard {
    wave: f32,
    /// The amount, faded in.
    level: f32,
    target: Target,
}

/// Moves `from` towards `to`, by `step` at most.
fn towards(from: f32, to: f32, step: f64) -> f32 {
    let step = step as f32;
    from + (to - from).clamp(-step, step)
}

impl RunningLfo {
    pub(crate) fn restart(&mut self) {
        self.cycles = 0.0;
        self.seconds = 0.0;
    }

    /// Whether it needs a look more often than once in a block.
    pub(crate) fn is_moving(&self, lfo: &Lfo) -> bool {
        let still_heard = self
            .heard
            .is_some_and(|heard| heard.target != Target::None && heard.level != 0.0);
        let wanted = lfo.on && (lfo.amount != 0.0 || self.amount != 0.0);
        (wanted && lfo.target != Target::None) || still_heard
    }

    /// Where the LFO is in cycles, some seconds after the last look, when the song is at `beats`.
    fn cycles_after(&self, lfo: &Lfo, seconds: f64, beats: f64) -> f64 {
        match lfo.rate {
            LfoRate::Free { hz } => {
                let hz = Target::LfoRate.moved(hz, self.rate_offset);
                (self.cycles + f64::from(hz) * seconds) % lfo.length()
            }
            LfoRate::Synced { beats: cycle } => beats / cycle,
        }
    }

    /// How many of the next samples to go before the next look, `most` at most, so that a step
    /// begins right at one, and the way to its level is a straight line up to the last sample,
    /// however long the blocks are. `beats_after` tells where the song is so many samples after
    /// the last look.
    pub(crate) fn samples_to_look(
        &self,
        lfo: &Lfo,
        sample_rate: f32,
        beats_after: impl Fn(usize) -> f64,
        most: usize,
    ) -> usize {
        let Some(heard) = self.heard.filter(|_| lfo.steps.on) else {
            return most;
        };
        let sample_rate = f64::from(sample_rate);
        let step_after = |samples: usize| {
            let seconds = samples as f64 / sample_rate;
            lfo.step_at(self.cycles_after(lfo, seconds, beats_after(samples)))
        };
        let step = step_after(0);
        let way = f64::from((lfo.steps.levels[step] - heard.wave).abs());
        let most = if way > 0.0 {
            let arrival = way / 2.0 * ROUNDING_S * sample_rate;
            most.min((arrival as usize).max(1))
        } else {
            most
        };
        if step_after(most) == step {
            return most;
        }
        (1..most).find(|n| step_after(*n) != step).unwrap_or(most)
    }

    /// Goes on by some seconds, in which the song goes through `beats`, and adds how far the target
    /// is moved at their end. `offsets` are those of the sources that can move the LFO itself.
    pub(crate) fn advance(
        &mut self,
        lfo: &Lfo,
        seconds: f64,
        beats: Range<f64>,
        offsets: &mut Offsets,
    ) {
        self.seconds += seconds;
        // No step begins on the way, so the one at its start is held until the end.
        let held = lfo
            .steps
            .on
            .then(|| lfo.step_at(self.cycles_after(lfo, 0.0, beats.start)));
        // The first look is at the note's first sample already, where its first step begins.
        let seconds_on = if held.is_some() && self.heard.is_none() {
            0.0
        } else {
            seconds
        };
        let cycles = self.cycles_after(lfo, seconds_on, beats.end);
        if let LfoRate::Free { .. } = lfo.rate {
            self.cycles = cycles;
        }
        self.rate_offset = offsets.of(Target::LfoRate);
        self.amount = offsets.moved(Target::LfoAmount, lfo.amount);

        let wave = match held {
            Some(step) => lfo.steps.levels[step],
            None => lfo.shape.at(cycles + f64::from(lfo.phase) / 360.0),
        };
        let faded_in = if self.seconds < f64::from(lfo.fade_in_s) {
            (self.seconds / f64::from(lfo.fade_in_s)) as f32
        } else {
            1.0
        };
        let level = if lfo.on { self.amount * faded_in } else { 0.0 };
        let heard = match self.heard {
            None => Heard {
                wave,
                level,
                target: lfo.target,
            },
            Some(old) => {
                let step = seconds / ROUNDING_S;
                // It lets go of the old target before it takes hold of a new one.
                let target = if old.level == 0.0 {
                    lfo.target
                } else {
                    old.target
                };
                let level = if target == lfo.target { level } else { 0.0 };
                // A jump of a ratio goes on from the same point of the wave and does not click, and
                // on a way there the ratios in between would be heard.
                let wave = if target.is_ratio() {
                    wave
                } else {
                    towards(old.wave, wave, 2.0 * step)
                };
                Heard {
                    wave,
                    level: towards(old.level, level, step),
                    target,
                }
            }
        };
        offsets.add(heard.target, heard.wave * heard.level);
        self.heard = Some(heard);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How far an LFO moves its target at many moments in a row.
    fn moves(lfo: &Lfo) -> Vec<f32> {
        const SECONDS: f64 = 0.001;
        let mut running = RunningLfo::default();
        let moves = (0..1000).map(|n| {
            let mut offsets = Offsets::default();
            let beats = f64::from(n) * 2.0 * SECONDS;
            running.advance(lfo, SECONDS, beats..beats, &mut offsets);
            offsets.of(lfo.target)
        });
        moves.collect()
    }

    #[test]
    fn a_negative_amount_moves_every_target_exactly_the_other_way() {
        for shape in LfoShape::ALL {
            for number in 1..Target::COUNT as u8 {
                for rate in [LfoRate::Free { hz: 7.3 }, LfoRate::Synced { beats: 0.5 }] {
                    let up = Lfo {
                        shape,
                        rate,
                        amount: 1.0,
                        phase: 30.0,
                        fade_in_s: 0.2,
                        target: Target::from_number(number),
                        ..Lfo::default()
                    };
                    let down = Lfo { amount: -1.0, ..up };
                    let opposite: Vec<f32> = moves(&down).iter().map(|by| -by).collect();
                    let expected = moves(&up);
                    assert_eq!(opposite, expected, "{up:?}");
                    let furthest = expected.iter().fold(0.0f32, |m, by| m.max(by.abs()));
                    assert!(furthest > 0.95, "{up:?}: {furthest}");
                }
            }
        }
    }
}
