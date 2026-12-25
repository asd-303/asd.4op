//! The knob for the operator that restarts another one: it has a step for each that can, and no other.

use crate::user::*;
use crate::wave::{SHAPES, WAVE_TAB};
use asd4op_engine::{NUM_OPS, OP_D};
use asd4op_ui::{Knob, Part, area};

const NAMES: [&str; NUM_OPS] = ["A Sync", "B Sync", "C Sync", "D Sync"];

fn on_the_wave_of(operator: usize) -> User {
    let mut user = User::new();
    user.click(OPERATORS[operator]);
    user.click(WAVE_TAB);
    user
}

/// What it reads and stands for, step by step.
const STEPS: [&[(&str, f64)]; 3] = [
    &[("off", 0.0), ("B", 2.0), ("C", 3.0), ("D", 4.0)],
    &[("off", 0.0), ("C", 3.0), ("D", 4.0)],
    &[("off", 0.0), ("D", 4.0)],
];

#[test]
fn it_stands_right_after_the_phase_of_every_wave_but_the_last_operators() {
    for operator in 0..NUM_OPS {
        for shape in SHAPES {
            let mut user = on_the_wave_of(operator);
            user.click(shape);
            if operator == OP_D {
                assert_eq!(area(Part::Knob(Knob::Sync), &user.view()), None);
                continue;
            }
            let (phase, sync) = (user.dial(Knob::Phase), user.dial(Knob::Sync));
            assert!(phase.x < sync.x && phase.y == sync.y);
            assert_eq!(user.text(Knob::Sync), "off");
        }
    }
}

#[test]
fn the_wheel_and_a_drag_go_through_the_operators_that_can_lead() {
    for (operator, steps) in STEPS.into_iter().enumerate() {
        let mut user = on_the_wave_of(operator);
        let (dial, name) = (user.dial(Knob::Sync), NAMES[operator]);
        let last = (steps.len() - 1) as f32;
        for (place, (text, value)) in steps.iter().enumerate() {
            assert_eq!(user.text(Knob::Sync), *text);
            assert_eq!(user.value(name), *value);
            let position = user.view().readouts[Knob::Sync].position;
            assert_eq!(position, place as f32 / last, "{name} {text}");
            user.scroll(dial, 1.0);
        }
        user.scroll(dial, -1.0);
        assert_eq!(user.value(name), steps[steps.len() - 2].1);

        // The wheel has stopped.
        user.wait(5000);
        user.pass_time();
        // From one end to the other, as with every knob.
        for (way, (_, value)) in [(-200.0, steps[steps.len() - 1]), (200.0, steps[0])] {
            user.edits.clear();
            user.drag(dial, (0.0, way));
            assert_eq!(user.value(name), value);
            assert_eq!(changed(&user.edits), [name]);
            assert_one_change(&user.edits, name);
        }
        user.drag(dial, (0.0, -200.0));
        user.double_click(dial);
        assert_eq!(user.value(name), 0.0);
    }
}

#[test]
fn a_letter_can_be_typed_if_that_operator_can_lead() {
    let mut user = on_the_wave_of(1);
    for (text, value) in [("C", 3.0), ("d", 4.0), ("off", 0.0), ("c", 3.0)] {
        user.enter(Knob::Sync, text);
        assert_eq!(user.value("B Sync"), value, "{text}");
    }
    for text in ["A", "B", "E", "3"] {
        user.edits.clear();
        user.enter(Knob::Sync, text);
        assert_eq!(user.edits, [], "{text}");
        assert_eq!(user.value("B Sync"), 3.0);
    }
}

/// A host may send any number of the range.
#[test]
fn a_leader_that_does_nothing_reads_as_off() {
    let mut user = on_the_wave_of(1);
    for value in [1.0, 2.0] {
        user.automate("B Sync", value);
        assert_eq!(user.text(Knob::Sync), "off");
        assert_eq!(user.view().readouts[Knob::Sync].position, 0.0);
        user.scroll(user.dial(Knob::Sync), 1.0);
        assert_eq!(user.text(Knob::Sync), "C");
    }
    user.automate("B Sync", 3.9);
    assert_eq!(user.text(Knob::Sync), "D");
}

#[test]
fn a_copy_keeps_the_leader_where_that_can_lead() {
    for (from, to, value, expected) in [
        (0, 1, 3.0, 3.0),
        (0, 1, 2.0, 0.0),
        (0, 2, 3.0, 0.0),
        (1, 0, 4.0, 4.0),
        (2, 3, 4.0, 0.0),
    ] {
        let mut user = User::new();
        user.automate(NAMES[from], value);
        user.automate(NAMES[to], 4.0);
        user.press_with(OPERATORS[from], ALT);
        user.move_with(OPERATORS[to], ALT);
        user.release();
        assert_eq!(user.value(NAMES[to]), expected, "{from} to {to}");
        assert_eq!(user.value(NAMES[from]), value);
    }
}
