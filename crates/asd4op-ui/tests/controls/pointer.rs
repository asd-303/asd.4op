use crate::user::*;
use crate::wave::WAVE_TAB;
use asd4op_engine::params::{PARAMS, fixed_hz, param};
use asd4op_engine::{NUM_ALGORITHMS, NUM_OPS};
use asd4op_ui::{Accent, Button, Display, Edit, Input, Knob, Page, Point, Vec2};

/// The knobs of operator A and the names of their parameters.
const OPERATOR_KNOBS: [(Knob, &str); 9] = [
    (Knob::Attack, "Attack"),
    (Knob::Decay, "Decay"),
    (Knob::Sustain, "Sustain"),
    (Knob::Release, "Release"),
    (Knob::Coarse, "Coarse"),
    (Knob::Fine, "Fine"),
    (Knob::Level, "Level"),
    (Knob::Feedback, "Feedback"),
    (Knob::Phase, "Phase"),
];

#[track_caller]
fn assert_near(actual: f64, expected: f64, tolerance: f64) {
    let apart = (actual - expected).abs();
    assert!(apart <= tolerance, "{actual}, not {expected}");
}

#[test]
fn every_knob_of_every_operator_changes_its_own_parameter() {
    for (operator, letter) in ["A", "B", "C", "D"].into_iter().enumerate() {
        for (knob, name) in OPERATOR_KNOBS {
            let mut user = User::new();
            user.automate("Algorithm", 11.0);
            user.automate("A Level", 0.5);
            // The four operators stand side by side in this algorithm.
            let x = 146.0 + 58.0 * (operator as f64 - 1.5);
            user.click(Point::new(x, 234.0));
            if knob == Knob::Phase {
                user.click(WAVE_TAB);
            }
            let name = format!("{letter} {name}");
            let def = param(id(&name));
            let before = user.value(&name);
            user.drag(user.dial(knob), (0.0, -45.0));
            assert_eq!(changed(&user.edits), [name.as_str()]);
            assert_one_change(&user.edits, &name);
            let way = (user.value(&name) - before) / (def.max - def.min);
            // A quarter of the way, to the next whole step, or as far as there is room.
            assert_near(way, 0.25, 0.001);
        }
    }
}

#[test]
fn a_knob_follows_the_pointer_up_and_to_the_right() {
    for (by, change) in [
        ((0.0, -18.0), 0.1),
        ((0.0, 18.0), -0.1),
        ((18.0, 0.0), 0.1),
        ((-18.0, 0.0), -0.1),
    ] {
        let mut user = User::new();
        user.drag(user.dial(Knob::Sustain), by);
        assert_near(user.value("A Sustain"), 0.6 + change, 1e-6);
    }
}

#[test]
fn shift_makes_a_drag_ten_times_finer() {
    let mut user = User::new();
    user.drag_with(user.dial(Knob::Sustain), (0.0, -18.0), SHIFT);
    assert_near(user.value("A Sustain"), 0.61, 1e-6);

    // Also when it is pressed on the way. What was reached until then stays.
    let mut user = User::new();
    let dial = user.dial(Knob::Sustain);
    user.press(dial);
    user.move_to(dial - Vec2::new(0.0, 3.0));
    user.move_to(dial - Vec2::new(0.0, 21.0));
    user.move_with(dial - Vec2::new(0.0, 39.0), SHIFT);
    user.release();
    assert_near(user.value("A Sustain"), 0.71, 1e-6);
}

#[test]
fn a_knob_stops_at_its_ends_and_the_pointer_finds_it_again() {
    let mut user = User::new();
    let dial = user.dial(Knob::Sustain);
    user.press(dial);
    user.move_to(dial - Vec2::new(0.0, 3.0));
    user.move_to(dial - Vec2::new(0.0, 5000.0));
    assert_eq!(user.value("A Sustain"), 1.0);
    user.move_to(dial - Vec2::new(0.0, 21.0));
    assert_near(user.value("A Sustain"), 0.7, 1e-6);
    user.move_to(dial + Vec2::new(0.0, 5000.0));
    assert_eq!(user.value("A Sustain"), 0.0);
    user.release();
    assert_one_change(&user.edits, "A Sustain");
}

#[test]
fn fixed_turns_coarse_and_fine_into_frequency_and_multiplier() {
    let mut user = User::new();
    assert_eq!(user.text(Knob::Coarse), "1");
    user.click(FIXED);
    assert_one_change(&user.edits, "A Fixed");
    assert_eq!(user.value("A Fixed"), 1.0);
    let place = user.dial(Knob::Frequency);
    user.edits.clear();
    user.drag(place, (0.0, -30.0));
    assert_eq!(changed(&user.edits), ["A Fixed Freq"]);
    assert_near(fixed_hz(user.value("A Fixed Freq")), 316.2, 0.1);
    user.drag(user.dial(Knob::Multiplier), (0.0, -45.0));
    assert_eq!(user.value("A Fixed Multi"), 2.0);
    assert_eq!(user.text(Knob::Multiplier), "× 10");

    user.click(FIXED);
    assert_eq!(user.dial(Knob::Coarse), place);
}

#[test]
fn volume_is_on_the_main_section() {
    let mut user = User::new();
    user.click(MAIN);
    assert_eq!(user.view().display, Display::Page(Page::Main));
    user.drag(user.dial(Knob::VOLUME), (0.0, -15.0));
    assert_one_change(&user.edits, "Gain");
    assert_near(user.value("Gain"), -7.5, 1e-5);
    assert_eq!(user.text(Knob::VOLUME), "−7.5 dB");
    // An operator leads back.
    user.click(OPERATORS[2]);
    assert_eq!(user.view().display, Display::Envelope);
    assert_eq!(user.view().selected, 2);
}

#[test]
fn feedback_can_be_changed_on_every_operator_in_every_algorithm() {
    for algorithm in 1..=NUM_ALGORITHMS {
        for (operator, letter) in ["A", "B", "C", "D"].into_iter().enumerate() {
            let mut user = User::new();
            user.click(OPERATORS[operator]);
            user.automate("Algorithm", algorithm as f64);
            let name = format!("{letter} Feedback");

            user.drag(user.dial(Knob::Feedback), (0.0, -45.0));
            assert_one_change(&user.edits, &name);
            assert_near(user.value(&name), 0.25, 1e-6);
            assert!(user.scroll(user.dial(Knob::Feedback), 1.0).used);
            assert_near(user.value(&name), 0.26, 1e-6);
            user.enter(Knob::Feedback, "40 %");
            assert_near(user.value(&name), 0.4, 1e-6);
            assert_eq!(changed(&user.edits), [name.as_str(); 3]);

            user.automate(&name, 0.7);
            assert_eq!(user.text(Knob::Feedback), "70 %");
            assert_near(
                user.view().readouts[Knob::Feedback].position.into(),
                0.7,
                1e-6,
            );
        }
    }
}

#[test]
fn a_click_selects_an_operator_and_changes_nothing() {
    let mut user = User::new();
    for operator in (0..NUM_OPS).rev() {
        user.wait(5000);
        user.press(OPERATORS[operator]);
        // No hand is perfectly still.
        user.move_to(OPERATORS[operator] + Vec2::new(1.0, -2.0));
        user.release();
        assert_eq!(user.view().selected, operator);
    }
    assert_eq!(user.edits, []);
}

#[test]
fn dragging_an_operator_sets_its_level() {
    let mut user = User::new();
    user.drag(OPERATORS[2], (0.0, -75.0));
    assert_eq!(user.view().selected, 2);
    assert_eq!(changed(&user.edits), ["C Level"]);
    assert_one_change(&user.edits, "C Level");
    assert_near(user.value("C Level"), 0.5, 1e-6);
    // Only up and down count, so the ring can be dragged past its neighbours.
    user.drag(OPERATORS[2], (60.0, 0.0));
    assert_near(user.value("C Level"), 0.5, 1e-6);
}

#[test]
fn alt_click_switches_an_operator_on_and_off() {
    let mut user = User::new();
    for on in [0.0, 1.0] {
        user.edits.clear();
        user.press_with(OPERATORS[3], ALT);
        // No hand is perfectly still. Further away it is no click, see `copy_operator.rs`.
        user.move_with(OPERATORS[3] - Vec2::new(1.0, 2.0), ALT);
        assert_eq!(user.edits, [], "not before it is let go");
        user.release();
        assert_eq!(changed(&user.edits), ["D On"]);
        assert_one_change(&user.edits, "D On");
        assert_eq!(user.value("D On"), on);
        assert_eq!(user.view().selected, 0, "it does not select");
    }
}

#[test]
fn switches_turn_and_turn_back() {
    for (place, name) in [(ON, "On"), (FIXED, "Fixed"), (RETRIGGER, "Retrigger")] {
        let mut user = User::new();
        user.click(OPERATORS[1]);
        let name = format!("B {name}");
        let before = user.value(&name);
        user.click(place);
        assert_eq!(user.value(&name), 1.0 - before, "{name}");
        user.click(place);
        assert_eq!(user.value(&name), before, "{name}");
        assert_eq!(changed(&user.edits), [name.as_str(), name.as_str()]);
        assert!(user.all_ended());
    }
}

#[test]
fn the_stepper_goes_round_the_algorithms() {
    let mut user = User::new();
    user.click(NEXT);
    assert_eq!(user.value("Algorithm"), 5.0);
    assert_one_change(&user.edits, "Algorithm");
    for expected in [4.0, 3.0, 2.0, 1.0, 12.0] {
        // Fast clicks count one by one.
        user.wait(100);
        user.press(PREVIOUS);
        user.release();
        assert_eq!(user.value("Algorithm"), expected);
    }
    user.click(NEXT);
    assert_eq!(user.value("Algorithm"), 1.0);
}

#[test]
fn the_sheet_opens_picks_and_closes() {
    for number in 1..=12 {
        let mut user = User::new();
        user.click(ALGORITHM_NAME);
        assert_eq!(user.view().display, Display::Algorithms);
        user.click(tile(number));
        assert_eq!(user.view().display, Display::Envelope);
        assert_eq!(user.value("Algorithm"), f64::from(number));
        // Picking the one that is already set is no change.
        assert_eq!(user.edits.is_empty(), number == 4);
        assert!(user.all_ended());
    }
    let mut user = User::new();
    user.click(ALGORITHM_NAME);
    assert_eq!(user.view().display, Display::Algorithms);
    user.click(ALGORITHM_NAME);
    assert_eq!(user.view().display, Display::Envelope);
    assert_eq!(user.edits, []);
}

/// The envelope's drawing: 390 px for the first 10 s, from x = 308, along a cube root.
fn time_x(milliseconds: f64) -> f64 {
    390.0 * (milliseconds / 10_000.0).cbrt()
}

/// The heights of the envelope's drawing: 136 px for the operator's level, up from y = 246.
fn time_y(level: f64) -> f64 {
    246.0 - 136.0 * level
}

#[test]
fn the_envelopes_points_move_the_knobs_and_stay_under_the_pointer() {
    // Operator A: attack 2 ms, decay 599 ms, sustain 60 %, release 300 ms, at a level of 80 %.
    let mut user = User::new();
    user.automate("A Level", 0.8);
    let (attack, decay) = (user.milliseconds("A Attack"), user.milliseconds("A Decay"));

    // The peak is drawn at its level of the operator's.
    let peak = Point::new(308.0 + time_x(attack), time_y(0.8));
    user.drag(peak, (60.0, 27.2));
    assert_eq!(changed(&user.edits), ["A Attack", "A Peak"]);
    assert_one_change(&user.edits, "A Attack");
    assert_one_change(&user.edits, "A Peak");
    let attack_after = user.milliseconds("A Attack");
    assert_near(time_x(attack_after), time_x(attack) + 60.0, 0.01);
    assert_near(user.value("A Peak") * 0.8, 0.6, 1e-5);
    assert_near(user.value("A Level"), 0.8, 1e-6);
    assert_eq!(user.milliseconds("A Decay"), decay);

    user.edits.clear();
    let end = attack_after + decay;
    let sustain = Point::new(308.0 + time_x(end), time_y(0.6 * 0.8));
    user.drag(sustain, (50.0, -13.6));
    assert_eq!(changed(&user.edits), ["A Decay", "A Sustain"]);
    let end_after = attack_after + user.milliseconds("A Decay");
    assert_near(time_x(end_after), time_x(end) + 50.0, 0.01);
    let level = user.value("A Sustain") * 0.8;
    assert_near(level, 0.6 * 0.8 + 0.1, 1e-5);

    user.edits.clear();
    let note_off = Point::new(714.0, time_y(level));
    user.drag(note_off, (30.0, 13.6));
    assert_eq!(changed(&user.edits), ["A Sustain"]);
    assert_near(user.value("A Sustain"), 0.6, 1e-5);

    user.edits.clear();
    let release = user.milliseconds("A Release");
    let end = Point::new(718.0 + time_x(release) * 190.0 / 390.0, 246.0);
    user.drag(end, (40.0, -27.2));
    assert_eq!(changed(&user.edits), ["A Release", "A End"]);
    let moved = time_x(user.milliseconds("A Release")) - time_x(release);
    assert_near(moved * 190.0 / 390.0, 40.0, 0.01);
    assert_near(user.value("A End") * 0.8, 0.2, 1e-5);
}

#[test]
fn the_initial_level_and_the_curves_have_points_of_their_own() {
    let mut user = User::new();
    // Straight, so the middle of the decay is half way down.
    user.automate("A Decay Curve", 0.0);
    user.click(OPERATORS[0]);
    user.edits.clear();
    user.drag(Point::new(308.0, 246.0), (0.0, -34.0));
    assert_eq!(changed(&user.edits), ["A Initial"]);
    assert_near(user.value("A Initial"), 0.25, 1e-5);

    // The middle of the decay, in time and in level: up makes most of the way go last.
    let (attack, decay) = (user.milliseconds("A Attack"), user.milliseconds("A Decay"));
    let middle = |ms: f64| 308.0 + time_x(ms);
    let x = middle(attack + decay / 2.0);
    user.edits.clear();
    user.drag(Point::new(x, time_y(0.8)), (0.0, -30.0));
    assert_eq!(changed(&user.edits), ["A Decay Curve"]);
    assert_near(user.value("A Decay Curve"), -0.5, 1e-5);
    // And the attack's, whose middle is at the start for an attack this short: down there
    // makes most of it go last too.
    let attack_curve = |user: &User| user.value("A Attack Curve");
    let before = attack_curve(&user);
    let x = middle(attack / 2.0);
    user.edits.clear();
    user.drag(Point::new(x, time_y(0.25 + 0.75 / 2.0)), (0.0, 12.0));
    assert_eq!(changed(&user.edits), ["A Attack Curve"]);
    assert!(attack_curve(&user) < before);
}

#[test]
fn a_time_beyond_the_axis_stays_until_its_point_is_moved_back() {
    let mut user = User::new();
    user.automate("A Release", 1.0);
    let end = Point::new(718.0 + 190.0, 246.0);
    user.drag(end, (30.0, 0.0));
    assert_eq!(user.edits, []);
    user.drag(end, (-19.0, 0.0));
    assert_near(user.milliseconds("A Release"), 7290.0, 1.0);
}

#[test]
fn points_can_be_dragged_out_of_any_corner() {
    // At level 0 every point lies on the base line.
    let mut user = User::new();
    user.click(OPERATORS[2]);
    let peak = Point::new(308.0 + time_x(user.milliseconds("C Attack")), 246.0);
    user.drag(peak, (60.0, -83.0));
    // The peak is at its top already.
    assert_eq!(changed(&user.edits), ["C Attack"]);
    let peak = Point::new(308.0 + time_x(user.milliseconds("C Attack")), 246.0);
    // And back to the start, and below the base line.
    user.drag(peak, (-500.0, 500.0));
    assert_eq!(user.value("C Peak"), 0.0);
    assert_eq!(user.value("C Attack"), 0.0);
}

#[test]
fn the_logo_opens_the_colours_and_a_click_picks_one() {
    for (index, accent) in Accent::ALL.into_iter().enumerate() {
        let mut user = User::new();
        assert_eq!(user.click(LOGO).accent, None);
        assert!(user.view().colours_open);
        let (column, row) = (index % 5, index / 5);
        let stone = Point::new(38.0 + 44.0 * column as f64, 24.0 + 30.0 * row as f64);
        let picked = user.click(stone).accent;
        assert_eq!(picked, (accent != Accent::Acid).then_some(accent));
        assert_eq!(user.view().accent, accent);
        assert!(!user.view().colours_open);
        assert_eq!(user.edits, [], "a colour is no part of the sound");
    }
}

#[test]
fn the_whole_name_belongs_to_the_logo() {
    for (x, opens) in [(66.0, true), (144.0, true), (170.0, false)] {
        let mut user = User::new();
        user.click(Point::new(x, 29.0));
        assert_eq!(user.view().colours_open, opens, "at {x}");
    }
}

#[test]
fn a_press_elsewhere_closes_the_colours_and_still_counts() {
    let mut user = User::new();
    user.click(LOGO);
    // Between two colours is not elsewhere.
    user.click(Point::new(60.0, 24.0));
    assert!(user.view().colours_open);
    user.click(OPERATORS[3]);
    assert!(!user.view().colours_open);
    assert_eq!(user.view().selected, 3);
}

#[test]
fn a_drag_goes_on_outside_the_window() {
    let mut user = User::new();
    let dial = user.dial(Knob::Feedback);
    user.press(dial);
    for x in [10.0, 200.0, 5000.0] {
        user.move_to(dial + Vec2::new(x, x));
    }
    user.move_to(Point::new(-300.0, -900.0));
    assert!(!user.all_ended());
    user.move_to(dial + Vec2::new(100.0, 0.0));
    user.release();
    assert_one_change(&user.edits, "A Feedback");
    // Nothing is held any more.
    user.edits.clear();
    user.move_to(dial);
    assert_eq!(user.edits, []);
}

#[test]
fn a_second_button_does_not_disturb_a_drag() {
    let mut user = User::new();
    let dial = user.dial(Knob::Sustain);
    let other = |at, time| Input::Press {
        at,
        button: Button::Other,
        modifiers: NONE,
        time,
    };
    user.press(dial);
    user.move_to(dial + Vec2::new(0.0, 20.0));
    let now = std::time::Instant::now();
    assert!(!user.give(other(user.dial(Knob::Feedback), now)).used);
    user.move_to(dial + Vec2::new(0.0, 30.0));
    user.give(Input::Release {
        button: Button::Other,
    });
    user.move_to(dial + Vec2::new(0.0, 40.0));
    user.release();
    assert_eq!(changed(&user.edits), ["A Sustain"]);
    assert_one_change(&user.edits, "A Sustain");

    // On its own it does nothing.
    user.edits.clear();
    user.give(other(OPERATORS[2], now));
    user.move_to(dial);
    assert_eq!(user.view().selected, 0);
    assert_eq!(user.edits, []);
}

#[test]
fn losing_the_focus_ends_a_drag_and_keeps_its_value() {
    let mut user = User::new();
    let dial = user.dial(Knob::Sustain);
    user.press(dial);
    user.move_to(dial + Vec2::new(0.0, 3.0));
    user.move_to(dial + Vec2::new(0.0, 21.0));
    user.give(Input::FocusLost);
    assert!(user.all_ended());
    user.move_to(dial + Vec2::new(0.0, 60.0));
    user.release();
    assert_one_change(&user.edits, "A Sustain");
    assert_near(user.value("A Sustain"), 0.5, 1e-6);
}

#[test]
fn a_press_after_a_lost_release_ends_the_first_drag() {
    let mut user = User::new();
    let dial = user.dial(Knob::Sustain);
    user.press(dial);
    user.move_to(dial + Vec2::new(0.0, 20.0));
    user.press(user.dial(Knob::Feedback));
    assert!(user.all_ended());
    assert_one_change(&user.edits, "A Sustain");
}

#[test]
fn keys_do_nothing_during_a_drag() {
    use asd4op_ui::Key;
    let mut user = User::new();
    let dial = user.dial(Knob::Sustain);
    user.press(dial);
    user.move_to(dial + Vec2::new(0.0, 20.0));
    let before = user.value("A Sustain");
    for key in [Key::Right, Key::Enter, Key::Text("5".to_string())] {
        user.key(key);
    }
    assert_eq!(user.value("A Sustain"), before);
    user.release();
    assert_one_change(&user.edits, "A Sustain");
}

#[test]
fn odd_positions_and_values_do_not_break_anything() {
    let mut user = User::new();
    let dial = user.dial(Knob::Sustain);
    for odd in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        user.click(Point::new(odd, odd));
        user.press(dial);
        user.move_to(Point::new(odd, 0.0));
        user.move_to(dial + Vec2::new(0.0, 20.0));
        user.release();
    }
    assert!(user.value("A Sustain").is_finite());
    for def in PARAMS {
        for odd in [f64::NAN, f64::INFINITY, -1e300] {
            let values = |i: usize| if i == def.id { odd } else { param(i).default };
            let mut user = User::new();
            user.controls.view(&values);
            for place in [dial, OPERATORS[1], NEXT, ON, FIXED] {
                let press = Input::Press {
                    at: place,
                    button: Button::Left,
                    modifiers: NONE,
                    time: std::time::Instant::now(),
                };
                let moved = Input::Move {
                    at: place + Vec2::new(30.0, 30.0),
                    modifiers: NONE,
                };
                for input in [press, moved, Input::FocusLost] {
                    for edit in user.controls.handle(input, &values).edits {
                        if let Edit::Set(_, value) = edit {
                            assert!(value.is_finite(), "{}", def.name);
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn a_double_click_on_a_dial_is_one_change_back_to_the_default() {
    let mut user = User::new();
    let dial = user.dial(Knob::Sustain);
    user.automate("A Sustain", 0.25);
    user.click(dial);
    assert_eq!(user.edits, [], "the first click moves nothing");
    user.wait(150);
    // No hand is perfectly still.
    user.press(dial + Vec2::new(1.0, -2.0));
    let sustain = id("A Sustain");
    let back = [
        Edit::Begin(sustain),
        Edit::Set(sustain, 0.6),
        Edit::End(sustain),
    ];
    assert_eq!(user.edits, back);
    // Held on, it does not drag.
    user.move_to(dial - Vec2::new(0.0, 40.0));
    user.release();
    assert_eq!(user.edits, back);
    assert_eq!(user.typing(), None);
}

#[test]
fn a_double_click_on_a_knob_at_its_default_sends_nothing() {
    let mut user = User::new();
    for (knob, _) in OPERATOR_KNOBS {
        if knob == Knob::Phase {
            user.click(WAVE_TAB);
        }
        user.double_click(user.dial(knob));
    }
    assert_eq!(user.edits, []);
}

#[test]
fn only_two_quick_clicks_on_the_same_dial_put_it_back() {
    let mut user = User::new();
    let (dial, number) = (user.dial(Knob::Sustain), user.number(Knob::Sustain));
    let decay = user.dial(Knob::Decay);
    user.automate("A Sustain", 0.25);
    user.automate("A Decay", 0.5);
    user.click(dial);
    user.click(dial);
    assert_eq!(user.edits, [], "too slow");
    for (first, second) in [(dial, number), (number, dial), (decay, dial)] {
        user.click(first);
        user.wait(100);
        user.press(second);
        user.release();
        assert_eq!(user.edits, [], "two different places");
        assert_eq!(user.typing(), None);
    }
    user.click(dial);
    for between in [decay, EMPTY, dial] {
        user.wait(100);
        user.press(between);
        user.release();
    }
    assert_eq!(user.edits, [], "something else in between");
    // Two quick drags, there and back.
    user.wait(5000);
    for _ in 0..2 {
        user.wait(100);
        user.press(dial);
        user.move_to(dial - Vec2::new(0.0, 20.0));
        user.move_to(dial);
        user.release();
    }
    assert!((user.value("A Sustain") - 0.25).abs() < 0.05, "drags");
}

/// Operators C and D stand at level 0 in a new asd.4op, so going back there would silence them.
#[test]
fn a_double_click_on_an_operator_only_selects_it() {
    let mut user = User::new();
    user.automate("C Level", 0.5);
    user.double_click(OPERATORS[2]);
    assert_eq!(user.view().selected, 2);
    assert_eq!(user.edits, []);
}
