//! Picking a target. No parameter holds one yet, but any stepped one keeps a number as well:
//! here it is the algorithm.

use crate::user::*;
use asd4op_engine::Target;
use asd4op_engine::params::ALGORITHM;
use asd4op_ui::{Display, Page, Part, Point, Redraw, area};

fn choosing(user: &mut User) {
    user.controls.choose_target(ALGORITHM);
}

/// The middle of a tile, counted from the top left.
pub fn target_tile(user: &User, index: usize) -> Point {
    let sheet = area(Part::Display, &user.view()).unwrap();
    let rows = Target::working().count().div_ceil(5);
    let (column, row) = ((index % 5) as f64, (index / 5) as f64);
    Point::new(
        sheet.x0 + sheet.width() / 5.0 * (column + 0.5),
        sheet.y0 + sheet.height() / rows as f64 * (row + 0.5),
    )
}

#[test]
fn a_new_sound_shows_no_targets() {
    let mut user = User::new();
    assert_eq!(user.view().targets, None);
    for at in [MAIN, ALGORITHM_NAME, OPERATORS[1], LOGO] {
        user.click(at);
        assert_eq!(user.view().targets, None);
    }
}

#[test]
fn a_click_picks_a_target_and_goes_back_to_the_page() {
    // The tiles after them go on with number 20, and the algorithm takes none beyond 12.
    for (index, number) in (1..=10).enumerate() {
        let mut user = User::new();
        user.click(MAIN);
        choosing(&mut user);
        assert_eq!(user.view().targets, Some(Target::PitchC), "number 4 is set");
        user.click(target_tile(&user, index));
        assert_eq!(user.value("Algorithm"), f64::from(number));
        assert_eq!(user.view().targets, None);
        assert_eq!(user.view().display, Display::Page(Page::Main));
        if number == 4 {
            assert_eq!(user.edits, [], "picking what is set is no change");
        } else {
            assert_one_change(&user.edits, "Algorithm");
        }
    }
}

#[test]
fn the_ratios_are_in_the_third_row() {
    for (index, number) in (20..=23).enumerate() {
        let mut user = User::new();
        user.click(LFO);
        user.click(crate::lfo::TARGET);
        user.click(target_tile(&user, 10 + index));
        assert_eq!(user.value("LFO Target"), f64::from(number));
        assert_one_change(&user.edits, "LFO Target");
    }
}

#[test]
fn the_sheet_stays_until_something_is_picked_or_shown_instead() {
    let mut user = User::new();
    user.click(MAIN);
    choosing(&mut user);
    let tiles = Target::working().count();
    if !tiles.is_multiple_of(5) {
        user.click(target_tile(&user, tiles)); // the empty end of the last row
    }
    user.click(EMPTY);
    assert!(user.view().targets.is_some());
    assert_eq!(user.controls.selection().page, Some(Page::Main));

    for place in [MAIN, ALGORITHM_NAME, OPERATORS[2]] {
        choosing(&mut user);
        user.click(place);
        assert_eq!(user.view().targets, None);
    }
    choosing(&mut user);
    let selection = user.controls.selection();
    user.controls.select(selection);
    assert_eq!(user.view().targets, None);
    assert_eq!(user.edits, []);
}

#[test]
fn a_target_that_the_host_changes_moves_on_the_sheet() {
    let mut user = User::new();
    user.click(MAIN);
    let page = user.view();
    choosing(&mut user);
    let before = user.view();
    assert_eq!(Redraw::between(&page, &before), Redraw::All);
    user.automate("Algorithm", 9.0);
    let after = user.view();
    assert_eq!(after.targets, Some(Target::LevelD));
    let redraw = Redraw::between(&before, &after);
    assert_eq!(redraw, Redraw::Parts(vec![Part::Graph, Part::Display]));
}
