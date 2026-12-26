//! The categories of the presets. Which ones a preset is in follows from its name and from whether
//! the user has saved it, so nothing about them has to be kept.

/// The first words of the factory sounds' names, in the order to show them. A list of their own,
/// so that the overview looks the same whatever presets the user has.
pub const PRESET_KINDS: [&str; 18] = [
    "bass", "brass", "chord", "clap", "crash", "fm", "fx", "hat", "keys", "kick", "lead", "pad",
    "perc", "pluck", "ride", "snare", "strings", "wind",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PresetCategory {
    All,
    /// Those that are no factory sounds.
    Mine,
    /// Those of one of [`PRESET_KINDS`].
    Kind(&'static str),
}

impl PresetCategory {
    pub(crate) const fn name(self) -> &'static str {
        match self {
            PresetCategory::All => "all",
            PresetCategory::Mine => "mine",
            PresetCategory::Kind(kind) => kind,
        }
    }

    /// Those to choose from. `has_own` is whether the user has saved a preset.
    pub(crate) fn offered(has_own: bool) -> Vec<PresetCategory> {
        let mine = has_own.then_some(PresetCategory::Mine);
        let kinds = PRESET_KINDS.map(PresetCategory::Kind);
        [PresetCategory::All]
            .into_iter()
            .chain(mine)
            .chain(kinds)
            .collect()
    }
}

/// The kind of the preset with this name. `None` if its first word is no kind, which only a preset
/// of the user can have.
pub fn preset_kind(name: &str) -> Option<&'static str> {
    let first = name.split_whitespace().next()?;
    let mut kinds = PRESET_KINDS.into_iter();
    kinds.find(|kind| kind.eq_ignore_ascii_case(first))
}
