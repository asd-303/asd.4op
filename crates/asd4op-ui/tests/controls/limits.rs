//! How far the knobs go: by dragging, by typing and by automation.

use crate::user::*;
use asd4op_engine::Rules;
use asd4op_ui::{Knob, Part, Point, Redraw, Vec2};

struct Limit {
    /// The click that leads to the knob.
    place: Point,
    knob: Knob,
    name: &'static str,
    highest: f64,
    text: &'static str,
    /// What can be typed a little below it.
    below: &'static str,
}

const fn limit(place: Point, knob: Knob, name: &'static str) -> Limit {
    Limit {
        place,
        knob,
        name,
        highest: 1.0,
        text: "60.00 s",
        below: "45.00 s",
    }
}

const B: Point = OPERATORS[1];

const LIMITS: [Limit; 9] = [
    Limit {
        highest: 48.0,
        text: "48",
        below: "45",
        ..limit(B, Knob::Coarse, "B Coarse")
    },
    Limit {
        highest: 6.0,
        text: "6.0 dB",
        below: "1.5 dB",
        ..limit(MAIN, Knob::VOLUME, "Gain")
    },
    limit(B, Knob::Attack, "B Attack"),
    limit(B, Knob::Decay, "B Decay"),
    limit(B, Knob::Release, "B Release"),
    limit(PITCH, Knob::PITCH_DECAY, "Pitch Decay"),
    limit(PITCH, Knob::PITCH_RELEASE, "Pitch Release"),
    limit(FILTER, Knob::FILTER_DECAY, "Filter Decay"),
    limit(LFO, Knob::LFO_FADE_IN, "LFO Fade In"),
];

fn at_the_knob(limit: &Limit) -> User {
    let mut user = User::new();
    user.click(limit.place);
    user
}

#[test]
fn a_knob_can_be_dragged_and_automated_to_its_limit() {
    for limit in &LIMITS {
        let mut user = at_the_knob(limit);
        user.drag(user.dial(limit.knob), (0.0, -400.0));
        assert_eq!(user.value(limit.name), limit.highest, "{}", limit.name);
        assert_eq!(user.text(limit.knob), limit.text, "{}", limit.name);

        let mut user = at_the_knob(limit);
        user.automate(limit.name, limit.highest);
        assert_eq!(user.text(limit.knob), limit.text, "{}", limit.name);
    }
}

#[test]
fn the_limit_and_what_is_below_it_can_be_typed() {
    for limit in &LIMITS {
        let mut user = at_the_knob(limit);
        user.enter(limit.knob, limit.text);
        assert_eq!(user.value(limit.name), limit.highest, "{}", limit.name);
        user.enter(limit.knob, limit.below);
        assert_eq!(user.text(limit.knob), limit.below, "{}", limit.name);
        // More than it can be, also as milliseconds, is the most.
        user.enter(limit.knob, "100000");
        assert_eq!(user.value(limit.name), limit.highest, "{}", limit.name);
    }
}

/// Operator B of a sound with these rules, whose times are in the upper half of their knobs.
fn with_long_times(rules: Rules) -> User {
    let mut user = User::new();
    user.controls.show_rules(rules);
    user.click(B);
    user.enter(Knob::Attack, "2 s");
    user.enter(Knob::Decay, "4 s");
    user.enter(Knob::Release, "3 s");
    user.automate("B Peak", 0.8);
    user.automate("B Level", 1.0);
    user
}

/// Where the attack ends in the drawing, so many seconds after the key.
fn peak(seconds: f64) -> Point {
    Point::new(308.0 + 390.0 * (seconds / 10.0).cbrt(), 246.0 - 136.0 * 0.8)
}

#[test]
fn long_times_are_typed_drawn_and_dragged_by_the_rules_of_the_sound() {
    for (rules, longest) in [(Rules::FIRST, "20.00 s"), (Rules::NEWEST, "60.00 s")] {
        let mut user = with_long_times(rules);
        for (knob, text) in [
            (Knob::Attack, "2.00 s"),
            (Knob::Decay, "4.00 s"),
            (Knob::Release, "3.00 s"),
        ] {
            assert_eq!(user.text(knob), text, "{rules:?}");
        }
        let env = user.view().patch.ops[1].env;
        for (time, seconds) in [
            (env.attack_s, 2.0),
            (env.decay_s, 4.0),
            (env.release_s, 3.0),
        ] {
            assert!((time - seconds).abs() < 1e-4, "{rules:?}: {time}");
        }

        // The point is there, says so, and stays under the pointer.
        user.move_to(peak(2.0));
        let readout = |user: &User| user.view().point.last().cloned();
        assert_eq!(readout(&user), Some(("attack", "2.00 s".to_string())));
        user.drag(peak(2.0), (peak(7.0).x - peak(2.0).x, 0.0));
        assert_eq!(user.text(Knob::Attack), "7.00 s", "{rules:?}");

        user.enter(Knob::Decay, "45 s");
        user.enter(Knob::Release, "100 s");
        let decay = if rules == Rules::FIRST {
            longest
        } else {
            "45.00 s"
        };
        assert_eq!(user.text(Knob::Decay), decay, "{rules:?}");
        assert_eq!(user.text(Knob::Release), longest);
    }
}

/// The values are places of the knobs, so a copy is right whatever the rules are.
#[test]
fn a_copied_operator_and_a_default_keep_their_times() {
    for rules in [Rules::FIRST, Rules::NEWEST] {
        let mut user = with_long_times(rules);
        user.press_with(B, ALT);
        user.move_with(OPERATORS[2] + Vec2::new(0.0, 5.0), ALT);
        user.move_with(OPERATORS[2], ALT);
        user.release();
        user.click(OPERATORS[2]);
        assert_eq!(user.text(Knob::Attack), "2.00 s", "{rules:?}");
        assert_eq!(user.text(Knob::Decay), "4.00 s", "{rules:?}");
        // Back where it stands in a new sound, and in an old one.
        user.double_click(user.dial(Knob::Decay));
        assert_eq!(user.text(Knob::Decay), "599.0 ms", "{rules:?}");
    }
}

#[test]
fn another_sound_with_the_same_values_and_other_rules_is_drawn_again() {
    let mut user = with_long_times(Rules::NEWEST);
    let before = user.view();
    user.controls.show_rules(Rules::FIRST);
    let after = user.view();
    let knobs = [Knob::Attack, Knob::Decay, Knob::Release].map(Part::Knob);
    let Redraw::Parts(parts) = Redraw::between(&before, &after) else {
        panic!("no more than what changes");
    };
    for part in knobs.into_iter().chain([Part::Display]) {
        assert!(parts.contains(&part), "{part:?}");
    }
    assert_eq!(parts.len(), 4, "{parts:?}");
}

#[test]
fn the_twelfth_algorithm_is_drawn_as_a_diamond() {
    let mut user = User::new();
    user.automate("Algorithm", 12.0);
    let places = [
        (146.0, 322.0),
        (111.0, 234.0),
        (181.0, 234.0),
        (146.0, 146.0),
    ];
    for (operator, (x, y)) in places.into_iter().enumerate() {
        user.click(Point::new(x, y));
        assert_eq!(user.view().selected, operator);
    }
}
