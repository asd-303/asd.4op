//! The phases of the partials of the operators' drawn waves in a saved sound: a part beside that of
//! their levels, which versions before this one read, and refuse if it is any longer. They skip this
//! one, and play the wave without phases.
//!
//! It is written as the levels are, see `drawn_levels.rs`: for each operator a count of at most 64,
//! then each phase in degrees. Missing phases are 0, and others than 0..360 are brought there on the
//! way in.

use crate::drawn_levels::{content, read};
use crate::project_parts::{self, Name};
use asd4op_engine::wave::{self, MAX_PARTIALS};
use asd4op_engine::{NUM_OPS, Phases};

const PHASES: &Name = b"PHAS";

/// The phases of all operators.
pub(crate) type AllPhases = [Phases; NUM_OPS];

/// The phases of a new asd.4op, and of sounds saved before there were any.
pub(crate) const NONE: AllPhases = [[0.0; MAX_PARTIALS]; NUM_OPS];

/// The part, or nothing without phases, so that such a sound is saved as it was before.
pub(crate) fn part(phases: &AllPhases) -> Vec<u8> {
    if *phases == NONE {
        return Vec::new();
    }
    project_parts::part(PHASES, &content(phases))
}

/// The phases in the parts that follow a sound.
pub(crate) fn load(parts: &[u8]) -> Result<AllPhases, &'static str> {
    match project_parts::find(PHASES, parts) {
        Some(content) => read(content, wave::limited_phases),
        None => Ok(NONE),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phases_round_trip_and_leave_out_those_of_0_at_the_end() {
        let mut phases = NONE;
        phases[1][2] = 180.0;
        phases[3] = std::array::from_fn(|place| 5.6 * place as f32);
        let part = part(&phases);
        assert_eq!(part[..4], *b"PHAS");
        // B's three and D's 64.
        assert_eq!(part.len(), 8 + 4 + 4 * (3 + 64));
        assert_eq!(load(&part), Ok(phases));
        assert_eq!(super::part(&NONE), b"");
        assert_eq!(load(b""), Ok(NONE));
    }

    #[test]
    fn phases_from_outside_are_limited_and_checked() {
        let mut content = vec![4];
        for phase in [f32::NAN, 450.0, -90.0, f32::INFINITY] {
            content.extend(phase.to_le_bytes());
        }
        content.extend([0, 0, 0]);
        // A newer version may have added something after them.
        content.push(9);
        let mut expected = NONE;
        expected[0][..3].copy_from_slice(&[0.0, 90.0, 270.0]);
        assert_eq!(load(&project_parts::part(PHASES, &content)), Ok(expected));

        let too_many = [&[65][..], &[0; 4 * 65 + 3]].concat();
        for broken in [&too_many[..], &[2, 0, 0, 0, 0], &[0, 0], b""] {
            assert!(load(&project_parts::part(PHASES, broken)).is_err());
        }
    }
}
