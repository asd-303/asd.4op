//! A pattern of drawn levels that the LFO plays one after the other, in place of its shape.

pub const MAX_STEPS: usize = 16;

/// The LFO's steps.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Steps {
    /// They take the place of the LFO's shape.
    pub on: bool,
    /// How many of them there are before the first comes again, 1..=[`MAX_STEPS`].
    pub count: u8,
    /// -1..=1.
    pub levels: [f32; MAX_STEPS],
}

impl Default for Steps {
    fn default() -> Self {
        Self {
            on: false,
            count: MAX_STEPS as u8,
            levels: [0.0; MAX_STEPS],
        }
    }
}

/// A step begins at the first sample after its time or this little before it, in steps. Hosts
/// round the position of the song, and a sample right on the beat must not fall just before it.
const EARLY: f64 = 1e-6;

/// The number of the last step that has begun at a time, which is counted in steps.
pub(crate) fn begun(time: f64) -> f64 {
    (time + EARLY).floor()
}

impl Steps {
    /// The steps that play.
    pub fn played(&self) -> &[f32] {
        &self.levels[..usize::from(self.count).clamp(1, MAX_STEPS)]
    }

    /// The step that plays after a time, which is counted in steps and may be before 0.
    pub(crate) fn place(&self, time: f64) -> usize {
        let count = self.played().len();
        let place = begun(time).rem_euclid(count as f64);
        (place as usize).min(count - 1)
    }

    /// The lowest and the highest level that plays.
    pub(crate) fn extremes(&self) -> (f32, f32) {
        let ends = (f32::INFINITY, f32::NEG_INFINITY);
        self.played().iter().fold(ends, |(lowest, highest), level| {
            (lowest.min(*level), highest.max(*level))
        })
    }
}
