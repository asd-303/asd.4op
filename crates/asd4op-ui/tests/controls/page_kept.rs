//! What only passes, a sheet or a drag in the graph, gives back the page that was shown.

use crate::presets::{ALL_PRESETS, NAME, SEARCH, names, preset};
use crate::user::*;
use crate::wave::WAVE_TAB;
use asd4op_ui::{Display, Input, Key, Page, Point, Response, Vec2};

/// Every place to be on, and the click that leads there from a new asd.4op.
fn places() -> [(Point, Display); 8] {
    [
        (OPERATORS[0], Display::Envelope),
        (WAVE_TAB, Display::Wave),
        (FILTER, Display::Page(Page::Filter)),
        (LFO, Display::Page(Page::Lfo)),
        (PITCH, Display::Page(Page::Pitch)),
        (MATRIX, Display::Page(Page::Matrix)),
        (MAIN, Display::Page(Page::Main)),
        (GLOBAL, Display::Page(Page::Global)),
    ]
}

fn escape(user: &mut User) -> Response {
    user.key(Key::Escape)
}

#[test]
fn closing_a_sheet_goes_back_to_the_page_under_it() {
    type Close = fn(&mut User);
    let sheets: [(Point, Display, &[Close]); 2] = [
        (
            ALGORITHM_NAME,
            Display::Algorithms,
            &[
                |user| drop(user.click(ALGORITHM_NAME)),
                |user| drop(user.click(tile(8))),
                |user| drop(escape(user)),
            ],
        ),
        (
            NAME,
            Display::Presets,
            &[|user| drop(user.click(NAME)), |user| drop(escape(user))],
        ),
    ];
    for (click, place) in places() {
        for (open, sheet, closes) in sheets {
            for close in closes {
                let mut user = User::new();
                user.click(click);
                let selection = user.controls.selection();
                user.click(open);
                assert_eq!(user.view().display, sheet);
                assert_eq!(user.controls.selection(), selection, "it is only passing");
                close(&mut user);
                assert_eq!(user.view().display, place);
            }
        }
        // From one sheet to the other, and only then back.
        let mut user = User::new();
        for at in [click, ALGORITHM_NAME, NAME, ALGORITHM_NAME, NAME, NAME] {
            user.click(at);
        }
        assert_eq!(user.view().display, place);
    }
}

#[test]
fn escape_closes_a_sheet_and_is_the_hosts_again_after_it() {
    for (click, place) in places() {
        for open in [ALGORITHM_NAME, NAME] {
            let mut user = User::new();
            user.click(click);
            assert!(!escape(&mut user).used, "nothing to close");
            user.click(open);
            assert!(escape(&mut user).used);
            assert_eq!(user.view().display, place);
            assert!(!escape(&mut user).used);
        }
    }
    let mut user = User::new();
    user.click(LFO);
    user.click(crate::lfo::TARGET);
    assert!(user.view().targets.is_some());
    assert!(escape(&mut user).used);
    assert_eq!(user.view().targets, None);
    assert_eq!(user.view().display, Display::Page(Page::Lfo));
    assert!(!escape(&mut user).used);
    assert_eq!(user.edits, []);
}

#[test]
fn other_keys_are_the_hosts_while_a_sheet_is_open() {
    let mut user = User::new();
    for open in [ALGORITHM_NAME, NAME] {
        user.click(open);
        assert!(!user.is_typing());
        for key in [Key::Text("a".to_string()), Key::Enter, Key::Left] {
            assert!(!user.key(key).used);
        }
    }
}

#[test]
fn a_number_typed_under_a_sheet_takes_the_first_escape() {
    let mut user = User::new();
    user.click(NAME);
    user.double_click(user.number(asd4op_ui::Knob::Level));
    assert!(escape(&mut user).used);
    assert_eq!(user.typing(), None);
    assert_eq!(user.view().display, Display::Presets);
    assert!(escape(&mut user).used);
    assert_eq!(user.view().display, Display::Envelope);
}

#[test]
fn a_dragged_ring_stays_on_the_page_and_a_click_opens_the_operator() {
    for (click, place) in places() {
        let mut user = User::new();
        user.click(click);
        user.drag(OPERATORS[1], (0.0, -30.0));
        assert_eq!(changed(&user.edits), ["B Level"]);
        assert_eq!(user.view().display, place);
        assert_eq!(user.view().selected, 1, "its knobs are shown where any are");

        user.click(OPERATORS[2]);
        let opened = match place {
            Display::Wave => Display::Wave,
            _ => Display::Envelope,
        };
        assert_eq!(user.view().display, opened);
        assert_eq!(user.view().selected, 2);
        assert_eq!(changed(&user.edits), ["B Level"], "a click moves nothing");
    }
}

#[test]
fn a_ring_can_be_dragged_beside_a_sheet() {
    let mut user = User::new();
    user.click(NAME);
    user.click(ALL_PRESETS);
    user.controls.list_presets(names(&["bell"]));
    user.drag(OPERATORS[1], (0.0, -30.0));
    assert_eq!(user.view().display, Display::Presets);
    assert!(user.click(preset(0)).preset.is_some());

    user.click(LFO);
    user.click(crate::lfo::TARGET);
    user.drag(OPERATORS[1], (0.0, 30.0));
    assert!(user.view().targets.is_some());
    user.click(OPERATORS[1]);
    assert_eq!(user.view().targets, None);
    assert_eq!(user.view().display, Display::Envelope);
}

#[test]
fn a_press_that_ends_without_a_click_opens_nothing() {
    // There and back again is a drag too.
    let mut user = User::new();
    user.click(MAIN);
    let main = user.view().display;
    user.press(OPERATORS[1]);
    assert_eq!(user.view().display, main, "it may become a drag");
    user.move_to(OPERATORS[1] - Vec2::new(0.0, 20.0));
    user.move_to(OPERATORS[1]);
    user.release();
    assert_eq!(user.view().display, main);
    // The release went to another window.
    user.press(OPERATORS[1]);
    user.give(Input::FocusLost);
    user.release();
    assert_eq!(user.view().display, main);
    // A project was loaded meanwhile.
    user.press(OPERATORS[1]);
    let selection = user.controls.selection();
    user.controls.select(selection);
    user.release();
    assert_eq!(user.view().display, main);
}

#[test]
fn an_operator_clicked_beside_a_sheet_over_a_wave_shows_its_wave() {
    let mut user = User::new();
    for at in [WAVE_TAB, NAME, SEARCH, OPERATORS[3]] {
        user.click(at);
    }
    assert_eq!(user.view().display, Display::Wave);
    assert_eq!(user.view().selected, 3);
}
