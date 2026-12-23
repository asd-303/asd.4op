//! The LFO's steps: their bars on its page.

use crate::lfo::{SHAPES, STEPS, SYNC, TARGET};
use crate::user::*;
use asd4op_engine::MAX_STEPS;
use asd4op_engine::params::LFO_STEP_BASE;
use asd4op_ui::{Bars, Edit, Input, Key, Knob, Part, Point, Redraw, step_bars};

fn on_the_steps() -> User {
    let mut user = User::new();
    user.click(LFO);
    user.click(STEPS);
    user.edits.clear();
    user
}

fn bars(user: &User) -> Bars {
    step_bars(&user.view()).expect("the bars are shown")
}

/// Where a step's bar ends at a level, -1..=1.
fn at(user: &User, place: usize, level: f64) -> Point {
    let bars = bars(user);
    let y = bars.plot.center().y - bars.plot.height() / 2.0 * level;
    Point::new(bars.bar(place).center().x, y)
}

fn levels(user: &User) -> Vec<f64> {
    let level = |step| user.value(&format!("LFO Step {step}"));
    // As they read, in whole percent.
    (1..=MAX_STEPS)
        .map(|step| (level(step) * 100.0).round() / 100.0)
        .collect()
}

/// `levels` and then steps at 0.
fn padded(levels: &[f64]) -> Vec<f64> {
    let mut all = levels.to_vec();
    all.resize(MAX_STEPS, 0.0);
    all
}

#[test]
fn the_steps_are_picked_beside_the_shapes_and_left_for_any_of_them() {
    let mut user = User::new();
    user.click(LFO);
    user.automate("LFO Shape", 2.0);
    assert!(step_bars(&user.view()).is_none());
    user.edits.clear();
    user.click(STEPS);
    assert_eq!(changed(&user.edits), ["LFO Steps On"]);
    assert_eq!(bars(&user).count, MAX_STEPS);
    assert_eq!(levels(&user), padded(&[]));
    user.edits.clear();
    user.click(STEPS);
    assert_eq!(user.edits, [], "they are picked already");

    // Back to the shape from before, which has no change of its own to make.
    user.click(SHAPES[2]);
    assert_eq!(changed(&user.edits), ["LFO Steps On"]);
    assert_eq!(user.value("LFO Steps On"), 0.0);
    user.click(STEPS);
    user.edits.clear();
    user.click(SHAPES[3]);
    assert_eq!(changed(&user.edits), ["LFO Shape", "LFO Steps On"]);
    assert_eq!(user.value("LFO Shape"), 3.0);
    assert!(step_bars(&user.view()).is_none());
}

#[test]
fn a_drag_across_the_bars_draws_them() {
    let mut user = on_the_steps();
    let riff = [0.0, 0.12, 0.19, 0.38, 0.69, -1.0, 1.0];
    user.press(at(&user, 0, riff[0]));
    for (place, level) in riff.into_iter().enumerate() {
        user.move_to(at(&user, place, level));
    }
    assert!(!user.all_ended(), "the host waits until it is let go");
    user.release();
    assert!(user.all_ended());
    assert_eq!(levels(&user), padded(&riff));
    for step in 2..=7 {
        assert_one_change(&user.edits, &format!("LFO Step {step}"));
    }
    assert_eq!(changed(&user.edits).len(), 6, "the first one stays at 0");
}

#[test]
fn a_fast_drag_leaves_no_bar_out() {
    for (from, to) in [((1, -0.5), (6, 0.5)), ((6, 0.5), (1, -0.5))] {
        let mut user = on_the_steps();
        user.press(at(&user, from.0, from.1));
        user.move_to(at(&user, to.0, to.1));
        user.release();
        let expected = [0.0, -0.5, -0.3, -0.1, 0.1, 0.3, 0.5];
        assert_eq!(levels(&user), padded(&expected));
        assert!(user.all_ended());
    }
}

#[test]
fn a_drag_past_the_ends_stops_at_the_last_bar_and_the_whole_level() {
    let mut user = on_the_steps();
    let plot = bars(&user).plot;
    user.press(at(&user, 14, 0.2));
    user.move_to(Point::new(plot.x1 + 30.0, plot.y0 - 50.0));
    user.release();
    let levels = levels(&user);
    assert_eq!((levels[14], levels[15]), (0.2, 1.0));
}

#[test]
fn a_double_click_puts_a_bar_back_to_0() {
    let mut user = on_the_steps();
    user.automate("LFO Step 5", 0.5);
    user.automate("LFO Step 6", 0.5);
    let bar = at(&user, 4, -0.75);
    user.click(bar);
    assert_eq!(user.value("LFO Step 5"), -0.75);
    user.wait(150);
    user.press(bar);
    user.release();
    assert_eq!(user.value("LFO Step 5"), 0.0);
    assert_eq!(user.value("LFO Step 6"), 0.5);
    assert!(user.all_ended());

    // Two slow clicks draw twice, and so do two on neighbours.
    user.click(bar);
    user.click(bar);
    assert_eq!(user.value("LFO Step 5"), -0.75);
    user.wait(150);
    user.press(at(&user, 5, -0.75));
    user.release();
    assert_eq!(user.value("LFO Step 6"), -0.75);
}

#[test]
fn a_stroke_is_not_the_first_click_of_two() {
    let mut user = on_the_steps();
    let bar = at(&user, 4, 0.5);
    user.press(bar);
    user.move_to(at(&user, 6, 0.5));
    user.move_to(bar);
    user.release();
    user.wait(100);
    user.press(bar);
    user.release();
    assert_eq!(user.value("LFO Step 5"), 0.5);
}

#[test]
fn as_many_bars_as_steps_are_shown() {
    let mut user = on_the_steps();
    for (typed, count) in [("5", 5), ("1", 1), ("40", 16), ("0", 1), ("12", 12)] {
        user.enter(Knob::LFO_STEPS, typed);
        assert_eq!(user.text(Knob::LFO_STEPS), count.to_string());
        assert_eq!(bars(&user).count, count);
    }
    // The last of them reaches to the right end.
    let bars = bars(&user);
    assert_eq!(bars.place_at(bars.plot.x1 - 1.0), 11);
}

#[test]
fn the_pointer_shows_which_step_it_is_on() {
    let mut user = on_the_steps();
    assert_eq!(user.view().step, None);
    user.move_to(at(&user, 7, 0.4));
    assert_eq!(user.view().step, Some(7));
    // While it draws, wherever the pointer goes.
    user.press(at(&user, 7, 0.4));
    user.move_to(Point::new(at(&user, 9, 0.0).x, 5.0));
    assert_eq!(user.view().step, Some(9));
    user.release();
    assert_eq!(user.view().step, None);
    user.move_to(at(&user, 7, 0.4));
    user.give(Input::PointerLeft);
    assert_eq!(user.view().step, None);
}

#[test]
fn nothing_else_changes_while_a_stroke_is_held() {
    let mut user = on_the_steps();
    user.press(at(&user, 2, 0.5));
    let edits = user.edits.len();
    user.scroll(user.dial(Knob::LFO_AMOUNT), 1.0);
    user.key(Key::Enter);
    assert_eq!(user.edits.len(), edits);
    // The window loses the pointer in the middle of it.
    user.give(Input::FocusLost);
    assert!(user.all_ended());
    user.move_to(at(&user, 5, 0.5));
    assert_eq!(user.value("LFO Step 6"), 0.0);
}

#[test]
fn a_page_that_goes_away_under_a_stroke_ends_it_well() {
    let mut user = on_the_steps();
    user.press(at(&user, 2, 0.5));
    user.automate("LFO Steps On", 0.0);
    user.move_to(Point::new(700.0, 200.0));
    user.release();
    assert!(user.all_ended());
    assert_eq!(changed(&user.edits), ["LFO Step 3"]);
}

#[test]
fn the_bars_make_way_for_the_sheet_of_targets() {
    let mut user = on_the_steps();
    user.click(TARGET);
    assert!(step_bars(&user.view()).is_none());
}

#[test]
fn only_what_changes_is_drawn_again() {
    let mut user = on_the_steps();
    user.click(SYNC);
    let mut redraw = |act: &dyn Fn(&mut User)| {
        let before = user.view();
        act(&mut user);
        Redraw::between(&before, &user.view())
    };
    let parts = |parts: &[Part]| Redraw::Parts(parts.to_vec());
    let page = Part::Display;
    assert_eq!(
        redraw(&|user| user.automate("LFO Step 4", 0.3)),
        parts(&[page])
    );
    // The page says how long a step is.
    assert_eq!(
        redraw(&|user| user.automate("LFO Synced Rate", 18.0)),
        parts(&[page, Part::Knob(Knob::LFO_SYNCED_RATE)])
    );
    assert_eq!(
        redraw(&|user| user.automate("LFO Step Count", 8.0)),
        parts(&[page, Part::Knob(Knob::LFO_STEPS)])
    );
    assert_eq!(
        redraw(&|user| {
            user.click(at(user, 1, 0.5));
        }),
        parts(&[page])
    );
    assert_eq!(
        redraw(&|user| user.automate("LFO Fade In", 0.3)),
        parts(&[Part::Knob(Knob::LFO_FADE_IN)])
    );
}

#[test]
fn the_edits_name_the_step_that_is_drawn() {
    let mut user = on_the_steps();
    user.click(at(&user, 15, -0.42));
    let id = LFO_STEP_BASE + 15;
    assert_eq!(
        user.edits,
        [Edit::Begin(id), Edit::Set(id, -0.42), Edit::End(id)]
    );
}
