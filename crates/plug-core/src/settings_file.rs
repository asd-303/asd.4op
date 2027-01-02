//! What a plugin remembers for its user rather than for a project, such as the size of its window: one
//! small text file in the user's own config folder, with a `name = value` on each line.
//!
//! The settings are a convenience, so nothing here ever fails. Whatever cannot be read counts
//! as the default, and what cannot be written is forgotten.

use crate::plugin_files::PluginFiles;
use crate::user_files::{read, replace, user_folder};
use std::ffi::OsString;
use std::marker::PhantomData;
use std::path::{Path, PathBuf};

/// Far more than a plugin writes. A longer file is not one of ours.
pub const LONGEST_SETTINGS: u64 = 4096;

/// What there is to remember. The default is what a new user has.
pub trait Settings: Default {
    /// Takes on a line of the file. Anything may stand there: an unknown name or a value that cannot be
    /// changes nothing.
    fn set(&mut self, name: &str, value: &str);

    /// All of the file, a line for each setting.
    fn to_text(&self) -> String;
}

/// Where the settings of a plugin are kept. Not for the audio thread: it reads and writes files.
#[derive(Clone, Debug)]
pub struct SettingsFile<P> {
    path: Option<PathBuf>,
    plugin: PhantomData<P>,
}

impl<P: PluginFiles> SettingsFile<P> {
    const fn new(path: Option<PathBuf>) -> Self {
        Self {
            path,
            plugin: PhantomData,
        }
    }

    /// Remembers nothing and touches no file.
    pub fn none() -> Self {
        Self::new(None)
    }

    pub fn at(path: impl Into<PathBuf>) -> Self {
        Self::new(Some(path.into()))
    }

    /// The file of the user who runs the host.
    pub fn of_user() -> Self {
        Self::of_user_in(|name| std::env::var_os(name))
    }

    /// The file of a user for whom the system has set these variables.
    pub fn of_user_in(variable: impl Fn(&str) -> Option<OsString>) -> Self {
        let folder = user_folder(variable, "XDG_CONFIG_HOME", ".config");
        Self::new(folder.map(|folder| folder.join(P::FOLDER).join("settings.conf")))
    }

    /// Where it is, if there is one. It may not have been created yet.
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub fn load(&self) -> P::Settings {
        let content = self
            .path()
            .and_then(|path| read(path, LONGEST_SETTINGS).ok());
        let text = content.and_then(|content| String::from_utf8(content).ok());
        let mut settings = P::Settings::default();
        for line in text.iter().flat_map(|text| text.lines()) {
            if let Some((name, value)) = line.split_once('=') {
                settings.set(name.trim(), value.trim());
            }
        }
        settings
    }

    /// Starts from what the file says now, because another open window may have changed the rest.
    pub fn change(&self, change: impl FnOnce(&mut P::Settings)) {
        let Some(path) = self.path() else { return };
        let mut settings = self.load();
        change(&mut settings);
        // The sound and the open screen are as the user wants them; only the next start is not.
        let _ = replace(path, settings.to_text().as_bytes());
    }
}
