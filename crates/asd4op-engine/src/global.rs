//! What shapes the whole sound rather than one part of it: spread, unison, tone, transpose, where
//! the notes stand between left and right, the shaper and how many notes sound at once.

use crate::matrix::key_position;
use crate::shaper::Shaper;
use crate::unison::{Places, Unison};

/// The most notes that sound at once.
pub const MAX_VOICES: usize = 32;
/// How many notes sound at once in a new sound, and in sounds from before it could be chosen.
pub const DEFAULT_VOICES: usize = 16;

/// How far, in cents, each of the two voices of a note is from its pitch at full spread.
const SPREAD_CENTS: f32 = 25.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Global {
    /// 0..=1. Above 0 each note has two voices, one detuned down and to the left, the other up
    /// and to the right. A note in unison has its copies instead.
    pub spread: f32,
    /// -1..=1: darker below 0, brighter above, untouched at 0.
    pub tone: f32,
    /// Semitones every note is moved by.
    pub transpose: f32,
    /// -1 (left) ..= 1 (right).
    pub pan: f32,
    /// -1..=1: how far up the keyboard moves a note to the right; below 0 to the left.
    pub key_pan: f32,
    /// 0..=1: how far each note may stand from the pan, at random.
    pub random_pan: f32,
    pub shaper: Shaper,
    /// 1..=[`MAX_VOICES`].
    pub voices: u8,
    pub unison: Unison,
    /// 0..=1: how much the velocity decides how loud a note is. At 0 every note is as loud as the
    /// hardest, at 1 a note's gain is its velocity, and in between it has this share of the decibels.
    pub volume_by_velocity: f32,
    /// Whether the highest partials of the waves are rounded off, before the filter.
    pub soft_top: bool,
}

impl Default for Global {
    /// What sounds from before these could be chosen were.
    fn default() -> Self {
        Self {
            spread: 0.0,
            tone: 0.0,
            transpose: 0.0,
            pan: 0.0,
            key_pan: 0.0,
            random_pan: 0.0,
            shaper: Shaper::default(),
            voices: DEFAULT_VOICES as u8,
            unison: Unison::default(),
            volume_by_velocity: 1.0,
            soft_top: false,
        }
    }
}

impl Global {
    /// The gain of a note for how hard it was played.
    pub(crate) fn velocity_gain(&self, velocity: f32) -> f32 {
        // Not a number, too, counts as what it always was, to the last bit.
        if self.volume_by_velocity < 1.0 {
            velocity.powf(self.volume_by_velocity.max(0.0))
        } else {
            velocity
        }
    }

    /// How many notes may sound at once.
    pub(crate) fn voice_limit(&self) -> usize {
        usize::from(self.voices).clamp(1, MAX_VOICES)
    }

    /// The semitones every note is moved by; 0 for a value that is no number.
    pub(crate) fn transpose(&self) -> f32 {
        if self.transpose.is_finite() {
            self.transpose
        } else {
            0.0
        }
    }

    fn spread(&self) -> f32 {
        if self.spread.is_finite() {
            self.spread.clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    pub(crate) fn spreads(&self) -> bool {
        self.spread() > 0.0
    }

    /// Where a note stands, -1 (left) ..= 1 (right). `random` is the note's own, -1..=1.
    fn place(&self, key: u8, random: f32) -> f32 {
        let place = self.pan + self.key_pan * key_position(key) + self.random_pan * random;
        if place.is_finite() {
            place.clamp(-1.0, 1.0)
        } else {
            0.0
        }
    }

    /// How loud a note is on the left and on the right. In the middle both sides are as loud as
    /// the note alone, so a sound from before has the same samples on both.
    pub(crate) fn sides(&self, key: u8, random: f32) -> [f32; 2] {
        let place = self.place(key, random);
        [(1.0 - place).min(1.0), (1.0 + place).min(1.0)]
    }

    /// The places of the two voices of a spread note that is as loud as `sides`. They share the
    /// note between them: at full spread one is only on the left, the other only on the right.
    /// Neither is detuned at no spread.
    pub(crate) fn spread_places(&self, [left, right]: [f32; 2]) -> Places {
        let spread = self.spread();
        let (near, far) = (0.5 * (1.0 + spread), 0.5 * (1.0 - spread));
        let octaves = f64::from(spread * SPREAD_CENTS) / 1200.0;
        Places::first(
            [[left * near, left * far], [right * far, right * near]],
            [(-octaves).exp2(), octaves.exp2()],
        )
    }
}
