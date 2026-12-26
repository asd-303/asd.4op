//! Presets: from the click to the file, the sound, the host and the project, and back.

use crate::rig::*;
use asd4op_clap::params::{ALGORITHM, OP_BASE, PARAMS, Params, param};
use asd4op_clap::preset_folder::PresetFolder;
use asd4op_clap::settings::SettingsFile;
use asd4op_engine::wave::{sine_levels, starting_levels};
use asd4op_engine::{NUM_OPS, Shape};
use asd4op_ui::{Button, Controls, Input, Key, Modifiers, Point, PresetProblem};
use clack_host::events::event_types::NoteOnEvent;
use clack_host::prelude::*;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

pub const FULL: (u16, u16) = (960, 560);

pub const PREVIOUS: Point = Point::new(299.0, 30.0);
pub const NAME: Point = Point::new(394.0, 30.0);
pub const NEXT: Point = Point::new(489.0, 30.0);
pub const STRIP_SAVE: Point = Point::new(532.0, 30.0);
/// In the panel under "save".
pub const DELETE: Point = Point::new(748.0, 72.0);
pub const FIELD: Point = Point::new(609.0, 103.0);
pub const SAVE: Point = Point::new(748.0, 103.0);
/// On the sheet.
pub const SEARCH: Point = Point::new(778.0, 83.0);
/// In the overview, which comes first: the tile that opens all presets.
pub const ALL_PRESETS: Point = Point::new(349.0, 135.0);
/// The first that a search finds.
pub const FIRST_FOUND: Point = Point::new(365.0, 143.0);
/// The first without a search, after "new sound".
pub const FIRST: Point = Point::new(528.0, 143.0);

/// B's level.
pub const LEVEL: usize = OP_BASE[1] + 2;

/// A folder for the presets of one test, gone afterwards.
pub struct TestFolder(PathBuf);

impl TestFolder {
    pub fn new() -> Self {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let number = COUNT.fetch_add(1, Ordering::Relaxed);
        let name = format!("asd4op-presets-{}-{number}", std::process::id());
        let path = std::env::temp_dir().join(name);
        let _ = fs::remove_dir_all(&path);
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    /// Where the presets are. asd.4op creates it when it first saves one.
    pub fn presets(&self) -> PresetFolder {
        PresetFolder::at(self.path())
    }

    pub fn path(&self) -> PathBuf {
        self.0.join("asd.4op/presets")
    }

    pub fn write(&self, file: &str, content: impl AsRef<[u8]>) {
        fs::create_dir_all(self.path()).unwrap();
        fs::write(self.path().join(file), content).unwrap();
    }

    pub fn read(&self, file: &str) -> Vec<u8> {
        fs::read(self.path().join(file)).unwrap()
    }

    /// What is in the folder, presets or not.
    pub fn files(&self) -> Vec<String> {
        let entries = fs::read_dir(self.path()).into_iter().flatten();
        let mut names: Vec<String> = entries
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    pub fn open(&self, params: &Arc<Params>) -> TestScreen {
        TestScreen::with_presets(params, SettingsFile::none(), self.presets(), FULL)
    }
}

impl Drop for TestFolder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The file of a preset in which only B's level is not the default.
pub fn sound(level: f64) -> Vec<u8> {
    let params = Params::default();
    params.set(LEVEL, level);
    params.save()
}

pub fn save_as(screen: &mut TestScreen, name: &str) {
    screen.click(STRIP_SAVE);
    assert!(screen.live.is_typing());
    screen.key(Key::Text(name.to_string()));
    screen.click(SAVE);
}

/// The name that a project remembers.
pub fn name_in(project: &[u8]) -> Option<String> {
    // After the sound, whose own parts come first.
    let mut parts = project[12 + 8 * PARAMS.len()..].windows(4);
    let sound = 12 + 8 * PARAMS.len() + parts.position(|name| name == b"VIEW").unwrap();
    let view = b"VIEW\x02\0\0\0..".len();
    let part = &project[sound + view..];
    if part.is_empty() {
        return None;
    }
    assert_eq!(part[..4], *b"PRES");
    assert_eq!(part[4..8], (part.len() as u32 - 8).to_le_bytes());
    Some(String::from_utf8(part[8..].to_vec()).unwrap())
}

/// Gives every parameter a value that is not its default.
pub fn move_everything(params: &Params) {
    for def in PARAMS {
        let values = [0.3, 0.7].map(|part| {
            let value = def.min + (def.max - def.min) * part;
            if def.kind.is_stepped() {
                value.round()
            } else {
                value
            }
        });
        let other = values.into_iter().find(|value| *value != def.default);
        params.set(def.id, other.unwrap());
    }
}

// Criterion 1.
#[test]
fn a_sound_saved_under_a_name_is_the_same_in_a_new_project() {
    let folder = TestFolder::new();
    let (_host, first) = playing();
    move_everything(&first);
    let mut screen = folder.open(&first);
    screen.click(STRIP_SAVE);
    assert!(screen.live.is_typing(), "a name can be typed at once");
    screen.key(Key::Text("glass bell".to_string()));
    assert!(screen.key(Key::Enter));
    assert_eq!(folder.files(), ["glass bell.4op"]);
    assert_eq!(
        folder.read("glass bell.4op"),
        first.save(),
        "only the sound"
    );

    let (mut host, second) = playing();
    let mut screen = folder.open(&second);
    screen.click(NAME);
    screen.click(ALL_PRESETS);
    screen.click(FIRST);
    for def in PARAMS {
        assert_eq!(second.get(def.id), first.get(def.id), "{}", def.name);
        assert_ne!(second.get(def.id), f64::from(def.default as f32));
    }
    assert_eq!(name_in(&host.save()).as_deref(), Some("glass bell"));

    // The sheet has closed, and the strip says where the sound came from.
    let mut controls = untouched();
    let saved = PARAMS.iter().map(|d| (d.id, second.get(d.id))).collect();
    let name = Some("glass bell".to_string());
    let drawn = std::array::from_fn(|x| second.drawn_waves().levels(x));
    let saved = asd4op_ui::SavedSound::Values {
        values: saved,
        drawn: Box::new(drawn),
        phases: Box::new([[0.0; 64]; NUM_OPS]),
    };
    controls.set_preset(name, saved);
    screen.update();
    assert_same_picture(&screen.pixels, &picture_of(&second, &controls));
}

#[test]
fn a_preset_keeps_the_drawn_waves() {
    let folder = TestFolder::new();
    let (_host, first) = playing();
    let square = starting_levels(Shape::Square);
    first.drawn_waves().set_levels(1, &square);
    save_as(&mut folder.open(&first), "square");
    assert_eq!(folder.read("square.4op"), first.save());

    let (_host, second) = playing();
    second.drawn_waves().set_levels(3, &square);
    folder.open(&second).click(NEXT);
    let levels: Vec<_> = (0..NUM_OPS)
        .map(|x| second.drawn_waves().levels(x))
        .collect();
    assert_eq!(
        levels,
        [sine_levels(), square, sine_levels(), sine_levels()]
    );
}

// Criterion 2.
#[test]
fn a_preset_of_a_version_with_fewer_parameters_takes_defaults_for_the_rest() {
    let folder = TestFolder::new();
    let old = include_bytes!("../fixtures/prototype-moved.state");
    folder.write("old.4op", old);
    let (_host, params) = playing();
    move_everything(&params);
    folder.open(&params).click(NEXT);
    let expected: [f32; 16] = [
        -6.0, 3.0, 250.0, 0.8, 0.2, 0.5, 0.4, 0.3, 5.0, 100.0, 0.6, 0.15, 0.3, 0.5, 0.25, 0.3,
    ];
    for def in PARAMS {
        let default = def.default as f32;
        let value = expected.get(def.id).copied().unwrap_or(default);
        assert_eq!(params.get(def.id), f64::from(value), "{}", def.name);
    }
}

#[test]
fn a_preset_of_a_newer_version_with_more_in_it_loads_what_is_known() {
    let folder = TestFolder::new();
    let mut newer = b"OPAL\x01\0\0\0\x02\0\0\0".to_vec();
    for (id, value) in [(9999, 1.0f32), (LEVEL as u32, 0.75)] {
        newer.extend(id.to_le_bytes());
        newer.extend(value.to_le_bytes());
    }
    newer.extend(b"MORE\x01\0\0\0x");
    folder.write("newer.4op", newer);
    let (_host, params) = playing();
    folder.open(&params).click(NEXT);
    assert_eq!(params.get(LEVEL), 0.75);
}

// Criterion 3.
#[test]
fn only_the_button_that_says_so_replaces_a_preset() {
    let folder = TestFolder::new();
    let (_host, params) = playing();
    let mut screen = folder.open(&params);
    save_as(&mut screen, "bell");
    let old = folder.read("bell.4op");

    params.edit(LEVEL, 0.75);
    screen.click(STRIP_SAVE);
    assert!(screen.key(Key::Enter));
    assert_eq!(folder.read("bell.4op"), old, "not with Enter");
    screen.click(SAVE);
    assert_eq!(folder.read("bell.4op"), params.save());
    assert_eq!(folder.files(), ["bell.4op"]);
}

#[test]
fn a_preset_that_another_window_has_just_saved_is_not_replaced_unasked() {
    let folder = TestFolder::new();
    let (_host, params) = playing();
    let mut screen = folder.open(&params);
    screen.click(STRIP_SAVE);
    screen.key(Key::Text("bell".to_string()));
    folder.write("bell.4op", sound(0.75));
    screen.click(SAVE);
    assert_eq!(folder.read("bell.4op"), sound(0.75), "the button said save");
    screen.click(SAVE);
    assert_eq!(
        folder.read("bell.4op"),
        params.save(),
        "now it said replace"
    );
}

#[test]
fn only_the_second_click_deletes_the_file() {
    let folder = TestFolder::new();
    for name in ["bell.4op", "fog.4op", "notes.txt"] {
        folder.write(name, sound(0.75));
    }
    let (mut host, params) = playing();
    let mut screen = folder.open(&params);
    screen.click(NEXT);
    screen.click(STRIP_SAVE);
    screen.click(DELETE);
    screen.click(FIELD);
    screen.click(DELETE);
    assert_eq!(folder.files(), ["bell.4op", "fog.4op", "notes.txt"]);
    screen.click(DELETE);
    assert_eq!(folder.files(), ["fog.4op", "notes.txt"]);
    assert_eq!(params.get(LEVEL), 0.75, "the sound stays");
    assert_eq!(name_in(&host.save()), None);

    // Its name is still in the field, for whoever wants it back.
    screen.click(SAVE);
    assert_eq!(folder.files(), ["bell.4op", "fog.4op", "notes.txt"]);
    assert_eq!(folder.read("bell.4op"), sound(0.75));
}

#[test]
fn the_arrows_go_round_in_the_order_of_the_sheet() {
    let folder = TestFolder::new();
    for (name, level) in [("Bell", 0.1), ("anvil", 0.2), ("choir", 0.3)] {
        folder.write(&format!("{name}.4op"), sound(level));
    }
    folder.write("broken.4op", "OPAL");
    let (mut host, params) = playing();
    let mut screen = folder.open(&params);
    let mut names = Vec::new();
    for arrow in [NEXT, NEXT, NEXT, NEXT, PREVIOUS, PREVIOUS, PREVIOUS] {
        screen.click(arrow);
        names.push(name_in(&host.save()).unwrap());
    }
    let order = ["anvil", "Bell", "choir", "anvil", "choir", "Bell", "anvil"];
    assert_eq!(names, order);
    assert_eq!(params.get(LEVEL), f64::from(0.2f32));

    // From a preset that is gone, to those around its place.
    for (arrow, expected) in [(NEXT, "choir"), (PREVIOUS, "anvil")] {
        while name_in(&host.save()).unwrap() != "Bell" {
            screen.click(NEXT);
        }
        fs::remove_file(folder.path().join("Bell.4op")).unwrap();
        screen.click(arrow);
        assert_eq!(name_in(&host.save()).unwrap(), expected);
        folder.write("Bell.4op", sound(0.1));
    }

    let (mut host, params) = playing();
    let mut screen = folder.open(&params);
    screen.click(PREVIOUS);
    assert_eq!(name_in(&host.save()).unwrap(), "choir", "the last one");

    let empty = TestFolder::new();
    let (mut host, params) = playing();
    let mut screen = empty.open(&params);
    screen.click(NEXT);
    screen.click(PREVIOUS);
    assert!(host.block(&EventBuffer::new()).1.is_empty());
    assert!(!empty.path().exists(), "looking creates nothing");
}

/// Everything in the folder, with its content.
pub fn snapshot(folder: &TestFolder) -> Vec<(String, Vec<u8>)> {
    let files = folder.files().into_iter();
    files
        .map(|file| (file.clone(), folder.read(&file)))
        .collect()
}

#[test]
fn a_preset_is_searched_heard_changed_and_saved_under_a_new_name() {
    let folder = TestFolder::new();
    for (name, level) in [("bass", 0.1), ("lead freaky", 0.2), ("lead low", 0.3)] {
        folder.write(&format!("{name}.4op"), sound(level));
    }
    let before = snapshot(&folder);
    let (mut host, params) = playing();
    let mut screen = folder.open(&params);
    screen.click(NAME);
    screen.click(SEARCH);
    for letter in ["f", "r", "e"] {
        assert!(screen.key(Key::Text(letter.to_string())));
    }
    assert!(screen.key(Key::Enter));
    assert_eq!(name_in(&host.save()).as_deref(), Some("lead freaky"));
    assert_eq!(params.get(LEVEL), f64::from(0.2f32));
    assert!(!screen.live.is_typing(), "the host can play it");
    assert_eq!(snapshot(&folder), before);

    params.edit(LEVEL, 0.75);
    save_as(&mut screen, "lead mine");
    assert_eq!(name_in(&host.save()).as_deref(), Some("lead mine"));
    assert!(!screen.live.is_typing(), "the panel has closed");
    let mut expected = before;
    expected.push(("lead mine.4op".to_string(), params.save()));
    assert_eq!(snapshot(&folder), expected);

    screen.click(NAME);
    screen.click(SEARCH);
    screen.key(Key::Text("mine".to_string()));
    params.edit(LEVEL, 0.5);
    screen.click(FIRST_FOUND);
    assert_eq!(params.get(LEVEL), 0.75, "it is in the list");
}

#[test]
fn nothing_typed_or_pressed_on_the_sheet_changes_a_file() {
    let folder = TestFolder::new();
    for name in ["bell", "fog"] {
        folder.write(&format!("{name}.4op"), sound(0.75));
    }
    let before = snapshot(&folder);
    let (_host, params) = playing();
    let mut screen = folder.open(&params);
    for text in ["", "bell", "new", "../new"] {
        for y in (60..312).step_by(12) {
            for x in (290..936).step_by(18) {
                // Closes the sheet if it is still open, which empties the search.
                screen.click(OPERATOR_A);
                screen.click(NAME);
                params.edit(LEVEL, 0.5);
                screen.click(SEARCH);
                screen.key(Key::Text(text.to_string()));
                let at = Point::new(x.into(), y.into());
                screen.click(at);
                screen.click(at);
                for key in [Key::Backspace, Key::Delete, Key::Tab, Key::Enter] {
                    screen.key(key);
                }
            }
        }
        assert!(snapshot(&folder) == before, "{text:?}");
    }
}

#[test]
fn the_arrows_go_through_all_presets_while_a_search_is_shown() {
    let folder = TestFolder::new();
    for name in ["bell", "fog", "organ"] {
        folder.write(&format!("{name}.4op"), sound(0.75));
    }
    let (mut host, params) = playing();
    let mut screen = folder.open(&params);
    screen.click(NAME);
    screen.click(SEARCH);
    screen.key(Key::Text("organ".to_string()));
    for expected in ["bell", "fog", "organ"] {
        screen.click(NEXT);
        assert_eq!(name_in(&host.save()).as_deref(), Some(expected));
    }
}

#[test]
fn searching_500_presets_is_immediate_and_reads_no_file() {
    let folder = TestFolder::new();
    for number in 0..500 {
        folder.write(&format!("preset {number:03}.4op"), sound(0.75));
    }
    let (_host, params) = playing();
    let mut screen = folder.open(&params);
    screen.click(NAME);
    screen.click(SEARCH);
    // Whoever looked into the folder from now on would find nothing.
    fs::remove_dir_all(folder.path()).unwrap();
    let mut times = Vec::new();
    for letter in "PRESET 49".chars() {
        let start = Instant::now();
        assert!(screen.key(Key::Text(letter.to_string())));
        assert!(screen.update());
        times.push(start.elapsed());
    }
    let expected = picture_with(&params, |controls| {
        let saved = || asd4op_ui::SavedSound::Values {
            values: PARAMS.iter().map(|d| (d.id, params.get(d.id))).collect(),
            drawn: Box::new([sine_levels(); NUM_OPS]),
            phases: Box::new([[0.0; 64]; NUM_OPS]),
        };
        controls.set_preset(None, saved());
        for input in [NAME, SEARCH] {
            controls.handle(press(input), &|id| params.get(id));
        }
        let names = (0..500).map(|number| format!("preset {number:03}"));
        controls.list_presets(names.collect());
        let key = Key::Text("PRESET 49".to_string());
        let modifiers = Modifiers::default();
        controls.handle(Input::Key { key, modifiers }, &|id| params.get(id));
    });
    assert_same_picture(&screen.pixels, &expected);
    // The user notices what takes longer. The median, because the machine may be busy.
    times.sort();
    assert!(times[4] < Duration::from_millis(100), "{times:?}");
}

fn press(at: Point) -> Input {
    Input::Press {
        at,
        button: Button::Left,
        modifiers: Modifiers::default(),
        time: Instant::now(),
    }
}

// Criterion 4.
#[test]
fn a_name_never_leaves_the_folder() {
    let folder = TestFolder::new();
    let (mut host, params) = playing();
    let mut screen = folder.open(&params);
    let outside = folder.0.join("asd.4op/outside.4op");
    save_as(&mut screen, "bell");
    fs::write(&outside, sound(0.75)).unwrap();
    for name in [
        "../outside",
        "..",
        ".hidden",
        "a/b",
        r"..\outside",
        "C:bell",
        "nul",
        "com1.x",
    ] {
        screen.click(NAME);
        save_as(&mut screen, name);
        assert_eq!(folder.files(), ["bell.4op"], "{name}");
        assert_eq!(name_in(&host.save()).unwrap(), "bell", "{name}");
    }
    let absolute = folder.0.join("absolute");
    let presets = folder.presets();
    for name in ["../outside", absolute.to_str().unwrap(), "a\0b", ""] {
        assert!(presets.load(name).is_err());
        let refused = Err(PresetProblem::BadName);
        assert_eq!(presets.save(name, b"", true), refused);
        assert_eq!(presets.delete(name), Err(PresetProblem::NotDeleted));
    }
    assert_eq!(fs::read(&outside).unwrap(), sound(0.75));
    assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 1);
    assert_eq!(fs::read_dir(folder.0.join("asd.4op")).unwrap().count(), 2);
}

#[test]
fn broken_huge_and_foreign_files_are_skipped_and_left_alone() {
    let folder = TestFolder::new();
    let good = sound(0.75);
    let mut huge = good.clone();
    huge.resize(64 * 1024 + 1, 0);
    let mut newer = good.clone();
    newer[4] = 2;
    let mut endless = good.clone();
    endless[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
    let foreign: [(&str, &[u8]); 10] = [
        ("empty.4op", b""),
        ("text.4op", b"not a sound"),
        ("half.4op", &good[..good.len() / 2]),
        ("huge.4op", &huge),
        ("newer.4op", &newer),
        ("endless.4op", &endless),
        ("other.txt", &good),
        ("capitals.4OP", &good),
        (".4op", &good),
        ("half.4op.1-2.new", &good),
    ];
    for (file, content) in foreign {
        folder.write(file, content);
    }
    fs::create_dir(folder.path().join("folder.4op")).unwrap();
    let before = folder.files();

    let (mut host, params) = playing();
    let mut screen = folder.open(&params);
    screen.click(NEXT);
    screen.click(PREVIOUS);
    screen.click(NAME);
    screen.click(ALL_PRESETS);
    screen.click(FIRST);
    assert!(host.block(&EventBuffer::new()).1.is_empty(), "none loads");
    assert_eq!(name_in(&host.save()), None);
    // They are not on the sheet, but still not to be written over.
    screen.click(NAME);
    for name in ["huge", "folder"] {
        save_as(&mut screen, name);
        screen.click(SAVE);
        screen.click(NAME);
    }
    assert_eq!(folder.files(), before);
    for (file, content) in foreign {
        assert_eq!(folder.read(file), content, "{file}");
    }
}

#[test]
fn numbers_out_of_range_are_brought_into_it() {
    let folder = TestFolder::new();
    let mut odd = b"OPAL\x01\0\0\0".to_vec();
    odd.extend((PARAMS.len() as u32).to_le_bytes());
    let values = [f32::NAN, f32::INFINITY, -1e30, 1e30, -0.0];
    for (def, value) in PARAMS.iter().zip(values.into_iter().cycle()) {
        odd.extend((def.id as u32).to_le_bytes());
        odd.extend(value.to_le_bytes());
    }
    folder.write("odd.4op", odd);
    let (mut host, params) = playing();
    folder.open(&params).click(NEXT);
    for def in PARAMS {
        let range = f64::from(def.min as f32)..=f64::from(def.max as f32);
        assert!(range.contains(&params.get(def.id)), "{}", def.name);
    }
    let (sound, _) = host.block(&EventBuffer::new());
    assert!(sound.iter().all(|sample| sample.is_finite()));
}

/// What a screen shows on which the presets are in this state.
fn picture_with(params: &Params, open: impl FnOnce(&mut Controls)) -> Vec<u32> {
    let mut controls = untouched();
    open(&mut controls);
    picture_of(params, &controls)
}

#[test]
fn a_failed_write_is_shown_and_keeps_the_old_preset() {
    let folder = TestFolder::new();
    // A file where the folder should be.
    fs::write(folder.0.join("asd.4op"), "occupied").unwrap();
    let (mut host, params) = playing();
    let mut screen = folder.open(&params);
    save_as(&mut screen, "bell");
    screen.update();
    let before = screen.pixels.clone();
    // The message goes away with the next press.
    screen.click(FIELD);
    assert!(screen.update());
    assert!(screen.pixels != before);
    assert_eq!(name_in(&host.save()), None);
    assert_eq!(fs::read(folder.0.join("asd.4op")).unwrap(), b"occupied");
}

#[cfg(unix)]
#[test]
fn a_preset_that_cannot_be_replaced_or_deleted_stays() {
    use std::os::unix::fs::PermissionsExt;
    let folder = TestFolder::new();
    folder.write("bell.4op", sound(0.75));
    let set_mode = |mode| fs::set_permissions(folder.path(), PermissionsExt::from_mode(mode));
    set_mode(0o500).unwrap();
    if fs::write(folder.path().join("probe"), "").is_ok() {
        return; // The tests run as root, who may write anywhere.
    }
    let presets = folder.presets();
    let saved = presets.save("bell", b"new", true);
    let deleted = presets.delete("bell");
    let (_host, params) = playing();
    let mut screen = folder.open(&params);
    screen.click(NEXT);
    params.edit(LEVEL, 0.5);
    screen.click(STRIP_SAVE);
    screen.click(SAVE);
    screen.click(DELETE);
    screen.click(DELETE);
    let left = folder.files();
    set_mode(0o700).unwrap();
    assert_eq!(saved, Err(PresetProblem::NotSaved));
    assert_eq!(deleted, Err(PresetProblem::NotDeleted));
    assert_eq!(left, ["bell.4op"], "and no half-written file");
    assert_eq!(folder.read("bell.4op"), sound(0.75));
}

#[cfg(unix)]
#[test]
fn a_link_is_replaced_or_deleted_instead_of_what_it_leads_to() {
    let folder = TestFolder::new();
    folder.write("other.txt", sound(0.75));
    let link = folder.path().join("bell.4op");
    let target = folder.path().join("other.txt");
    let presets = folder.presets();
    for act in [
        |presets: &PresetFolder| presets.save("bell", b"new", true),
        |presets: &PresetFolder| presets.delete("bell"),
    ] {
        let _ = fs::remove_file(&link);
        std::os::unix::fs::symlink(&target, &link).unwrap();
        assert_eq!(presets.names(), ["bell"]);
        assert_eq!(act(&presets), Ok(()));
        assert_eq!(folder.read("other.txt"), sound(0.75));
    }
    // One that leads nowhere is no preset, but its name is taken.
    std::os::unix::fs::symlink(folder.path().join("nowhere"), &link).unwrap();
    assert!(presets.names().is_empty());
    let taken = Err(PresetProblem::NameTaken);
    assert_eq!(presets.save("bell", b"new", false), taken);
}

#[test]
fn without_a_folder_there_is_nothing_to_save_to() {
    let (mut host, params) = playing();
    let mut screen = TestScreen::new(&params, SettingsFile::none(), FULL);
    params.edit(LEVEL, 0.75);
    screen.click(STRIP_SAVE);
    assert!(!screen.live.is_typing(), "it is not offered");
    screen.click(NEXT);
    assert!(!screen.key(Key::Text("bell".to_string())));
    screen.click(SAVE);
    assert_eq!(name_in(&host.save()), None);
    let of_none = PresetFolder::none();
    let refused = Err(PresetProblem::NotSaved);
    assert_eq!(of_none.save("bell", b"", true), refused);
}

// Criterion 5.
#[test]
fn the_host_hears_of_every_value_a_preset_changes() {
    let folder = TestFolder::new();
    let everything = Params::default();
    move_everything(&everything);
    // Two stay as they are.
    for id in [LEVEL, ALGORITHM] {
        everything.set(id, param(id).default);
    }
    folder.write("bell.4op", everything.save());
    let (mut host, params) = playing();
    let mut screen = folder.open(&params);
    screen.click(NEXT);
    let changed = PARAMS
        .iter()
        .filter(|def| ![LEVEL, ALGORITHM].contains(&def.id));
    // Together, so that it is one change for the host.
    let begins = changed.clone().map(|def| Sent::Begin(def.id));
    let values = changed.clone();
    let values = values.map(|def| Sent::Value(def.id, everything.get(def.id)));
    let ends = changed.map(|def| Sent::End(def.id));
    let expected: Vec<Sent> = begins.chain(values).chain(ends).collect();
    assert_eq!(host.block(&EventBuffer::new()).1, expected);
    assert!(host.block(&EventBuffer::new()).1.is_empty(), "only once");

    // The same preset again changes nothing.
    screen.click(NEXT);
    assert!(host.block(&EventBuffer::new()).1.is_empty());
    // Saving is no change of the sound.
    save_as(&mut screen, "fog");
    assert!(host.block(&EventBuffer::new()).1.is_empty());
}

// Criterion 6.
#[test]
fn the_project_comes_back_with_the_name_of_the_preset() {
    let folder = TestFolder::new();
    folder.write("καμπάνα.4op", sound(0.75));
    let (mut host, params) = playing();
    folder.open(&params).click(NEXT);
    let project = host.save();
    assert_eq!(name_in(&project).as_deref(), Some("καμπάνα"));
    // The sound and the selection are where older versions look for them.
    let start = [&params.save()[..], b"VIEW\x02\0\0\0\0\0"].concat();
    assert_eq!(project[..start.len()], start);

    let (mut host, params) = playing();
    let mut screen = folder.open(&params);
    host.load(&project);
    assert_eq!(host.save(), project);
    screen.update();
    let saved = |params: &Params| {
        let values = PARAMS.iter().map(|def| (def.id, params.get(def.id)));
        asd4op_ui::SavedSound::Values {
            values: values.collect(),
            drawn: Box::new(std::array::from_fn(|x| params.drawn_waves().levels(x))),
            phases: Box::new(std::array::from_fn(|x| params.drawn_waves().phases(x))),
        }
    };
    let name = Some("καμπάνα".to_string());
    let loaded = saved(&params);
    let expected = picture_with(&params, |c| c.set_preset(name.clone(), loaded.clone()));
    assert_same_picture(&screen.pixels, &expected);
    assert_same_picture(&folder.open(&params).pixels, &expected);

    // The sound differs from the preset, in the project as in the window.
    params.edit(LEVEL, 0.5);
    let project = host.save();
    let (mut host, params) = playing();
    host.load(&project);
    let changed = picture_with(&params, |c| c.set_preset(name.clone(), loaded));
    assert_same_picture(&folder.open(&params).pixels, &changed);

    // On a computer without the preset the name is there all the same, and so is "save".
    let elsewhere = TestFolder::new();
    let lost = picture_with(&params, |c| c.set_preset(name, asd4op_ui::SavedSound::Lost));
    assert_same_picture(&elsewhere.open(&params).pixels, &lost);
}

#[test]
fn a_project_without_a_preset_takes_the_name_away() {
    let folder = TestFolder::new();
    folder.write("bell.4op", sound(0.75));
    let old = include_bytes!("../fixtures/prototype-moved.state");
    let (mut host, params) = playing();
    let without = host.save();
    let mut screen = folder.open(&params);
    for project in [&without[..], old] {
        screen.click(NEXT);
        assert_eq!(name_in(&host.save()).as_deref(), Some("bell"));
        host.load(project);
        assert_eq!(name_in(&host.save()), None);
        screen.update();
    }
}

#[test]
fn a_name_in_a_project_that_no_preset_can_have_is_none() {
    let (mut host, _params) = playing();
    let project = host.save();
    let part = |name: &[u8]| [b"PRES", &(name.len() as u32).to_le_bytes()[..], name].concat();
    let long = [b'a'; 300];
    for bad in [
        part(b""),
        part(b"../bell"),
        part(b"/etc/passwd"),
        part(b"a\0b"),
        part(b"\xFF\xFE"),
        part(&long),
        b"PRES\x05\0\0\0bell".to_vec(),
        b"PRES".to_vec(),
    ] {
        host.load(&[&project[..], &part(b"bell")].concat());
        assert_eq!(name_in(&host.save()).as_deref(), Some("bell"));
        host.load(&[&project[..], &bad].concat());
        assert_eq!(host.save(), project, "{bad:?}");
    }
}

// Criterion 7.
#[test]
fn a_preset_sounds_the_same_as_the_values_it_sets() {
    let folder = TestFolder::new();
    let mut other = Params::default();
    for (id, value) in [(LEVEL, 0.9), (OP_BASE[0], 3.0), (ALGORITHM, 9.0)] {
        other.set(id, value);
    }
    folder.write("bell.4op", other.save());
    let play = |host: &mut Host, load: &mut dyn FnMut()| {
        let mut sound = Vec::new();
        for block in 0..400 {
            let mut events = EventBuffer::new();
            if block == 0 {
                let note = Pckn::new(0u16, 0u16, 60u16, 0u32);
                events.push(&NoteOnEvent::new(0, note, 0.8));
            }
            if block == 200 {
                load();
            }
            sound.push(host.block(&events).0);
        }
        sound
    };
    let (mut host, params) = playing();
    let mut screen = folder.open(&params);
    let loaded = play(&mut host, &mut || screen.click(NEXT));
    let (mut host, params) = playing();
    let set = play(&mut host, &mut || {
        for def in PARAMS {
            params.set(def.id, other.get(def.id));
        }
    });
    assert!(loaded == set);
    let (mut host, _params) = playing();
    let untouched = play(&mut host, &mut || ());
    assert!(loaded[..200] == untouched[..200]);
    assert!(loaded[200..] != untouched[200..], "another sound");
    let is_heard = |block: &Vec<f32>| block.iter().any(|sample| sample.abs() > 0.01);
    assert!(loaded[200..].iter().all(is_heard), "the note goes on");

    // A preset with the sound that is there already is not heard at all.
    other = Params::default();
    folder.write("bell.4op", other.save());
    let (mut host, params) = playing();
    let mut screen = folder.open(&params);
    assert!(play(&mut host, &mut || screen.click(NEXT)) == untouched);
}

/// Run by hand:
/// `cargo test --release -p asd4op-clap --test screen -- --ignored --nocapture preset_times`.
/// The targets are 100 ms for the sheet and 50 ms for a preset, with 500 of them.
#[test]
#[ignore = "measures, checks nothing"]
fn preset_times() {
    let folder = TestFolder::new();
    for number in 0..500 {
        folder.write(
            &format!("preset {number:03}.4op"),
            sound(0.001 * f64::from(number)),
        );
    }
    let (_host, params) = playing();
    let mut screen = folder.open(&params);
    let mut measure = |what: &str, place: Point, undo: Option<Point>| {
        let mut times: Vec<Duration> = (0..200)
            .map(|_| {
                let start = Instant::now();
                screen.click(place);
                screen.update();
                let time = start.elapsed();
                if let Some(undo) = undo {
                    screen.click(undo);
                    screen.update();
                }
                time
            })
            .collect();
        times.sort();
        let [median, worst] = [times[100], times[199]].map(|time| time.as_secs_f64() * 1000.0);
        println!("{what}: median {median:.2} ms, worst {worst:.2} ms, with the picture");
    };
    measure("a preset loads", NEXT, None);
    measure("the sheet opens", NAME, Some(NAME));
}
