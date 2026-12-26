//! The number of the rules that a sound was made with, see [`Rules`]: a part after its values and
//! drawn waves, see `project_parts.rs`.
//!
//! Its content is the number as a u32, LE. A sound without the part has the first rules, as those
//! that asd.4op 0.1.0 has saved. That version skips the part, and plays such a sound by its own
//! rules.

use crate::project_parts::{self, Name};
use asd4op_engine::Rules;

const RULES: &Name = b"RULE";

/// The part, or nothing for the first rules, so that such a sound is saved as it was before there
/// were any others.
pub(crate) fn part(rules: Rules) -> Vec<u8> {
    if rules == Rules::FIRST {
        return Vec::new();
    }
    project_parts::part(RULES, &rules.number().to_le_bytes())
}

/// The rules in the parts that follow a sound.
pub(crate) fn load(parts: &[u8]) -> Result<Rules, &'static str> {
    let Some(content) = project_parts::find(RULES, parts) else {
        return Ok(Rules::FIRST);
    };
    // A newer version may have added something after it.
    let (number, _) = content.split_first_chunk().ok_or("truncated rules")?;
    Ok(Rules::from_number(u32::from_le_bytes(*number)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_number_comes_back_also_one_from_a_newer_version() {
        for number in [0, 1, 2, u32::MAX] {
            let rules = Rules::from_number(number);
            assert_eq!(load(&part(rules)), Ok(rules));
        }
        assert_eq!(part(Rules::FIRST), b"");
        assert_eq!(part(Rules::from_number(1)), b"RULE\x04\0\0\0\x01\0\0\0");
        assert!(load(b"RULE\x03\0\0\0\x01\0\0").is_err());
        let longer = b"RULE\x05\0\0\0\x01\0\0\0\x09";
        assert_eq!(load(longer), Ok(Rules::from_number(1)));
    }
}
