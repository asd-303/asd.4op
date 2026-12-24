//! Random levels that the LFO plays in place of its shape.

/// What becomes of the levels, one for each cycle. Its number is saved in projects, so the list is
/// append-only. 0 stands for none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Random {
    /// Sample and hold: each level is held until the next.
    Held = 1,
    /// Smooth noise: from each level to the next without a corner.
    Smooth = 2,
}

impl Random {
    pub const ALL: [Random; 2] = [Random::Held, Random::Smooth];

    /// The one with a number, or the last one for a number that is too large.
    pub fn from_number(number: u8) -> Option<Self> {
        let place = usize::from(number).checked_sub(1)?;
        Some(Self::ALL[place.min(Self::ALL.len() - 1)])
    }

    pub fn number(self) -> u8 {
        self as u8
    }

    pub fn name(self) -> &'static str {
        match self {
            Random::Held => "sample & hold",
            Random::Smooth => "smooth noise",
        }
    }

    /// The wave that a seed stands for after some cycles, -1..=1.
    pub fn at(self, seed: u32, cycles: f64) -> f32 {
        let cycle = cycles.floor();
        let from = level(seed, cycle as i64);
        match self {
            Random::Held => from,
            Random::Smooth => {
                let to = level(seed, (cycle + 1.0) as i64);
                // Flat at both ends, so that it goes on from one way to the next without a corner.
                let share = (cycles - cycle) as f32;
                from + (to - from) * share * share * (3.0 - 2.0 * share)
            }
        }
    }
}

/// 2^64 divided by the golden ratio.
const GOLDEN: u64 = 0x9e37_79b9_7f4a_7c15;

/// A number whose every bit depends on all bits of another one, as splitmix64 ends.
fn stirred(mut x: u64) -> u64 {
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

/// The level of a cycle, spread evenly over -1..=1. Unlike the engine's other random numbers it does
/// not come from the one before it: a song may jump to any cycle, and has to find the same level there.
pub(crate) fn level(seed: u32, cycle: i64) -> f32 {
    const HIGHEST: u64 = (1 << 24) - 1;
    let own = stirred(u64::from(seed).wrapping_add(GOLDEN));
    let bits = stirred(own ^ cycle as u64) >> 40;
    (bits as f64 / HIGHEST as f64 * 2.0 - 1.0) as f32
}

/// The seed of a note that follows one with another seed, from a random number of its own.
pub(crate) fn next_seed(before: u32, random: f32) -> u32 {
    let both = u64::from(before) << 32 | u64::from(random.to_bits());
    (stirred(both.wrapping_add(GOLDEN)) >> 32) as u32
}
