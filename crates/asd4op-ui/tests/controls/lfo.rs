//! The LFO's page.

use crate::user::*;
use asd4op_engine::Target;
use asd4op_ui::{Display, Knob, Page, Part, Point, Redraw};

pub const TARGET: Point = Point::new(365.0, 372.0);
pub const TARGET_2: Point = Point::new(691.0, 372.0);
pub const SYNC: Point = Point::new(840.0, 80.0);
/// Sine, triangle, square and saw.
pub const SHAPES: [Point; 4] = [
    Point::new(598.0, 80.0),
    Point::new(630.0, 80.0),
    Point::new(662.0, 80.0),
    Point::new(694.0, 80.0),
];
pub const HELD: Point = Point::new(726.0, 80.0);
pub const SMOOTH: Point = Point::new(758.0, 80.0);
pub const STEPS: Point = Point::new(790.0, 80.0);

const RATE: Knob = Knob::LFO_RATE;
const SYNCED_RATE: Knob = Knob::LFO_SYNCED_RATE;
const AMOUNT: Knob = Knob::LFO_AMOUNT;
const PHASE: Knob = Knob::LFO_PHASE;
const FADE_IN: Knob = Knob::LFO_FADE_IN;

fn on_its_page() -> User {
    let mut user = User::new();
    user.click(LFO);
    assert_eq!(user.view().display, Display::Page(Page::Lfo));
    user
}

#[test]
fn a_click_on_a_shape_picks_it() {
    for (number, at) in SHAPES.into_iter().enumerate().rev() {
        let mut user = on_its_page();
        user.automate("LFO Shape", f64::from(number != 3) * 3.0);
        user.click(at);
        assert_eq!(user.value("LFO Shape"), number as f64);
        assert_one_change(&user.edits, "LFO Shape");
        user.edits.clear();
        user.click(at);
        assert_eq!(user.edits, [], "it is picked already");
    }
}

#[test]
fn the_switches_turn_it_off_and_sync_it() {
    let mut user = on_its_page();
    for (at, name, values) in [
        (PAGE_ON, "LFO On", [0.0, 1.0]),
        (SYNC, "LFO Sync", [1.0, 0.0]),
    ] {
        for value in values {
            user.edits.clear();
            user.click(at);
            assert_eq!(user.value(name), value);
            assert_eq!(changed(&user.edits), [name]);
        }
    }
}

#[test]
fn its_knobs_show_its_values() {
    let user = on_its_page();
    for (knob, text) in [
        (RATE, "5.00 Hz"),
        (AMOUNT, "0 %"),
        (PHASE, "0°"),
        (FADE_IN, "0.0 ms"),
    ] {
        assert_eq!(user.text(knob), text);
    }
}

#[test]
fn a_synced_rate_takes_the_place_of_the_rate() {
    let mut user = on_its_page();
    let place = user.dial(RATE);
    user.click(SYNC);
    assert_eq!(user.dial(SYNCED_RATE), place);
    assert_eq!(user.text(SYNCED_RATE), "1/4");
    assert_eq!(user.text(RATE), "", "not shown");
    // Up is faster, as for the other one.
    user.scroll(place, 1.0);
    assert_eq!(user.text(SYNCED_RATE), "1/8 D");
    user.enter(SYNCED_RATE, "2 bars");
    assert_eq!(user.text(SYNCED_RATE), "2 bars");
    assert_eq!(user.value("LFO Synced Rate"), 3.0);
    user.click(SYNC);
    assert_eq!(user.text(RATE), "5.00 Hz");
}

#[test]
fn the_target_is_picked_from_the_sheet() {
    let mut user = on_its_page();
    user.click(TARGET);
    assert_eq!(user.view().targets, Some(Target::Pitch));
    // The first tile of the second row of five.
    user.click(Point::new(350.0, 56.0 + 256.0 * 1.5 / 5.0));
    assert_eq!(user.value("LFO Target"), 6.0);
    assert_one_change(&user.edits, "LFO Target");
    assert_eq!(user.view().targets, None);
    assert_eq!(user.view().display, Display::Page(Page::Lfo));
}

#[test]
fn only_what_changes_is_drawn_again() {
    let mut user = on_its_page();
    let drag = |user: &mut User, knob: Knob| {
        let before = user.view();
        user.drag(user.dial(knob), (30.0, -30.0));
        Redraw::between(&before, &user.view())
    };
    let parts = |parts: &[Part]| Redraw::Parts(parts.to_vec());
    let wave = Part::Display;
    // From 0 on it is heard, so the knobs of the wave light up, too.
    let knobs = [AMOUNT, RATE, PHASE, FADE_IN].map(Part::Knob);
    assert_eq!(
        drag(&mut user, AMOUNT),
        parts(&[&[wave][..], &knobs].concat())
    );
    for (knob, expected) in [
        (RATE, parts(&[Part::Knob(RATE)])),
        (FADE_IN, parts(&[Part::Knob(FADE_IN)])),
        (AMOUNT, parts(&[wave, Part::Knob(AMOUNT)])),
        (PHASE, parts(&[wave, Part::Knob(PHASE)])),
    ] {
        assert_eq!(drag(&mut user, knob), expected);
    }
    for (at, expected) in [
        (SHAPES[2], parts(&[wave])),
        // Its knobs turn grey.
        (
            PAGE_ON,
            parts(&[
                wave,
                Part::Knob(AMOUNT),
                Part::Knob(RATE),
                Part::Knob(PHASE),
                Part::Knob(FADE_IN),
            ]),
        ),
        (SYNC, Redraw::All),
    ] {
        let before = user.view();
        user.click(at);
        assert_eq!(Redraw::between(&before, &user.view()), expected, "{at:?}");
    }
    // The wave of the main page stands still.
    user.click(MAIN);
    let before = user.view();
    user.automate("LFO Amount", 0.9);
    assert_eq!(Redraw::between(&before, &user.view()), parts(&[]));
}

#[test]
fn the_amount_goes_both_ways_from_the_middle() {
    for (by, text) in [((0.0, -45.0), "+50 %"), ((0.0, 45.0), "−50 %")] {
        let mut user = on_its_page();
        assert_eq!(user.view().readouts[AMOUNT].position, 0.5);
        user.drag(user.dial(AMOUNT), by);
        assert_eq!(user.text(AMOUNT), text);
        assert_one_change(&user.edits, "LFO Amount");
    }
}

#[test]
fn the_amount_can_be_typed_with_a_minus() {
    let mut user = on_its_page();
    for (typed, value, shown) in [
        ("-60", -0.6, "−60 %"),
        ("−25 %", -0.25, "−25 %"),
        ("30", 0.3, "+30 %"),
        ("-250 %", -1.0, "−100 %"),
        ("-0", 0.0, "0 %"),
    ] {
        user.enter(AMOUNT, typed);
        assert!((user.value("LFO Amount") - value).abs() < 1e-6, "{typed}");
        assert_eq!(user.text(AMOUNT), shown);
    }
}
