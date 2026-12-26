//! The categories on the sheet of presets: which presets each shows, and what else a press on one
//! and what comes after it change.

use crate::presets::*;
use crate::save_panel::DELETE;
use crate::user::*;
use asd4op_ui::{Display, Key, PRESET_KINDS, Point, PresetCategory, PresetRequest, preset_kind};

/// The word of a category, whose place depends on whether "mine" is there.
fn word(user: &User, word: &str) -> Point {
    let mine = sheet(user).has_own.then_some("mine");
    let mut words = ["all"].into_iter().chain(mine).chain(PRESET_KINDS);
    let index = words.position(|other| other == word);
    let index = index.unwrap_or_else(|| panic!("{word} is not there"));
    let (column, line) = ((index % 10) as f64, (index / 10) as f64);
    Point::new(314.0 + 61.2 * column, 117.0 + 27.0 * line)
}

fn choose(user: &mut User, category: &str) {
    let at = word(user, category);
    let response = user.click(at);
    assert!(response.used);
    assert_eq!(response.preset, None, "{category} asks for nothing");
    assert_eq!(response.edits, []);
}

/// As the caller answers: all names, and which of them are factory sounds.
fn list(user: &mut User, all: &[&str], factory: &[&str]) {
    user.controls.list_presets(names(all));
    user.controls.set_factory_presets(names(factory));
}

const FACTORY: [&str; 5] = ["bass acid", "bass sub", "keys organ", "kick", "pad glass"];

/// The sheet of the factory sounds and presets of the user, without a current one.
fn user_with(own: &[&str]) -> User {
    let mut user = user_of(None);
    user.click(NAME);
    let mut all = [&FACTORY[..], own].concat();
    all.sort_by_key(|name| name.to_lowercase());
    list(&mut user, &all, &FACTORY);
    user
}

fn chosen(user: &User) -> PresetCategory {
    sheet(user).category
}

#[test]
fn the_kind_is_the_first_word_whatever_the_case() {
    for (name, kind) in [
        ("bass acid", Some("bass")),
        ("Bass Dirty", Some("bass")),
        ("KICK", Some("kick")),
        ("kick", Some("kick")),
        ("  pad  wide", Some("pad")),
        ("strings", Some("strings")),
        ("bassoon", None),
        ("kicks hard", None),
        ("my kick", None),
        ("glass bell", None),
        ("mine", None),
        ("all", None),
        ("", None),
    ] {
        assert_eq!(preset_kind(name), kind, "{name:?}");
    }
}

#[test]
fn a_category_shows_its_presets_in_the_order_of_all() {
    let mut user = user_with(&["BASS big", "bassoon", "fog", "Kick 2"]);
    assert_eq!(chosen(&user), PresetCategory::All);
    let all = sheet(&user).names;
    assert_eq!(all.len(), 9);
    for (category, expected) in [
        ("bass", &["bass acid", "BASS big", "bass sub"][..]),
        ("kick", &["kick", "Kick 2"]),
        ("mine", &["BASS big", "bassoon", "fog", "Kick 2"]),
        ("pad", &["pad glass"]),
    ] {
        choose(&mut user, category);
        let shown = sheet(&user);
        assert_eq!(shown.names, expected, "{category}");
        assert!(!shown.new_sound, "it stands only among all");
        assert_eq!((shown.page, shown.pages), (0, 1));
        for (index, name) in expected.iter().enumerate() {
            assert_eq!(user.click(place(index)).preset, load(name));
        }
        assert_eq!(user.click(place(expected.len())).preset, None);
    }
    choose(&mut user, "all");
    assert!(sheet(&user).new_sound);
    assert_eq!(sheet(&user).names, all, "also those of no kind");
    assert_eq!(user.click(NEW_SOUND).preset, Some(PresetRequest::New));
}

#[test]
fn every_word_chooses_its_category() {
    for own in [&[][..], &["fog"]] {
        let mut user = user_with(own);
        for kind in PRESET_KINDS {
            choose(&mut user, kind);
            assert_eq!(chosen(&user), PresetCategory::Kind(kind));
        }
        choose(&mut user, "all");
        assert_eq!(chosen(&user), PresetCategory::All);
    }
}

#[test]
fn an_empty_category_has_nothing_to_press() {
    let mut user = user_with(&[]);
    choose(&mut user, "wind");
    let shown = sheet(&user);
    assert!(shown.names.is_empty() && !shown.new_sound);
    assert_eq!((shown.page, shown.pages), (0, 1));
    assert_eq!(user.click(place(0)).preset, None);
}

#[test]
fn the_pages_count_only_the_category_and_start_at_the_current_preset() {
    let bass: Vec<String> = (1..=30).map(|n| format!("bass {n:02}")).collect();
    let lead: Vec<String> = (1..=13).map(|n| format!("lead {n:02}")).collect();
    let mut user = user_of(Some("bass 25"));
    user.click(NAME);
    user.controls.list_presets([bass, lead].concat());
    assert_eq!((sheet(&user).page, sheet(&user).pages), (2, 4));

    choose(&mut user, "lead");
    assert_eq!((sheet(&user).page, sheet(&user).pages), (0, 2));
    assert_eq!(sheet(&user).names.len(), 12, "no tile goes to a new sound");
    user.click(NEXT_PAGE);
    assert_eq!(sheet(&user).names, ["lead 13"]);
    choose(&mut user, "lead");
    assert_eq!(sheet(&user).page, 0, "from the first page again");

    choose(&mut user, "bass");
    assert_eq!((sheet(&user).page, sheet(&user).pages), (2, 3));
    assert!(sheet(&user).names.contains(&"bass 25".to_string()));
    choose(&mut user, "all");
    assert_eq!(sheet(&user).page, 2);
}

#[test]
fn typing_searches_all_presets_and_a_category_empties_the_search() {
    let mut user = user_with(&["my kick"]);
    choose(&mut user, "bass");
    user.click(SEARCH);
    assert_eq!(
        chosen(&user),
        PresetCategory::Kind("bass"),
        "nothing typed yet"
    );
    user.write("ki");
    assert_eq!(chosen(&user), PresetCategory::All);
    assert_eq!(sheet(&user).names, ["kick", "my kick"]);

    choose(&mut user, "pad");
    assert_eq!(sheet(&user).search.text, "");
    assert_eq!(sheet(&user).names, ["pad glass"]);
    assert!(!user.is_typing(), "the host has the keys");

    user.click(SEARCH);
    user.write("organ");
    choose(&mut user, "all");
    assert_eq!(sheet(&user).search.text, "");
    assert_eq!(sheet(&user).names.len(), 6);

    // Emptied by hand, the search leaves all of them.
    choose(&mut user, "pad");
    user.click(SEARCH);
    user.write("k");
    user.key(Key::Backspace);
    assert_eq!(chosen(&user), PresetCategory::All);
    assert!(sheet(&user).new_sound);
}

#[test]
fn enter_in_an_empty_search_keeps_the_category() {
    let mut user = user_with(&[]);
    choose(&mut user, "bass");
    user.click(SEARCH);
    assert_eq!(user.key(Key::Enter).preset, None);
    assert_eq!(chosen(&user), PresetCategory::Kind("bass"));
    assert_eq!(sheet(&user).names, ["bass acid", "bass sub"]);
}

#[test]
fn the_category_stays_through_loading_saving_and_deleting() {
    let mut user = user_with(&["fog"]);
    choose(&mut user, "bass");
    let kept = PresetCategory::Kind("bass");
    let set = |user: &mut User, name: Option<&str>| {
        let name = name.map(str::to_string);
        user.controls.set_preset(name, defaults());
    };

    // The arrows ask for the neighbour among all presets, which may be of another category.
    assert_eq!(user.click(NEXT_PRESET).preset, Some(PresetRequest::Next));
    set(&mut user, Some("pad glass"));
    list(&mut user, &[&FACTORY[..], &["fog"]].concat(), &FACTORY);
    assert_eq!(chosen(&user), kept);
    assert_eq!(sheet(&user).names, ["bass acid", "bass sub"]);

    let saved = [&FACTORY[..], &["bass new", "fog"]].concat();
    set(&mut user, Some("bass new"));
    list(&mut user, &saved, &FACTORY);
    assert_eq!(chosen(&user), kept);
    assert_eq!(sheet(&user).names, ["bass acid", "bass sub", "bass new"]);

    user.click(STRIP_SAVE);
    user.click(DELETE);
    let delete = PresetRequest::Delete("bass new".to_string());
    assert_eq!(user.click(DELETE).preset, Some(delete));
    set(&mut user, None);
    list(&mut user, &[&FACTORY[..], &["fog"]].concat(), &FACTORY);
    assert_eq!(chosen(&user), kept);
    assert_eq!(sheet(&user).names, ["bass acid", "bass sub"]);
}

#[test]
fn the_category_stays_while_the_window_is_open() {
    let mut user = user_with(&["fog"]);
    for (category, expected) in [
        ("bass", &["bass acid", "bass sub"][..]),
        ("mine", &["fog"][..]),
    ] {
        choose(&mut user, category);
        user.click(NAME);
        assert_ne!(user.view().display, Display::Presets);
        user.click(NAME);
        list(&mut user, &[&FACTORY[..], &["fog"]].concat(), &FACTORY);
        assert_eq!(sheet(&user).names, expected, "{category}");
    }
}

#[test]
fn mine_is_there_only_for_a_user_with_presets() {
    let mut user = user_with(&[]);
    assert!(!sheet(&user).has_own);
    // The kinds take its place.
    choose(&mut user, "bass");
    list(&mut user, &[&FACTORY[..], &["fog"]].concat(), &FACTORY);
    assert!(sheet(&user).has_own);
    choose(&mut user, "mine");
    assert_eq!(sheet(&user).names, ["fog"]);
}

#[test]
fn a_preset_that_takes_the_place_of_a_factory_sound_is_mine() {
    let mut user = user_with(&["fog"]);
    choose(&mut user, "mine");
    let others = FACTORY.map(|name| if name == "kick" { "" } else { name });
    let set_kick = |user: &mut User, is_own: bool| {
        let factory = if is_own { &others } else { &FACTORY };
        list(user, &[&FACTORY[..], &["fog"]].concat(), factory);
    };
    set_kick(&mut user, true);
    assert_eq!(sheet(&user).names, ["kick", "fog"]);
    choose(&mut user, "kick");
    assert_eq!(sheet(&user).names, ["kick"], "and of its kind");
    choose(&mut user, "mine");
    set_kick(&mut user, false);
    assert_eq!(sheet(&user).names, ["fog"], "the factory sound is back");
}

#[test]
fn without_the_last_preset_of_the_user_mine_goes_back_to_all() {
    let mut user = user_with(&["fog", "rain"]);
    choose(&mut user, "mine");
    list(&mut user, &[&FACTORY[..], &["rain"]].concat(), &FACTORY);
    assert_eq!(chosen(&user), PresetCategory::Mine);
    assert_eq!(sheet(&user).names, ["rain"]);
    list(&mut user, &FACTORY, &FACTORY);
    assert_eq!(chosen(&user), PresetCategory::All);
    let shown = sheet(&user);
    assert!(shown.new_sound && !shown.has_own);
    assert_eq!(shown.names, FACTORY);
}
