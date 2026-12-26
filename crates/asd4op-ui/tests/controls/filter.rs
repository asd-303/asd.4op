//! The filter's page.

use crate::envelope::FILTER_ENVELOPE as ENVELOPE_SWITCH;
use crate::user::*;
use asd4op_engine::{FilterType, SaturationCurve, Target};
use asd4op_ui::{Edit, Knob, Part, Point, Redraw};

/// Low, high, band and notch.
pub const SWITCHES: [Point; 4] = [at(600.0), at(655.0), at(715.0), at(780.0)];
pub const LADDER: Point = at(840.0);
/// Under the plot: 12 and 24 dB, or the poles of the ladder in their place.
pub const SLOPES: [Point; 2] = [under(320.0), under(390.0)];
pub const POLES: [Point; 4] = [under(313.0), under(350.0), under(387.0), under(440.0)];
/// Soft, warm, hard and fold, while the saturation does something.
pub const CURVES: [Point; 4] = [under(705.0), under(770.0), under(830.0), under(890.0)];

const fn at(x: f64) -> Point {
    Point::new(x, 80.0)
}

const fn under(x: f64) -> Point {
    Point::new(x, 291.0)
}

fn on_the_page() -> User {
    let mut user = User::new();
    user.click(FILTER);
    user
}

#[test]
fn a_click_turns_the_filter_on_and_off() {
    let mut user = on_the_page();
    for on in [true, false] {
        user.edits.clear();
        user.click(PAGE_ON);
        assert_one_change(&user.edits, "Filter On");
        assert_eq!(user.view().patch.filter.on, on);
    }
}

#[test]
fn a_click_picks_a_type() {
    let mut user = on_the_page();
    for filter_type in [
        FilterType::Notch,
        FilterType::Low,
        FilterType::Band,
        FilterType::High,
    ] {
        let switch = SWITCHES[filter_type as usize];
        user.edits.clear();
        user.click(switch);
        assert_one_change(&user.edits, "Filter Type");
        assert_eq!(user.view().patch.filter.filter_type, filter_type);
        // One of them is always on.
        user.edits.clear();
        user.click(switch);
        assert_eq!(user.edits, []);
    }
}

#[test]
fn a_click_changes_the_slope() {
    let mut user = on_the_page();
    for (steep, slope) in [(true, SLOPES[1]), (false, SLOPES[0])] {
        user.edits.clear();
        user.click(slope);
        assert_one_change(&user.edits, "Filter 24 dB");
        assert_eq!(user.view().patch.filter.steep, steep);
    }
}

#[test]
fn every_knob_can_be_typed() {
    let mut user = on_the_page();
    for (knob, typed, name, shown) in [
        (Knob::FILTER_ATTACK, "5", "Filter Attack", "5.0 ms"),
        (Knob::FILTER_DECAY, "1.2 s", "Filter Decay", "1.20 s"),
        (Knob::FILTER_SUSTAIN, "25", "Filter Sustain", "25 %"),
        (Knob::FILTER_RELEASE, "80 ms", "Filter Release", "80.0 ms"),
        (Knob::FILTER_FREQUENCY, "440", "Filter Frequency", "440 Hz"),
        (Knob::FILTER_RESONANCE, "70 %", "Filter Resonance", "70 %"),
        (Knob::FILTER_DRIVE, "40", "Filter Drive", "40 %"),
        (Knob::FILTER_ENVELOPE, "-50", "Filter Envelope", "−50 %"),
        (Knob::FILTER_SATURATION, "35 %", "Filter Saturation", "35 %"),
    ] {
        user.edits.clear();
        user.enter(knob, typed);
        assert_one_change(&user.edits, name);
        assert_eq!(user.text(knob), shown);
    }
}

#[test]
fn the_page_follows_the_host() {
    let mut user = on_the_page();
    user.automate("Filter Frequency", 1.0);
    user.automate("Filter Type", 3.0);
    user.automate("Filter Envelope", -1.0);
    assert_eq!(user.text(Knob::FILTER_FREQUENCY), "20.0 kHz");
    assert_eq!(user.text(Knob::FILTER_ENVELOPE), "−100 %");
    assert_eq!(user.view().patch.filter.filter_type, FilterType::Notch);
}

/// Every setting of the page that is not about the ladder.
const OF_THE_OTHER_KINDS: [&str; 5] = [
    "Filter Type",
    "Filter 24 dB",
    "Filter Frequency",
    "Filter Resonance",
    "Filter Drive",
];

#[test]
fn the_ladder_takes_the_place_of_the_other_kinds_and_leaves_their_settings() {
    let mut user = on_the_page();
    user.click(SWITCHES[2]);
    user.click(SLOPES[1]);
    let before = OF_THE_OTHER_KINDS.map(|name| user.value(name));

    user.edits.clear();
    user.click(LADDER);
    assert_eq!(changed(&user.edits), ["Filter Ladder"]);
    assert_one_change(&user.edits, "Filter Ladder");
    assert_eq!(user.view().patch.filter.ladder, 4);
    user.edits.clear();
    user.click(LADDER);
    assert_eq!(user.edits, [], "it is chosen already");

    // Back to the kind it was, and to another one.
    for (kind, changes) in [
        (2, &["Filter Ladder"][..]),
        (1, &["Filter Ladder", "Filter Type"]),
    ] {
        user.automate("Filter Ladder", 4.0);
        user.edits.clear();
        user.click(SWITCHES[kind]);
        assert_eq!(changed(&user.edits), changes);
        assert_eq!(user.view().patch.filter.ladder, 0);
        assert_eq!(user.value("Filter Type"), kind as f64);
        if kind == 2 {
            assert_eq!(OF_THE_OTHER_KINDS.map(|name| user.value(name)), before);
        }
    }
}

/// The host makes one step to undo of what is held at the same time.
#[test]
fn leaving_the_ladder_for_another_type_is_one_change() {
    let mut user = on_the_page();
    user.click(LADDER);
    user.edits.clear();
    user.click(SWITCHES[3]);
    let steps = user.edits.iter().map(|edit| match edit {
        Edit::Begin(_) => 'b',
        Edit::Set(..) => 's',
        Edit::End(_) => 'e',
    });
    assert_eq!(steps.collect::<String>(), "bbssee");
}

#[test]
fn the_ladder_has_one_to_four_poles_where_the_others_have_their_slope() {
    let mut user = on_the_page();
    user.click(LADDER);
    for poles in [1, 2, 3, 4u8] {
        user.edits.clear();
        user.click(POLES[usize::from(poles) - 1]);
        assert_eq!(changed(&user.edits), ["Filter Ladder"]);
        assert_eq!(user.view().patch.filter.ladder, poles);
        user.edits.clear();
        user.click(POLES[usize::from(poles) - 1]);
        assert_eq!(user.edits, []);
    }
}

#[test]
fn the_ladder_comes_back_with_the_poles_it_had() {
    let mut user = on_the_page();
    user.click(LADDER);
    user.click(POLES[1]);
    user.click(SWITCHES[0]);
    assert_eq!(user.value("Filter Ladder"), 0.0);
    user.click(LADDER);
    assert_eq!(user.value("Filter Ladder"), 2.0);
}

#[test]
fn the_curve_is_there_while_the_saturation_does_something() {
    let click_all = |user: &mut User| {
        user.edits.clear();
        for curve in CURVES {
            user.click(curve);
        }
        changed(&user.edits)
    };
    // The filter is off in a new sound, and the saturation works without it.
    let mut user = on_the_page();
    assert!(!user.view().patch.filter.on);
    assert_eq!(click_all(&mut user), [""; 0]);
    user.drag(user.dial(Knob::FILTER_SATURATION), (0.0, -90.0));
    assert!(user.value("Filter Saturation") > 0.4);
    for (number, curve) in SaturationCurve::ALL.into_iter().enumerate() {
        user.automate("Filter Saturation Curve", ((number + 1) % 4) as f64);
        user.edits.clear();
        user.click(CURVES[number]);
        assert_eq!(changed(&user.edits), ["Filter Saturation Curve"]);
        assert_one_change(&user.edits, "Filter Saturation Curve");
        assert_eq!(user.view().patch.filter.saturation_curve, curve);
        user.edits.clear();
        user.click(CURVES[number]);
        assert_eq!(user.edits, []);
    }
    user.automate("Filter Saturation", 0.0);
    assert_eq!(click_all(&mut user), [""; 0]);

    // A source raises it from 0.
    user.automate("Mod Wheel Target 1", Target::Saturation.number().into());
    user.automate("Mod Wheel Amount 1", 0.5);
    assert!(!click_all(&mut user).is_empty());
}

/// A sound of a newer asd.4op may have numbers that are not known here. The ladder is off with one, and the
/// saturation warm.
#[test]
fn unknown_numbers_are_shown_as_such_and_kept_until_another_is_chosen() {
    let unknown = || {
        let mut user = on_the_page();
        user.automate("Filter Type", 1.0);
        user.automate("Filter Saturation", 0.5);
        user.automate("Filter Ladder", 7.0);
        user.automate("Filter Saturation Curve", 9.0);
        user.edits.clear();
        user
    };
    let mut user = unknown();
    assert_eq!(user.text(Knob::FILTER_LADDER), "off (7)");
    assert_eq!(user.text(Knob::FILTER_SATURATION_CURVE), "warm (9)");
    user.move_to(LADDER);
    user.move_to(CURVES[0]);
    for place in [ENVELOPE_SWITCH, ENVELOPE_SWITCH, SLOPES[1], GLOBAL, FILTER] {
        user.click(place);
    }
    assert_eq!(changed(&user.edits), ["Filter 24 dB"]);
    assert_eq!(user.value("Filter Ladder"), 7.0);
    assert_eq!(user.value("Filter Saturation Curve"), 9.0);

    for (at, name, value) in [
        // The type that it plays with is a choice too.
        (SWITCHES[1], "Filter Ladder", 0.0),
        (LADDER, "Filter Ladder", 4.0),
        (CURVES[0], "Filter Saturation Curve", 0.0),
        (CURVES[1], "Filter Saturation Curve", 1.0),
    ] {
        let mut user = unknown();
        user.click(at);
        assert_eq!(changed(&user.edits), [name]);
        assert_eq!(user.value(name), value);
    }
}

#[test]
fn what_the_host_changes_is_drawn_again() {
    let mut user = on_the_page();
    user.automate("Filter Saturation", 0.5);
    for (name, value) in [
        ("Filter Ladder", 4.0),
        ("Filter Ladder", 7.0),
        ("Filter Ladder", 8.0),
        ("Filter Saturation Curve", 0.0),
        ("Filter Saturation Curve", 7.0),
        ("Filter Saturation Curve", 8.0),
    ] {
        let before = user.view();
        user.automate(name, value);
        let after = user.view();
        let panel = Redraw::Parts(vec![Part::Display]);
        assert_eq!(Redraw::between(&before, &after), panel, "{name} {value}");
    }
}
