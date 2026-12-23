//! The matrix page: two targets with amounts for each source.

use crate::user::*;
use asd4op_engine::params::matrix_amount;
use asd4op_engine::{MatrixSource, ROUTES, Target};
use asd4op_ui::{Display, Key, Knob, Page, Part, Point, Redraw, area};

/// The name of a slot's target on the page. The rows are the sources.
pub fn target_name(row: usize, route: usize) -> Point {
    Point::new(440.0 + 260.0 * route as f64, 136.0 + 82.0 * row as f64)
}

/// The middle of a slot's slider, where its handle stands at 0 %.
fn slider(row: usize, route: usize) -> Point {
    Point::new(538.0 + 260.0 * route as f64, 163.0 + 82.0 * row as f64)
}

fn number(row: usize, route: usize) -> Point {
    Point::new(630.0 + 260.0 * route as f64, 136.0 + 82.0 * row as f64)
}

fn knob(row: usize, route: usize) -> Knob {
    Knob::OfPage {
        param: matrix_amount(MatrixSource::ALL[row], route),
        name: "amount",
    }
}

fn names(row: usize, route: usize) -> (String, String) {
    let source = ["Velocity", "Key", "Aftertouch", "Bend", "Mod Wheel"][row];
    let name = |what| format!("{source} {what} {}", route + 1);
    (name("Target"), name("Amount"))
}

fn slots() -> impl Iterator<Item = (usize, usize)> {
    (0..MatrixSource::COUNT).flat_map(|row| (0..ROUTES).map(move |route| (row, route)))
}

fn on_page() -> User {
    let mut user = User::new();
    user.click(MATRIX);
    assert_eq!(user.view().display, Display::Page(Page::Matrix));
    user
}

/// The first tile of the sheet: the pitch of all operators.
fn first_tile(user: &User) -> Point {
    let sheet = area(Part::Display, &user.view()).unwrap();
    Point::new(sheet.x0 + 20.0, sheet.y0 + 20.0)
}

#[test]
fn a_click_on_a_target_opens_the_sheet_and_the_next_one_picks() {
    for (row, route) in slots() {
        let (target, _) = names(row, route);
        let mut user = on_page();
        user.click(target_name(row, route));
        assert_eq!(user.view().targets, Some(Target::None), "{target}");
        user.click(first_tile(&user));
        assert_eq!(user.view().targets, None);
        assert_eq!(user.view().display, Display::Page(Page::Matrix));
        assert_eq!(changed(&user.edits), [target.as_str()]);
        assert_one_change(&user.edits, &target);
        assert_eq!(user.value(&target), f64::from(Target::Pitch.number()));
        let picked = user.view().patch.matrix.0[row][route].target;
        assert_eq!(picked, Target::Pitch);
    }
}

#[test]
fn without_a_target_all_of_the_line_opens_the_sheet() {
    let mut user = on_page();
    user.click(number(2, 1));
    assert!(user.view().targets.is_some());
}

#[test]
fn the_handle_of_an_amount_stays_under_the_pointer() {
    for (row, route) in slots() {
        let (_, amount) = names(row, route);
        let mut user = on_page();
        // The handle has 224 pixels from -100 to 100 %.
        user.drag(slider(row, route), (56.0, 0.0));
        assert_eq!(changed(&user.edits), [amount.as_str()]);
        assert_one_change(&user.edits, &amount);
        assert!((user.value(&amount) - 0.5).abs() < 1e-6);
        assert_eq!(user.text(knob(row, route)), "+50 %");
        user.drag(slider(row, route), (-112.0, 40.0));
        assert_eq!(user.text(knob(row, route)), "−50 %");
        user.drag(slider(row, route), (-400.0, 0.0));
        assert_eq!(user.text(knob(row, route)), "−100 %");
    }
}

#[test]
fn the_wheel_and_shift_work_on_amounts_too() {
    let mut user = on_page();
    user.scroll(slider(1, 0), 5.0);
    user.wait(1000);
    user.pass_time();
    assert_one_change(&user.edits, "Key Amount 1");
    assert_eq!(user.text(knob(1, 0)), "+10 %");
    user.drag_with(slider(4, 1), (56.0, 0.0), SHIFT);
    assert_eq!(user.text(knob(4, 1)), "+5 %");
}

#[test]
fn an_amount_can_be_typed() {
    let mut user = on_page();
    user.automate("Bend Target 2", f64::from(Target::FmDepth.number()));
    user.double_click(number(3, 1));
    assert_eq!(user.typing().as_deref(), Some("0 %"));
    user.write("-35");
    user.key(Key::Enter);
    assert_one_change(&user.edits, "Bend Amount 2");
    assert_eq!(user.text(knob(3, 1)), "−35 %");

    // The host takes the target away, and the number with it.
    user.double_click(number(3, 1));
    assert!(user.typing().is_some());
    user.automate("Bend Target 2", 0.0);
    assert_eq!(user.typing(), None);
}

#[test]
fn the_page_follows_the_host_and_draws_only_its_panel_again() {
    let mut user = on_page();
    for (row, route) in slots() {
        for name in <[String; 2]>::from(names(row, route)) {
            let before = user.view();
            user.automate(&name, 1.0);
            let after = user.view();
            let redraw = Redraw::between(&before, &after);
            assert_eq!(redraw, Redraw::Parts(vec![Part::Display]), "{name}");
        }
    }
}

#[test]
fn nothing_of_the_page_can_be_reached_through_the_sheet_over_it() {
    let mut user = on_page();
    user.click(target_name(0, 0));
    user.scroll(slider(0, 0), 3.0);
    user.drag(slider(3, 0), (60.0, 0.0));
    assert!(
        changed(&user.edits)
            .iter()
            .all(|name| *name == "Velocity Target 1")
    );
}

#[test]
fn a_target_that_does_not_work_shows_as_none_and_is_kept() {
    let mut user = on_page();
    for number in [Target::COUNT as f64, 31.0] {
        user.automate("Velocity Target 1", number);
        assert_eq!(user.view().patch.matrix.0[0][0].target, Target::None);
        user.click(target_name(0, 0));
        assert_eq!(user.view().targets, Some(Target::None));
        user.click(MATRIX);
        user.drag(slider(0, 0), (20.0, 0.0));
        assert_eq!(user.value("Velocity Target 1"), number);
    }
}
