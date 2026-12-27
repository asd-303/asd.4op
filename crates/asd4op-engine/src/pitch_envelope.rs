//! The pitch envelope: from an initial pitch to the amount, on to a sustained pitch and to the one
//! it ends on, each in semitones beside the note. It holds its last pitch as long as the note
//! sounds.

use crate::env::{EnvParams, EnvRates, EnvShape, Level, Looping};
use crate::{Offsets, Target};
use std::ops::{Add, Mul, Sub};

/// Settings of the pitch envelope. The default is the envelope asd.4op always had: from the note to
/// the amount and back, whether the key is held or not. So it is a one shot that ends where its
/// decay does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PitchEnvelope {
    pub on: bool,
    /// Where a note starts, in semitones, -96..=96.
    pub initial: f32,
    /// Where the attack leads, in semitones, -60..=60. [`Target::PitchEnvelopeAmount`] moves it.
    pub amount: f32,
    /// Where the decay leads, in semitones, -96..=96.
    pub sustain: f32,
    /// Where the release leads, in semitones, -96..=96.
    pub end: f32,
    pub attack_s: f32,
    pub decay_s: f32,
    pub release_s: f32,
    /// See [`EnvShape`] for these and those below.
    pub attack_curve: f32,
    pub decay_curve: f32,
    pub release_curve: f32,
    pub looping: Looping,
    pub time_by_velocity: f32,
    pub time_by_key: f32,
    /// The pitch it moves: [`Target::Pitch`] or that of one operator.
    pub target: Target,
}

impl Default for PitchEnvelope {
    fn default() -> Self {
        Self {
            on: true,
            initial: 0.0,
            amount: 0.0,
            sustain: 0.0,
            end: 0.0,
            attack_s: 0.0,
            decay_s: 0.1,
            release_s: 0.1,
            attack_curve: 0.0,
            decay_curve: 1.0,
            release_curve: 1.0,
            looping: Looping::OneShot,
            time_by_velocity: 0.0,
            time_by_key: 0.0,
            target: Target::Pitch,
        }
    }
}

/// The furthest that a level goes, in semitones.
const FURTHEST: f32 = 96.0;

impl PitchEnvelope {
    /// Whether it is set to anything that the envelope asd.4op always had could not do. That one is
    /// looked at every [`SPAN`](crate::modulation::SPAN) samples, and has to be, so that old
    /// projects render the same samples. All others are followed with every sample. The release
    /// does not count, because it goes nowhere between a sustain and an end on the note.
    pub(crate) fn is_staged(&self) -> bool {
        let Self {
            on,
            amount,
            attack_s,
            decay_s,
            release_s,
            release_curve,
            target,
            ..
        } = *self;
        let always_there = Self {
            on,
            amount,
            attack_s,
            decay_s,
            release_s,
            release_curve,
            target,
            ..Self::default()
        };
        on && *self != always_there
    }

    /// Whether it does anything, unless a source moves its amount.
    pub(crate) fn moves(&self) -> bool {
        self.on && (self.amount != 0.0 || self.is_staged())
    }

    /// The amount as `offsets` move it, in semitones.
    pub(crate) fn moved_amount(&self, offsets: &Offsets) -> f32 {
        offsets.moved(Target::PitchEnvelopeAmount, self.amount)
    }

    /// How far it moves its target while it is at `level`, in semitones, with the amount as
    /// `offsets` move it.
    pub(crate) fn semitones(&self, level: PitchLevel, offsets: &Offsets) -> f32 {
        let amount = self.moved_amount(offsets);
        level.semitones(amount)
    }

    /// Adds how far it moves its target while it is at `level`.
    pub(crate) fn move_pitch(&self, level: PitchLevel, offsets: &mut Offsets) {
        const SEMITONES_AT_FULL_SCALE: f32 = 12.0;
        if self.on {
            let semitones = self.semitones(level, offsets);
            offsets.add(self.target, semitones / SEMITONES_AT_FULL_SCALE);
        }
    }

    /// All of its settings but the levels.
    fn shape(&self) -> EnvShape {
        EnvShape {
            attack_curve: self.attack_curve,
            decay_curve: self.decay_curve,
            release_curve: self.release_curve,
            looping: self.looping,
            time_by_velocity: self.time_by_velocity,
            time_by_key: self.time_by_key,
            ..EnvShape::default()
        }
    }

    /// For a note with this velocity (0..=1) and key. `times` multiplies every time.
    pub(crate) fn rates(
        &self,
        sample_rate: f32,
        times: f32,
        velocity: f32,
        key: u8,
    ) -> EnvRates<PitchLevel> {
        let shape = self.shape();
        let times = times * shape.time_factor(velocity, key);
        let params = EnvParams {
            attack_s: self.attack_s,
            decay_s: self.decay_s,
            release_s: self.release_s,
            ..EnvParams::default()
        };
        let levels = [
            PitchLevel::beside_the_note(self.initial),
            PitchLevel::AMOUNT,
            PitchLevel::beside_the_note(self.sustain),
            PitchLevel::beside_the_note(self.end),
        ];
        // Followed with every sample, stages end where their times say, also between two of them.
        let shortest = if self.is_staged() { 0.0 } else { 1.0 };
        EnvRates::between(levels, &params, &shape, sample_rate, times, shortest)
    }
}

/// Where the pitch envelope is: at a share of its amount, and so many semitones besides. The
/// share is kept apart because a source may move the amount at any time, also while the pitch
/// falls away from it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct PitchLevel {
    share: f32,
    semitones: f32,
}

impl PitchLevel {
    const AMOUNT: Self = Self {
        share: 1.0,
        semitones: 0.0,
    };

    pub(crate) fn beside_the_note(semitones: f32) -> Self {
        let semitones = if semitones.is_nan() { 0.0 } else { semitones };
        Self {
            share: 0.0,
            semitones: semitones.clamp(-FURTHEST, FURTHEST),
        }
    }

    /// In semitones beside the note, with the amount at so many.
    #[inline]
    pub(crate) fn semitones(self, amount: f32) -> f32 {
        amount * self.share + self.semitones
    }
}

impl Default for EnvRates<PitchLevel> {
    fn default() -> Self {
        PitchEnvelope::default().rates(48_000.0, 1.0, 1.0, 60)
    }
}

impl Add for PitchLevel {
    type Output = Self;

    #[inline]
    fn add(self, other: Self) -> Self {
        Self {
            share: self.share + other.share,
            semitones: self.semitones + other.semitones,
        }
    }
}

impl Sub for PitchLevel {
    type Output = Self;

    #[inline]
    fn sub(self, other: Self) -> Self {
        Self {
            share: self.share - other.share,
            semitones: self.semitones - other.semitones,
        }
    }
}

impl Mul<f32> for PitchLevel {
    type Output = Self;

    #[inline]
    fn mul(self, factor: f32) -> Self {
        Self {
            share: self.share * factor,
            semitones: self.semitones * factor,
        }
    }
}

impl Level for PitchLevel {
    /// To the amount and from it is a whole way, whatever the amount is at the moment. So a loop
    /// always takes its whole attack.
    #[inline]
    fn distance(self, to: Self) -> f32 {
        let way = to - self;
        way.share.abs().max(way.semitones.abs() / FURTHEST)
    }

    #[inline]
    fn step_to(self, goal: Self, length: f32) -> Self {
        let distance = self.distance(goal);
        if distance > 0.0 {
            let way = goal - self;
            // In this order a share alone goes by exactly `length`.
            Self {
                share: way.share / distance * length,
                semitones: way.semitones / distance * length,
            }
        } else {
            Self::default()
        }
    }

    #[inline]
    fn is_past(self, from: Self, goal: Self) -> bool {
        let (beyond, way) = (self - goal, goal - from);
        beyond.share * way.share + beyond.semitones * way.semitones >= 0.0
    }

    #[inline]
    fn scaled(self, factor: f64) -> Self {
        Self {
            share: self.share.scaled(factor),
            semitones: self.semitones.scaled(factor),
        }
    }

    /// Never: the pitch it ends on is held, even on the note itself, where it may be moved away.
    #[inline]
    fn is_silent(self) -> bool {
        false
    }
}
