//! Alt and a drag from one operator onto another copies it; Alt and a click still switches.

use crate::user::*;
use crate::wave::WAVE_TAB;
use asd4op_engine::params::{PARAMS, choices, operator_params};
use asd4op_engine::wave::starting_levels;
use asd4op_engine::{Levels, NUM_OPS, Shape};
use asd4op_ui::{Edit, Input, Key, Knob, Point, Vec2};

/// A user whose operators differ in every setting and in their drawn waves.
fn with_different_operators() -> (User, [Levels; NUM_OPS]) {
    let mut user = User::new();
    for x in 0..NUM_OPS {
        for (n, id) in operator_params(x).enumerate() {
            let def = PARAMS.iter().find(|def| def.id == id).unwrap();
            let steps = def.max - def.min;
            let value = if def.kind.is_stepped() {
                def.min + ((x + n) as f64) % (steps + 1.0)
            } else {
                def.min + steps * (0.1 + 0.2 * x as f64 + 0.003 * n as f64)
            };
            user.automate(def.name, value);
        }
    }
    let shapes = [Shape::Sine, Shape::Saw, Shape::Square, Shape::Triangle];
    let drawn = shapes.map(starting_levels);
    user.controls.show_drawn(drawn);
    // The operators keep their places.
    user.automate("Algorithm", 4.0);
    (user, drawn)
}

fn settings(user: &User, x: usize) -> Vec<f64> {
    let names = operator_params(x).map(|id| PARAMS.iter().find(|def| def.id == id).unwrap().name);
    names.map(|name| user.value(name)).collect()
}

/// The settings that a copy of one operator has as another one: all of them, but for a leader that
/// cannot restart that one, which leaves it off.
fn copied(user: &User, from: usize, to: usize) -> Vec<f64> {
    let own = settings(user, from).into_iter().zip(operator_params(to));
    own.map(|(value, id)| match choices(id) {
        Some(choices) if !choices.contains(&value) => 0.0,
        _ => value,
    })
    .collect()
}

fn alt_drag(user: &mut User, from: Point, to: Point) {
    user.wait(5000);
    user.press_with(from, ALT);
    for step in 1..=5 {
        user.move_with(from + (to - from) * (f64::from(step) / 5.0), ALT);
    }
}

#[test]
fn a_copied_operator_has_every_value_and_the_wave_of_the_first() {
    for from in 0..NUM_OPS {
        for to in (0..NUM_OPS).filter(|to| *to != from) {
            let (mut user, drawn) = with_different_operators();
            let before: Vec<Vec<f64>> = (0..NUM_OPS).map(|x| settings(&user, x)).collect();
            assert_ne!(before[from], before[to]);
            alt_drag(&mut user, OPERATORS[from], OPERATORS[to]);
            assert_eq!(user.edits, [], "nothing before it is let go");
            let response = user.release();
            assert!(response.used);
            for (x, before) in before.iter().enumerate() {
                let expected = if x == to {
                    &copied(&user, from, to)
                } else {
                    before
                };
                assert_eq!(&settings(&user, x), expected, "{from} to {to}: {x}");
            }
            assert_eq!(response.drawn, Some((to, drawn[from])));
            assert!(response.drawing_done);
            assert_eq!(user.view().drawn[to], drawn[from]);
            assert_eq!(user.view().selected, 0, "it does not select");
        }
    }
}

#[test]
fn a_copy_is_one_change_in_which_everything_is_held_together() {
    let (mut user, _) = with_different_operators();
    alt_drag(&mut user, OPERATORS[1], OPERATORS[2]);
    let edits = user.release().edits;
    assert!(user.all_ended());
    let begun = edits.iter().take_while(|e| matches!(e, Edit::Begin(_)));
    let begun = begun.count();
    assert!(begun > 10);
    assert_eq!(edits.len(), 3 * begun);
    let (sets, ends) = edits[begun..].split_at(begun);
    assert!(sets.iter().all(|e| matches!(e, Edit::Set(..))));
    assert!(ends.iter().all(|e| matches!(e, Edit::End(_))));

    // Once more there is nothing left to change.
    alt_drag(&mut user, OPERATORS[1], OPERATORS[2]);
    let response = user.release();
    assert_eq!((response.edits, response.drawn), (vec![], None));
    assert!(!response.drawing_done);
}

#[test]
fn let_go_elsewhere_nothing_is_copied_or_switched() {
    let elsewhere = [Point::new(146.0, 380.0), EMPTY, Point::new(600.0, 180.0)];
    // Back on the first one too: it was no click.
    for to in elsewhere.into_iter().chain([OPERATORS[1]]) {
        let (mut user, _) = with_different_operators();
        alt_drag(&mut user, OPERATORS[1], Point::new(100.0, 380.0));
        user.move_with(to, ALT);
        let response = user.release();
        assert!(response.used);
        assert_eq!((response.edits, response.drawn), (vec![], None), "{to:?}");
        assert_eq!(user.view().copying, None);
    }
    // The window lost the pointer or the keyboard on the way.
    let (mut user, _) = with_different_operators();
    alt_drag(&mut user, OPERATORS[1], OPERATORS[2]);
    assert_eq!(user.give(Input::FocusLost).edits, []);
    assert_eq!(user.release().edits, []);
}

#[test]
fn the_screen_shows_what_is_copied_where() {
    let (mut user, _) = with_different_operators();
    user.press_with(OPERATORS[1], ALT);
    assert_eq!(user.view().copying, None, "it may be a click");
    let away = Point::new(100.0, 380.0);
    user.move_with(away, ALT);
    let copying = user.view().copying.unwrap();
    assert_eq!((copying.from, copying.to, copying.at), (1, None, away));
    user.move_with(OPERATORS[2] + Vec2::new(5.0, 20.0), ALT);
    assert_eq!(user.view().copying.unwrap().to, Some(2));
    // On the way over a knob, the knob is not pointed at, and the wheel does not turn it.
    let dial = user.dial(Knob::Coarse);
    user.move_with(dial, ALT);
    assert_eq!(user.scroll(dial, 1.0).edits, []);
    user.release();
}

#[test]
fn a_press_with_alt_stays_on_the_page() {
    for place in [MAIN, ALGORITHM_NAME, WAVE_TAB] {
        let (mut user, _) = with_different_operators();
        user.click(place);
        let display = user.view().display;
        alt_drag(&mut user, OPERATORS[1], OPERATORS[2]);
        // A sheet stays open too: the key is no use for it now.
        user.key(Key::Escape);
        user.release();
        assert_eq!(settings(&user, 2), copied(&user, 1, 2));
        user.press_with(OPERATORS[3], ALT);
        user.release();
        assert_eq!(user.view().display, display, "{place:?}");
        assert_eq!(user.view().selected, 0);
    }
}

#[test]
fn a_project_loaded_during_the_press_is_left_as_it_is() {
    for to in [OPERATORS[1], OPERATORS[2]] {
        let (mut user, _) = with_different_operators();
        user.press_with(OPERATORS[1], ALT);
        user.move_with(to, ALT);
        let selection = user.controls.selection();
        user.controls.select(selection);
        let response = user.release();
        assert_eq!((response.edits, response.drawn), (vec![], None));
    }
}
