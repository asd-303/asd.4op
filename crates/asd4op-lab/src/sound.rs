//! An asd.4op sound: a new one, or the sound part of a project or a preset file, changed by
//! parameter names and the texts that asd.4op's screen shows for values.

use asd4op_clap::params::Params;

/// A sound file is a preset or a project's state; anything larger is not one of ours.
pub const LARGEST_SOUND_FILE: u64 = 1 << 20;

/// The sound of a new asd.4op.
pub fn new() -> Params {
    Params::default()
}

/// The sound in a preset file or a saved project. What follows the sound in a project is left.
pub fn load(bytes: &[u8]) -> Result<Params, String> {
    let params = Params::default();
    params
        .load(bytes)
        .map_err(|e| format!("not an asd.4op sound: {e}"))?;
    Ok(params)
}

/// Reads [`load`]'s file, refusing one larger than [`LARGEST_SOUND_FILE`].
pub fn read(path: &std::path::Path) -> Result<Params, String> {
    let size = std::fs::metadata(path)
        .map_err(|e| format!("cannot read the sound file: {e}"))?
        .len();
    if size > LARGEST_SOUND_FILE {
        return Err("the sound file is too large to be an asd.4op sound".into());
    }
    let bytes = std::fs::read(path).map_err(|e| format!("cannot read the sound file: {e}"))?;
    load(&bytes)
}

/// Sets one parameter from `Name=value`, as in `Pitch Amount=+24 st` or `A Decay=300 ms`. Names
/// are those of the host's list, in any case; values are what the screen shows or accepts.
pub fn set(params: &Params, setting: &str) -> Result<(), String> {
    let (name, value) = setting
        .split_once('=')
        .ok_or_else(|| format!("`{setting}` is not Name=value"))?;
    let name = name.trim();
    let def = params
        .table()
        .iter()
        .find(|d| d.name.eq_ignore_ascii_case(name))
        .ok_or_else(|| format!("no parameter is named `{name}`; `asd4op-lab params` lists them"))?;
    let rules = params.rules();
    let value = rules
        .parse_value(def.shown_as, value)
        .ok_or_else(|| format!("`{}` is not a value of {}", value.trim(), def.name))?;
    if !(def.min..=def.max).contains(&value) {
        let shown = |v| rules.format_value(def.shown_as, v);
        return Err(format!(
            "{} goes from {} to {}",
            def.name,
            shown(def.min),
            shown(def.max)
        ));
    }
    params.set(def.id, value);
    Ok(())
}

/// Every parameter as `Name = value`, one a line, in the order of the table.
pub fn list(params: &Params) -> String {
    let rules = params.rules();
    params
        .table()
        .iter()
        .map(|d| {
            let text = rules.format_value(d.shown_as, params.get(d.id));
            format!("{} = {text}\n", d.name)
        })
        .collect()
}
