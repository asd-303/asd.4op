//! The knobs that let a level follow the note: each operator's by velocity and by key, and the
//! volume's by velocity.

use crate::user::*;
use asd4op_engine::MatrixSource;
use asd4op_engine::params::{matrix_amount, param};
use asd4op_ui::{Knob, Part, area};

const LETTERS: [&str; 4] = ["A", "B", "C", "D"];
const BOTH: [(Knob, &str); 2] = [
    (Knob::LevelByVelocity, "Level by Velocity"),
    (Knob::LevelByKey, "Level by Key"),
];

#[test]
fn each_operator_has_them_to_drag_to_type_and_to_automate() {
    for (operator, letter) in OPERATORS.into_iter().zip(LETTERS) {
        for (knob, name) in BOTH {
            let name = format!("{letter} {name}");
            let mut user = User::new();
            user.click(operator);
            assert_eq!(user.text(knob), "0 %");
            user.edits.clear();
            user.drag(user.dial(knob), (0.0, -400.0));
            assert_one_change(&user.edits, &name);
            assert_eq!(changed(&user.edits), [name.as_str()]);
            assert_eq!(user.text(knob), "+100 %");
            user.drag(user.dial(knob), (0.0, 800.0));
            assert_eq!(user.text(knob), "−100 %");
            user.enter(knob, "35");
            assert_eq!(user.text(knob), "+35 %");
            user.automate(&name, -0.2);
            assert_eq!(user.text(knob), "−20 %");
            user.double_click(user.dial(knob));
            assert_eq!(user.value(&name), 0.0);
        }
        let mut user = User::new();
        user.click(operator);
        user.enter(Knob::LevelByVelocity, "50");
        user.enter(Knob::LevelByKey, "-25 %");
        let x = LETTERS.iter().position(|own| *own == letter).unwrap();
        let op = user.view().patch.ops[x];
        assert_eq!((op.level_by_velocity, op.level_by_key), (0.5, -0.25));
    }
}

#[test]
fn the_volume_has_one_on_the_main_page() {
    let mut user = User::new();
    user.click(MAIN);
    let knob = Knob::VOLUME_BY_VELOCITY;
    assert_eq!(user.text(knob), "100 %");
    user.edits.clear();
    user.drag(user.dial(knob), (0.0, 400.0));
    assert_one_change(&user.edits, "Volume by Velocity");
    assert_eq!(user.view().patch.global.volume_by_velocity, 0.0);
    user.enter(knob, "50");
    assert_eq!(user.text(knob), "50 %");
    user.automate("Volume by Velocity", 0.25);
    assert_eq!(user.text(knob), "25 %");
}

/// The marks of a dial reach this far from its middle.
const DIAL: f64 = 27.1;

#[test]
fn seven_knobs_leave_room_for_the_ratio_and_for_each_other() {
    let mut user = User::new();
    user.automate("A Fine", 498.0);
    let ratio = area(Part::Ratio, &user.view()).unwrap();
    let [coarse, fine] = [Knob::Coarse, Knob::Fine].map(|knob| user.dial(knob).x);
    assert!(coarse + DIAL <= ratio.x0 && ratio.x1 <= fine - DIAL);
    for row in [
        [
            Knob::Coarse,
            Knob::Fine,
            Knob::Level,
            Knob::LevelByVelocity,
            Knob::LevelByKey,
            Knob::Feedback,
            Knob::Phase,
        ],
        [
            Knob::Frequency,
            Knob::Multiplier,
            Knob::Level,
            Knob::LevelByVelocity,
            Knob::LevelByKey,
            Knob::Feedback,
            Knob::Phase,
        ],
    ] {
        if row[0] == Knob::Frequency {
            user.click(FIXED);
        }
        let view = user.view();
        let areas = row.map(|knob| area(Part::Knob(knob), &view).unwrap());
        for pair in areas.windows(2) {
            assert!(pair[0].x1 < pair[1].x0, "{pair:?}");
        }
        assert!(areas[0].x0 >= 284.0 && areas[6].x1 <= 936.0);
    }
}

/// What is drawn is the level as it is set.
#[test]
fn the_picture_of_the_wave_does_not_follow_a_note() {
    let mut user = User::new();
    user.click(MAIN);
    let drawn = |user: &User| {
        let mut screen = asd4op_ui::Screen::new(1.0);
        screen.draw(&user.view());
        screen.pixels().to_vec()
    };
    let before = drawn(&user);
    user.automate("A Level by Velocity", -1.0);
    user.automate("B Level by Velocity", -0.5);
    user.automate("B Level by Key", 0.5);
    assert!(drawn(&user) == before);
}

#[test]
fn a_double_click_puts_the_bend_wheel_back_to_what_a_new_sound_has() {
    let amount = matrix_amount(MatrixSource::Bend, 0);
    let mut user = User::new();
    user.automate("Bend Target 1", 1.0);
    user.click(MATRIX);
    // The slider in the fourth row, on the left.
    let slider = asd4op_ui::Point::new(500.0, 106.0 + 82.0 * 3.0 + 57.0);
    user.drag(slider, (60.0, 0.0));
    assert_ne!(user.value("Bend Amount 1"), 0.0);
    user.double_click(slider);
    let expected = param(amount).in_new_sound();
    assert_eq!(user.value("Bend Amount 1"), f64::from(expected as f32));
}
