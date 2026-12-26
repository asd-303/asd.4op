//! The categories on the sheet of presets: the overview, which presets each category shows, and the
//! ways between them and the search.

use crate::presets::*;
use crate::save_panel::DELETE;
use crate::user::*;
use asd4op_ui::{
    Display, Key, PRESET_KINDS, Point, PresetCategory, PresetRequest, Redraw, SheetContent,
    preset_kind,
};

/// The title of a category, which goes back to the overview.
const BACK: Point = Point::new(330.0, 83.0);

/// The middle of a tile of the overview, counted from the top left.
fn tile(index: usize) -> Point {
    let (column, row) = ((index % 5) as f64, (index / 5) as f64);
    Point::new(284.0 + 130.4 * (column + 0.5), 110.0 + 50.5 * (row + 0.5))
}

/// Opens a category from the overview.
#[track_caller]
fn open(user: &mut User, category: &str) {
    assert_eq!(content(user), SheetContent::Overview);
    let mine = sheet(user).has_own.then_some("mine");
    let mut words = ["all"].into_iter().chain(mine).chain(PRESET_KINDS);
    let index = words.position(|other| other == category);
    press_quietly(user, tile(index.expect("it has a tile")));
}

fn go_back(user: &mut User) {
    press_quietly(user, BACK);
    assert_eq!(content(user), SheetContent::Overview);
}

/// It changes only what the sheet shows, and nothing is asked of the caller.
#[track_caller]
fn press_quietly(user: &mut User, at: Point) {
    let response = user.click(at);
    assert!(response.used);
    assert_eq!(response.preset, None);
    assert_eq!(response.edits, []);
}

fn content(user: &User) -> SheetContent {
    sheet(user).content
}

fn kind(kind: &'static str) -> SheetContent {
    SheetContent::Category(PresetCategory::Kind(kind))
}

const ALL: SheetContent = SheetContent::Category(PresetCategory::All);
const MINE: SheetContent = SheetContent::Category(PresetCategory::Mine);

const FACTORY: [&str; 5] = ["bass acid", "bass sub", "keys organ", "kick", "pad glass"];

/// As the caller answers: the factory sounds and these presets of the user.
fn list(user: &mut User, own: &[&str]) {
    let mut all = [&FACTORY[..], own].concat();
    all.sort_by_key(|name| name.to_lowercase());
    user.controls.list_presets(names(&all));
    user.controls.set_factory_presets(names(&FACTORY));
}

fn set(user: &mut User, name: Option<&str>) {
    let name = name.map(str::to_string);
    user.controls.set_preset(name, defaults());
}

/// The overview, with these presets of the user, and this one as the current one.
fn user_playing(current: Option<&str>, own: &[&str]) -> User {
    let mut user = user_of(current);
    assert_eq!(user.click(NAME).preset, Some(PresetRequest::List));
    list(&mut user, own);
    user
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
fn every_tile_of_the_overview_opens_its_category_and_the_title_goes_back() {
    for own in [&[][..], &["fog"]] {
        let mut user = user_playing(None, own);
        let shown = sheet(&user);
        assert_eq!(shown.content, SheetContent::Overview, "it comes first");
        assert!(shown.names.is_empty() && !shown.new_sound);
        assert_eq!(shown.pages, 1);
        for name in PRESET_KINDS {
            open(&mut user, name);
            assert_eq!(content(&user), kind(name));
            go_back(&mut user);
        }
        open(&mut user, "all");
        assert_eq!(content(&user), ALL);
        go_back(&mut user);
        let after_the_last = tile(19);
        if own.is_empty() {
            press_quietly(&mut user, after_the_last);
            assert_eq!(content(&user), SheetContent::Overview);
        }
        // Nothing is there to go back to.
        press_quietly(&mut user, BACK);
        assert_eq!(content(&user), SheetContent::Overview);
    }
}

#[test]
fn a_category_shows_its_presets_in_the_order_of_all() {
    let mut user = user_playing(None, &["BASS big", "bassoon", "fog", "Kick 2"]);
    for (category, expected) in [
        ("bass", &["bass acid", "BASS big", "bass sub"][..]),
        ("kick", &["kick", "Kick 2"]),
        ("mine", &["BASS big", "bassoon", "fog", "Kick 2"]),
        ("pad", &["pad glass"]),
        ("wind", &[]),
    ] {
        open(&mut user, category);
        let shown = sheet(&user);
        assert_eq!(shown.names, expected, "{category}");
        assert!(!shown.new_sound, "it stands only among all");
        assert_eq!((shown.page, shown.pages), (0, 1));
        for (index, name) in expected.iter().enumerate() {
            assert_eq!(user.click(place(index)).preset, load(name));
        }
        assert_eq!(user.click(place(expected.len())).preset, None);
        go_back(&mut user);
    }
    open(&mut user, "all");
    assert!(sheet(&user).new_sound);
    assert_eq!(sheet(&user).names.len(), 9, "also those of no kind");
    assert_eq!(user.click(NEW_SOUND).preset, Some(PresetRequest::New));
}

#[test]
fn the_pages_count_only_the_category_and_start_at_the_current_preset() {
    let bass: Vec<String> = (1..=30).map(|n| format!("bass {n:02}")).collect();
    let lead: Vec<String> = (1..=13).map(|n| format!("lead {n:02}")).collect();
    let mut user = user_of(Some("bass 25"));
    user.click(NAME);
    user.controls.list_presets([bass, lead].concat());

    open(&mut user, "lead");
    assert_eq!((sheet(&user).page, sheet(&user).pages), (0, 2));
    assert_eq!(sheet(&user).names.len(), 12, "no tile goes to a new sound");
    user.click(NEXT_PAGE);
    assert_eq!(sheet(&user).names, ["lead 13"]);
    go_back(&mut user);
    open(&mut user, "lead");
    assert_eq!(sheet(&user).page, 0, "from the first page again");

    go_back(&mut user);
    open(&mut user, "bass");
    assert_eq!((sheet(&user).page, sheet(&user).pages), (2, 3));
    assert!(sheet(&user).names.contains(&"bass 25".to_string()));
    go_back(&mut user);
    open(&mut user, "all");
    assert_eq!((sheet(&user).page, sheet(&user).pages), (2, 4));
}

#[test]
fn the_overview_marks_the_category_of_the_current_preset() {
    let own = &["Bass dirty", "fog"];
    for (current, expected) in [
        (Some("kick"), Some(PresetCategory::Kind("kick"))),
        (Some("Bass dirty"), Some(PresetCategory::Kind("bass"))),
        (Some("fog"), Some(PresetCategory::Mine)),
        (Some("deleted elsewhere"), None),
        (None, None),
    ] {
        let user = user_playing(current, own);
        assert_eq!(sheet(&user).current_category, expected, "{current:?}");
    }
    let mut user = user_playing(Some("kick"), own);
    set(&mut user, Some("pad glass"));
    let pad = Some(PresetCategory::Kind("pad"));
    assert_eq!(sheet(&user).current_category, pad, "it follows the arrows");
}

#[test]
fn a_search_goes_through_all_presets_and_back_to_where_the_user_was() {
    let mut user = user_playing(None, &["my kick"]);
    for category in [None, Some("bass"), Some("mine")] {
        if let Some(category) = category {
            open(&mut user, category);
        }
        let before = sheet(&user);
        user.click(SEARCH);
        assert_eq!(content(&user), before.content, "nothing is typed yet");
        user.write("ki");
        let found = sheet(&user);
        assert_eq!(found.content, SheetContent::Found);
        assert_eq!(found.names, ["kick", "my kick"]);
        assert!(!found.new_sound);
        press_quietly(&mut user, BACK);
        assert_eq!(content(&user), SheetContent::Found, "no title goes back");
        assert_eq!(user.click(place(1)).preset, load("my kick"));

        user.click(SEARCH);
        user.key(Key::Escape);
        assert_eq!(content(&user), before.content);
        assert_eq!(sheet(&user).names, before.names);
        // Emptied letter by letter.
        user.write("k");
        assert_eq!(content(&user), SheetContent::Found);
        user.key(Key::Backspace);
        assert_eq!(content(&user), before.content);
        assert!(user.is_typing());
        if category.is_some() {
            go_back(&mut user);
        }
    }
}

#[test]
fn after_a_search_the_page_is_the_one_before_or_that_of_a_preset_loaded_meanwhile() {
    let mut user = user_of(Some("001"));
    user.click(NAME);
    user.controls.list_presets(numbered(60));
    open(&mut user, "all");
    user.click(NEXT_PAGE);
    user.click(NEXT_PAGE);
    user.click(SEARCH);
    user.write("0");
    user.click(NEXT_PAGE);
    assert_eq!(sheet(&user).page, 1);
    user.click(SEARCH);
    user.key(Key::Escape);
    assert_eq!(sheet(&user).page, 2);
    user.write("050");
    // The arrows leave the list open.
    assert_eq!(user.click(NEXT_PRESET).preset, Some(PresetRequest::Next));
    set(&mut user, Some("050"));
    user.click(SEARCH);
    user.key(Key::Escape);
    assert_eq!(sheet(&user).page, 4);
    assert!(sheet(&user).names.contains(&"050".to_string()));
}

#[test]
fn escape_closes_the_list_from_everywhere() {
    for category in [None, Some("bass")] {
        let mut user = user_playing(None, &[]);
        if let Some(category) = category {
            open(&mut user, category);
        }
        assert!(user.key(Key::Escape).used);
        assert_eq!(user.view().display, Display::Envelope);
    }
}

#[test]
fn the_list_opens_where_the_user_left_it() {
    let mut user = user_playing(None, &["fog"]);
    for (category, expected) in [("bass", &["bass acid", "bass sub"][..]), ("mine", &["fog"])] {
        open(&mut user, category);
        user.click(SEARCH);
        user.write("organ");
        user.click(NAME);
        assert_ne!(user.view().display, Display::Presets);
        user.click(NAME);
        list(&mut user, &["fog"]);
        assert_eq!(sheet(&user).search.text, "");
        assert_eq!(sheet(&user).names, expected, "{category}");
        go_back(&mut user);
    }
    user.click(NAME);
    user.click(NAME);
    list(&mut user, &["fog"]);
    assert_eq!(content(&user), SheetContent::Overview);
}

#[test]
fn the_category_stays_through_loading_saving_and_deleting() {
    let mut user = user_playing(None, &["fog"]);
    open(&mut user, "bass");

    // The arrows ask for the neighbour among all presets, which may be of another category.
    assert_eq!(user.click(NEXT_PRESET).preset, Some(PresetRequest::Next));
    set(&mut user, Some("pad glass"));
    list(&mut user, &["fog"]);
    assert_eq!(content(&user), kind("bass"));
    assert_eq!(sheet(&user).names, ["bass acid", "bass sub"]);

    set(&mut user, Some("bass new"));
    list(&mut user, &["bass new", "fog"]);
    assert_eq!(content(&user), kind("bass"));
    assert_eq!(sheet(&user).names, ["bass acid", "bass new", "bass sub"]);

    user.click(STRIP_SAVE);
    user.click(DELETE);
    let delete = PresetRequest::Delete("bass new".to_string());
    assert_eq!(user.click(DELETE).preset, Some(delete));
    set(&mut user, None);
    list(&mut user, &["fog"]);
    assert_eq!(content(&user), kind("bass"));
    assert_eq!(sheet(&user).names, ["bass acid", "bass sub"]);
}

#[test]
fn mine_is_there_only_for_a_user_with_presets() {
    let mut user = user_playing(None, &[]);
    assert!(!sheet(&user).has_own);
    list(&mut user, &["fog"]);
    assert!(sheet(&user).has_own);
    open(&mut user, "mine");
    assert_eq!(content(&user), MINE);
    assert_eq!(sheet(&user).names, ["fog"]);
}

#[test]
fn a_preset_that_takes_the_place_of_a_factory_sound_is_mine() {
    let mut user = user_playing(None, &["fog"]);
    open(&mut user, "mine");
    let factory = |user: &mut User, factory: &[&str]| {
        user.controls
            .list_presets(names(&[&FACTORY[..], &["fog"]].concat()));
        user.controls.set_factory_presets(names(factory));
    };
    factory(
        &mut user,
        &["bass acid", "bass sub", "keys organ", "pad glass"],
    );
    assert_eq!(sheet(&user).names, ["kick", "fog"]);
    go_back(&mut user);
    open(&mut user, "kick");
    assert_eq!(sheet(&user).names, ["kick"], "and of its kind");
    go_back(&mut user);
    open(&mut user, "mine");
    factory(&mut user, &FACTORY);
    assert_eq!(sheet(&user).names, ["fog"], "the factory sound is back");
}

#[test]
fn without_the_last_preset_of_the_user_mine_goes_back_to_the_overview() {
    let mut user = user_playing(None, &["fog", "rain"]);
    open(&mut user, "mine");
    list(&mut user, &["rain"]);
    assert_eq!(content(&user), MINE);
    assert_eq!(sheet(&user).names, ["rain"]);
    list(&mut user, &[]);
    assert_eq!(content(&user), SheetContent::Overview);
    assert!(!sheet(&user).has_own);
}

#[test]
fn going_to_a_category_and_back_redraws_only_the_large_panel() {
    use asd4op_ui::Part;
    let mut user = user_playing(None, &["fog"]);
    for at in [tile(1), BACK] {
        let before = user.view();
        user.click(at);
        let redraw = Redraw::between(&before, &user.view());
        let Redraw::Parts(parts) = redraw else {
            panic!("everything is drawn again");
        };
        assert_eq!(parts, [Part::Display]);
    }
}

#[test]
fn after_a_sound_is_loaded_the_list_opens_in_the_category_from_before() {
    // From the search, which is over then.
    let mut user = user_playing(Some("kick"), &[]);
    open(&mut user, "bass");
    user.click(SEARCH);
    user.write("organ");
    assert_eq!(user.key(Key::Enter).preset, load("keys organ"));
    set(&mut user, Some("keys organ"));
    user.controls.close_presets();
    user.click(NAME);
    list(&mut user, &[]);
    assert_eq!(content(&user), kind("bass"));
    assert_eq!(sheet(&user).search.text, "");
    assert_eq!(sheet(&user).names, ["bass acid", "bass sub"]);
}

#[test]
fn the_list_opens_at_the_page_of_the_current_preset() {
    let mut user = user_of(Some("001"));
    user.click(NAME);
    user.controls.list_presets(numbered(60));
    open(&mut user, "all");
    user.click(NEXT_PAGE);
    assert_eq!(user.click(place(0)).preset, load("012"));
    set(&mut user, Some("012"));
    user.controls.close_presets();
    // The arrows go on while it is closed.
    set(&mut user, Some("050"));
    user.click(NAME);
    user.controls.list_presets(numbered(60));
    assert_eq!(content(&user), ALL);
    assert_eq!(sheet(&user).page, 4);
    // Closed on another page.
    user.click(NEXT_PAGE);
    user.click(NAME);
    user.click(NAME);
    user.controls.list_presets(numbered(60));
    assert_eq!(sheet(&user).page, 4);
}
