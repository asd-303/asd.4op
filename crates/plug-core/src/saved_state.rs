//! The state that a plugin saves in songs and presets.
//!
//! Four letters of the plugin, a u32 with the version of the format, a u32 with the count of parameters,
//! and for each its id as a u32 and its value as an f32; all little-endian. Then parts, see `parts.rs`:
//! the plugin's own, and the number of the rules that the values go by, unless it is 0.
//!
//! It comes from anywhere, so every length is checked before anything is made of it, and every value is
//! brought into its range.

use crate::param_values::ParamValues;
use crate::parts::{self, Name};

/// What the states of a plugin begin with. They never change.
pub type Letters = [u8; 4];

/// A newer one is refused. So a parameter or a part is added without raising it.
const VERSION: u32 = 1;

/// The part with the number of the rules, as a u32.
const RULES: &Name = b"RULE";

/// The parameters in a state.
pub struct SavedValues {
    /// In the order of the table.
    pub values: Vec<f64>,
    /// 0 for a state that was saved before there were others.
    pub rules: u32,
}

impl ParamValues {
    /// The state, with the plugin's own parts as [`parts::part`] makes them. They may have any names but
    /// `RULE`, and `PRES` if the name of the preset is saved too, see [`SharedPresetName`](crate::SharedPresetName).
    pub fn save(&self, letters: Letters, parts: &[u8]) -> Vec<u8> {
        let params = self.table().params();
        let mut out = Vec::with_capacity(12 + 8 * params.len() + parts.len() + 12);
        out.extend_from_slice(&letters);
        out.extend_from_slice(&VERSION.to_le_bytes());
        out.extend_from_slice(&(params.len() as u32).to_le_bytes());
        for (param, value) in params.iter().zip(self.all()) {
            out.extend_from_slice(&param.id.to_le_bytes());
            out.extend_from_slice(&(value as f32).to_le_bytes());
        }
        out.extend_from_slice(parts);
        out.extend(rules_part(self.rules()));
        out
    }

    /// The parameters in a state for these, and the parts that follow them. Nothing is taken on yet: a
    /// plugin first reads its own parts too, and then calls [`Self::load`], so a state that is broken
    /// anywhere changes nothing.
    pub fn read<'a>(
        &self,
        letters: Letters,
        state: &'a [u8],
    ) -> Result<(SavedValues, &'a [u8]), &'static str> {
        const TRUNCATED: &str = "truncated state";
        let rest = state
            .strip_prefix(&letters)
            .ok_or("not a state of this plugin")?;
        let (version, rest) = rest.split_first_chunk().ok_or(TRUNCATED)?;
        if u32::from_le_bytes(*version) > VERSION {
            return Err("state from a newer version");
        }
        let (count, rest) = rest.split_first_chunk().ok_or(TRUNCATED)?;
        let length = usize::try_from(u32::from_le_bytes(*count))
            .ok()
            .and_then(|count| count.checked_mul(8));
        let (entries, parts) = length
            .and_then(|length| rest.split_at_checked(length))
            .ok_or(TRUNCATED)?;
        let rules = rules_in(parts)?;
        // Not those of a new plugin: what this state lacks has to leave it as it was.
        let params = self.table().params();
        let mut values: Vec<f64> = params.iter().map(|param| param.absent).collect();
        for &[i0, i1, i2, i3, v0, v1, v2, v3] in entries.as_chunks::<8>().0 {
            let id = u32::from_le_bytes([i0, i1, i2, i3]);
            let value = f32::from_le_bytes([v0, v1, v2, v3]);
            if let Some(place) = self.position(id) {
                values[place] = params[place].sanitize(value.into());
            }
        }
        Ok((SavedValues { values, rules }, parts))
    }
}

/// Nothing for the first rules, so that such a state is saved as it was before there were any others.
fn rules_part(rules: u32) -> Vec<u8> {
    if rules == 0 {
        return Vec::new();
    }
    parts::part(RULES, &rules.to_le_bytes())
}

fn rules_in(parts: &[u8]) -> Result<u32, &'static str> {
    let Some(content) = parts::find(RULES, parts) else {
        return Ok(0);
    };
    // A newer version may have added something after it.
    let (number, _) = content.split_first_chunk().ok_or("truncated rules")?;
    Ok(u32::from_le_bytes(*number))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_number_comes_back_also_one_from_a_newer_version() {
        for number in [0, 1, 2, u32::MAX] {
            assert_eq!(rules_in(&rules_part(number)), Ok(number));
        }
        assert_eq!(rules_part(0), b"");
        assert_eq!(rules_part(1), b"RULE\x04\0\0\0\x01\0\0\0");
        assert!(rules_in(b"RULE\x03\0\0\0\x01\0\0").is_err());
        let longer = b"RULE\x05\0\0\0\x01\0\0\0\x09";
        assert_eq!(rules_in(longer), Ok(1));
    }
}
