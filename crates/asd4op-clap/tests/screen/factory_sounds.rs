//! Factory sounds: listed, loaded and left alone beside the user's own presets.

use crate::presets::*;
use crate::rig::*;
use asd4op_clap::factory_sounds::{FACTORY_SOUNDS, FactorySound};
use asd4op_clap::params::{PARAMS, Params};
use asd4op_clap::preset_folder::PresetFolder;
use asd4op_clap::preset_library::PresetLibrary;
use asd4op_clap::settings::SettingsFile;
use asd4op_ui::{Button, Controls, Input, Key, Modifiers, PRESET_KINDS, Point, PresetProblem};
use std::fs;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn open(params: &Arc<Params>, library: PresetLibrary) -> TestScreen {
    TestScreen::with_presets(params, SettingsFile::none(), library, FULL)
}

/// Factory sounds with these names and levels of B, instead of the real ones, which may change.
fn factory(sounds: &[(&str, f64)]) -> &'static [FactorySound] {
    let sounds = sounds.iter().map(|(name, level)| FactorySound {
        name: name.to_string().leak(),
        content: sound(*level).leak(),
    });
    sounds.collect::<Vec<_>>().leak()
}

/// What a screen without a preset shows once the user has opened all presets, with this answer.
fn picture_of_all_presets(params: &Params, answer: impl FnOnce(&mut Controls)) -> Vec<u32> {
    let mut controls = untouched();
    let saved = asd4op_ui::SavedSound::Values {
        values: PARAMS.iter().map(|d| (d.id, params.get(d.id))).collect(),
        drawn: Box::new(std::array::from_fn(|x| params.drawn_waves().levels(x))),
        phases: Box::new(std::array::from_fn(|x| params.drawn_waves().phases(x))),
    };
    controls.set_preset(None, saved);
    let press = |at| Input::Press {
        at,
        button: Button::Left,
        modifiers: Modifiers::default(),
        time: Instant::now(),
    };
    controls.handle(press(NAME), &|id| params.get(id));
    answer(&mut controls);
    controls.handle(press(ALL_PRESETS), &|id| params.get(id));
    picture_of(params, &controls)
}

fn names(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| name.to_string()).collect()
}

/// Whether a project remembers this preset, which is what it ends with.
fn is_of(project: &[u8], preset: &str) -> bool {
    let length = (preset.len() as u32).to_le_bytes();
    project.ends_with(&[b"PRES", &length[..], preset.as_bytes()].concat())
}

// Criterion 1.
#[test]
fn a_new_user_finds_and_loads_every_factory_sound() {
    assert!(!FACTORY_SOUNDS.is_empty());
    let folder = TestFolder::new();
    let library = || PresetLibrary::new(folder.presets(), FACTORY_SOUNDS);
    let (mut host, params) = playing();
    let start = host.save();
    let mut screen = open(&params, library());
    assert_eq!(host.save(), start, "the default sound stays as it is");

    // All are on the sheet.
    screen.click(NAME);
    screen.click(ALL_PRESETS);
    screen.update();
    let mut all: Vec<String> = FACTORY_SOUNDS.iter().map(|s| s.name.to_string()).collect();
    all.sort_by_key(|name| name.to_lowercase());
    let expected = picture_of_all_presets(&params, |controls| {
        controls.list_presets(all.clone());
        controls.set_factory_presets(all.clone());
    });
    assert_same_picture(&screen.pixels, &expected);
    screen.click(NAME);

    // The arrows go through them, and the search finds each.
    for name in &all {
        screen.click(NEXT);
        assert!(is_of(&host.save(), name), "{name}");
    }
    for name in &all {
        let factory = FACTORY_SOUNDS.iter().find(|sound| sound.name == name);
        let expected = Params::default();
        expected.load(factory.unwrap().content).unwrap();
        screen.click(NAME);
        screen.click(SEARCH);
        screen.key(Key::Text(name.clone()));
        screen.key(Key::Enter);
        assert!(is_of(&host.save(), name), "{name}");
        assert!(params.save() == expected.save(), "{name}");
    }
    assert!(!folder.path().exists(), "nothing is written for the user");
}

#[test]
fn they_stand_among_the_users_own_in_the_order_of_the_names() {
    let folder = TestFolder::new();
    for name in ["Bell", "organ"] {
        folder.write(&format!("{name}.4op"), sound(0.75));
    }
    let bank = factory(&[("pad", 0.3), ("anvil", 0.1), ("choir", 0.2)]);
    let (mut host, params) = playing();
    let mut screen = open(&params, PresetLibrary::new(folder.presets(), bank));
    screen.click(NAME);
    screen.click(ALL_PRESETS);
    screen.update();
    let expected = picture_of_all_presets(&params, |controls| {
        controls.list_presets(names(&["anvil", "Bell", "choir", "organ", "pad"]));
        controls.set_factory_presets(names(&["anvil", "choir", "pad"]));
    });
    assert_same_picture(&screen.pixels, &expected);

    let mut order = Vec::new();
    for arrow in [NEXT, NEXT, NEXT, NEXT, NEXT, NEXT, PREVIOUS, PREVIOUS] {
        screen.click(arrow);
        order.push(name_in(&host.save()).unwrap());
    }
    let expected = [
        "anvil", "Bell", "choir", "organ", "pad", "anvil", "pad", "organ",
    ];
    assert_eq!(order, expected);
}

// Criterion 2.
#[test]
fn a_factory_sound_is_neither_saved_over_nor_deleted() {
    let folder = TestFolder::new();
    let library = PresetLibrary::new(folder.presets(), factory(&[("kick", 0.2)]));
    let (mut host, params) = playing();
    let mut screen = open(&params, library.clone());
    screen.click(NEXT);
    params.edit(LEVEL, 0.75);
    for name in ["kick", "KICK"] {
        save_as(&mut screen, name);
        screen.click(SAVE);
        screen.key(Key::Enter);
        assert!(screen.live.is_typing(), "another name can be typed at once");
        screen.click(DELETE);
        screen.click(DELETE);
        screen.key(Key::Escape);
    }
    assert!(folder.files().is_empty());
    assert_eq!(name_in(&host.save()).as_deref(), Some("kick"));

    // Whatever asks for it.
    for replace in [false, true] {
        let refused = Err(PresetProblem::FactoryName);
        assert_eq!(library.save("Kick", b"new", replace), refused);
    }
    assert_eq!(library.delete("kick"), Err(PresetProblem::NotDeleted));
    assert!(folder.files().is_empty());

    save_as(&mut screen, "kick 2");
    assert_eq!(folder.files(), ["kick 2.4op"]);
    assert_eq!(folder.read("kick 2.4op"), params.save());
}

#[test]
fn a_preset_of_the_user_wins_over_a_factory_sound_with_its_name() {
    for own in ["kick", "Kick"] {
        let folder = TestFolder::new();
        folder.write(&format!("{own}.4op"), sound(0.75));
        let before = snapshot(&folder);
        let bank = factory(&[("kick", 0.2), ("pad", 0.3)]);
        let library = || PresetLibrary::new(folder.presets(), bank);
        let (mut host, params) = playing();
        let mut screen = open(&params, library());
        screen.click(NAME);
        screen.click(ALL_PRESETS);
        screen.update();
        let expected = picture_of_all_presets(&params, |controls| {
            controls.list_presets(names(&[own, "pad"]));
            controls.set_factory_presets(names(&["pad"]));
        });
        assert_same_picture(&screen.pixels, &expected);
        screen.click(FIRST);
        assert_eq!(params.get(LEVEL), 0.75);
        for expected in ["pad", own, "pad"] {
            screen.click(NEXT);
            assert_eq!(name_in(&host.save()).as_deref(), Some(expected));
        }
        assert!(snapshot(&folder) == before, "byte for byte");

        // It is theirs to change and to delete, and then the factory sound is there again.
        screen.click(PREVIOUS);
        params.edit(LEVEL, 0.5);
        screen.click(STRIP_SAVE);
        screen.click(SAVE);
        assert_eq!(folder.files(), [format!("{own}.4op")]);
        assert_eq!(folder.read(&format!("{own}.4op")), params.save());
        screen.click(STRIP_SAVE);
        screen.click(DELETE);
        screen.click(DELETE);
        assert!(folder.files().is_empty());
        screen.key(Key::Escape);
        screen.click(NEXT);
        assert_eq!(name_in(&host.save()).as_deref(), Some("kick"));
        assert_eq!(params.get(LEVEL), f64::from(0.2f32));
    }
}

/// A tile of the overview for a user who has presets: "all" first, then "mine" and the kinds.
fn tile(index: usize) -> Point {
    let (column, row) = ((index % 5) as f64, (index / 5) as f64);
    Point::new(284.0 + 130.4 * (column + 0.5), 110.0 + 50.5 * (row + 0.5))
}

/// The title of a category, which goes back to the overview.
const BACK: Point = Point::new(330.0, 83.0);

#[test]
fn going_through_the_categories_changes_no_file_and_no_sound() {
    let folder = TestFolder::new();
    for name in ["bass dirty", "fog", "kick firm"] {
        folder.write(&format!("{name}.4op"), sound(0.75));
    }
    let before = snapshot(&folder);
    let library = PresetLibrary::new(folder.presets(), FACTORY_SOUNDS);
    let (mut host, params) = playing();
    let mut screen = open(&params, library);
    params.edit(LEVEL, 0.5);
    let project = host.save();
    screen.click(NAME);
    screen.update();
    let overview = screen.pixels.clone();
    for index in 0..2 + PRESET_KINDS.len() {
        screen.click(tile(index));
        screen.update();
        assert!(screen.pixels != overview, "{index} opens");
        for key in [Key::Backspace, Key::Delete, Key::Tab, Key::Enter] {
            assert!(!screen.key(key), "for the host");
        }
        screen.click(BACK);
        screen.update();
        assert_same_picture(&screen.pixels, &overview);
        assert!(snapshot(&folder) == before, "{index}");
        assert!(host.save() == project, "{index}");
    }
}

#[test]
fn mine_shows_the_presets_of_the_user_until_the_last_is_deleted() {
    let folder = TestFolder::new();
    folder.write("kick.4op", sound(0.75));
    let bank = factory(&[("bass", 0.1), ("kick", 0.2)]);
    let (mut host, params) = playing();
    let mut screen = open(&params, PresetLibrary::new(folder.presets(), bank));
    screen.click(NAME);
    screen.click(tile(1));
    screen.click(FIRST_FOUND);
    assert_eq!(name_in(&host.save()).as_deref(), Some("kick"));
    assert_eq!(params.get(LEVEL), 0.75, "not the factory sound");

    save_as(&mut screen, "fog");
    screen.click(NAME);
    for name in ["fog", "kick"] {
        screen.click(FIRST_FOUND);
        assert_eq!(name_in(&host.save()).as_deref(), Some(name));
        screen.click(NAME);
        screen.click(STRIP_SAVE);
        screen.click(DELETE);
        screen.click(DELETE);
        screen.key(Key::Escape);
    }
    assert!(folder.files().is_empty());

    // It is the overview again, where the kinds have moved up to where "mine" was.
    screen.click(tile(1));
    screen.click(FIRST_FOUND);
    assert_eq!(name_in(&host.save()).as_deref(), Some("bass"));
}

#[test]
fn a_broken_file_does_not_hide_the_factory_sound_and_is_left_alone() {
    for own in ["kick", "Kick"] {
        let folder = TestFolder::new();
        folder.write(&format!("{own}.4op"), "OPAL");
        let library = PresetLibrary::new(folder.presets(), factory(&[("kick", 0.2)]));
        let (mut host, params) = playing();
        let mut screen = open(&params, library);
        screen.click(NEXT);
        assert_eq!(name_in(&host.save()).as_deref(), Some("kick"));
        assert_eq!(params.get(LEVEL), f64::from(0.2f32));
        save_as(&mut screen, "kick");
        screen.click(SAVE);
        screen.click(DELETE);
        screen.click(DELETE);
        assert_eq!(folder.files(), [format!("{own}.4op")]);
        assert_eq!(folder.read(&format!("{own}.4op")), b"OPAL");
    }
}

#[test]
fn a_project_keeps_the_sound_when_the_factory_sound_changes() {
    let (mut host, params) = playing();
    let old = PresetLibrary::new(PresetFolder::none(), factory(&[("kick", 0.2)]));
    open(&params, old).click(NEXT);
    let project = host.save();

    let (mut host, params) = playing();
    let new = PresetLibrary::new(PresetFolder::none(), factory(&[("kick", 0.9)]));
    let mut screen = open(&params, new);
    host.load(&project);
    screen.update();
    assert_eq!(params.get(LEVEL), f64::from(0.2f32));
    assert_eq!(host.save(), project);
}

#[test]
fn they_load_where_no_preset_can_be_kept() {
    let (_host, params) = playing();
    let bank = factory(&[("kick", 0.2)]);
    let mut screen = open(&params, PresetLibrary::new(PresetFolder::none(), bank));
    screen.click(NEXT);
    assert_eq!(params.get(LEVEL), f64::from(0.2f32));
    screen.click(STRIP_SAVE);
    assert!(!screen.live.is_typing(), "saving is still not offered");
}

#[test]
fn a_large_bank_beside_many_presets_stays_quick() {
    let folder = TestFolder::new();
    for number in 0..200 {
        folder.write(&format!("own {number:03}.4op"), sound(0.75));
    }
    let bank: Vec<String> = (0..70)
        .map(|number| format!("factory {number:02}"))
        .collect();
    let bank: Vec<(&str, f64)> = bank.iter().map(|name| (name.as_str(), 0.2)).collect();
    let library = PresetLibrary::new(folder.presets(), factory(&bank));
    let (_host, params) = playing();
    let mut screen = open(&params, library);
    let mut median = |act: &mut dyn FnMut(&mut TestScreen)| {
        let mut times: Vec<Duration> = (0..9)
            .map(|_| {
                let start = Instant::now();
                act(&mut screen);
                screen.update();
                start.elapsed()
            })
            .collect();
        times.sort();
        times[4]
    };
    // The user notices what takes longer. The median, because the machine may be busy.
    let limit = Duration::from_millis(100);
    let arrow = median(&mut |screen| screen.click(PREVIOUS));
    let sheet = median(&mut |screen| screen.click(NAME));
    assert!(arrow < limit && sheet < limit, "{arrow:?}, {sheet:?}");
    println!("an arrow takes {arrow:?}, the sheet {sheet:?}");
}

#[test]
fn only_files_of_the_user_are_ever_touched() {
    let folder = TestFolder::new();
    let library = PresetLibrary::new(folder.presets(), factory(&[("kick", 0.2)]));
    folder.write("kick.4op", sound(0.75));
    fs::write(folder.path().join("notes.txt"), "mine").unwrap();
    assert_eq!(
        library.save("kick", b"new", false),
        Err(PresetProblem::NameTaken)
    );
    assert_eq!(library.delete("kick"), Ok(()));
    assert_eq!(folder.files(), ["notes.txt"]);
}
