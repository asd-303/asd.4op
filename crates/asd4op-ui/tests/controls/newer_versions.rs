//! The version under the colours, and the way to a newer one.

use crate::user::*;
use asd4op_ui::{DOWNLOADS, Key, Part, Point, Redraw};

/// The words to click, once the logo was clicked.
const LINK: Point = Point::new(210.0, 84.0);
const VERSION: Point = Point::new(50.0, 84.0);

#[test]
fn the_version_is_the_one_in_cargo_toml() {
    let manifest = include_str!("../../../../Cargo.toml");
    let (_, package) = manifest.split_once("[workspace.package]").unwrap();
    let mut lines = package.lines();
    let version = lines
        .find_map(|line| line.strip_prefix("version = "))
        .unwrap();
    assert_eq!(User::new().view().version, version.trim_matches('"'));
}

#[test]
fn the_page_is_that_of_the_downloads() {
    assert_eq!(DOWNLOADS, "https://asd303.dev/#download");
}

#[test]
fn only_a_click_on_the_link_asks_for_the_page() {
    let mut user = User::new();
    assert!(!user.click(LINK).opens_downloads, "the graph is there");
    assert!(!user.click(LOGO).opens_downloads);
    assert!(!user.move_to(LINK).opens_downloads);
    assert!(!user.click(VERSION).opens_downloads);
    assert!(!user.scroll(LINK, 1.0).opens_downloads);
    assert!(!user.key(Key::Enter).opens_downloads);
    assert!(user.view().colours_open);

    assert!(user.click(LINK).opens_downloads);
    assert!(!user.move_to(EMPTY).opens_downloads, "it is asked for once");
    assert!(user.view().colours_open, "there is room for the address");
    assert_eq!(user.edits, []);
}

#[test]
fn a_double_click_asks_once() {
    let mut user = User::new();
    user.click(LOGO);
    user.wait(5000);
    assert!(user.press(LINK).opens_downloads);
    user.release();
    user.wait(150);
    assert!(!user.press(LINK).opens_downloads);
    user.release();
    assert!(user.click(LINK).opens_downloads);
}

#[test]
fn what_lies_under_it_is_not_clicked() {
    let mut user = User::new();
    // One operator above the other, the topmost under the line.
    user.automate("Algorithm", 1.0);
    user.click(LOGO);
    for x in [30.0, 130.0, 146.0, 260.0] {
        user.click(Point::new(x, 84.0));
        assert_eq!(user.view().selected, 0, "at {x}");
        assert!(user.view().colours_open, "at {x}");
    }
}

#[test]
fn the_address_takes_the_place_of_the_link_until_the_colours_close() {
    let mut user = User::new();
    user.click(LOGO);
    user.click(LINK);
    let before = user.view();
    user.controls.show_downloads_address();
    let strip = Redraw::Parts(vec![Part::Strip]);
    assert_eq!(Redraw::between(&before, &user.view()), strip);
    assert!(user.view().shows_address);
    assert!(!user.click(LINK).opens_downloads, "it is only text");
    assert!(user.view().shows_address);

    user.key(Key::Escape);
    user.click(LOGO);
    assert!(!user.view().shows_address);
    assert!(user.click(LINK).opens_downloads, "another try");
}

#[test]
fn an_address_that_comes_too_late_changes_nothing() {
    let mut user = User::new();
    let before = user.view();
    user.controls.show_downloads_address();
    assert_eq!(user.view(), before);
    user.click(LOGO);
    assert!(!user.view().shows_address);
}
