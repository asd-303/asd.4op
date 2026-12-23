//! How sources move their targets: each voice adds up what its sources ask for.

use crate::{NUM_OPS, Target};

/// How many samples a voice goes from one look at its sources to the next. In between, what
/// they move runs along a straight line, so it makes no steps.
pub(crate) const SPAN: usize = 16;

/// How far all sources together move each target, for one voice at one moment.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Offsets([f32; Target::COUNT]);

impl Offsets {
    /// Adds what one source asks for. 1 is the target's full scale.
    pub fn add(&mut self, target: Target, offset: f32) {
        if target != Target::None {
            self.0[target as usize] += offset;
        }
    }

    /// Adds a share of other offsets.
    pub(crate) fn add_share(&mut self, other: &Offsets, share: f32) {
        for (sum, offset) in self.0.iter_mut().zip(&other.0) {
            *sum += offset * share;
        }
    }

    /// How far a target is moved. 1 is its full scale.
    pub(crate) fn of(&self, target: Target) -> f32 {
        self.0[target as usize]
    }

    /// Where these offsets move a target's value `base`.
    pub fn moved(&self, target: Target, base: f32) -> f32 {
        target.moved(base, self.of(target))
    }

    /// These offsets with those of the operators' ratios from `next`. Returns whether that makes a
    /// difference.
    pub(crate) fn take_ratios(&mut self, next: &Offsets) -> bool {
        let ratios = OWN_RATIO.map(|target| next.of(target));
        let taken = OWN_RATIO.map(|target| self.of(target)) != ratios;
        for (target, offset) in OWN_RATIO.into_iter().zip(ratios) {
            self.0[target as usize] = offset;
        }
        taken
    }
}

/// The targets that move the ratio of one operator.
pub(crate) const OWN_RATIO: [Target; NUM_OPS] = [
    Target::RatioA,
    Target::RatioB,
    Target::RatioC,
    Target::RatioD,
];

/// What a source can go by.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moment {
    pub key: u8,
    /// 0..=1.
    pub velocity: f32,
    /// Samples the engine has rendered up to this moment.
    pub clock: u64,
}

/// A source from outside the engine, see [`Engine::set_source`](crate::Engine::set_source).
pub type Source = fn(&Moment, &mut Offsets);
