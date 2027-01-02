//! What a state holds besides the parameters: parts that follow after them.
//!
//! Each part is its name in four letters, a u32 with its length, then as many bytes; all LE.
//! Parts with unknown names are skipped, so older versions load the states of newer ones. One that is
//! cut off counts as missing.

pub type Name = [u8; 4];

pub fn part(name: &Name, content: &[u8]) -> Vec<u8> {
    let mut out = name.to_vec();
    out.extend_from_slice(&(content.len() as u32).to_le_bytes());
    out.extend_from_slice(content);
    out
}

/// The content of the first part with a name.
pub fn find<'a>(name: &Name, mut parts: &'a [u8]) -> Option<&'a [u8]> {
    loop {
        let (other, rest) = parts.split_first_chunk::<4>()?;
        let (length, rest) = rest.split_first_chunk::<4>()?;
        let length = usize::try_from(u32::from_le_bytes(*length)).ok()?;
        let (content, rest) = rest.split_at_checked(length)?;
        if other == name {
            return Some(content);
        }
        parts = rest;
    }
}
