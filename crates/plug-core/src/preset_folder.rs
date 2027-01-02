//! The user's presets: a folder with one file for each, its name and the plugin's extension, that
//! holds the sound as a project does. Sharing a preset means sending its file, so the files here may
//! come from anyone.

use crate::plugin_files::PluginFiles;
use crate::preset_problem::PresetProblem;
use crate::user_files::{read, replace, user_folder};
use std::ffi::OsString;
use std::fs;
use std::io;
use std::marker::PhantomData;
use std::path::{Path, PathBuf};

/// Room for thousands of parameters. A longer file is not one of ours.
const LONGEST_FILE: u64 = 64 * 1024;

/// In bytes. File systems take 255, with the extension and what is added to it while a file is
/// being written.
const LONGEST_NAME: usize = 200;

/// Where the presets of a plugin are kept. Not for the audio thread: it reads and writes files.
#[derive(Clone, Debug)]
pub struct PresetFolder<P> {
    path: Option<PathBuf>,
    plugin: PhantomData<P>,
}

impl<P: PluginFiles> PresetFolder<P> {
    const fn new(path: Option<PathBuf>) -> Self {
        Self {
            path,
            plugin: PhantomData,
        }
    }

    /// Has no presets, keeps none, and touches no file.
    pub fn none() -> Self {
        Self::new(None)
    }

    pub fn at(path: impl Into<PathBuf>) -> Self {
        Self::new(Some(path.into()))
    }

    /// The folder of the user who runs the host.
    pub fn of_user() -> Self {
        Self::of_user_in(|name| std::env::var_os(name))
    }

    /// The folder of a user for whom the system has set these variables.
    pub fn of_user_in(variable: impl Fn(&str) -> Option<OsString>) -> Self {
        let folder = user_folder(variable, "XDG_DATA_HOME", ".local/share");
        Self::new(folder.map(|folder| folder.join(P::FOLDER).join("presets")))
    }

    /// Where it is, if there is one. It may not have been created yet.
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// The names of the presets, in the order of the alphabet. What is in the files is not
    /// looked at.
    pub fn names(&self) -> Vec<String> {
        let entries = self
            .path
            .as_ref()
            .and_then(|folder| fs::read_dir(folder).ok());
        let names = entries.into_iter().flatten().filter_map(|entry| {
            let entry = entry.ok()?;
            let file = entry.file_name();
            let name = file.to_str()?.strip_suffix(P::PRESET_EXTENSION)?;
            // Asked of the path, because the user may keep links to files elsewhere.
            let is_file = fs::metadata(entry.path()).is_ok_and(|file| file.is_file());
            (is_file && is_possible_name(name)).then(|| name.to_string())
        });
        let mut names: Vec<String> = names.collect();
        names.sort_by_cached_key(|name| sort_key(name));
        names
    }

    /// What the file of a preset holds, unchecked.
    pub fn load(&self, name: &str) -> io::Result<Vec<u8>> {
        let path = self.file(name).ok_or(io::ErrorKind::NotFound)?;
        read(&path, LONGEST_FILE)
    }

    /// Whether something in the folder has the name of this preset's file, readable or not.
    pub fn has(&self, name: &str) -> bool {
        let path = self.file(name);
        path.is_some_and(|path| fs::symlink_metadata(path).is_ok())
    }

    /// Unless it may replace the preset that has this name, it leaves that alone, whether or
    /// not the user has seen it on the list.
    pub fn save(&self, name: &str, sound: &[u8], may_replace: bool) -> Result<(), PresetProblem> {
        if !is_possible_name(name) {
            return Err(PresetProblem::BadName);
        }
        let path = self.file(name).ok_or(PresetProblem::NotSaved)?;
        // Nobody could load it again.
        if sound.len() as u64 > LONGEST_FILE {
            return Err(PresetProblem::NotSaved);
        }
        if !may_replace && self.has(name) {
            return Err(PresetProblem::NameTaken);
        }
        replace(&path, sound).map_err(|_| PresetProblem::NotSaved)
    }

    /// Fine if it is gone already.
    pub fn delete(&self, name: &str) -> Result<(), PresetProblem> {
        let path = self.file(name).ok_or(PresetProblem::NotDeleted)?;
        match fs::remove_file(path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(PresetProblem::NotDeleted),
            _ => Ok(()),
        }
    }

    /// The file of a preset, which is always one in this folder.
    fn file(&self, name: &str) -> Option<PathBuf> {
        let folder = self.path.as_ref()?;
        is_possible_name(name).then(|| folder.join(format!("{name}{}", P::PRESET_EXTENSION)))
    }
}

/// Capitals make no difference, except between names that are otherwise the same.
pub fn sort_key(name: &str) -> (String, String) {
    (name.to_lowercase(), name.to_string())
}

/// Whether a file on any system can have this name, and it leads nowhere else. A preset has to
/// be of use to someone who gets it on another system too.
pub fn is_possible_name(name: &str) -> bool {
    let forbidden = |letter: char| letter.is_control() || r#"/\<>:"|?*"#.contains(letter);
    !name.trim().is_empty()
        && name.len() <= LONGEST_NAME
        && !name.starts_with('.')
        && !name.contains(forbidden)
        && !is_device(name)
}

/// The names that Windows keeps for its devices, with whatever follows after a dot.
fn is_device(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default();
    let stem = stem.trim_end().to_uppercase();
    if ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"].contains(&stem.as_str()) {
        return true;
    }
    let port = stem.strip_prefix("COM").or(stem.strip_prefix("LPT"));
    port.is_some_and(|number| {
        let mut digits = number.chars();
        let digit = digits.next();
        digits.next().is_none() && digit.is_some_and(|d| "0123456789¹²³".contains(d))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_that_cannot_be_files_everywhere_are_refused() {
        for name in [
            "",
            " ",
            "\t",
            ".",
            "..",
            ".hidden",
            "../bell",
            "a/b",
            "/etc/passwd",
            r"a\b",
            r"..\b",
            "C:bell",
            "a\0b",
            "a\nb",
            "a\u{7f}",
            "a\u{85}",
            "what?",
            "a*",
            "<a>",
            "a|b",
            "\"a\"",
            "con",
            "CON",
            "Aux",
            "nul.old",
            "prn ",
            "com1",
            "LPT9",
            "com0",
            "COM².x",
            "conin$",
        ] {
            assert!(!is_possible_name(name), "{name:?}");
        }
        assert!(!is_possible_name(&"a".repeat(201)));
        for name in [
            "bell",
            "Glass Bell 2",
            "v1.2",
            "a..b",
            "καμπάνα",
            "ベル",
            "🔔",
            "it's (new) #1 & 100 %",
            "console",
            "com",
            "com10",
            "comb",
            "lpt",
            "null",
            "bell.old",
        ] {
            assert!(is_possible_name(name), "{name:?}");
        }
        assert!(is_possible_name(&"a".repeat(200)));
    }
}
