//! Note lengths, for what repeats in time with the song.

/// The names and the beats, from the longest to the shortest. D is dotted, T a triplet, and a
/// bar has four beats. The places are saved in projects, so the list is append-only.
pub(super) const NOTE_LENGTHS: [(&str, f64); 22] = [
    ("4 bars", 16.0),
    ("2 bars D", 12.0),
    ("4 bars T", 32.0 / 3.0),
    ("2 bars", 8.0),
    ("1 bar D", 6.0),
    ("2 bars T", 16.0 / 3.0),
    ("1 bar", 4.0),
    ("1/2 D", 3.0),
    ("1 bar T", 8.0 / 3.0),
    ("1/2", 2.0),
    ("1/4 D", 1.5),
    ("1/2 T", 4.0 / 3.0),
    ("1/4", 1.0),
    ("1/8 D", 0.75),
    ("1/4 T", 2.0 / 3.0),
    ("1/8", 0.5),
    ("1/16 D", 0.375),
    ("1/8 T", 1.0 / 3.0),
    ("1/16", 0.25),
    ("1/32 D", 0.1875),
    ("1/16 T", 1.0 / 6.0),
    ("1/32", 0.125),
];

fn note_length(place: f64) -> (&'static str, f64) {
    NOTE_LENGTHS[(place.round() as usize).min(NOTE_LENGTHS.len() - 1)]
}

/// How many beats the note length at a place of the list has.
pub fn note_beats(place: f64) -> f64 {
    note_length(place).1
}

pub(super) fn note_name(place: f64) -> &'static str {
    note_length(place).0
}

/// The place of the note length with a name. Also takes the words behind the letters, and a dot
/// for a dotted one.
pub(super) fn note_named(name: &str) -> Option<f64> {
    let short = |name: &str| {
        let name = name.to_lowercase().replace("bars", "bar");
        let name = name.replace("dotted", "d").replace("triplet", "t");
        name.replace('.', "d").replace(' ', "")
    };
    let name = short(name);
    let mut lengths = NOTE_LENGTHS.iter();
    let place = lengths.position(|(own, _)| short(own) == name)?;
    Some(place as f64)
}
