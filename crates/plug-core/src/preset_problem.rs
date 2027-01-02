/// Why something the user wanted with a preset was not done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PresetProblem {
    NoName,
    /// No file can have this name.
    BadName,
    /// It is that of a factory preset, which cannot be replaced.
    FactoryName,
    /// Another preset has this name, and the user has not agreed to replace it.
    NameTaken,
    NotSaved,
    NotLoaded,
    NotDeleted,
}
