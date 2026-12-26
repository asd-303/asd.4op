//! Trying presets loses nothing: "back to my changes" brings back the sound that one replaced, and
//! "new sound" is a click away.

use crate::presets::*;
use crate::rig::*;
use asd4op_clap::params::{GAIN, OP_WAVE_BASE, PARAMS, Params, param};
use asd4op_engine::wave::{sine_levels, starting_levels};
use asd4op_engine::{NUM_OPS, OP_A, OP_D, Shape};
use asd4op_ui::{Key, Point, SavedSound, Vec2};
use clack_host::prelude::*;
use std::sync::Arc;

const WAY_BACK: Point = Point::new(640.0, 30.0);
/// The first tile of all presets, and the one after it.
const NEW_SOUND: Point = Point::new(365.0, 143.0);
const FIRST_PRESET: Point = Point::new(528.0, 143.0);
const MAIN: Point = Point::new(202.0, 522.0);
const WAVE_TAB: Point = Point::new(424.0, 80.0);
/// On the bars of a drawn wave, half as high as the first one stands.
const FIRST_BAR: Point = Point::new(312.0, 194.0);

/// "bell", "fog" and "organ", which differ in B's level, and an asd.4op with a window.
fn with_three_presets() -> (TestFolder, Host, Arc<Params>, TestScreen) {
    let folder = TestFolder::new();
    for (name, level) in [("bell", 0.1), ("fog", 0.2), ("organ", 0.3)] {
        folder.write(&format!("{name}.4op"), sound(level));
    }
    let (host, params) = playing();
    let screen = folder.open(&params);
    (folder, host, params, screen)
}

/// The user moves B's level by dragging its ring.
fn drag_level(screen: &mut TestScreen) {
    screen.press(OPERATOR_B);
    screen.move_to(OPERATOR_B - Vec2::new(0.0, 20.0));
    screen.move_to(OPERATOR_B - Vec2::new(0.0, 40.0));
    screen.release();
}

/// The sound, and the name of the preset it came from.
fn whole(host: &mut Host, params: &Params) -> (Vec<u8>, Option<String>) {
    let project = host.save();
    let name = ["bell", "fog", "organ"].into_iter().find(|name| {
        let length = (name.len() as u32).to_le_bytes();
        project.ends_with(&[b"PRES", &length[..], name.as_bytes()].concat())
    });
    (params.save(), name.map(str::to_string))
}

#[test]
fn it_restores_every_value_the_drawn_waves_the_name_and_the_mark() {
    // Whatever replaces the sound.
    let replace: [fn(&mut TestScreen); 5] = [
        |screen| screen.click(NEXT),
        |screen| screen.click(PREVIOUS),
        |screen| {
            screen.click(NAME);
            screen.click(ALL_PRESETS);
            screen.click(NEW_SOUND);
        },
        // The same preset again, without the changes.
        |screen| {
            screen.click(NAME);
            screen.click(ALL_PRESETS);
            screen.click(FIRST_PRESET);
        },
        |screen| {
            screen.click(NAME);
            screen.click(SEARCH);
            screen.key(Key::Text("organ".to_string()));
            screen.key(Key::Enter);
        },
    ];
    for replace in replace {
        let (_folder, mut host, params, mut screen) = with_three_presets();
        screen.click(NEXT);
        screen.click(MAIN);
        move_everything(&params);
        for (operator, shape) in [Shape::Saw, Shape::Square, Shape::Triangle]
            .into_iter()
            .enumerate()
        {
            let levels = starting_levels(shape);
            params.drawn_waves().set_levels(operator, &levels);
        }
        let mine = whole(&mut host, &params);
        assert_eq!(mine.1.as_deref(), Some("bell"));
        screen.update();
        let picture = screen.pixels.clone();

        replace(&mut screen);
        assert!(whole(&mut host, &params).0 != mine.0);
        let replaced: Vec<f64> = PARAMS.iter().map(|def| params.get(def.id)).collect();
        host.block(&EventBuffer::new());

        screen.click(WAY_BACK);
        assert!(whole(&mut host, &params) == mine);
        screen.update();
        assert_same_picture(&screen.pixels, &picture);

        // The host hears each value that changes once, all at the same time and as one group.
        let changed: Vec<usize> = PARAMS
            .iter()
            .zip(replaced)
            .filter(|(def, replaced)| params.get(def.id) != *replaced)
            .map(|(def, _)| def.id)
            .collect();
        let begins = changed.iter().map(|id| Sent::Begin(*id));
        let values = changed.iter().map(|id| Sent::Value(*id, params.get(*id)));
        let ends = changed.iter().map(|id| Sent::End(*id));
        let expected: Vec<Sent> = begins.chain(values).chain(ends).collect();
        assert_eq!(host.block(&EventBuffer::new()).1, expected);

        // It has gone back, so there is nothing more to go back to.
        screen.click(WAY_BACK);
        assert!(whole(&mut host, &params) == mine);
        assert!(host.block(&EventBuffer::new()).1.is_empty());
    }
}

#[test]
fn a_drawn_wave_alone_is_a_change_too() {
    let (_folder, _host, params, mut screen) = with_three_presets();
    screen.click(NEXT);
    let square = starting_levels(Shape::Square);
    params.drawn_waves().set_levels(OP_D, &square);
    screen.click(NEXT);
    assert_eq!(params.drawn_waves().levels(OP_D), sine_levels());
    screen.click(WAY_BACK);
    assert_eq!(params.drawn_waves().levels(OP_D), square);
}

#[test]
fn it_is_offered_only_for_changes() {
    let (_folder, mut host, params, mut screen) = with_three_presets();
    for _ in 0..3 {
        screen.click(NEXT);
        screen.update();
        let shown = screen.pixels.clone();
        let before = whole(&mut host, &params);
        screen.click(WAY_BACK);
        assert!(whole(&mut host, &params) == before);
        assert!(!screen.update());
        assert_same_picture(&screen.pixels, &shown);
    }
}

#[test]
fn trying_many_presets_keeps_it_until_the_next_edit() {
    let (_folder, mut host, params, mut screen) = with_three_presets();
    screen.click(NEXT);
    drag_level(&mut screen);
    let first = whole(&mut host, &params);
    assert_ne!(params.get(LEVEL), f64::from(0.1f32));
    screen.click(NAME);
    screen.click(ALL_PRESETS);
    screen.click(NAME);
    for _ in 0..3 {
        let picks = [
            (FIRST_PRESET + Vec2::new(163.0, 0.0), Some("fog")),
            (NEW_SOUND, None),
        ];
        for (tile, expected) in picks {
            screen.click(NAME);
            screen.click(tile);
            assert_eq!(whole(&mut host, &params).1.as_deref(), expected);
        }
        screen.click(NEXT);
    }
    screen.click(WAY_BACK);
    assert!(whole(&mut host, &params) == first);

    // An edit of what replaced it: that is what there is to go back to from now on.
    screen.click(NEXT);
    drag_level(&mut screen);
    let second = whole(&mut host, &params);
    screen.click(WAY_BACK);
    assert!(whole(&mut host, &params) == second, "it is not offered");
    screen.click(NEXT);
    screen.click(WAY_BACK);
    assert!(whole(&mut host, &params) == second);
}

#[test]
fn only_an_edit_takes_it_away() {
    let (_folder, mut host, params, mut screen) = with_three_presets();
    screen.click(NEXT);
    drag_level(&mut screen);
    let mine = whole(&mut host, &params);
    screen.click(NEXT);
    // Looking around, and an operator that is only selected.
    for place in [
        MAIN,
        OPERATOR_A,
        NAME,
        NAME,
        ALGORITHM_NAME,
        ALGORITHM_NAME,
        OPERATOR_A,
    ] {
        screen.click(place);
    }
    screen.click(WAY_BACK);
    assert!(whole(&mut host, &params) == mine);

    // A level drawn for a wave is an edit, though no parameter holds it.
    screen.click(NEXT);
    params.set(OP_WAVE_BASE[OP_A], Shape::Drawn.number().into());
    screen.click(WAVE_TAB);
    screen.click(FIRST_BAR);
    assert!(params.drawn_waves().levels(OP_A) != sine_levels());
    let edited = whole(&mut host, &params);
    screen.click(WAY_BACK);
    assert!(whole(&mut host, &params) == edited);
}

/// Hosts load an earlier project to undo, too: then all of the sound is as the host has it.
#[test]
fn a_loaded_project_takes_it_away() {
    let (_folder, mut host, _params, mut screen) = with_three_presets();
    screen.click(NEXT);
    drag_level(&mut screen);
    let project = host.save();
    screen.click(NEXT);
    let other = host.save();
    for loaded in [&other, &project] {
        host.load(loaded);
        screen.update();
        screen.click(WAY_BACK);
        assert!(host.save() == *loaded);
    }
    // Also if the project comes in just before the click, unseen by the window.
    screen.click(NEXT);
    host.load(&other);
    screen.click(WAY_BACK);
    assert!(host.save() == other);
}

/// Automation, or a host that undoes value by value. Neither knows the name or the drawn waves.
#[test]
fn values_from_the_host_leave_it_and_are_replaced_with_the_rest() {
    let (_folder, mut host, params, mut screen) = with_three_presets();
    screen.click(NEXT);
    drag_level(&mut screen);
    let mine = whole(&mut host, &params);
    host.block(&EventBuffer::new());
    screen.click(NEXT);
    host.block(&EventBuffer::new());
    host.block(&automation(GAIN, -30.0));
    // Moved by the host, the preset is no change of the user that could take the place of theirs.
    screen.click(NEXT);
    host.block(&EventBuffer::new());
    host.block(&automation(GAIN, -20.0));
    screen.update();
    screen.click(WAY_BACK);
    assert!(whole(&mut host, &params) == mine);
}

#[test]
fn it_is_still_there_when_the_window_opens_again() {
    let (folder, mut host, params, mut screen) = with_three_presets();
    screen.click(NEXT);
    drag_level(&mut screen);
    let mine = whole(&mut host, &params);
    screen.click(NEXT);
    screen.update();
    let shown = screen.pixels.clone();
    drop(screen);
    let mut screen = folder.open(&params);
    assert_same_picture(&screen.pixels, &shown);
    screen.click(WAY_BACK);
    assert!(whole(&mut host, &params) == mine);
}

#[test]
fn a_sound_without_a_preset_comes_back_too() {
    let (folder, mut host, params, mut screen) = with_three_presets();
    drag_level(&mut screen);
    let mine = whole(&mut host, &params);
    assert_eq!(mine.1, None);
    screen.click(NEXT);
    screen.click(WAY_BACK);
    assert!(whole(&mut host, &params) == mine);

    // And one whose preset was deleted meanwhile keeps its name, as a project would.
    screen.click(NEXT);
    drag_level(&mut screen);
    let mine = whole(&mut host, &params);
    screen.click(NEXT);
    std::fs::remove_file(folder.path().join("bell.4op")).unwrap();
    screen.click(WAY_BACK);
    assert!(whole(&mut host, &params) == mine);
    assert_eq!(mine.1.as_deref(), Some("bell"));
}

#[test]
fn it_is_there_where_nothing_can_be_saved() {
    let (mut host, params) = playing();
    let bank = asd4op_clap::factory_sounds::FACTORY_SOUNDS;
    let library = asd4op_clap::preset_library::PresetLibrary::new(
        asd4op_clap::preset_folder::PresetFolder::none(),
        bank,
    );
    let settings = asd4op_clap::settings::SettingsFile::none();
    let mut screen = TestScreen::with_presets(&params, settings, library, FULL);
    drag_level(&mut screen);
    let mine = host.save();
    screen.click(NEXT);
    screen.click(WAY_BACK);
    assert!(host.save() == mine);
}

#[test]
fn the_new_sound_is_that_of_a_new_asd4op() {
    let (_folder, mut host, params, mut screen) = with_three_presets();
    let new = whole(&mut host, &params);
    screen.click(NEXT);
    move_everything(&params);
    let square = starting_levels(Shape::Square);
    (0..NUM_OPS).for_each(|x| params.drawn_waves().set_levels(x, &square));
    screen.click(NAME);
    screen.click(ALL_PRESETS);
    screen.click(NEW_SOUND);
    assert!(whole(&mut host, &params) == new, "without a name");
    for def in PARAMS {
        let new = f64::from(param(def.id).in_new_sound() as f32);
        assert_eq!(params.get(def.id), new, "{}", def.name);
    }
}

#[test]
fn a_sound_picked_on_the_sheet_closes_it_and_it_opens_again_for_the_next() {
    let (_folder, mut host, params, mut screen) = with_three_presets();
    screen.click(MAIN);
    screen.update();
    let main = screen.pixels.clone();
    screen.click(NAME);
    screen.click(ALL_PRESETS);
    for (column, level) in [(1.0, 0.1), (2.0, 0.2), (3.0, 0.3), (1.0, 0.1)] {
        screen.click(NEW_SOUND + Vec2::new(163.0 * column, 0.0));
        assert_eq!(params.get(LEVEL), f64::from(level as f32));
        assert!(!screen.key(Key::Escape), "for the host: it is closed");
        screen.click(NAME);
    }
    // With a search too, from which the first is loaded with Enter.
    screen.click(SEARCH);
    screen.key(Key::Text("o".to_string()));
    screen.key(Key::Enter);
    assert_eq!(whole(&mut host, &params).1.as_deref(), Some("organ"));
    assert!(!screen.live.is_typing(), "the host can play it");
    screen.click(NAME);
    screen.click(SEARCH);
    screen.key(Key::Text("o".to_string()));
    screen.click(FIRST_PRESET);
    assert_eq!(whole(&mut host, &params).1.as_deref(), Some("fog"));
    assert!(!screen.key(Key::Escape), "for the host");

    screen.click(NAME);
    assert!(screen.key(Key::Escape), "it closes the sheet");
    assert!(!screen.key(Key::Escape), "for the host");
    screen.click(NAME);
    screen.click(NEW_SOUND);
    screen.update();
    assert_same_picture(&screen.pixels, &main);
}

#[test]
fn a_preset_that_cannot_be_loaded_leaves_the_sheet_open_with_the_reason() {
    let (folder, mut host, params, mut screen) = with_three_presets();
    let before = whole(&mut host, &params);
    screen.click(NAME);
    screen.click(ALL_PRESETS);
    // Another window has deleted it.
    std::fs::remove_file(folder.path().join("bell.4op")).unwrap();
    screen.click(FIRST_PRESET);
    assert!(whole(&mut host, &params) == before);
    screen.update();
    let with_reason = screen.pixels.clone();
    // Any press takes the reason away, also one on an empty place.
    screen.click(NEW_SOUND + Vec2::new(0.0, 135.0));
    screen.update();
    assert!(screen.pixels != with_reason);
    assert!(screen.key(Key::Escape), "it was still open");
    assert!(!screen.key(Key::Escape), "for the host");
}

#[test]
fn the_strip_says_so_and_marks_the_changes_again() {
    let (_folder, mut host, params, mut screen) = with_three_presets();
    let bell = |level: f64| {
        let new = PARAMS.iter().map(|d| (d.id, d.in_new_sound()));
        let mut values: Vec<(usize, f64)> = new.collect();
        values[LEVEL].1 = level;
        SavedSound::Values {
            values,
            drawn: Box::new([sine_levels(); NUM_OPS]),
            phases: Box::new([[0.0; 64]; NUM_OPS]),
        }
    };
    screen.click(NEXT);
    params.edit(LEVEL, 0.75);
    screen.click(NEXT);
    screen.update();
    let mut controls = untouched();
    controls.set_preset(Some("fog".to_string()), bell(0.2));
    controls.offer_way_back(true);
    assert_same_picture(&screen.pixels, &picture_of(&params, &controls));

    screen.click(WAY_BACK);
    screen.update();
    controls.set_preset(Some("bell".to_string()), bell(0.1));
    controls.offer_way_back(false);
    assert_same_picture(&screen.pixels, &picture_of(&params, &controls));
    assert_eq!(whole(&mut host, &params).1.as_deref(), Some("bell"));
}
