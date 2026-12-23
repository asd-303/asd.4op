//! The panel under "save" in the strip: what it asks to save and delete, and how it closes.

use crate::presets::*;
use crate::user::*;
use crate::wave::{SHAPES, WAVE_TAB};
use asd4op_ui::{
    Deletion, Display, Input, Key, Knob, Page, Point, PresetProblem, PresetRequest, SavePanel,
    SavedSound,
};

pub const FIELD: Point = Point::new(609.0, 103.0);
pub const SAVE: Point = Point::new(748.0, 103.0);
pub const DELETE: Point = Point::new(748.0, 72.0);
/// On the panel, beside everything that can be pressed.
const PANEL: Point = Point::new(600.0, 72.0);

/// Below the panel and to the right of it, on nothing in particular.
const OUTSIDE: [Point; 3] = [
    Point::new(609.0, 140.0),
    Point::new(820.0, 103.0),
    Point::new(490.0, 103.0),
];

fn save(name: &str, replace: bool) -> Option<PresetRequest> {
    let name = name.to_string();
    Some(PresetRequest::Save { name, replace })
}

fn delete(name: &str) -> Option<PresetRequest> {
    Some(PresetRequest::Delete(name.to_string()))
}

fn open(user: &mut User, presets: &[&str]) {
    assert_eq!(user.click(STRIP_SAVE).preset, Some(PresetRequest::List));
    user.controls.list_presets(names(presets));
}

/// The panel is open beside these presets, with the first of them loaded.
fn user_at_panel(presets: &[&str]) -> User {
    let mut user = user_of(presets.first().copied());
    open(&mut user, presets);
    user
}

#[track_caller]
fn panel(user: &User) -> SavePanel {
    user.view().presets.saving.expect("the panel is open")
}

fn is_open(user: &User) -> bool {
    user.view().presets.saving.is_some()
}

/// Types a name over the one in the field.
fn type_name(user: &mut User, name: &str) {
    while !panel(user).name.text.is_empty() {
        user.key(Key::Backspace);
    }
    user.write(name);
}

#[test]
fn save_opens_the_panel_on_every_page_with_the_name_ready_to_replace() {
    let pages = [
        OPERATORS[1],
        FILTER,
        LFO,
        PITCH,
        MATRIX,
        MAIN,
        GLOBAL,
        ALGORITHM_NAME,
        NAME,
        LOGO,
    ];
    for page in pages {
        for changed in [false, true] {
            let mut user = user_of(Some("bell"));
            if changed {
                user.automate("B Level", 0.9);
            }
            user.click(page);
            let display = user.view().display;
            open(&mut user, &["bell"]);
            assert_eq!(user.view().display, display, "the page stays under it");
            let name = panel(&user).name;
            assert!(name.typing && name.selected, "ready for another name");
            assert_eq!(name.text, "bell");
            user.write("tin");
            assert_eq!(panel(&user).name.text, "tin");
        }
    }
    let user = user_at_panel(&[]);
    assert_eq!(panel(&user).name.text, "", "no preset, no name");
}

#[test]
fn escape_and_a_press_outside_close_it_and_change_nothing() {
    let close: Vec<Option<Point>> = OUTSIDE
        .into_iter()
        .chain([
            STRIP_SAVE,
            NAME,
            NEXT_PRESET,
            PREVIOUS_PRESET,
            LOGO,
            EMPTY,
            OPERATORS[1],
            NEXT,
            MAIN,
            RETRIGGER,
            FIXED,
        ])
        .map(Some)
        .chain([None])
        .collect();
    for page in [None, Some(MAIN), Some(NAME)] {
        for place in &close {
            let mut user = user_of(Some("bell"));
            if let Some(page) = page {
                user.click(page);
                user.controls.list_presets(names(&["bell", "fog"]));
            }
            let before = user.view();
            open(&mut user, &["bell", "fog"]);
            user.click(DELETE);
            type_name(&mut user, "tin");
            let response = match place {
                Some(place) => user.click(*place),
                None => user.key(Key::Escape),
            };
            assert!(response.used);
            assert_eq!(response.preset, None, "{place:?}");
            assert_eq!(user.edits, [], "{place:?}");
            assert!(!user.is_typing());
            assert!(user.view() == before, "{place:?}");
            open(&mut user, &["bell", "fog"]);
            assert_eq!(panel(&user).name.text, "bell", "what was typed is gone");
            assert_eq!(panel(&user).deletion, Deletion::Offered);
        }
    }
}

#[test]
fn nothing_under_the_panel_or_beside_it_turns_while_it_is_open() {
    let mut user = user_at_panel(&["bell"]);
    user.scroll(user.dial(Knob::Level), 3.0);
    user.drag(user.dial(Knob::Level), (0.0, 30.0));
    assert_eq!(user.edits, []);
    assert!(!is_open(&user), "the drag began with a press outside");

    // The bars of a drawn wave lie under it.
    user.click(WAVE_TAB);
    user.click(SHAPES[5]);
    user.edits.clear();
    assert_eq!(user.view().display, Display::Wave);
    let bar = Point::new(520.0, 125.0);
    user.move_to(bar);
    assert!(user.view().bar.is_some());
    open(&mut user, &["bell"]);
    user.move_to(bar);
    assert_eq!(user.view().bar, None);
    let before = user.view().drawn;
    user.click(Point::new(609.0, 160.0));
    assert_eq!(user.view().drawn, before);
}

#[test]
fn only_the_button_replaces() {
    let mut user = user_at_panel(&["bell", "Fog"]);
    assert!(
        panel(&user).replaces,
        "the name of the current one is there"
    );
    assert_eq!(user.click(SAVE).preset, save("bell", true));

    type_name(&mut user, "new");
    assert!(!panel(&user).replaces);
    assert_eq!(user.click(SAVE).preset, save("new", false));
    type_name(&mut user, "newer");
    assert_eq!(user.key(Key::Enter).preset, save("newer", false));

    // Some file systems do not tell capitals, so this is the same preset.
    for typed in ["bell", " bell ", "BELL"] {
        type_name(&mut user, typed);
        assert!(panel(&user).replaces);
        assert_eq!(user.key(Key::Enter).preset, None, "{typed}");
        assert_eq!(panel(&user).problem, Some(PresetProblem::NameTaken));
        assert!(user.is_typing(), "another name can be typed at once");
        assert_eq!(user.click(SAVE).preset, save("bell", true));
        assert_eq!(panel(&user).problem, None);
    }
    type_name(&mut user, "fog");
    assert_eq!(user.click(SAVE).preset, save("Fog", true));
}

#[test]
fn a_preset_whose_name_differs_only_in_capitals_is_not_mixed_up() {
    let mut user = user_at_panel(&["BELL", "bell"]);
    for name in ["bell", "BELL"] {
        type_name(&mut user, name);
        assert_eq!(user.click(SAVE).preset, save(name, true));
    }
}

#[test]
fn a_search_does_not_hide_that_a_name_is_taken() {
    let mut user = user_at_sheet(&["bell", "fog"]);
    user.click(SEARCH);
    user.write("fog");
    open(&mut user, &["bell", "fog"]);
    assert_eq!(sheet(&user).search.text, "fog", "it stays as it was");
    assert!(!sheet(&user).search.typing);
    assert!(panel(&user).replaces);
    assert_eq!(user.click(DELETE).preset, None);
    assert_eq!(user.click(DELETE).preset, delete("bell"));
}

#[test]
fn a_preset_needs_a_name() {
    let mut user = user_at_panel(&[]);
    for name in ["", "   "] {
        type_name(&mut user, name);
        assert_eq!(user.click(SAVE).preset, None);
        assert_eq!(panel(&user).problem, Some(PresetProblem::NoName));
        assert!(user.is_typing(), "type it now");
        assert_eq!(user.key(Key::Enter).preset, None);
    }
}

#[test]
fn it_stays_open_until_the_preset_is_saved() {
    let mut user = user_at_panel(&["bell"]);
    type_name(&mut user, "tin");
    assert_eq!(user.click(SAVE).preset, save("tin", false));
    user.controls.show_preset_problem(PresetProblem::NotSaved);
    assert_eq!(panel(&user).problem, Some(PresetProblem::NotSaved));
    assert_eq!(sheet(&user).problem, None);
    assert_eq!(panel(&user).name.text, "tin", "to try it again");
    assert_eq!(user.key(Key::Enter).preset, save("tin", false));
    assert_eq!(panel(&user).problem, None);
    user.controls
        .set_preset(Some("tin".to_string()), defaults());
    user.controls.close_saving();
    assert!(!is_open(&user) && !user.is_typing());
    assert_eq!(user.view().presets.current.as_deref(), Some("tin"));
}

#[test]
fn only_the_second_click_deletes() {
    let mut user = user_at_panel(&["bell", "fog"]);
    assert_eq!(panel(&user).deletion, Deletion::Offered);
    assert_eq!(user.click(DELETE).preset, None);
    assert_eq!(panel(&user).deletion, Deletion::Sure);
    assert_eq!(user.click(DELETE).preset, delete("bell"));

    // Anything else in between means no.
    for place in [
        FIELD,
        PANEL,
        SAVE,
        EMPTY,
        NEXT_PRESET,
        OPERATORS[1],
        user.dial(Knob::Level),
        NAME,
        LOGO,
    ] {
        let mut user = user_at_panel(&["bell", "fog"]);
        user.click(DELETE);
        user.click(place);
        if !is_open(&user) {
            open(&mut user, &["bell", "fog"]);
        }
        assert_eq!(panel(&user).deletion, Deletion::Offered, "{place:?}");
        assert_eq!(user.click(DELETE).preset, None, "{place:?}");
    }
    let mut user = user_at_panel(&["bell", "fog"]);
    user.click(DELETE);
    user.write("x");
    assert_eq!(panel(&user).deletion, Deletion::Offered, "a key too");
}

#[test]
fn only_a_preset_that_is_there_can_be_deleted() {
    for current in [None, Some("gone")] {
        let mut user = user_of(current);
        open(&mut user, &["bell"]);
        assert_eq!(panel(&user).deletion, Deletion::Impossible);
        assert_eq!(user.click(DELETE).preset, None);
        assert_eq!(user.click(DELETE).preset, None);
        assert!(is_open(&user));
    }
}

#[test]
fn the_name_of_a_deleted_preset_stays_to_save_it_again() {
    let mut user = user_at_panel(&["bell"]);
    user.controls.set_preset(None, defaults());
    user.controls.list_presets(Vec::new());
    assert_eq!(panel(&user).name.text, "bell");
    assert_eq!(user.click(SAVE).preset, save("bell", false));
}

#[test]
fn a_name_is_typed_like_a_number() {
    let mut user = user_at_panel(&["bell"]);
    user.click(FIELD);
    user.write("s");
    assert_eq!(panel(&user).name.text, "bells", "a click keeps the old one");
    type_name(&mut user, &"W".repeat(50));
    assert_eq!(panel(&user).name.text.chars().count(), 24);
    user.write("\u{0}\n");
    assert_eq!(panel(&user).name.text.chars().count(), 24);
    user.click(PANEL);
    assert!(user.is_typing(), "as long as the panel is open");
    assert_eq!(user.edits, []);
}

#[test]
fn a_user_who_went_elsewhere_can_go_on_typing_after_a_click() {
    let mut user = user_at_panel(&["bell"]);
    user.write("tin");
    user.give(Input::FocusLost);
    assert!(is_open(&user) && !user.is_typing());
    assert!(!user.key(Key::Text("x".to_string())).used);
    user.click(FIELD);
    assert!(user.is_typing());
    assert_eq!(panel(&user).name.text, "tin");
    user.give(Input::FocusLost);
    assert!(user.key(Key::Escape).used);
    assert!(!is_open(&user));
}

#[test]
fn a_project_that_is_loaded_closes_it() {
    let mut user = user_at_panel(&["bell"]);
    let selection = user.controls.selection();
    user.controls.select(selection);
    assert!(!is_open(&user));
    assert_eq!(user.view().display, Display::Envelope);
    user.click(MAIN);
    assert_eq!(user.view().display, Display::Page(Page::Main));
}

#[test]
fn save_is_not_there_where_nothing_can_be_saved() {
    let mut user = User::new();
    for sound in [SavedSound::Nowhere, SavedSound::Lost] {
        let can_save = sound != SavedSound::Nowhere;
        user.controls.set_preset(None, sound);
        assert_eq!(user.view().presets.can_save, can_save);
        user.click(STRIP_SAVE);
        assert_eq!(is_open(&user), can_save);
    }
}
