//! The LFO: a slow wave that moves up to two targets, for each note by itself or with the song.

use crate::{Offsets, Random, Route, Steps, Target, random, steps};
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

/// What the LFO plays: its shape, or what takes the place of that.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LfoWave {
    Shape(LfoShape),
    /// Those of [`Lfo::steps`].
    Steps,
    Random(Random),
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
    /// Random levels, which play in place of the shape and of the steps.
    pub random: Option<Random>,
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
    /// What it moves beside that target, with an amount of its own. On the same target the two add
    /// up.
    pub second: Route,
}

impl Default for Lfo {
    fn default() -> Self {
        Self {
            on: true,
            shape: LfoShape::Sine,
            steps: Steps::default(),
            random: None,
            rate: LfoRate::Free { hz: 5.0 },
            amount: 0.0,
            phase: 0.0,
            fade_in_s: 0.0,
            target: Target::Pitch,
            second: Route::default(),
        }
    }
}

impl Lfo {
    /// Its two targets with their amounts.
    pub fn routes(&self) -> [Route; 2] {
        let first = Route {
            target: self.target,
            amount: self.amount,
        };
        [first, self.second]
    }

    /// What it moves now where it is set to a target: that one, or [`Target::None`] if it is off, or
    /// for a target of its own, which only other sources move.
    pub(crate) fn moved(&self, target: Target) -> Target {
        match target {
            Target::LfoRate | Target::LfoAmount => Target::None,
            target if self.on => target,
            _ => Target::None,
        }
    }

    /// What it plays now. If more than one takes the place of the shape, the random levels do.
    pub fn wave(&self) -> LfoWave {
        match self.random {
            Some(random) => LfoWave::Random(random),
            None if self.steps.on => LfoWave::Steps,
            None => LfoWave::Shape(self.shape),
        }
    }

    /// The lowest and the highest value it takes.
    pub(crate) fn extremes(&self) -> (f32, f32) {
        match self.wave() {
            LfoWave::Steps => self.steps.extremes(),
            LfoWave::Shape(_) | LfoWave::Random(_) => (-1.0, 1.0),
        }
    }

    /// How many cycles make up all of the wave: for steps, each is a cycle, and random levels never
    /// come again.
    fn length(&self) -> f64 {
        match self.wave() {
            LfoWave::Shape(_) => 1.0,
            LfoWave::Steps => self.steps.played().len() as f64,
            LfoWave::Random(_) => f64::INFINITY,
        }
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
    /// The amounts at the last look, with what sources add to them.
    amounts: [f32; 2],
    /// The key that the note began with. A solo voice that goes on to another one keeps it, or its
    /// random levels would jump off the beat.
    key: u8,
    /// See [`Self::seed`].
    own_seed: u32,
    heard: Option<[Heard; 2]>,
}

/// What the LFO gives to one of its targets, with its jumps rounded.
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

impl Heard {
    fn moves(&self) -> bool {
        self.target != Target::None && self.level != 0.0
    }

    /// How far it gets on the way to this from what it gave before. `step` is the time since then, as
    /// a share of [`ROUNDING_S`].
    fn after(self, old: &Heard, step: f64) -> Self {
        // It lets go of the old target before it takes hold of a new one.
        let target = if old.level == 0.0 {
            self.target
        } else {
            old.target
        };
        let level = if target == self.target {
            self.level
        } else {
            0.0
        };
        // A jump of a ratio goes on from the same point of the wave and does not click, and on a way
        // there the ratios in between would be heard.
        let wave = if target.is_ratio() {
            self.wave
        } else {
            towards(old.wave, self.wave, 2.0 * step)
        };
        Self {
            wave,
            level: towards(old.level, level, step),
            target,
        }
    }
}

/// A level that is held until the next one, and which one it is.
#[derive(Clone, Copy, Debug)]
struct HeldLevel {
    step: i64,
    level: f32,
}

impl RunningLfo {
    /// Starts anew with a note on a key, which has a random number of its own.
    pub(crate) fn restart(&mut self, key: u8, random: f32) {
        self.cycles = 0.0;
        self.seconds = 0.0;
        self.key = key;
        self.own_seed = random::next_seed(self.own_seed, random);
    }

    /// Whether it needs a look more often than once in a block.
    pub(crate) fn is_moving(&self, lfo: &Lfo) -> bool {
        let still_heard = self.heard.iter().flatten().any(Heard::moves);
        let mut routes = lfo.routes().into_iter().zip(self.amounts);
        let wanted = lfo.on
            && routes.any(|(route, amount)| {
                route.target != Target::None && (route.amount != 0.0 || amount != 0.0)
            });
        wanted || still_heard
    }

    /// What decides the random levels of the note. By itself each note has levels of its own. In time
    /// with the song the key decides them, together with the place in the song: so the song sounds the
    /// same whenever it is played from a place, and the notes of a chord still move apart.
    fn seed(&self, lfo: &Lfo) -> u32 {
        match lfo.rate {
            LfoRate::Free { .. } => self.own_seed,
            LfoRate::Synced { .. } => self.key.into(),
        }
    }

    /// The level that is held after some cycles, or `None` for a wave that holds none.
    fn held_at(&self, lfo: &Lfo, cycles: f64) -> Option<HeldLevel> {
        let turns = f64::from(lfo.phase) / 360.0;
        match lfo.wave() {
            LfoWave::Steps => {
                let place = lfo.steps.place(cycles + turns * lfo.length());
                Some(HeldLevel {
                    step: place as i64,
                    level: lfo.steps.levels[place],
                })
            }
            LfoWave::Random(Random::Held) => {
                let step = steps::begun(cycles + turns);
                Some(HeldLevel {
                    step: step as i64,
                    level: Random::Held.at(self.seed(lfo), step),
                })
            }
            LfoWave::Random(Random::Smooth) | LfoWave::Shape(_) => None,
        }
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
        let Some([first, second]) = self.heard else {
            return most;
        };
        let sample_rate = f64::from(sample_rate);
        let held_after = |samples: usize| {
            let seconds = samples as f64 / sample_rate;
            self.held_at(lfo, self.cycles_after(lfo, seconds, beats_after(samples)))
        };
        let Some(now) = held_after(0) else {
            return most;
        };
        // A second target that is not moved needs no look of its own.
        let second = Some(second).filter(Heard::moves);
        let most = [Some(first), second]
            .into_iter()
            .flatten()
            .map(|heard| f64::from((now.level - heard.wave).abs()))
            .filter(|way| *way > 0.0)
            .map(|way| ((way / 2.0 * ROUNDING_S * sample_rate) as usize).max(1))
            .fold(most, usize::min);
        let is_next =
            |samples: usize| held_after(samples).is_some_and(|then| then.step != now.step);
        if !is_next(most) {
            return most;
        }
        (1..most).find(|n| is_next(*n)).unwrap_or(most)
    }

    /// Goes on by some seconds, in which the song goes through `beats`, and adds how far its targets
    /// are moved at their end. `offsets` are those of the sources that can move the LFO itself.
    pub(crate) fn advance(
        &mut self,
        lfo: &Lfo,
        seconds: f64,
        beats: Range<f64>,
        offsets: &mut Offsets,
    ) {
        self.seconds += seconds;
        // No step begins on the way, so the one at its start is held until the end.
        let held = self.held_at(lfo, self.cycles_after(lfo, 0.0, beats.start));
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
        // Before the LFO adds anything, so that neither target moves the other one's amount.
        let routes = lfo.routes();
        self.amounts = routes.map(|route| offsets.moved(Target::LfoAmount, route.amount));

        let time = cycles + f64::from(lfo.phase) / 360.0;
        let wave = match (held, lfo.wave()) {
            (Some(held), _) => held.level,
            (None, LfoWave::Random(random)) => random.at(self.seed(lfo), time),
            (None, _) => lfo.shape.at(time),
        };
        let faded_in = if self.seconds < f64::from(lfo.fade_in_s) {
            (self.seconds / f64::from(lfo.fade_in_s)) as f32
        } else {
            1.0
        };
        let heard: [Heard; 2] = std::array::from_fn(|n| {
            let level = if lfo.on {
                self.amounts[n] * faded_in
            } else {
                0.0
            };
            let new = Heard {
                wave,
                level,
                target: routes[n].target,
            };
            self.heard
                .map_or(new, |old| new.after(&old[n], seconds / ROUNDING_S))
        });
        for heard in heard {
            offsets.add(heard.target, heard.wave * heard.level);
        }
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
