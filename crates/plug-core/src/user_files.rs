//! The files that plugins keep for their user: where they are, and how to read and write one. Not for
//! the audio thread.

use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

/// The folder where programs keep the files of their user, on the system this is built for. On
/// Linux it is the one `linux` names, or else `linux_default` in the user's home.
pub(crate) fn user_folder(
    variable: impl Fn(&str) -> Option<OsString>,
    linux: &str,
    linux_default: &str,
) -> Option<PathBuf> {
    // A relative path would depend on the folder the host happens to run in.
    let folder = |name| {
        let path = variable(name).map(PathBuf::from);
        path.filter(|path| path.is_absolute())
    };
    if cfg!(target_os = "windows") {
        folder("APPDATA")
    } else if cfg!(target_os = "macos") {
        folder("HOME").map(|home| home.join("Library/Application Support"))
    } else {
        folder(linux).or_else(|| folder("HOME").map(|home| home.join(linux_default)))
    }
}

/// The content of a file that is no longer than `longest`. Of a longer one nothing is kept in memory.
pub(crate) fn read(path: &Path, longest: u64) -> io::Result<Vec<u8>> {
    let file = fs::metadata(path)?;
    // Opening something that is not a file, such as a pipe, could wait forever.
    if !file.is_file() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    if file.len() > longest {
        return Err(io::ErrorKind::FileTooLarge.into());
    }
    let mut content = Vec::new();
    // It may have grown since.
    let length = File::open(path)?
        .take(longest + 1)
        .read_to_end(&mut content)?;
    if length as u64 > longest {
        return Err(io::ErrorKind::FileTooLarge.into());
    }
    Ok(content)
}

/// Writes a new file and moves it into place, so that whoever reads at any moment, or after a
/// crash, finds either the old content or the new one. If something has the new file's name already,
/// such as one that another plugin in this process is writing, that is left alone.
pub(crate) fn replace(path: &Path, content: &[u8]) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let (new, mut file) = new_file(path)?;
    let result = file
        .write_all(content)
        // Otherwise the name could reach the disk before the content.
        .and_then(|()| file.sync_all());
    drop(file);
    let result = result.and_then(|()| fs::rename(&new, path));
    if result.is_err() {
        let _ = fs::remove_file(&new);
    }
    result
}

/// Creates a file beside another one, with a name that nothing has.
fn new_file(path: &Path) -> io::Result<(PathBuf, File)> {
    static CREATED: AtomicU32 = AtomicU32::new(0);

    loop {
        let number = CREATED.fetch_add(1, Ordering::Relaxed);
        let new = path.with_extension(format!("{}-{number}.new", std::process::id()));
        match File::create_new(&new) {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            created => return created.map(|file| (new, file)),
        }
    }
}

#[cfg(all(test, any(target_os = "macos", target_os = "windows")))]
mod tests {
    use super::*;

    /// The folder if only this variable is set.
    fn folder(variable: &str, value: &str) -> Option<PathBuf> {
        let read = |name: &str| (name == variable).then(|| value.into());
        user_folder(read, "XDG_CONFIG_HOME", ".config")
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_mac_keeps_everything_in_application_support() {
        let expected = "/Users/me/Library/Application Support";
        assert_eq!(folder("HOME", "/Users/me"), Some(expected.into()));
        assert_eq!(folder("HOME", "me"), None);
        assert_eq!(folder("XDG_CONFIG_HOME", "/c"), None);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn windows_keeps_everything_in_the_roaming_folder() {
        let expected = r"C:\Users\me\AppData\Roaming";
        assert_eq!(folder("APPDATA", expected), Some(expected.into()));
        // On another drive, or on a server.
        assert_eq!(folder("APPDATA", r"D:\me"), Some(r"D:\me".into()));
        let shared = r"\\server\home\me";
        assert_eq!(folder("APPDATA", shared), Some(shared.into()));
        for relative in ["", "me", r"\me", "C:me"] {
            assert_eq!(folder("APPDATA", relative), None, "{relative}");
        }
        // Set by tools that come from other systems.
        assert_eq!(folder("HOME", r"C:\Users\me"), None);
        assert_eq!(folder("XDG_CONFIG_HOME", r"C:\c"), None);
    }
}
