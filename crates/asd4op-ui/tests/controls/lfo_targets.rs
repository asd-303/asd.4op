//! The LFO's two targets, each with its field and its amount, and its random levels.

use crate::lfo::{HELD, SHAPES, SMOOTH, STEPS, TARGET, TARGET_2};
use crate::target_sheet::target_tile;
use crate::user::*;
use asd4op_engine::params::{LFO_TARGET, LFO_TARGET_2, matrix_amount, matrix_target, param};
use asd4op_engine::reach::Mover;
use asd4op_engine::{LfoWave, MatrixSource, Random, Target};
use asd4op_ui::{Display, Knob, Page, Part, Point, Redraw, Vec2, step_bars};
use std::f64::consts::PI;

const AMOUNT: Knob = Knob::LFO_AMOUNT;
const AMOUNT_2: Knob = Knob::LFO_AMOUNT_2;

fn on_its_page() -> User {
    let mut user = User::new();
    user.click(LFO);
    user
}

fn wave(user: &User) -> LfoWave {
    user.view().patch.lfo.wave()
}

#[test]
fn a_click_on_a_random_wave_picks_it_and_one_on_any_other_leaves_it() {
    let mut user = on_its_page();
    user.automate("LFO Shape", 2.0);
    for (at, value, random) in [(HELD, 1.0, Random::Held), (SMOOTH, 2.0, Random::Smooth)] {
        user.click(at);
        assert_eq!(user.value("LFO Random"), value);
        assert_eq!(wave(&user), LfoWave::Random(random));
        assert_one_change(&user.edits, "LFO Random");
        assert_eq!(changed(&user.edits), ["LFO Random"]);
        user.edits.clear();
        user.click(at);
        assert_eq!(user.edits, [], "it is picked already");
    }
    user.click(STEPS);
    assert_eq!(changed(&user.edits), ["LFO Steps On", "LFO Random"]);
    assert_eq!(wave(&user), LfoWave::Steps);
    assert!(step_bars(&user.view()).is_some());
    user.click(HELD);
    assert_eq!(user.value("LFO Steps On"), 0.0);
    assert!(step_bars(&user.view()).is_none());
    user.edits.clear();
    // Back to the shape from before.
    user.click(SHAPES[2]);
    assert_eq!(changed(&user.edits), ["LFO Random"]);
    assert_eq!(user.value("LFO Shape"), 2.0);
    assert!(matches!(wave(&user), LfoWave::Shape(_)));
}

/// Of a later asd.4op. It plays as off, so the shape is what is picked. The number is kept until another
/// wave is.
#[test]
fn an_unknown_kind_of_random_levels_shows_the_shape_until_a_wave_is_picked() {
    for (at, random) in [(HELD, 1.0), (SMOOTH, 2.0)] {
        let mut user = on_its_page();
        user.automate("LFO Shape", 2.0);
        user.automate("LFO Random", 9.0);
        assert!(matches!(wave(&user), LfoWave::Shape(_)));
        user.click(SHAPES[2]);
        assert_eq!(user.edits, [], "it is picked already");
        assert_eq!(user.value("LFO Random"), 9.0);
        user.click(at);
        assert_eq!(changed(&user.edits), ["LFO Random"]);
        assert_eq!(user.value("LFO Random"), random);
    }
}

#[test]
fn random_levels_hide_the_steps_that_a_host_turns_on_with_them() {
    let mut user = on_its_page();
    user.automate("LFO Steps On", 1.0);
    user.automate("LFO Random", 1.0);
    assert!(step_bars(&user.view()).is_none());
    assert_eq!(user.text(Knob::LFO_STEPS), "", "no knob for them");
    // A click on what is shown as picked puts the other one out of the way.
    user.click(HELD);
    assert_eq!(changed(&user.edits), ["LFO Steps On"]);
}

#[test]
fn each_field_opens_the_sheet_for_its_own_target() {
    for (field, name, id) in [
        (TARGET, "LFO Target", LFO_TARGET),
        (TARGET_2, "LFO Target 2", LFO_TARGET_2),
    ] {
        let mut user = on_its_page();
        user.automate("LFO Target", 6.0);
        user.automate("LFO Target 2", 7.0);
        user.click(field);
        let view = user.view();
        assert_eq!(view.choosing, Some(id));
        let set = Target::from_number(user.value(name) as u8);
        assert_eq!(view.targets, Some(set));
        // The first of the second row, or the third.
        user.click(target_tile(&user, 7));
        assert_eq!(user.value(name), 8.0);
        assert_one_change(&user.edits, name);
        assert_eq!(changed(&user.edits), [name]);
        assert_eq!(user.view().choosing, None);
        assert_eq!(user.view().display, Display::Page(Page::Lfo));
    }
}

#[test]
fn a_click_on_a_field_under_the_sheet_closes_it_or_goes_on_to_the_other_target() {
    let mut user = on_its_page();
    user.click(TARGET);
    user.click(TARGET_2);
    assert_eq!(user.view().choosing, Some(LFO_TARGET_2));
    user.click(TARGET_2);
    assert_eq!((user.view().choosing, user.view().targets), (None, None));
    assert_eq!(user.edits, []);
}

#[test]
fn the_second_amount_is_dragged_typed_and_reset_by_itself() {
    let mut user = on_its_page();
    user.automate("LFO Target 2", Target::Volume.number().into());
    user.drag(user.dial(AMOUNT_2), (0.0, -45.0));
    assert_eq!(user.text(AMOUNT_2), "+50 %");
    assert_one_change(&user.edits, "LFO Amount 2");
    user.enter(AMOUNT_2, "-30");
    assert_eq!(user.text(AMOUNT_2), "−30 %");
    assert_eq!(user.value("LFO Amount"), 0.0);
    user.scroll(user.dial(AMOUNT_2), 1.0);
    assert_eq!(user.text(AMOUNT_2), "−28 %");
    user.double_click(user.dial(AMOUNT_2));
    assert_eq!(user.value("LFO Amount 2"), 0.0);
}

#[test]
fn nothing_moves_when_the_steps_get_their_knob() {
    let mut user = on_its_page();
    let knobs = [
        AMOUNT,
        AMOUNT_2,
        Knob::LFO_RATE,
        Knob::LFO_PHASE,
        Knob::LFO_FADE_IN,
    ];
    let places = knobs.map(|knob| user.dial(knob));
    user.click(STEPS);
    assert_eq!(knobs.map(|knob| user.dial(knob)), places);
    // The knobs of both rows stand under each other.
    assert_eq!(user.dial(Knob::LFO_PHASE).x, places[0].x);
    assert_eq!(user.dial(Knob::LFO_STEPS).x, places[1].x);
}

/// The place on the arc around a knob's dial.
fn on_arc(user: &User, knob: Knob, position: f64) -> Point {
    user.dial(knob) + Vec2::from_angle(PI * (0.75 + 1.5 * position)) * 29.0
}

#[test]
fn both_targets_on_one_knob_have_ends_and_names_of_their_own() {
    let knob = Knob::FILTER_RESONANCE;
    let mut user = User::new();
    user.click(FILTER);
    user.automate("Filter Resonance", 0.5);
    for (name, amount) in [("LFO", 0.1), ("LFO", 0.3)].iter().zip(["", " 2"]) {
        let ((name, amount), number) = (name, amount);
        let target = Target::Resonance.number().into();
        user.automate(&format!("{name} Target{number}"), target);
        user.automate(&format!("{name} Amount{number}"), *amount);
    }
    for (mover, name, from, to) in [
        (Mover::Lfo, "LFO Amount", 0.6, 0.7),
        (Mover::LfoSecond, "LFO Amount 2", 0.8, 0.9),
        (Mover::LfoSecond, "LFO Amount 2", 0.2, 0.05),
    ] {
        user.automate("LFO Amount", 0.1);
        user.automate("LFO Amount 2", 0.3);
        user.edits.clear();
        user.wait(5000);
        user.press(on_arc(&user, knob, from));
        assert_eq!(user.view().pointed.unwrap().mover, Some(mover));
        for step in 1..=20 {
            let place = from + (to - from) * f64::from(step) / 20.0;
            user.move_to(on_arc(&user, knob, place));
        }
        user.release();
        assert_eq!(changed(&user.edits), [name]);
        // The first 3 pixels tell a drag from a click.
        let amount = (to - 0.5f64).abs();
        assert!((user.value(name) - amount).abs() < 0.03, "{name}");
    }
}

#[test]
fn a_source_of_both_amounts_has_an_end_on_each_knob() {
    let wheel = Mover::Matrix(MatrixSource::ModWheel, 0);
    let mut user = on_its_page();
    user.automate("LFO Target 2", Target::Volume.number().into());
    let target = param(matrix_target(MatrixSource::ModWheel, 0)).name;
    user.automate(target, Target::LfoAmount.number().into());
    let amount = param(matrix_amount(MatrixSource::ModWheel, 0)).name;
    for knob in [AMOUNT, AMOUNT_2] {
        user.automate(amount, 0.2);
        user.move_to(on_arc(&user, knob, 0.7));
        let pointed = user.view().pointed.unwrap();
        assert_eq!((pointed.knob, pointed.mover), (knob, Some(wheel)));
    }
}

#[test]
fn an_amount_is_grey_while_its_target_leads_nowhere() {
    let mut user = on_its_page();
    let volume = Target::Volume.number().into();
    let resonance = Target::Resonance.number().into();
    let amount = |knob| Part::Knob(knob);
    let mut redraw = |name: &str, value: f64| {
        let before = user.view();
        user.automate(name, value);
        Redraw::between(&before, &user.view())
    };
    let field = |mover| Part::Target(mover);
    let parts = |parts: &[Part]| Redraw::Parts(parts.to_vec());
    // From none to one that is heard, and to one that is off.
    let both = [amount(AMOUNT_2), field(Mover::LfoSecond)];
    assert_eq!(redraw("LFO Target 2", volume), parts(&both));
    assert_eq!(redraw("LFO Target 2", resonance), parts(&both));
    assert_eq!(redraw("Filter On", 1.0), parts(&both));
    let first = [field(Mover::Lfo)];
    assert_eq!(redraw("LFO Target", volume), parts(&first));
}

#[test]
fn only_what_changes_is_drawn_again() {
    let mut user = on_its_page();
    user.automate("LFO Target 2", Target::Volume.number().into());
    user.automate("LFO Amount", 0.5);
    let mut redraw = |act: &dyn Fn(&mut User)| {
        let before = user.view();
        act(&mut user);
        Redraw::between(&before, &user.view())
    };
    let parts = |parts: &[Part]| Redraw::Parts(parts.to_vec());
    let page = Part::Display;
    assert_eq!(
        redraw(&|user| {
            user.click(HELD);
        }),
        parts(&[page])
    );
    assert_eq!(
        redraw(&|user| {
            user.click(SMOOTH);
        }),
        parts(&[page])
    );
    // The page says how fast the levels come.
    let rate = [page, Part::Knob(Knob::LFO_RATE)];
    assert_eq!(redraw(&|user| user.automate("LFO Rate", 0.3)), parts(&rate));
    // The drawing has the amount of the first target.
    let second = [Part::Knob(AMOUNT_2)];
    let more = |user: &mut User| user.automate("LFO Amount 2", 0.3);
    assert_eq!(redraw(&more), parts(&second));
    let first = [page, Part::Knob(AMOUNT)];
    let more = |user: &mut User| user.automate("LFO Amount", 0.3);
    assert_eq!(redraw(&more), parts(&first));
    assert_eq!(
        redraw(&|user| {
            user.click(TARGET);
        }),
        Redraw::All
    );
    assert_eq!(
        redraw(&|user| {
            user.click(TARGET_2);
        }),
        Redraw::All
    );
}
