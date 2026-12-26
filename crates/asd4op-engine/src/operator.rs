//! One operator's settings: tuning, level, envelope, phase, on/off, feedback and wave.

use crate::env::{EnvParams, EnvShape};
use crate::matrix::{limited, octaves_from_middle_c};
use crate::wave::Wave;
use crate::{FmKind, Offsets, Rules, Target};

/// Fixed-frequency mode is clamped to this range, in Hz.
pub const FIXED_HZ_MIN: f32 = 0.1;
pub const FIXED_HZ_MAX: f32 = 20_000.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OpPatch {
    /// Frequency ratio to the played note (ratio mode), with [`Self::fine`] in it.
    pub ratio: f32,
    /// The factor that Fine has brought into the ratio. It stays when modulation moves the rest.
    pub fine: f32,
    /// 0..=1. For a carrier: output level. For a modulator: modulation depth.
    pub level: f32,
    /// -1..=1. At 1 the softest note has 40 dB less of the level than the hardest, which has all of
    /// it, on a straight line in decibels. Below 0 the hardest has less.
    pub level_by_velocity: f32,
    /// -1..=1. At 1 each octave above middle C raises the level by 12 dB, up to 1, and each one below
    /// lowers it by as much. Below 0 it is the other way round.
    pub level_by_key: f32,
    pub env: EnvParams,
    /// The envelope's levels, curves, loop and time scaling.
    pub env_shape: EnvShape,
    /// Fixed-frequency mode: ignore the key and run at `fixed_hz * fixed_multi`.
    pub fixed: bool,
    pub fixed_hz: f32,
    pub fixed_multi: f32,
    /// Start phase in degrees, 0..360.
    pub phase: f32,
    /// True: restart at the start phase on each new note. False: free-running.
    pub retrigger: bool,
    /// An operator that is off is silent and modulates nothing.
    pub on: bool,
    /// Self-modulation, 0..=1.
    pub feedback: f32,
    pub wave: Wave,
    /// The operator that starts the wave of this one again in each of its own cycles. Not every one
    /// can, see [`Patch::leaders`](crate::Patch::leaders).
    pub sync: Option<usize>,
    /// How it acts on the operators it modulates.
    pub fm: FmKind,
}

impl Default for OpPatch {
    fn default() -> Self {
        Self {
            ratio: 1.0,
            fine: 1.0,
            level: 0.0,
            level_by_velocity: 0.0,
            level_by_key: 0.0,
            env: EnvParams::default(),
            env_shape: EnvShape::default(),
            fixed: false,
            fixed_hz: 100.0,
            fixed_multi: 1.0,
            phase: 0.0,
            retrigger: true,
            on: true,
            feedback: 0.0,
            wave: Wave::default(),
            sync: None,
            fm: FmKind::default(),
        }
    }
}

/// How far the velocity lowers a level that follows it all the way, in decibels.
const BY_VELOCITY_DB: f32 = 40.0;
/// How far each octave moves a level that follows the key all the way, in decibels.
const BY_KEY_DB: f32 = 12.0;

impl OpPatch {
    /// Whether notes have levels of their own.
    pub(crate) fn level_follows_notes(&self) -> bool {
        self.level_by_velocity != 0.0 || self.level_by_key != 0.0
    }

    /// The level of a note, 0..=1, before any source moves it. The key is given as octaves from
    /// middle C. A level of 0 stays there, so no note makes a silent operator sound.
    pub(crate) fn level_of_note(&self, velocity: f32, octaves: f32) -> f32 {
        let level = self.level.clamp(0.0, 1.0);
        if !self.level_follows_notes() {
            return level;
        }
        let by_velocity = limited(self.level_by_velocity, -1.0, 1.0);
        let by_key = limited(self.level_by_key, -1.0, 1.0);
        let softer = if by_velocity > 0.0 {
            by_velocity * (1.0 - velocity)
        } else {
            -by_velocity * velocity
        };
        let db = by_key * octaves * BY_KEY_DB - softer * BY_VELOCITY_DB;
        (level * 10f32.powf(db / 20.0)).min(1.0)
    }

    /// The level as it is set, and the lowest and the highest that notes have.
    pub(crate) fn levels_of_notes(&self) -> [f32; 3] {
        let ends = [0.0, 1.0].map(|velocity| {
            [0, 127].map(|key| self.level_of_note(velocity, octaves_from_middle_c(key)))
        });
        let ends = ends.as_flattened().iter().copied();
        [
            self.level.clamp(0.0, 1.0),
            ends.clone().fold(f32::INFINITY, f32::min),
            ends.fold(f32::NEG_INFINITY, f32::max),
        ]
    }

    /// Frequency in Hz for a note at `key_hz`.
    pub fn hz(&self, key_hz: f32) -> f64 {
        if self.fixed {
            (self.fixed_hz as f64 * self.fixed_multi as f64)
                .clamp(FIXED_HZ_MIN as f64, FIXED_HZ_MAX as f64)
        } else {
            key_hz as f64 * self.ratio as f64
        }
    }

    /// The same while `target`, this operator's ratio, is moved.
    pub(crate) fn moved_hz(
        &self,
        key_hz: f32,
        target: Target,
        offsets: &Offsets,
        rules: Rules,
    ) -> f64 {
        let offset = offsets.of(target);
        if self.fixed || offset == 0.0 {
            self.hz(key_hz)
        } else {
            let ratio = rules.moved(target, self.ratio / self.fine, offset);
            f64::from(key_hz) * f64::from(ratio) * f64::from(self.fine)
        }
    }

    /// Phase, in cycles, at which the wave starts, and at which another operator starts it again.
    pub(crate) fn start(&self) -> f64 {
        self.phase as f64 / 360.0
    }

    /// Phase, in cycles (0..1), at which a new note starts. A free-running operator starts
    /// where it would be had it run since sample 0 of the engine's clock.
    pub(crate) fn start_phase(&self, key_hz: f32, clock: u64, sample_rate: f32) -> f64 {
        let since = if self.retrigger {
            0.0
        } else {
            self.hz(key_hz) * clock as f64 / sample_rate as f64
        };
        (self.start() + since).rem_euclid(1.0)
    }
}
