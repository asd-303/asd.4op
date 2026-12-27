//! Unison: how the copies of a note lie around its pitch and between left and right.

use crate::Target;
use crate::matrix::{Glide, limited};
use crate::modulation::Offsets;
use std::f32::consts::FRAC_PI_4;

/// The most copies of a note.
pub const MAX_UNISON: usize = 8;
/// The most cents from the lowest copy to the highest.
pub(crate) const MOST_DETUNE: f32 = 100.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Unison {
    /// How many copies a new note has, 1..=[`MAX_UNISON`]. 1 is the note alone.
    pub voices: u8,
    /// Cents from the lowest copy to the highest, 0..=100.
    pub detune: f32,
    /// How far apart the copies are between left and right, 0..=1.
    pub width: f32,
    /// Whether each copy of a new note starts at a fixed point of its wave, the same on every note and
    /// every key, and not at a random one. An operator that runs free goes on doing so.
    pub fixed_start: bool,
}

impl Default for Unison {
    fn default() -> Self {
        Self {
            voices: 1,
            detune: 20.0,
            width: 1.0,
            fixed_start: false,
        }
    }
}

impl Unison {
    /// How many copies a new note has.
    pub(crate) fn copies(&self) -> usize {
        usize::from(self.voices).clamp(1, MAX_UNISON)
    }

    fn detune(&self) -> f32 {
        limited(self.detune, 0.0, MOST_DETUNE)
    }

    fn width(&self) -> f32 {
        limited(self.width, 0.0, 1.0)
    }
}

/// What the copies have of the sound on their side at full width, from the lowest copy to the
/// highest: below 0 on the left, above 0 on the right.
///
/// On each side these add up to 1, so that both are as loud as each other. And each side's
/// copies, weighed by them, have the pitch of the note as their mean, so that neither side sounds
/// sharp or flat, however far the copies are detuned. Two copies have only one for each side.
const SHARES: [&[f32]; MAX_UNISON - 1] = {
    const HALF: f32 = 1.0 / 2.0;
    const THIRD: f32 = 1.0 / 3.0;
    const QUARTER: f32 = 1.0 / 4.0;
    [
        &[-1.0, 1.0],
        &[-HALF, 1.0, -HALF],
        &[-HALF, HALF, HALF, -HALF],
        &[-THIRD, HALF, -THIRD, HALF, -THIRD],
        // Three equal copies on each side cannot have the note as their mean.
        &[
            -15.0 / 52.0,
            19.0 / 52.0,
            18.0 / 52.0,
            -18.0 / 52.0,
            -19.0 / 52.0,
            15.0 / 52.0,
        ],
        &[-QUARTER, THIRD, -QUARTER, THIRD, -QUARTER, THIRD, -QUARTER],
        &[
            -QUARTER, QUARTER, QUARTER, -QUARTER, QUARTER, -QUARTER, -QUARTER, QUARTER,
        ],
    ]
};

/// Where the copies of a note start whose start is fixed, from the lowest copy to the highest: in 256ths
/// of two cycles of the slowest operator that is heard. Saved sounds depend on them, so they never change.
///
/// They were searched for. The first 50 ms of a note were measured with many sets, at 0 to 100 cents over
/// four octaves, for a saw, a square, a sine, three pairs of FM, and two saws an octave apart, beside 300
/// random starts. These are of the best sets for each number of copies. On average over all of that the
/// peaks, the loudness and what the sides have in common are below the middle one of the random starts.
/// Sides that go against each other counted double, because such a note gets thin where both are added up.
/// Evenly spaced points would not do: as the pitches are evenly spaced too, all copies would soon come
/// together in one loud peak.
const STARTS: [&[u8]; MAX_UNISON - 1] = [
    &[29, 172],
    &[246, 41, 23],
    &[54, 1, 88, 90],
    &[77, 108, 22, 64, 185],
    &[151, 173, 209, 40, 241, 150],
    &[112, 222, 178, 18, 195, 235, 223],
    &[158, 168, 193, 253, 156, 21, 73, 220],
];

/// The points of [`STARTS`] for so many copies, two or more, in cycles, 0..2.
pub(crate) fn starts(copies: usize) -> [f64; MAX_UNISON] {
    let mut cycles = [0.0; MAX_UNISON];
    let starts = STARTS[copies.clamp(2, MAX_UNISON) - 2];
    for (cycles, start) in cycles.iter_mut().zip(starts) {
        *cycles = f64::from(*start) / 128.0;
    }
    cycles
}

/// How loud on the left and on the right each copy of a note is, and what its frequencies are
/// multiplied by.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Places {
    pub(crate) gains: [[f32; MAX_UNISON]; 2],
    pub(crate) detune: [f64; MAX_UNISON],
}

impl Places {
    /// Of a note alone, that is as loud as `sides` on the left and right.
    pub(crate) fn alone(sides: [f32; 2]) -> Self {
        Self::first(sides.map(|side| [side, 0.0]), [1.0; 2])
    }

    /// Of one or two copies: how loud each is on the left, and on the right, and its detune.
    pub(crate) fn first(gains: [[f32; 2]; 2], detune: [f64; 2]) -> Self {
        let mut places = Self {
            gains: [[0.0; MAX_UNISON]; 2],
            detune: [1.0; MAX_UNISON],
        };
        for (side, gains) in places.gains.iter_mut().zip(gains) {
            side[..2].copy_from_slice(&gains);
        }
        places.detune[..2].copy_from_slice(&detune);
        places
    }

    /// The step per sample that leads from `start` to these places.
    pub(crate) fn step_from(&self, start: &Self, samples: usize) -> Self {
        let share = 1.0 / samples.max(1) as f32;
        let gain = |side: usize, copy: usize| self.gains[side][copy] - start.gains[side][copy];
        Self {
            gains: [0, 1].map(|side| std::array::from_fn(|copy| gain(side, copy) * share)),
            detune: std::array::from_fn(|copy| {
                (self.detune[copy] - start.detune[copy]) / samples.max(1) as f64
            }),
        }
    }

    /// Of a note's `copies`, two or more, that is as loud as `sides` on the left and right.
    ///
    /// Copies start anywhere in their waves, so their powers add up, and not their heights. The
    /// powers are what stays the same for any number of copies and any width.
    pub(crate) fn of(copies: usize, detune: f32, width: f32, sides: [f32; 2]) -> Self {
        let mut places = Self::alone(sides);
        let shares = SHARES[copies.clamp(2, MAX_UNISON) - 2];
        // The same at no width, and 1 and 0 at full width.
        let near = ((1.0 + width) * FRAC_PI_4).sin();
        let far = ((1.0 - width) * FRAC_PI_4).sin();
        let highest = 0.5 * f64::from(detune) / 1200.0;
        let step = 2.0 * highest / (shares.len() - 1) as f64;
        for (copy, share) in shares.iter().enumerate() {
            let [left, right] = if *share < 0.0 {
                [near, far]
            } else {
                [far, near]
            };
            let height = share.abs().sqrt();
            places.gains[0][copy] = sides[0] * height * left;
            places.gains[1][copy] = sides[1] * height * right;
            places.detune[copy] = (copy as f64 * step - highest).exp2();
        }
        places
    }
}

/// The detune and the width that the voices share, on their way to where the patch has them. Set
/// at once, a width would click.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Settings {
    detune: Glide,
    width: Glide,
}

impl Settings {
    pub(crate) fn new(unison: &Unison) -> Self {
        let mut settings = Self {
            detune: Glide::default(),
            width: Glide::default(),
        };
        settings.detune.run(0.0, unison.detune(), 0);
        settings.width.run(0.0, unison.width(), 0);
        settings
    }

    pub(crate) fn send(&mut self, unison: &Unison, sample_rate: f32) {
        self.detune.send(unison.detune(), sample_rate);
        self.width.send(unison.width(), sample_rate);
    }

    pub(crate) fn are_moving(&self) -> bool {
        self.detune.is_moving() || self.width.is_moving()
    }

    pub(crate) fn advance(&mut self, samples: u32) {
        self.detune.advance(samples);
        self.width.advance(samples);
    }

    pub(crate) fn settle(&mut self) {
        self.detune.settle();
        self.width.settle();
    }

    /// The detune and the width so many samples from now, moved by `offsets`.
    pub(crate) fn after(&self, samples: u32, offsets: &Offsets) -> (f32, f32) {
        let moved = |target, glide: &Glide| offsets.moved(target, glide.after(samples));
        (
            moved(Target::UnisonDetune, &self.detune),
            moved(Target::UnisonWidth, &self.width),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_sides_are_as_loud_and_have_the_pitch_of_the_note() {
        for shares in SHARES {
            for side in [-1.0, 1.0] {
                let own = shares.iter().enumerate();
                let own: Vec<(f32, f32)> = own
                    .filter(|(_, share)| share.signum() == side)
                    .map(|(copy, share)| (copy as f32, share.abs()))
                    .collect();
                let whole: f32 = own.iter().map(|(_, share)| share).sum();
                assert!((whole - 1.0).abs() < 1e-6, "{shares:?}: {whole}");
                let mean: f32 = own.iter().map(|(copy, share)| copy * share).sum();
                let middle = 0.5 * (shares.len() - 1) as f32;
                let only_one = shares.len() == 2;
                assert!(only_one || (mean - middle).abs() < 1e-6, "{shares:?}");
            }
        }
        for (more, (shares, starts)) in SHARES.iter().zip(STARTS).enumerate() {
            assert_eq!([shares.len(), starts.len()], [more + 2; 2]);
        }
    }
}
