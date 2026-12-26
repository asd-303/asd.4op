//! The levels of the operators' drawn waves in a saved sound: a part after the values of the
//! parameters, see `project_parts.rs`.
//!
//! For each operator, A to D: a byte with how many levels follow, at most
//! [`MAX_PARTIALS`], then each level as an `f32`, little-endian. Missing levels are 0. A saved
//! sound comes from anywhere, so every level is limited to 0..=1 on the way in.

use crate::project_parts::{self, Name};
use asd4op_engine::wave::{self, MAX_PARTIALS};
use asd4op_engine::{Levels, NUM_OPS};

const DRAWN: &Name = b"DRAW";

/// The levels of all operators.
pub(crate) type AllLevels = [Levels; NUM_OPS];

/// The levels of a new asd.4op, and of sounds saved before there were drawn waves.
pub(crate) fn untouched() -> AllLevels {
    [wave::sine_levels(); NUM_OPS]
}

/// The part, or nothing if every operator has the levels of a new asd.4op. A sound without drawn
/// waves is then saved as it was before there were any.
pub(crate) fn part(levels: &AllLevels) -> Vec<u8> {
    if *levels == untouched() {
        return Vec::new();
    }
    project_parts::part(DRAWN, &content(levels))
}

/// What a part has of a value for each partial of each operator.
pub(crate) fn content(all: &[[f32; MAX_PARTIALS]; NUM_OPS]) -> Vec<u8> {
    let mut content = Vec::with_capacity(NUM_OPS * (1 + 4 * MAX_PARTIALS));
    for operator in all {
        // The partials up to the last that is not 0.
        let count = operator
            .iter()
            .rposition(|value| *value != 0.0)
            .map_or(0, |last| last + 1);
        content.push(count as u8);
        for value in &operator[..count] {
            content.extend_from_slice(&value.to_le_bytes());
        }
    }
    content
}

/// The levels in the parts that follow a sound, or those of a new asd.4op if there are none.
pub(crate) fn load(parts: &[u8]) -> Result<AllLevels, &'static str> {
    match project_parts::find(DRAWN, parts) {
        Some(content) => read(content, wave::limited),
        None => Ok(untouched()),
    }
}

/// The values in the content of a part, those of each operator made valid by `limited`.
pub(crate) fn read(
    mut content: &[u8],
    limited: fn(&[f32]) -> [f32; MAX_PARTIALS],
) -> Result<[[f32; MAX_PARTIALS]; NUM_OPS], &'static str> {
    let mut all = [[0.0; MAX_PARTIALS]; NUM_OPS];
    for values in &mut all {
        let (&count, rest) = content.split_first().ok_or("truncated drawn waves")?;
        let count = usize::from(count);
        if count > MAX_PARTIALS {
            return Err("too many partials in a drawn wave");
        }
        let (bytes, rest) = rest
            .split_at_checked(4 * count)
            .ok_or("truncated drawn waves")?;
        let read: Vec<f32> = bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|bytes| f32::from_le_bytes(*bytes))
            .collect();
        *values = limited(&read);
        content = rest;
    }
    Ok(all)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_round_trip_and_leave_out_the_silent_end() {
        let mut levels = untouched();
        levels[1] = wave::starting_levels(asd4op_engine::Shape::Square);
        levels[3] = [0.0; MAX_PARTIALS];
        let part = part(&levels);
        // A's one level, B's 63, C's one, D's none.
        assert_eq!(part.len(), 8 + 4 + 4 * (1 + 63 + 1));
        assert_eq!(load(&part), Ok(levels));
        assert_eq!(super::part(&untouched()), b"");
    }

    #[test]
    fn levels_from_outside_are_limited_and_checked() {
        let mut content = vec![3];
        for level in [f32::NAN, 7.0, -1.0] {
            content.extend_from_slice(&level.to_le_bytes());
        }
        content.extend([0, 0, 0]);
        let loaded = load(&project_parts::part(DRAWN, &content)).unwrap();
        assert_eq!(loaded[0][..4], [0.0, 1.0, 0.0, 0.0]);
        assert_eq!(loaded[1], [0.0; MAX_PARTIALS]);

        let too_many = project_parts::part(DRAWN, &[65]);
        assert!(load(&too_many).is_err());
        let short = project_parts::part(DRAWN, &[2, 0, 0, 0, 0]);
        assert!(load(&short).is_err());
        let missing_operators = project_parts::part(DRAWN, &[0, 0]);
        assert!(load(&missing_operators).is_err());
        assert_eq!(load(b""), Ok(untouched()));
    }
}
