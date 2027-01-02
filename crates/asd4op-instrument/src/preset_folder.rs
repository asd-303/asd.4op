//! The user's presets: a folder with one file for each, `<name>.4op`.

use crate::own_files::OwnFiles;

/// Where the presets are kept, as [`plug_core::PresetFolder`].
pub type PresetFolder = plug_core::PresetFolder<OwnFiles>;

#[cfg(test)]
#[cfg(any(target_os = "linux", target_os = "windows"))]
mod tests {
    use super::*;
    use std::ffi::OsString;
    use std::path::{Path, PathBuf};

    fn folder_of_user(variable: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
        let folder = PresetFolder::of_user_in(variable);
        folder.path().map(Path::to_path_buf)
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
