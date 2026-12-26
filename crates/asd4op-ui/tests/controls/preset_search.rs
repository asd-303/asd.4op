//! The search on the sheet of presets: which it finds, in what order, and what the keys do.

use crate::presets::*;
use crate::user::*;
use asd4op_ui::{Display, Input, Key, Knob, PresetProblem, PresetRequest};

/// The sheet of these presets, with the first of them loaded, and the search ready to type in.
fn user_at_search(presets: &[&str]) -> User {
    let mut user = user_at_sheet(presets);
    user.click(SEARCH);
    user
}

/// What is found once a text is typed over the one that is there.
fn found(user: &mut User, text: &str) -> Vec<String> {
    user.click(EMPTY);
    user.click(SEARCH);
    user.write(text);
    sheet(user).names
}

#[test]
fn each_letter_leaves_the_names_that_contain_the_text() {
    let mut user = user_at_search(&["bass", "lead freaky", "lead low", "Refresh"]);
    assert_eq!(sheet(&user).names.len(), 4);
    for letter in ["f", "r", "e"] {
        let response = user.key(Key::Text(letter.to_string()));
        assert!(response.used);
        assert_eq!(response.preset, None, "typing asks for nothing");
        assert_eq!(sheet(&user).names, ["lead freaky", "Refresh"]);
    }
    user.write("a");
    assert_eq!(sheet(&user).names, ["lead freaky"]);
    user.key(Key::Backspace);
    assert_eq!(sheet(&user).names, ["lead freaky", "Refresh"]);
    assert_eq!(user.edits, []);
}

#[test]
fn names_that_start_with_the_text_come_first_and_capitals_make_no_difference() {
    let presets = ["a bell", "Bell", "bellows", "Big Bell", "drum", "ÉTÉ"];
    let mut user = user_at_search(&presets);
    for text in ["bell", "BELL", " bell ", "Bell"] {
        let expected = ["Bell", "bellows", "a bell", "Big Bell"];
        assert_eq!(found(&mut user, text), expected, "{text:?}");
    }
    assert_eq!(found(&mut user, "été"), ["ÉTÉ"]);
    let expected = ["Bell", "bellows", "Big Bell", "a bell"];
    assert_eq!(found(&mut user, "b"), expected);
}

#[test]
fn every_word_must_be_in_the_name_in_any_order() {
    let mut user = user_at_search(&["bass low", "lead freaky", "lead low", "low lead"]);
    assert_eq!(found(&mut user, "lead lo"), ["lead low", "low lead"]);
    assert_eq!(found(&mut user, "low  lead"), ["low lead", "lead low"]);
    assert_eq!(found(&mut user, "low bas"), ["bass low"]);
    assert_eq!(found(&mut user, "low freaky"), [""; 0]);
    assert_eq!(found(&mut user, "   ").len(), 4, "blanks are no word");
}

#[test]
fn the_pages_are_those_of_the_names_found() {
    let mut user = user_of(Some("120"));
    user.click(NAME);
    user.click(ALL_PRESETS);
    user.controls.list_presets(numbered(500));
    assert_eq!((sheet(&user).page, sheet(&user).pages), (10, 42));
    user.click(SEARCH);
    user.write("1");
    // 001, 010 to 019, 021 and so on, but those from 100 to 199 come first.
    let first: Vec<String> = (100..112).map(|number| number.to_string()).collect();
    assert_eq!(sheet(&user).names, first);
    assert_eq!((sheet(&user).page, sheet(&user).pages), (0, 15));
    user.write("7");
    assert_eq!((sheet(&user).page, sheet(&user).pages), (0, 2));
    user.click(NEXT_PAGE);
    let last = sheet(&user);
    assert_eq!(last.page, 1);
    assert_eq!(last.search.text, "17", "it stays");
    assert_eq!(last.names, ["217", "317", "417"]);
    assert_eq!(user.click(place(1)).preset, load("317"));
    user.click(NEXT_PAGE);
    assert_eq!(sheet(&user).page, 0, "round to the first");

    user.click(SEARCH);
    user.key(Key::Escape);
    assert_eq!(sheet(&user).page, 10, "back at the current one");
}

#[test]
fn nothing_found_leaves_an_empty_page() {
    let mut user = user_at_search(&["bell", "fog"]);
    user.write("x");
    let shown = sheet(&user);
    assert!(shown.names.is_empty());
    assert_eq!((shown.page, shown.pages), (0, 1));
    assert_eq!(user.key(Key::Enter).preset, None);
    assert!(user.is_typing(), "to try something else");
    assert_eq!(user.click(place(0)).preset, None);
}

#[test]
fn enter_loads_the_first_name_found() {
    let mut user = user_at_search(&["a bell", "bell", "fog"]);
    user.write("bell");
    assert_eq!(user.key(Key::Enter).preset, load("bell"));
    // The caller could not load it.
    user.controls.show_preset_problem(PresetProblem::NotLoaded);
    assert_eq!(sheet(&user).problem, Some(PresetProblem::NotLoaded));
    assert!(user.is_typing());
    assert_eq!(user.key(Key::Enter).preset, load("bell"));
    // Now it could: the host gets the keys, to play the sound.
    user.controls.close_presets();
    assert!(!user.is_typing());
    assert_eq!(user.view().display, Display::Envelope);
    // The search is over.
    user.click(NAME);
    user.controls
        .list_presets(names(&["a bell", "bell", "fog"]));
    assert_eq!(sheet(&user).search.text, "");
    assert_eq!(sheet(&user).names, ["a bell", "bell", "fog"]);
}

#[test]
fn enter_without_a_search_loads_nothing_and_gives_the_keys_back() {
    for text in ["", "  "] {
        let mut user = user_at_search(&["bell", "fog"]);
        user.write(text);
        assert_eq!(user.key(Key::Enter).preset, None);
        assert!(!user.is_typing());
        assert_eq!(user.view().display, Display::Presets);
    }
}

#[test]
fn escape_empties_the_search_and_then_closes_the_sheet() {
    let mut user = user_at_search(&["bell", "fog"]);
    user.write("fog");
    assert!(user.key(Key::Escape).used);
    assert_eq!(sheet(&user).search.text, "");
    assert_eq!(sheet(&user).names, ["bell", "fog"]);
    assert!(user.is_typing());
    assert!(user.key(Key::Escape).used);
    assert!(!user.is_typing());
    assert_eq!(user.view().display, Display::Envelope);
    assert!(!user.key(Key::Escape).used, "for the host");
}

#[test]
fn closing_the_sheet_empties_the_search() {
    for elsewhere in [NAME, MAIN, OPERATORS[1], ALGORITHM_NAME] {
        let mut user = user_at_search(&["bell", "fog"]);
        user.write("fog");
        user.click(elsewhere);
        assert!(!user.key(Key::Text("x".to_string())).used);
        user.click(NAME);
        user.controls.list_presets(names(&["bell", "fog"]));
        assert_eq!(sheet(&user).search.text, "");
        assert_eq!(sheet(&user).names, ["bell", "fog"]);
    }
}

#[test]
fn a_search_is_typed_like_a_number() {
    let mut user = user_at_sheet(&["bell"]);
    assert!(!user.key(Key::Text("x".to_string())).used, "for the host");
    user.click(SEARCH);
    user.write("tin");
    assert_eq!(sheet(&user).search.text, "tin");
    user.click(SEARCH);
    user.write(" bell");
    user.key(Key::Backspace);
    assert_eq!(sheet(&user).search.text, "tin bel", "behind the old one");
    user.click(EMPTY);
    assert!(!user.is_typing());
    user.click(SEARCH);
    user.write(&"W".repeat(50));
    assert_eq!(sheet(&user).search.text, "W".repeat(24), "over the old one");
    user.give(Input::FocusLost);
    assert!(!user.key(Key::Text("x".to_string())).used);

    user.double_click(user.number(Knob::Level));
    user.click(SEARCH);
    user.write("tin");
    assert_eq!(user.typing(), None, "never both at once");
    user.double_click(user.number(Knob::Level));
    user.write("50");
    assert_eq!(user.typing().as_deref(), Some("50"));
    assert_eq!(sheet(&user).search.text, "tin");
    assert_eq!(user.edits, []);
}

#[test]
fn the_arrows_of_the_strip_do_not_follow_the_search() {
    let mut user = user_at_search(&["bell", "fog", "organ"]);
    user.write("organ");
    assert_eq!(user.click(NEXT_PRESET).preset, Some(PresetRequest::Next));
    user.controls
        .set_preset(Some("fog".to_string()), defaults());
    user.controls.list_presets(names(&["bell", "fog", "organ"]));
    assert_eq!(sheet(&user).names, ["organ"], "the search stays");
}

#[test]
fn nothing_on_the_sheet_asks_to_save_or_delete() {
    // Every place on the sheet, searching and not, twice for what asks "sure?".
    for text in ["", "be", "bell", "new"] {
        for y in (58..312).step_by(6) {
            for x in (286..936).step_by(12) {
                let mut user = user_at_search(&["bell", "fog"]);
                user.write(text);
                let at = asd4op_ui::Point::new(x.into(), y.into());
                let clicks = [user.click(at), user.click(at)];
                let enter = user.key(Key::Enter);
                for response in clicks.into_iter().chain([enter]) {
                    assert!(
                        matches!(
                            response.preset,
                            None | Some(PresetRequest::Load(_) | PresetRequest::New)
                        ),
                        "{text:?} at {at:?}: {:?}",
                        response.preset
                    );
                    assert_eq!(response.edits, []);
                }
                assert_eq!(user.view().presets.saving, None);
            }
        }
    }
}
