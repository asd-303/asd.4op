//! Two plugins with everything they keep for their user in one folder: neither finds, changes or deletes
//! what is the other's.

mod support;

use plug_core::parts;
use plug_core::{FactoryPreset, PluginFiles, PresetFolder, PresetLibrary, Settings, SettingsFile};
use plug_core::{PresetProblem, SharedPresetName};
use std::fs;
use support::TestFolder;

#[derive(Clone, Debug)]
struct Delay;

#[derive(Clone, Debug)]
struct Organ;

impl PluginFiles for Delay {
    const FOLDER: &str = "Delay";
    const PRESET_EXTENSION: &str = ".delay";
    const FACTORY_PRESETS: &[FactoryPreset] = &[FactoryPreset {
        name: "short",
        content: b"factory delay",
    }];
    type Settings = Size;
}

impl PluginFiles for Organ {
    const FOLDER: &str = "Organ";
    const PRESET_EXTENSION: &str = ".organ";
    const FACTORY_PRESETS: &[FactoryPreset] = &[];
    type Settings = Size;
}

/// Both have a setting of the same name.
#[derive(Debug, Default, PartialEq)]
struct Size(u32);

impl Settings for Size {
    fn set(&mut self, name: &str, value: &str) {
        if let ("size", Ok(size)) = (name, value.parse()) {
            self.0 = size;
        }
    }

    fn to_text(&self) -> String {
        format!("size = {}\n", self.0)
    }
}

/// Presets and settings as they are for a user whose folders are all this one.
fn files<P: PluginFiles>(home: &TestFolder) -> (PresetLibrary<P>, SettingsFile<P>) {
    let variable = |_: &str| Some(home.path().into());
    let folder = PresetFolder::of_user_in(variable);
    assert!(folder.path().unwrap().starts_with(home.path()));
    (
        PresetLibrary::new(folder, P::FACTORY_PRESETS),
        SettingsFile::of_user_in(variable),
    )
}

fn names<P: PluginFiles>(library: &PresetLibrary<P>) -> Vec<String> {
    library
        .list()
        .into_iter()
        .map(|preset| preset.name)
        .collect()
}

#[test]
fn each_has_its_own_presets() {
    let home = TestFolder::new("presets");
    let (delay, _) = files::<Delay>(&home);
    let (organ, _) = files::<Organ>(&home);
    delay.save("hall", b"a delay", false).unwrap();
    assert_eq!(names(&delay), ["hall", "short"]);
    assert!(names(&organ).is_empty());

    // The name is not taken, and replacing one leaves the other.
    organ.save("Hall", b"an organ", false).unwrap();
    organ.save("hall", b"an organ", true).unwrap();
    organ.save("short", b"an organ", false).unwrap();
    assert_eq!(delay.load_own("hall").unwrap(), b"a delay");
    assert_eq!(organ.load_own("hall").unwrap(), b"an organ");
    assert_eq!(delay.load_factory("short"), Some(&b"factory delay"[..]));
    assert_eq!(organ.load_factory("short"), None);

    organ.delete("hall").unwrap();
    assert_eq!(delay.load_own("hall").unwrap(), b"a delay");
    assert!(organ.load_own("hall").is_err());
}

#[test]
fn each_has_its_own_settings() {
    let home = TestFolder::new("settings");
    let (_, delay) = files::<Delay>(&home);
    let (_, organ) = files::<Organ>(&home);
    delay.change(|size| size.0 = 3);
    assert_eq!((delay.load(), organ.load()), (Size(3), Size(0)));
    organ.change(|size| size.0 = 5);
    assert_eq!((delay.load(), organ.load()), (Size(3), Size(5)));
}

/// Somebody may keep the presets of all plugins together.
#[test]
fn presets_of_both_can_be_in_the_very_same_folder() {
    let folder = TestFolder::new("same");
    let delay = PresetFolder::<Delay>::at(folder.path());
    let organ = PresetFolder::<Organ>::at(folder.path());
    std::thread::scope(|scope| {
        scope.spawn(|| (0..100).for_each(|_| delay.save("hall", b"a delay", true).unwrap()));
        scope.spawn(|| (0..100).for_each(|_| organ.save("hall", b"an organ", true).unwrap()));
    });
    assert_eq!(
        (delay.names(), organ.names()),
        (vec!["hall".into()], vec!["hall".into()])
    );
    assert_eq!(
        organ.save("hall", b"", false),
        Err(PresetProblem::NameTaken)
    );
    organ.delete("hall").unwrap();
    assert_eq!(delay.load("hall").unwrap(), b"a delay");
    assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 1);
}

/// Each plugin that is built counts the files it writes by itself, so in one host the names of two that
/// are being written can be the same.
#[test]
fn a_file_that_the_other_is_writing_is_left_alone() {
    let folder = TestFolder::new("writing");
    let process = std::process::id();
    let others: Vec<_> = (0..1000)
        .map(|number| folder.path().join(format!("hall.{process}-{number}.new")))
        .collect();
    others
        .iter()
        .for_each(|file| fs::write(file, "half").unwrap());
    let delay = PresetFolder::<Delay>::at(folder.path());
    delay.save("hall", b"a delay", false).unwrap();
    assert!(others.iter().all(|file| fs::read(file).unwrap() == b"half"));
}

#[test]
fn a_project_of_one_changes_no_preset_name_of_the_other() {
    let (delay, organ) = (
        SharedPresetName::<()>::default(),
        SharedPresetName::<()>::default(),
    );
    delay.load(&parts::part(b"PRES", b"hall"));
    assert_eq!(delay.get(), (Some("hall".to_string()), 1));
    assert_eq!(organ.get(), (None, 0));
}
