//! The global page: the soft top, the shaper, unison, transpose, voices and pan; and tone and spread on the main
//! page.

use crate::target_sheet::target_tile;
use crate::user::*;
use asd4op_engine::{MatrixSource, ShaperCurve, Target};
use asd4op_ui::{Knob, Part, Point, Redraw};

/// Soft, hard, fold and the shaper's own switch.
const SWITCHES: [Point; 4] = [at(710.0), at(765.0), at(822.0), at(880.0)];

/// Beside the title.
const SOFT_TOP: Point = at(400.0);

/// Under the plot, at its right end.
const FIXED_START: Point = Point::new(870.0, 291.0);

const fn at(x: f64) -> Point {
    Point::new(x, 80.0)
}

fn on_the_page() -> User {
    let mut user = User::new();
    user.click(GLOBAL);
    user
}

#[test]
fn a_click_picks_a_curve() {
    let mut user = on_the_page();
    for curve in [ShaperCurve::Fold, ShaperCurve::Soft, ShaperCurve::Hard] {
        let switch = SWITCHES[curve as usize];
        user.edits.clear();
        user.click(switch);
        assert_one_change(&user.edits, "Shaper Curve");
        assert_eq!(user.view().patch.global.shaper.curve, curve);
        // One of them is always on.
        user.edits.clear();
        user.click(switch);
        assert_eq!(user.edits, []);
    }
}

#[test]
fn a_click_turns_the_shaper_on_and_off() {
    let mut user = on_the_page();
    for on in [true, false] {
        user.edits.clear();
        user.click(SWITCHES[3]);
        assert_one_change(&user.edits, "Shaper On");
        assert_eq!(user.view().patch.global.shaper.on, on);
    }
}

#[test]
fn a_click_turns_the_soft_top_on_and_off() {
    let mut user = on_the_page();
    for on in [true, false] {
        user.edits.clear();
        user.click(SOFT_TOP);
        assert_one_change(&user.edits, "Soft Top");
        assert_eq!(changed(&user.edits), ["Soft Top"]);
        assert_eq!(user.view().patch.global.soft_top, on);
    }
    // Between its name and the shaper's switches there is nothing.
    user.edits.clear();
    user.click(at(560.0));
    assert_eq!(user.edits, []);
}

#[test]
fn a_click_turns_the_fixed_start_on_and_off() {
    let mut user = on_the_page();
    // Also before there are copies, as their knobs can be turned.
    for copies in [1.0, 4.0] {
        user.automate("Unison Voices", copies);
        for on in [true, false] {
            user.edits.clear();
            user.click(FIXED_START);
            assert_one_change(&user.edits, "Unison Fixed Start");
            assert_eq!(changed(&user.edits), ["Unison Fixed Start"]);
            assert_eq!(user.view().patch.global.unison.fixed_start, on);
        }
    }
    // Beside it there is nothing.
    user.edits.clear();
    for x in [610.0, 790.0] {
        user.click(Point::new(x, 291.0));
    }
    assert_eq!(user.edits, []);
}

#[test]
fn the_knobs_of_the_page_can_be_typed() {
    let mut user = on_the_page();
    for (knob, typed, name, shown) in [
        (Knob::SHAPER_DRIVE, "75", "Shaper Drive", "75 %"),
        (Knob::SHAPER_MIX, "40 %", "Shaper Dry/Wet", "40 %"),
        (Knob::TRANSPOSE, "-12", "Transpose", "−12 st"),
        (Knob::VOICES, "6", "Voices", "6"),
        (Knob::PAN, "30 L", "Pan", "30 L"),
        (Knob::KEY_PAN, "-50", "Pan by Key", "−50 %"),
        (Knob::RANDOM_PAN, "20", "Random Pan", "20 %"),
        (Knob::UNISON_VOICES, "7", "Unison Voices", "7"),
        (Knob::UNISON_DETUNE, "35", "Unison Detune", "35.0 ct"),
        (Knob::UNISON_WIDTH, "80", "Unison Width", "80 %"),
    ] {
        user.edits.clear();
        user.enter(knob, typed);
        assert_one_change(&user.edits, name);
        assert_eq!(user.text(knob), shown, "{name}");
    }
    let global = user.view().patch.global;
    assert_eq!((global.transpose, global.voices), (-12.0, 6));
    assert_eq!((global.unison.voices, global.unison.detune), (7, 35.0));
    assert!((global.pan + 0.3).abs() < 1e-6, "{}", global.pan);
}

#[test]
fn tone_and_spread_are_on_the_main_page() {
    let mut user = User::new();
    user.click(MAIN);
    for (knob, typed, name, shown) in [
        (Knob::TONE, "-25", "Tone", "−25 %"),
        (Knob::SPREAD, "60", "Spread", "60 %"),
    ] {
        user.edits.clear();
        user.enter(knob, typed);
        assert_one_change(&user.edits, name);
        assert_eq!(user.text(knob), shown, "{name}");
    }
}

#[test]
fn the_wheel_steps_transpose_and_voices_one_at_a_time() {
    let mut user = on_the_page();
    for shown in ["+1 st", "+2 st"] {
        user.scroll(user.dial(Knob::TRANSPOSE), 1.0);
        assert_eq!(user.text(Knob::TRANSPOSE), shown);
    }
    for shown in ["17", "18"] {
        user.scroll(user.dial(Knob::VOICES), 1.0);
        assert_eq!(user.text(Knob::VOICES), shown);
    }
}

#[test]
fn the_wheel_and_a_drag_turn_unison() {
    let mut user = on_the_page();
    for shown in ["2", "3"] {
        user.scroll(user.dial(Knob::UNISON_VOICES), 1.0);
        assert_eq!(user.text(Knob::UNISON_VOICES), shown);
    }
    user.drag(user.dial(Knob::UNISON_DETUNE), (0.0, -40.0));
    assert!(user.value("Unison Detune") > 30.0);
    user.drag(user.dial(Knob::UNISON_WIDTH), (0.0, 40.0));
    assert!(user.value("Unison Width") < 0.9);
}

/// Which knobs of the page look another way once there are copies.
fn changed_by_copies(page: Point) -> Redraw {
    let mut user = User::new();
    user.click(page);
    let alone = user.view();
    user.automate("Unison Voices", 4.0);
    let in_unison = user.view();
    // From one number of copies to another nothing more changes.
    user.automate("Unison Voices", 5.0);
    let more = Redraw::between(&in_unison, &user.view());
    let own = Part::Knob(Knob::UNISON_VOICES);
    let expected = if page == GLOBAL { vec![own] } else { vec![] };
    assert_eq!(more, Redraw::Parts(expected));
    Redraw::between(&alone, &in_unison)
}

#[test]
fn knobs_show_whether_they_are_heard_with_copies_and_without() {
    assert_eq!(
        changed_by_copies(MAIN),
        Redraw::Parts(vec![Part::Knob(Knob::SPREAD)])
    );
    assert_eq!(
        changed_by_copies(GLOBAL),
        Redraw::Parts(vec![
            Part::Knob(Knob::UNISON_VOICES),
            Part::Knob(Knob::UNISON_DETUNE),
            Part::Knob(Knob::UNISON_WIDTH),
        ])
    );
}

#[test]
fn the_detune_and_the_width_can_be_picked_as_targets() {
    for target in [Target::UnisonDetune, Target::UnisonWidth] {
        let mut user = User::new();
        user.click(MATRIX);
        user.click(crate::matrix::target_name(
            MatrixSource::ModWheel as usize,
            0,
        ));
        // In the order of their numbers, but for the four ratios before them.
        user.click(target_tile(&user, usize::from(target.number()) + 3));
        let picked = user.view().patch.matrix.0[MatrixSource::ModWheel as usize][0];
        assert_eq!(picked.target, target);
    }
}

#[test]
fn the_fixed_start_shows_whether_it_is_heard() {
    let mut user = on_the_page();
    let display = Part::Display;
    let before = user.view();
    user.automate("Unison Fixed Start", 1.0);
    let on = user.view();
    assert_eq!(
        Redraw::between(&before, &on),
        Redraw::Parts(vec![display.clone()])
    );
    user.automate("Unison Voices", 2.0);
    let Redraw::Parts(parts) = Redraw::between(&on, &user.view()) else {
        panic!("only some parts change");
    };
    assert!(parts.contains(&display));
}

#[test]
fn the_page_follows_the_host() {
    let mut user = on_the_page();
    let before = user.view();
    user.automate("Soft Top", 1.0);
    let display = Redraw::Parts(vec![Part::Display]);
    assert_eq!(Redraw::between(&before, &user.view()), display);
    user.automate("Shaper On", 1.0);
    user.automate("Shaper Curve", 2.0);
    user.automate("Transpose", 7.0);
    user.automate("Pan", 1.0);
    user.automate("Voices", 1.0);
    assert_eq!(user.text(Knob::TRANSPOSE), "+7 st");
    assert_eq!(user.text(Knob::PAN), "100 R");
    assert_eq!(user.text(Knob::VOICES), "1");
    let shaper = user.view().patch.global.shaper;
    assert!(shaper.on);
    assert_eq!(shaper.curve, ShaperCurve::Fold);
}
