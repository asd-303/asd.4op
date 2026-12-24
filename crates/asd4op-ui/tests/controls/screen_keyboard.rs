//! The keyboard along the bottom of the screen and its wheels, played with the pointer.

use crate::user::*;
use asd4op_ui::{Input, KeyboardView, Knob, Part, Play, Played, Point, Redraw, Response, Vec2};

/// The small keyboard in the strip.
const SIGN: Point = Point::new(823.0, 30.0);
const BEND: Point = Point::new(38.0, 591.0);
const MOD_WHEEL: Point = Point::new(122.0, 622.0);
const OCTAVE_DOWN: Point = Point::new(198.0, 602.0);
const OCTAVE_UP: Point = Point::new(254.0, 602.0);
/// From one end of a wheel to the other.
const WHEEL_WAY: f64 = 62.0;

/// In the middle of a white key's width, counted from the left end, at a height of the screen.
fn white(place: u8, y: f64) -> Point {
    Point::new(284.0 + 652.0 / 29.0 * (f64::from(place) + 0.5), y)
}

/// The same for the black key after a white one.
fn black(place: u8, y: f64) -> Point {
    Point::new(284.0 + 652.0 / 29.0 * (f64::from(place) + 1.0), y)
}

fn player() -> User {
    let mut user = User::new();
    user.controls.show_keyboard(true);
    user
}

fn keyboard(user: &User) -> KeyboardView {
    user.view().keyboard.unwrap()
}

#[track_caller]
fn pressed(response: &Response) -> (u8, f32) {
    match response.played[..] {
        [Play::Press { key, velocity }] => (key, velocity),
        ref other => panic!("{other:?}"),
    }
}

#[test]
fn it_is_hidden_until_the_user_asks_for_it() {
    let mut user = User::new();
    assert_eq!(user.view().keyboard, None);
    for at in [white(14, 600.0), BEND, MOD_WHEEL, OCTAVE_UP] {
        assert_eq!(user.press(at).played, []);
        assert_eq!(user.move_to(at - Vec2::new(0.0, 9.0)).played, []);
        assert_eq!(user.release().played, []);
        assert_eq!(user.scroll(at, 1.0).played, []);
    }
    let response = user.click(SIGN);
    assert_eq!(response.keyboard, Some(true));
    assert!(response.edits.is_empty() && user.edits.is_empty());
    assert_eq!(user.view().keyboard, None, "until there is room for it");
    user.controls.show_keyboard(true);
    assert_eq!(user.click(SIGN).keyboard, Some(false));
    assert_eq!(user.click(EMPTY).keyboard, None);
}

#[test]
fn a_click_on_a_key_is_one_note() {
    let mut user = player();
    let response = user.press(white(14, 591.0));
    assert_eq!(pressed(&response), (60, 0.6), "middle C in the middle");
    assert_eq!(response.redraw, Redraw::Parts(vec![Part::Keyboard]));
    assert_eq!(keyboard(&user).played.keys, 1 << 60, "it lights up at once");
    let released = user.release();
    assert_eq!(released.played, [Play::LetGo]);
    assert!(released.used);
    assert_eq!(keyboard(&user).played.keys, 0);
    assert_eq!(user.release().played, []);
    assert!(user.edits.is_empty(), "no parameter is touched");
}

#[test]
fn further_down_is_louder_on_white_and_black_keys() {
    let mut user = player();
    for (at, key) in [
        (white(14, 559.0), 60),
        (white(14, 623.0), 60),
        (black(14, 559.0), 61),
        (black(14, 597.0), 61),
    ] {
        let (pressed, velocity) = pressed(&user.press(at));
        assert_eq!(pressed, key);
        let expected = if at.y < 560.0 { 0.2..0.25 } else { 0.95..1.0 };
        assert!(expected.contains(&velocity), "{velocity} at {at:?}");
        user.release();
    }
}

#[test]
fn a_drag_goes_from_key_to_key() {
    let mut user = player();
    user.press(white(14, 620.0));
    assert_eq!(user.move_to(white(14, 600.0)).played, [], "the same key");
    assert_eq!(pressed(&user.move_to(white(15, 620.0))).0, 62);
    assert_eq!(pressed(&user.move_to(black(15, 580.0))).0, 63);
    assert_eq!(keyboard(&user).played.keys, 1 << 63, "one at a time");
    // Above the keys and beside them the last one goes on.
    assert_eq!(user.move_to(Point::new(600.0, 300.0)).played, []);
    assert_eq!(user.move_to(MOD_WHEEL).played, []);
    assert_eq!(keyboard(&user).played.keys, 1 << 63);
    assert_eq!(user.release().played, [Play::LetGo]);
    assert_eq!(user.move_to(white(3, 600.0)).played, [], "nothing is held");
}

/// Some systems say that the pointer left, others only where it is while a button is held.
#[test]
fn a_key_is_let_go_when_the_pointer_leaves_the_window() {
    let mut user = player();
    let outside = [(480.0, 641.0), (961.0, 600.0), (-1.0, 600.0), (480.0, -1.0)];
    let moves = outside.map(|at| Input::Move {
        at: at.into(),
        modifiers: NONE,
    });
    for leaving in moves.into_iter().chain([Input::PointerLeft]) {
        user.press(white(14, 600.0));
        assert_eq!(user.give(leaving).played, [Play::LetGo]);
        // The button may have gone up out there without a word.
        assert_eq!(user.move_to(white(16, 600.0)).played, []);
        assert_eq!(user.release().played, []);
    }
}

#[test]
fn a_lost_release_does_not_leave_a_key_behind() {
    let mut user = player();
    user.press(white(14, 600.0));
    assert_eq!(user.give(Input::FocusLost).played, [Play::LetGo]);
    user.press(white(14, 600.0));
    let response = user.press(EMPTY);
    assert_eq!(response.played, [Play::LetGo]);
}

#[test]
fn the_octave_buttons_move_the_keys() {
    let mut user = player();
    let lowest = |user: &User| keyboard(user).lowest;
    assert_eq!(lowest(&user), 36);
    user.click(OCTAVE_UP);
    assert_eq!(pressed(&user.press(white(0, 600.0))).0, 48);
    user.release();
    for _ in 0..9 {
        user.click(OCTAVE_UP);
    }
    assert_eq!(pressed(&user.press(white(28, 600.0))).0, 120);
    user.release();
    for _ in 0..9 {
        user.click(OCTAVE_DOWN);
    }
    assert_eq!(pressed(&user.press(white(0, 600.0))).0, 0);
}

#[test]
fn the_modulation_wheel_stays_where_it_is_put() {
    let mut user = player();
    assert_eq!(user.press(MOD_WHEEL).played, [], "a press alone is no move");
    let half = MOD_WHEEL - Vec2::new(0.0, WHEEL_WAY / 2.0);
    assert_eq!(user.move_to(half).played, [Play::ModWheel(0.5)]);
    assert_eq!(user.move_to(half).played, []);
    let far = MOD_WHEEL - Vec2::new(0.0, 500.0);
    assert_eq!(user.move_to(far).played, [Play::ModWheel(1.0)]);
    assert_eq!(user.release().played, []);
    assert_eq!(keyboard(&user).played.mod_wheel, 1.0);

    // Below the window too.
    user.wait(5000);
    user.press(MOD_WHEEL);
    user.move_to(MOD_WHEEL + Vec2::new(0.0, 100.0));
    user.give(Input::PointerLeft);
    assert_eq!(keyboard(&user).played.mod_wheel, 0.0);
    user.release();

    user.wait(5000);
    user.press(MOD_WHEEL);
    let fine = user.move_with(half, SHIFT);
    assert_eq!(fine.played, [Play::ModWheel(0.05)]);
    user.release();
    user.double_click(MOD_WHEEL);
    assert_eq!(keyboard(&user).played.mod_wheel, 0.0);
    assert!(user.edits.is_empty());
}

#[test]
fn the_mouse_wheel_turns_the_modulation_wheel_only() {
    let mut user = player();
    let response = user.scroll(MOD_WHEEL, 2.0);
    assert_eq!(response.played, [Play::ModWheel(0.1)]);
    assert!(response.used);
    assert_eq!(user.scroll(MOD_WHEEL, -9.0).played, [Play::ModWheel(0.0)]);
    assert_eq!(user.scroll(MOD_WHEEL, -1.0).played, [], "at its end");
    for at in [BEND, white(14, 600.0)] {
        assert_eq!(user.scroll(at, 1.0).played, []);
    }
}

#[test]
fn pitch_bend_springs_back() {
    let mut user = player();
    user.press(BEND);
    let up = user.move_to(BEND - Vec2::new(0.0, WHEEL_WAY / 4.0));
    assert_eq!(up.played, [Play::Bend(0.5)]);
    let down = user.move_to(BEND + Vec2::new(0.0, WHEEL_WAY));
    assert_eq!(down.played, [Play::Bend(-1.0)]);
    assert_eq!(user.release().played, [Play::Bend(0.0)]);
    assert_eq!(keyboard(&user).played.bend, 0.0);
    // A click moves nothing, so a wheel that the host has turned stays.
    let played = Played {
        bend: 0.5,
        ..Played::default()
    };
    assert!(user.controls.show_played(played));
    user.press(BEND);
    assert_eq!(user.release().played, []);
    user.press(BEND);
    user.move_to(BEND - Vec2::new(0.0, WHEEL_WAY / 8.0));
    assert_eq!(keyboard(&user).played.bend, 0.75, "from where it stands");
}

#[test]
fn what_the_host_plays_is_shown() {
    let mut user = player();
    let played = Played {
        keys: 1 << 40 | 1 << 127,
        bend: -0.5,
        mod_wheel: 0.25,
    };
    assert!(user.controls.show_played(played));
    assert!(!user.controls.show_played(played), "nothing new");
    user.press(white(14, 600.0));
    assert_eq!(keyboard(&user).played.keys, played.keys | 1 << 60);
    user.controls.show_keyboard(false);
    let other = Played::default();
    assert!(!user.controls.show_played(other), "it is not on the screen");
}

#[test]
fn playing_leaves_the_rest_of_the_screen_alone() {
    let mut user = player();
    user.click(ALGORITHM_NAME);
    let sheet = user.view().display;
    user.press(white(14, 600.0));
    // A key that is held may be dragged over the knobs, which do not show themselves for it, and
    // the keys of the computer still go to the host.
    user.move_to(user.dial(Knob::Level));
    assert_eq!(user.view().pointed, None);
    assert!(!user.key(asd4op_ui::Key::Text("a".into())).used);
    user.release();
    assert_eq!(user.view().display, sheet);
    assert!(user.edits.is_empty());
}
