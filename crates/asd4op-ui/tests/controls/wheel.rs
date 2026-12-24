use crate::user::*;
use crate::wave::WAVE_TAB;
use asd4op_engine::params::param;
use asd4op_ui::{Edit, Input, Knob, Point, Vec2};

#[track_caller]
fn assert_near(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 1e-6, "{actual}, not {expected}");
}

#[test]
fn the_wheel_nudges_the_knob_under_it_and_shift_makes_smaller_steps() {
    let mut user = User::new();
    for (place, steps, modifiers, expected) in [
        (user.dial(Knob::Sustain), 1.0, NONE, 0.61),
        (user.number(Knob::Sustain), 2.0, NONE, 0.63),
        (user.dial(Knob::Sustain), -3.0, NONE, 0.60),
        (user.dial(Knob::Sustain), 1.0, SHIFT, 0.601),
        (user.dial(Knob::Sustain), -1.0, SHIFT, 0.60),
        (user.dial(Knob::Sustain), 0.25, NONE, 0.6025),
    ] {
        assert!(user.scroll_with(place, steps, modifiers).used);
        assert_near(user.value("A Sustain"), expected);
    }
    assert_eq!(changed(&user.edits), ["A Sustain"]);
}

#[test]
fn one_turn_is_one_change_that_ends_after_a_pause() {
    let mut user = User::new();
    let dial = user.dial(Knob::Sustain);
    for _ in 0..30 {
        user.scroll(dial, 1.0);
        user.wait(100);
        user.pass_time();
    }
    assert!(!user.all_ended());
    user.wait(1000);
    user.pass_time();
    assert_one_change(&user.edits, "A Sustain");
    assert!(!user.controls.wheel_turns());

    // The next turn is a change of its own, even if no one said that time has passed.
    user.scroll(dial, -1.0);
    user.wait(1000);
    user.scroll(dial, -1.0);
    assert_eq!(changed(&user.edits), ["A Sustain"; 3]);
}

#[test]
fn everything_else_the_user_does_ends_a_turn() {
    let sustain = |user: &mut User| user.scroll(user.dial(Knob::Sustain), 1.0);
    let mut user = User::new();
    sustain(&mut user);
    user.scroll(user.dial(Knob::Feedback), 1.0);
    assert_eq!(changed(&user.edits), ["A Sustain", "A Feedback"]);
    assert_one_change(&user.edits, "A Sustain");

    // `give` checks that a drag of the same knob does not begin it twice.
    for place in [user.dial(Knob::Sustain), OPERATORS[1], EMPTY] {
        let mut user = User::new();
        sustain(&mut user);
        user.press(place);
        assert_one_change(&user.edits, "A Sustain");
        user.move_to(place - Vec2::new(0.0, 30.0));
        user.release();
        assert!(user.all_ended());
    }

    let mut user = User::new();
    sustain(&mut user);
    user.give(Input::FocusLost);
    assert_one_change(&user.edits, "A Sustain");
}

#[test]
fn the_wheel_stops_at_both_ends() {
    let mut user = User::new();
    let dial = user.dial(Knob::Sustain);
    for (steps, end) in [(1000.0, 1.0), (-1000.0, 0.0)] {
        user.scroll(dial, steps);
        assert_eq!(user.value("A Sustain"), end);
        user.wait(5000);
        user.pass_time();
        user.edits.clear();
        user.scroll(dial, steps);
        assert_eq!(user.edits, [], "it is there already");
    }
    // It turns back at once, however far the wheel went on.
    user.scroll(dial, 1.0);
    assert_near(user.value("A Sustain"), 0.01);
}

#[test]
fn a_stepped_knob_moves_by_whole_steps_and_small_ones_add_up() {
    let mut user = User::new();
    let dial = user.dial(Knob::Coarse);
    user.scroll(dial, 1.0);
    assert_eq!(user.value("A Coarse"), 2.0);
    user.scroll_with(dial, 1.0, SHIFT);
    assert_eq!(user.value("A Coarse"), 3.0);
    for _ in 0..9 {
        user.scroll(dial, 0.1);
    }
    assert_eq!(user.value("A Coarse"), 3.0);
    user.scroll(dial, 0.1);
    assert_eq!(user.value("A Coarse"), 4.0);
    for _ in 0..4 {
        user.scroll(dial, -0.25);
    }
    assert_eq!(user.value("A Coarse"), 3.0);
    user.scroll(dial, -50.0);
    assert_eq!(user.value("A Coarse"), 0.0);

    // What is left of an earlier turn does not count.
    user.scroll(dial, 0.9);
    user.wait(5000);
    user.scroll(dial, 0.9);
    assert_eq!(user.value("A Coarse"), 0.0);
}

#[test]
fn the_wheel_does_nothing_where_there_is_no_knob() {
    let mut user = User::new();
    let off_screen = Point::new(-50.0, 9000.0);
    for place in [EMPTY, OPERATORS[1], NEXT, LOGO, off_screen] {
        assert!(!user.scroll(place, 1.0).used, "{place:?}");
    }
    let dial = user.dial(Knob::Sustain);
    for odd in [f64::NAN, f64::INFINITY] {
        user.scroll(dial, odd);
        user.scroll(Point::new(odd, dial.y), 1.0);
    }
    assert_eq!(user.edits, []);
}

#[test]
fn the_wheel_does_nothing_while_something_is_held_or_typed() {
    let mut user = User::new();
    let (dial, other) = (user.dial(Knob::Sustain), user.dial(Knob::Feedback));
    user.press(dial);
    for place in [dial, other] {
        user.scroll(place, 1.0);
    }
    assert_eq!(user.edits, [], "held, but not moved yet");
    user.move_to(dial - Vec2::new(0.0, 21.0));
    let dragged = user.value("A Sustain");
    for place in [dial, other] {
        user.scroll(place, 1.0);
    }
    assert_eq!(user.value("A Sustain"), dragged);
    user.release();
    assert_eq!(changed(&user.edits), ["A Sustain"]);

    user.edits.clear();
    user.double_click(user.number(Knob::Sustain));
    for place in [dial, other] {
        user.scroll(place, 1.0);
    }
    assert_eq!(user.edits, []);
    assert!(user.typing().is_some(), "still typing");
}

#[test]
fn the_wheel_follows_a_value_that_the_host_moves() {
    let mut user = User::new();
    let dial = user.dial(Knob::Sustain);
    user.scroll(dial, 1.0);
    user.automate("A Sustain", 0.2);
    user.scroll(dial, 1.0);
    assert_near(user.value("A Sustain"), 0.21);

    // The knob under the wheel becomes another one, and the first change still ends.
    let coarse = user.dial(Knob::Coarse);
    user.scroll(coarse, 1.0);
    user.automate("A Fixed", 1.0);
    user.scroll(coarse, 1.0);
    user.give(Input::FocusLost);
    assert!(user.all_ended());
    let expected = ["A Sustain", "A Coarse", "A Fixed Freq"];
    assert_eq!(changed(&user.edits), expected);
}

#[test]
fn every_knob_can_be_turned_with_the_wheel() {
    let mut user = User::new();
    user.click(OPERATORS[1]);
    for (knob, name) in [
        (Knob::Attack, "B Attack"),
        (Knob::Decay, "B Decay"),
        (Knob::Release, "B Release"),
        (Knob::Fine, "B Fine"),
        (Knob::Level, "B Level"),
        (Knob::Feedback, "B Feedback"),
        (Knob::Phase, "B Phase"),
    ] {
        if knob == Knob::Phase {
            user.click(WAVE_TAB);
        }
        user.edits.clear();
        user.automate(name, param(id(name)).min);
        user.scroll(user.dial(knob), 1.0);
        assert!(matches!(user.edits[..], [.., Edit::Begin(own), Edit::Set(..)] if own == id(name)));
    }
    user.click(MAIN);
    user.edits.clear();
    user.scroll(user.dial(Knob::VOLUME), -1.0);
    assert_eq!(changed(&user.edits), ["Gain"]);
}
