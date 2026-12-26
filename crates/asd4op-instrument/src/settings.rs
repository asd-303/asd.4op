//! What asd.4op remembers for its user rather than for a project: the accent colour, the size
//! of the window, and whether the keyboard is shown. One small text file in the user's own config
//! folder, with a `name = value` on each line.
//!
//! The settings are a convenience, so nothing here ever fails. Whatever cannot be read counts
//! as the default, and what cannot be written is forgotten.

use crate::user_files::{read, replace, user_folder};
use asd4op_ui::{Accent, WIDTH};
use std::ffi::OsString;
use std::path::PathBuf;

/// The widths that are believed. A window is 720 to 2880 pixels wide, on screens scaled by
/// anything from a half to six.
const WIDTHS: std::ops::RangeInclusive<u32> = 120..=5760;

/// How the keyboard is set.
const SHOWN: &str = "shown";
const HIDDEN: &str = "hidden";

/// Far more than asd.4op writes. A longer file is not one of ours.
const LONGEST_FILE: u64 = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub accent: Accent,
    /// How wide the window is, in pixels of a screen that is not scaled. Its shape is fixed, but for
    /// the keyboard, so this is its size.
    pub width: u32,
    /// The keyboard along the bottom of the screen is shown.
    pub keyboard: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            accent: Accent::default(),
            width: WIDTH as u32,
            keyboard: false,
        }
    }
}

impl Settings {
    fn parse(text: &str) -> Self {
        let mut settings = Self::default();
        for line in text.lines() {
            let Some((name, value)) = line.split_once('=') else {
                continue;
            };
            let value = value.trim();
            match name.trim() {
                "accent" => {
                    let known = Accent::ALL.into_iter().find(|a| a.name() == value);
                    settings.accent = known.unwrap_or(settings.accent);
                }
                "width" => {
                    let width = value.parse().ok().filter(|width| WIDTHS.contains(width));
                    settings.width = width.unwrap_or(settings.width);
                }
                "keyboard" => settings.keyboard = value == SHOWN,
                _ => {}
            }
        }
        settings
    }

    fn to_text(self) -> String {
        let keyboard = if self.keyboard { SHOWN } else { HIDDEN };
        let (accent, width) = (self.accent.name(), self.width);
        format!("accent = {accent}\nwidth = {width}\nkeyboard = {keyboard}\n")
    }
}

/// Where the settings are kept. Not for the audio thread: it reads and writes files.
#[derive(Clone, Debug)]
pub struct SettingsFile(Option<PathBuf>);

impl SettingsFile {
    /// Remembers nothing and touches no file.
    pub fn none() -> Self {
        Self(None)
    }

    pub fn at(path: impl Into<PathBuf>) -> Self {
        Self(Some(path.into()))
    }

    /// The file of the user who runs the host.
    pub fn of_user() -> Self {
        Self(file_of_user(|name| std::env::var_os(name)))
    }

    pub fn load(&self) -> Settings {
        let content = self
            .0
            .as_deref()
            .and_then(|path| read(path, LONGEST_FILE).ok());
        let text = content.and_then(|content| String::from_utf8(content).ok());
        text.map_or_else(Settings::default, |text| Settings::parse(&text))
    }

    pub fn save_accent(&self, accent: Accent) {
        self.change(|settings| settings.accent = accent);
    }

    pub fn save_keyboard(&self, shown: bool) {
        self.change(|settings| settings.keyboard = shown);
    }

    pub fn save_width(&self, width: u32) {
        self.change(|settings| settings.width = width);
    }

    /// Starts from what the file says now, because another open asd.4op may have changed the rest.
    fn change(&self, change: impl FnOnce(&mut Settings)) {
        let Some(path) = &self.0 else { return };
        let mut settings = self.load();
        change(&mut settings);
        // The sound and the open screen are as the user wants them; only the next start is not.
        let _ = replace(path, settings.to_text().as_bytes());
    }
}

/// Where the settings of the user are.
fn file_of_user(variable: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let folder = user_folder(variable, "XDG_CONFIG_HOME", ".config")?;
    Some(folder.join("asd.4op").join("settings.conf"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// A folder of its own for one test, gone afterwards.
    struct Folder(PathBuf);

    impl Folder {
        fn new(test: &str) -> Self {
            let name = format!("asd4op-settings-{test}-{}", std::process::id());
            let path = std::env::temp_dir().join(name);
            let _ = fs::remove_dir_all(&path);
            fs::create_dir(&path).unwrap();
            Self(path)
        }

        fn file(&self) -> SettingsFile {
            SettingsFile::at(self.0.join("settings.conf"))
        }

        fn write(&self, content: impl AsRef<[u8]>) {
            fs::write(self.0.join("settings.conf"), content).unwrap();
        }

        fn names(&self) -> Vec<OsString> {
            let entries = fs::read_dir(&self.0).unwrap();
            entries.map(|entry| entry.unwrap().file_name()).collect()
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    const MINT: Settings = Settings {
        accent: Accent::Mint,
        width: 1200,
        keyboard: true,
    };

    #[test]
    fn a_missing_file_means_defaults() {
        let folder = Folder::new("missing");
        assert_eq!(folder.file().load(), Settings::default());
        assert_eq!(SettingsFile::none().load(), Settings::default());
        assert_eq!(Settings::default().width, 960);
        assert!(folder.names().is_empty(), "reading creates nothing");
    }

    #[test]
    fn what_was_saved_is_read_back() {
        let folder = Folder::new("saved");
        for accent in Accent::ALL {
            folder.file().save_accent(accent);
            assert_eq!(folder.file().load().accent, accent);
        }
        folder.file().save_width(1200);
        assert_eq!(folder.file().load().width, 1200);
        assert_eq!(
            folder.names(),
            ["settings.conf"],
            "nothing else is left behind"
        );
    }

    /// The names are in users' files, so they stay even when a colour's shade changes.
    #[test]
    fn an_accent_saved_by_an_earlier_version_is_still_the_same_accent() {
        let folder = Folder::new("earlier");
        for (saved, accent) in [
            ("acid", Accent::Acid),
            ("amber", Accent::Amber),
            ("coral", Accent::Coral),
            ("red", Accent::Red),
            ("pink", Accent::Pink),
            ("violet", Accent::Violet),
            ("blue", Accent::Blue),
            ("ice", Accent::Ice),
            ("mint", Accent::Mint),
            ("bone", Accent::Bone),
        ] {
            folder.write(format!("accent = {saved}\nwidth = 1200\n"));
            let expected = Settings {
                accent,
                width: 1200,
                keyboard: false,
            };
            assert_eq!(folder.file().load(), expected);
        }
    }

    #[test]
    fn saving_one_setting_keeps_what_another_window_saved() {
        let folder = Folder::new("two-windows");
        let (one, other) = (folder.file(), folder.file());
        one.save_accent(Accent::Mint);
        other.save_width(1200);
        other.save_keyboard(true);
        assert_eq!(one.load(), MINT);
        one.save_accent(Accent::Red);
        assert_eq!(other.load().width, 1200);
    }

    #[test]
    fn saving_creates_the_folder() {
        let folder = Folder::new("create");
        let file = SettingsFile::at(folder.0.join("a/b/settings.conf"));
        file.save_width(1200);
        assert_eq!(file.load().width, 1200);
    }

    #[test]
    fn broken_files_mean_defaults() {
        let folder = Folder::new("broken");
        let mut huge = MINT.to_text().into_bytes();
        huge.resize(LONGEST_FILE as usize + 1, b'\n');
        let broken: [&[u8]; 9] = [
            b"",
            b"\0\0\0\0",
            b"\xFF\xFE accent = mint",
            b"accent",
            b"=\n==\n= =",
            b"accent = \nwidth =",
            b"[settings]\naccent: mint",
            b"accent = plaid\nwidth = wide",
            &huge,
        ];
        for content in broken {
            folder.write(content);
            let text = String::from_utf8_lossy(&content[..content.len().min(40)]);
            assert_eq!(folder.file().load(), Settings::default(), "{text:?}");
        }
    }

    #[test]
    fn a_broken_line_leaves_the_others_standing() {
        let folder = Folder::new("line");
        folder.write("later = 7\naccent=mint\r\nwidth = -1\n");
        let expected = Settings {
            accent: Accent::Mint,
            ..Settings::default()
        };
        assert_eq!(folder.file().load(), expected);
        folder.write("accent = MINT\n  width  =  1200  ");
        assert_eq!(folder.file().load().accent, Accent::default());
        assert_eq!(folder.file().load().width, 1200);
    }

    #[test]
    fn absurd_sizes_mean_the_default_size() {
        let folder = Folder::new("sizes");
        for width in [
            "0",
            "119",
            "5761",
            "4294967296",
            "-960",
            "NaN",
            "960.5",
            "1e3",
        ] {
            folder.write(format!("width = {width}"));
            assert_eq!(folder.file().load().width, 960, "{width}");
        }
    }

    #[test]
    fn a_place_that_cannot_be_written_is_harmless() {
        let folder = Folder::new("unwritable");
        // A folder where the file should be, and a file where a folder should be.
        fs::create_dir(folder.0.join("settings.conf")).unwrap();
        fs::write(folder.0.join("occupied"), "").unwrap();
        for file in [
            folder.file(),
            SettingsFile::at(folder.0.join("occupied/settings.conf")),
        ] {
            file.save_accent(Accent::Mint);
            assert_eq!(file.load(), Settings::default());
        }
        assert_eq!(folder.names().len(), 2, "no half-written file is left");
        SettingsFile::none().save_accent(Accent::Mint);
    }

    /// Many windows saving at once: every reader sees a whole file with someone's settings.
    #[test]
    fn a_reader_never_sees_half_a_file() {
        let folder = Folder::new("whole");
        folder.write(MINT.to_text());
        std::thread::scope(|scope| {
            for width in [1200, 2400] {
                let file = folder.file();
                scope.spawn(move || {
                    for _ in 0..200 {
                        file.save_width(width);
                    }
                });
            }
            for _ in 0..500 {
                let settings = folder.file().load();
                assert_eq!(settings.accent, Accent::Mint);
                assert!([1200, 2400].contains(&settings.width));
            }
        });
        assert_eq!(folder.names(), ["settings.conf"]);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_file_is_in_the_users_config_folder() {
        let file = |config: Option<&str>, home: Option<&str>| {
            file_of_user(|name| match name {
                "XDG_CONFIG_HOME" => config.map(OsString::from),
                "HOME" => home.map(OsString::from),
                _ => None,
            })
        };
        assert_eq!(
            file(Some("/c"), Some("/h")),
            Some("/c/asd.4op/settings.conf".into())
        );
        assert_eq!(
            file(None, Some("/h")),
            Some("/h/.config/asd.4op/settings.conf".into())
        );
        assert_eq!(
            file(Some(""), Some("/h")),
            Some("/h/.config/asd.4op/settings.conf".into())
        );
        assert_eq!(
            file(Some("c"), Some("/h")),
            Some("/h/.config/asd.4op/settings.conf".into())
        );
        assert_eq!(file(None, None), None);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn the_file_is_in_the_users_roaming_folder() {
        let file = |roaming: Option<&str>| {
            file_of_user(|name| roaming.filter(|_| name == "APPDATA").map(OsString::from))
        };
        assert_eq!(
            file(Some(r"C:\Users\me\AppData\Roaming")),
            Some(r"C:\Users\me\AppData\Roaming\asd.4op\settings.conf".into())
        );
        assert_eq!(file(Some("Roaming")), None);
        assert_eq!(file(None), None);
    }
}
