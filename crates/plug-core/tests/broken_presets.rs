//! Presets come from strangers. Whatever is in a file, or a file is called, it does no harm.

mod support;

use plug_core::meanings::Percent;
use plug_core::{FactoryPreset, Settings, SettingsFile, Table, parts};
use plug_core::{Param, ParamValues, PluginFiles, PresetFolder, PresetProblem, SharedPresetName};
use std::fs;
use std::io::ErrorKind;
use support::TestFolder;

#[derive(Clone, Debug)]
struct Delay;

impl PluginFiles for Delay {
    const FOLDER: &str = "Delay";
    const PRESET_EXTENSION: &str = ".delay";
    const FACTORY_PRESETS: &[FactoryPreset] = &[];
    type Settings = Text;
}

/// Keeps whatever it is given.
#[derive(Debug, Default, PartialEq)]
struct Text(String);

impl Settings for Text {
    fn set(&mut self, name: &str, value: &str) {
        self.0.push_str(name);
        self.0.push_str(value);
    }

    fn to_text(&self) -> String {
        format!("text = {}\n", self.0)
    }
}

const fn param(id: u32) -> Param {
    Param {
        id,
        name: "",
        group: "",
        min: -1.0,
        max: 1.0,
        steps: false,
        absent: 0.0,
        new: 0.5,
        meaning: &Percent,
    }
}

static TABLE: Table = Table::new(&[param(1), param(2), param(7)]);

/// As large as a preset may be.
const LONGEST: usize = 64 * 1024;

/// A whole preset, with a name after it as in a song.
fn whole() -> Vec<u8> {
    let values = ParamValues::new(TABLE, 1);
    let mut preset = values.save(*b"TEST", &parts::part(b"MINE", &[3; 20]));
    preset.extend(parts::part(b"PRES", "Glocke 1 \u{1f514}".as_bytes()));
    preset
}

/// Puts these bytes into a preset's file and opens it as a plugin does. What cannot be read changes
/// nothing, and what can is in range.
fn open(folder: &TestFolder, bytes: &[u8]) {
    fs::write(folder.path().join("bell.delay"), bytes).unwrap();
    let presets = PresetFolder::<Delay>::at(folder.path());
    let content = presets.load("bell").unwrap();
    assert_eq!(content, bytes);

    let values = ParamValues::new(TABLE, 1);
    let Ok((saved, rest)) = values.read(*b"TEST", &content) else {
        assert!(values.all().eq([0.5; 3]));
        return;
    };
    values.load(&saved.values, saved.rules);
    assert!(values.all().all(|value| (-1.0..=1.0).contains(&value)));
    let name = SharedPresetName::<()>::default();
    name.load(rest);
    if let (Some(name), _) = name.get() {
        // Only one that is a file in the folder, and can be saved.
        presets.save(&name, b"", true).unwrap();
        assert!(folder.path().join(format!("{name}.delay")).is_file());
        presets.delete(&name).unwrap();
    }
}

/// The same numbers in every run.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn bytes(&mut self, most: u64) -> Vec<u8> {
        let length = self.next() % (most + 1);
        (0..length).map(|_| (self.next() >> 32) as u8).collect()
    }
}

#[test]
fn a_preset_cut_anywhere_does_no_harm() {
    let folder = TestFolder::new("cut");
    let whole = whole();
    for end in 0..=whole.len() {
        open(&folder, &whole[..end]);
        open(&folder, &whole[end..]);
    }
}

#[test]
fn a_changed_preset_does_no_harm() {
    let folder = TestFolder::new("changed");
    let whole = whole();
    for place in 0..whole.len() {
        for byte in [0, 1, b'/', b'.', 0x7F, 0x80, 0xFF] {
            let mut changed = whole.clone();
            changed[place] = byte;
            open(&folder, &changed);
        }
    }
}

#[test]
fn random_bytes_do_no_harm() {
    let folder = TestFolder::new("random");
    let whole = whole();
    let mut random = Random(0x2545_F491_4F6C_DD1D);
    for _ in 0..1000 {
        let bytes = random.bytes(300);
        open(&folder, &bytes);
        // Also behind what shows that it is a preset: the count, the values, and the parts.
        for known in [8, 12, 12 + 3 * 8] {
            open(&folder, &[&whole[..known], &bytes].concat());
        }
        // And as the name of the preset in a song.
        let name = parts::part(b"PRES", &bytes);
        open(&folder, &[&whole[..12 + 3 * 8], &name].concat());
    }
}

#[test]
fn a_preset_that_is_too_large_is_neither_read_nor_written() {
    let folder = TestFolder::new("large");
    let presets = PresetFolder::<Delay>::at(folder.path());
    let largest = vec![7; LONGEST];
    presets.save("bell", &largest, false).unwrap();
    assert_eq!(presets.load("bell").unwrap(), largest);

    let larger = vec![7; LONGEST + 1];
    let problem = Err(PresetProblem::NotSaved);
    assert_eq!(presets.save("bell", &larger, true), problem);
    assert_eq!(presets.load("bell").unwrap(), largest, "it stays");

    // More than there is memory for. Nothing is written for it on the disk.
    for length in [LONGEST as u64 + 1, 1 << 40] {
        let file = fs::File::create(folder.path().join("huge.delay")).unwrap();
        if file.set_len(length).is_ok() {
            let error = presets.load("huge").unwrap_err();
            assert_eq!(error.kind(), ErrorKind::FileTooLarge);
        }
    }
}

#[test]
fn no_name_leads_out_of_the_folder() {
    let folder = TestFolder::new("names");
    let outside = folder.path().join("outside.delay");
    fs::write(&outside, "outside").unwrap();
    let presets = PresetFolder::<Delay>::at(folder.path().join("presets"));
    let long = "a".repeat(201);
    let absolute = folder.path().join("outside");
    let absolute = absolute.to_str().unwrap();
    for name in [
        "../outside",
        r"..\outside",
        absolute,
        "",
        "a\0b",
        "nul",
        &long,
    ] {
        assert!(presets.load(name).is_err(), "{name:?}");
        assert_eq!(presets.save(name, b"", true), Err(PresetProblem::BadName));
        assert_eq!(presets.delete(name), Err(PresetProblem::NotDeleted));
        let shared = SharedPresetName::<()>::default();
        shared.load(&parts::part(b"PRES", name.as_bytes()));
        assert_eq!(shared.get(), (None, 1), "{name:?}");
    }
    assert_eq!(fs::read(outside).unwrap(), b"outside");
}

#[test]
fn settings_of_any_bytes_do_no_harm() {
    let folder = TestFolder::new("settings");
    let path = folder.path().join("settings.conf");
    let file = SettingsFile::<Delay>::at(&path);
    let mut random = Random(0x9E37_79B9_7F4A_7C15);
    for _ in 0..1000 {
        fs::write(&path, random.bytes(300)).unwrap();
        file.load();
        let text: Vec<u8> = random.bytes(300).iter().map(|byte| byte % 128).collect();
        fs::write(&path, text).unwrap();
        file.load();
    }
    fs::write(&path, [b"a = b\n".repeat(1000)].concat()).unwrap();
    assert_eq!(file.load(), Text::default(), "too long");
}
