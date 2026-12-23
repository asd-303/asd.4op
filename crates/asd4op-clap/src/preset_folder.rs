//! The user's presets: a folder with one file for each, `<name>.4op`, that holds the sound as
//! a project does. Sharing a preset means sending its file, so the files here may come from
//! anyone.

use crate::user_files::{read, replace, user_folder};
use asd4op_ui::PresetProblem;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::PathBuf;

const EXTENSION: &str = ".4op";

/// Room for a hundred times the parameters there are. A longer file is not one of ours.
const LONGEST_FILE: u64 = 64 * 1024;

/// In bytes. File systems take 255, with the extension and what is added to it while a file is
/// being written.
const LONGEST_NAME: usize = 200;

/// Where the presets are kept. Not for the audio thread: it reads and writes files.
#[derive(Clone, Debug)]
pub struct PresetFolder(Option<PathBuf>);

impl PresetFolder {
    /// Has no presets, keeps none, and touches no file.
    pub fn none() -> Self {
        Self(None)
    }

    pub fn at(path: impl Into<PathBuf>) -> Self {
        Self(Some(path.into()))
    }

    /// The folder of the user who runs the host.
    pub fn of_user() -> Self {
        Self(folder_of_user(|name| std::env::var_os(name)))
    }

    pub(crate) fn is_none(&self) -> bool {
        self.0.is_none()
    }

    /// The names of the presets, in the order of the alphabet. What is in the files is not
    /// looked at.
    pub fn names(&self) -> Vec<String> {
        let entries = self.0.as_ref().and_then(|folder| fs::read_dir(folder).ok());
        let names = entries.into_iter().flatten().filter_map(|entry| {
            let entry = entry.ok()?;
            let file = entry.file_name();
            let name = file.to_str()?.strip_suffix(EXTENSION)?;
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
        let path = self.path(name).ok_or(io::ErrorKind::NotFound)?;
        read(&path, LONGEST_FILE)
    }

    /// Whether something in the folder has the name of this preset's file, readable or not.
    pub(crate) fn has(&self, name: &str) -> bool {
        let path = self.path(name);
        path.is_some_and(|path| fs::symlink_metadata(path).is_ok())
    }

    /// Unless it may replace the preset that has this name, it leaves that alone, whether or
    /// not the user has seen it on the list.
    pub fn save(&self, name: &str, sound: &[u8], may_replace: bool) -> Result<(), PresetProblem> {
        if !is_possible_name(name) {
            return Err(PresetProblem::BadName);
        }
        let path = self.path(name).ok_or(PresetProblem::NotSaved)?;
        if !may_replace && self.has(name) {
            return Err(PresetProblem::NameTaken);
        }
        replace(&path, sound).map_err(|_| PresetProblem::NotSaved)
    }

    /// Fine if it is gone already.
    pub fn delete(&self, name: &str) -> Result<(), PresetProblem> {
        let path = self.path(name).ok_or(PresetProblem::NotDeleted)?;
        match fs::remove_file(path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(PresetProblem::NotDeleted),
            _ => Ok(()),
        }
    }

    /// The file of a preset, which is always one in this folder.
    fn path(&self, name: &str) -> Option<PathBuf> {
        let folder = self.0.as_ref()?;
        is_possible_name(name).then(|| folder.join(format!("{name}{EXTENSION}")))
    }
}

/// Capitals make no difference, except between names that are otherwise the same.
pub(crate) fn sort_key(name: &str) -> (String, String) {
    (name.to_lowercase(), name.to_string())
}

/// Whether a file on any system can have this name, and it leads nowhere else. A preset has to
/// be of use to someone who gets it on another system too.
pub(crate) fn is_possible_name(name: &str) -> bool {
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

/// Where the presets of the user are.
fn folder_of_user(variable: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let folder = user_folder(variable, "XDG_DATA_HOME", ".local/share")?;
    Some(folder.join("asd.4op").join("presets"))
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
            "bell.4op",
        ] {
            assert!(is_possible_name(name), "{name:?}");
        }
        assert!(is_possible_name(&"a".repeat(200)));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_presets_are_in_the_users_data_folder() {
        let folder = |data: Option<&str>, home: Option<&str>| {
            folder_of_user(|name| match name {
                "XDG_DATA_HOME" => data.map(OsString::from),
                "HOME" => home.map(OsString::from),
                _ => None,
            })
        };
        assert_eq!(
            folder(Some("/d"), Some("/h")),
            Some("/d/asd.4op/presets".into())
        );
        assert_eq!(
            folder(None, Some("/h")),
            Some("/h/.local/share/asd.4op/presets".into())
        );
        assert_eq!(
            folder(Some("d"), Some("/h")),
            Some("/h/.local/share/asd.4op/presets".into())
        );
        assert_eq!(folder(None, None), None);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn the_presets_are_in_the_users_roaming_folder() {
        let folder = |roaming: Option<&str>| {
            folder_of_user(|name| roaming.filter(|_| name == "APPDATA").map(OsString::from))
        };
        assert_eq!(
            folder(Some(r"C:\Users\me\AppData\Roaming")),
            Some(r"C:\Users\me\AppData\Roaming\asd.4op\presets".into())
        );
        assert_eq!(folder(Some("Roaming")), None);
        assert_eq!(folder(None), None);
    }
}
