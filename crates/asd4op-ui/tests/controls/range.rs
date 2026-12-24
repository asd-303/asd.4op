//! The range of a knob: the ends of what its sources do to it, and what taking hold of one does.

use crate::user::*;
use asd4op_engine::params::{cutoff_hz, matrix_amount, matrix_target, param};
use asd4op_engine::reach::{Mover, moved};
use asd4op_engine::{MatrixSource, ROUTES, Rules, Target};
use asd4op_ui::{Edit, Input, Knob, Part, Point, Redraw, Response, Vec2};
use std::f64::consts::PI;

const WHEEL: Mover = Mover::Matrix(MatrixSource::ModWheel, 0);

/// A user on the filter page, whose frequency stands at 0.4.
fn on_filter() -> User {
    let mut user = User::new();
    user.automate("Filter Frequency", 0.4);
    user.click(FILTER);
    user
}

fn set(user: &mut User, mover: Mover, target: Target, amount: f64) {
    let id = match mover {
        Mover::Lfo => id("LFO Target"),
        Mover::LfoSecond => id("LFO Target 2"),
        Mover::Matrix(source, route) => matrix_target(source, route),
    };
    user.automate(param(id).name, target.number().into());
    user.automate(amount_name(mover), amount);
}

fn amount_name(mover: Mover) -> &'static str {
    param(mover.amount_param()).name
}

/// The place on the arc around a knob's dial, whose turn is three quarters of a circle.
fn on_arc(user: &User, knob: Knob, position: f64) -> Point {
    user.dial(knob) + Vec2::from_angle(PI * (0.75 + 1.5 * position)) * 29.0
}

/// Where an offset leads the filter's frequency, on its dial.
fn led(offset: f32) -> f64 {
    moved(id("Filter Frequency"), 0.4, offset, Rules::NEWEST)
}

/// Takes hold of what is at one place on the arc and drags it around the knob to another one.
/// Returns what the last step was answered with.
fn pull(user: &mut User, knob: Knob, from: f64, to: f64) -> Response {
    user.wait(5000);
    user.press(on_arc(user, knob, from));
    for step in 1..=20 {
        let place = from + (to - from) * f64::from(step) / 20.0;
        user.move_to(on_arc(user, knob, place));
    }
    user.release()
}

fn pointed(user: &User) -> Option<Mover> {
    user.view().pointed?.mover
}

/// A drag begins once the pointer has gone 3 pixels, which are not a part of it: on the arc about
/// 0.02 of the dial.
const BEGINNING: f64 = 0.022;

#[test]
fn dragging_an_end_sets_the_amount_and_nothing_else() {
    let mut user = on_filter();
    set(&mut user, WHEEL, Target::FilterFrequency, 0.2);
    pull(&mut user, Knob::FILTER_FREQUENCY, led(0.2), 0.9);
    assert_eq!(changed(&user.edits), ["Mod Wheel Amount 1"]);
    assert_one_change(&user.edits, "Mod Wheel Amount 1");
    assert!(user.all_ended());
    assert!((user.value("Filter Frequency") - 0.4).abs() < 1e-6);

    // The wheel at full now leads to where the end was let go.
    let amount = user.value("Mod Wheel Amount 1") as f32;
    assert!((led(amount) - (0.9 - BEGINNING)).abs() < 2e-3, "{amount}");
    let octaves = (cutoff_hz(led(amount)) / cutoff_hz(0.4)).log2();
    assert!((f64::from(amount) - octaves / 5.0).abs() < 1e-5);

    // The matrix page has the same amount.
    let shown = user.view().patch.matrix.0[MatrixSource::ModWheel as usize][0];
    assert_eq!(shown.amount, amount);
}

#[test]
fn an_end_dragged_past_the_knob_turns_the_amount_around() {
    let mut user = on_filter();
    set(&mut user, WHEEL, Target::FilterFrequency, 0.2);
    pull(&mut user, Knob::FILTER_FREQUENCY, led(0.2), 0.2);
    let amount = user.value("Mod Wheel Amount 1") as f32;
    assert!(amount < 0.0);
    assert!((led(amount) - (0.2 + BEGINNING)).abs() < 2e-3, "{amount}");
}

#[test]
fn a_source_that_goes_both_ways_can_be_dragged_at_either_end() {
    for mover in [Mover::Lfo, Mover::Matrix(MatrixSource::Bend, 1)] {
        for (way, to) in [(1.0, 0.75), (-1.0, 0.05)] {
            let mut user = on_filter();
            set(&mut user, mover, Target::FilterFrequency, 0.3);
            pull(&mut user, Knob::FILTER_FREQUENCY, led(0.3 * way), to);
            assert_eq!(changed(&user.edits), [amount_name(mover)]);
            assert_one_change(&user.edits, amount_name(mover));
            let amount = user.value(amount_name(mover)) as f32;
            assert!(amount > 0.3, "{mover:?} {way}: {amount}");
            let to = to - BEGINNING * f64::from(way);
            assert!((led(amount * way) - to).abs() < 2e-3, "{amount}");
        }
    }
}

/// Every route there is on one knob, all to the same place, together with the LFO.
#[test]
fn every_source_of_a_crowded_knob_can_be_taken_hold_of() {
    let knob = Knob::FILTER_RESONANCE;
    for resonance in [0.0, 0.5, 1.0] {
        let mut user = on_filter();
        user.automate("Filter Resonance", resonance);
        let all: Vec<Mover> = Mover::all().collect();
        assert_eq!(all.len(), 2 + ROUTES * MatrixSource::COUNT);
        for mover in &all {
            set(&mut user, *mover, Target::Resonance, 0.1);
        }
        for mover in all {
            let mut places = (0..=400).map(|step| f64::from(step) / 400.0);
            let place = places.find(|place| {
                user.move_to(on_arc(&user, knob, *place));
                pointed(&user) == Some(mover)
            });
            let place = place.unwrap_or_else(|| panic!("{mover:?} at {resonance}"));
            user.edits.clear();
            user.click(on_arc(&user, knob, place));
            assert!(user.edits.is_empty(), "a click changes nothing");
            // Away from the limit that the ends may be cut at.
            let to = if resonance == 1.0 {
                place - 0.3
            } else {
                place + 0.3
            };
            pull(&mut user, knob, place, to);
            assert_eq!(changed(&user.edits), [amount_name(mover)]);
            user.automate(amount_name(mover), 0.1);
        }
    }
}

#[test]
fn a_double_click_on_an_end_sets_the_amount_to_nothing() {
    let mut user = on_filter();
    set(&mut user, WHEEL, Target::FilterFrequency, 0.4);
    let end = on_arc(&user, Knob::FILTER_FREQUENCY, led(0.4));
    user.double_click(end);
    assert_eq!(changed(&user.edits), ["Mod Wheel Amount 1"]);
    assert_one_change(&user.edits, "Mod Wheel Amount 1");
    assert_eq!(user.value("Mod Wheel Amount 1"), 0.0);
    assert!((user.value("Filter Frequency") - 0.4).abs() < 1e-6);

    // The source is still set to the knob, and can be pulled out again from where that stands.
    pull(&mut user, Knob::FILTER_FREQUENCY, 0.4, 0.7);
    assert!(user.value("Mod Wheel Amount 1") > 0.3);
}

#[test]
fn an_end_at_the_limit_keeps_its_amount_until_it_is_pulled_back() {
    let mut user = on_filter();
    user.automate("Filter Frequency", 0.6);
    set(&mut user, WHEEL, Target::FilterFrequency, 1.0);
    let led = |offset| moved(id("Filter Frequency"), 0.6, offset, Rules::NEWEST);
    assert_eq!(led(1.0), 1.0);
    // Down, out of the dial's end.
    pull(&mut user, Knob::FILTER_FREQUENCY, 1.0, 1.15);
    assert!(user.edits.is_empty());
    assert_eq!(user.value("Mod Wheel Amount 1"), 1.0);
    // Even once around, over the gap at the bottom, nothing jumps to the other end.
    pull(&mut user, Knob::FILTER_FREQUENCY, 1.0, 1.32);
    assert_eq!(user.value("Mod Wheel Amount 1"), 1.0);
    pull(&mut user, Knob::FILTER_FREQUENCY, 1.0, 0.8);
    let amount = user.value("Mod Wheel Amount 1") as f32;
    assert!((led(amount) - (0.8 + BEGINNING)).abs() < 2e-3);
}

#[test]
fn shift_makes_the_steps_of_an_end_smaller() {
    let mut user = on_filter();
    set(&mut user, WHEEL, Target::FilterFrequency, 0.2);
    let knob = Knob::FILTER_FREQUENCY;
    let from = led(0.2);
    user.press_with(on_arc(&user, knob, from), SHIFT);
    for step in 1..=20 {
        let place = from + 0.02 * f64::from(step);
        user.move_with(on_arc(&user, knob, place), SHIFT);
    }
    user.release();
    let way = led(user.value("Mod Wheel Amount 1") as f32) - from;
    assert!((way - 0.1 * (0.4 - BEGINNING)).abs() < 1e-3, "{way}");
}

#[test]
fn the_dial_the_number_and_the_wheel_do_what_they_did() {
    let knob = Knob::FILTER_FREQUENCY;
    let mut user = on_filter();
    set(&mut user, WHEEL, Target::FilterFrequency, 0.2);
    user.drag(user.dial(knob), (18.0, 0.0));
    assert_eq!(changed(&user.edits), ["Filter Frequency"]);
    assert!((user.value("Filter Frequency") - 0.5).abs() < 1e-6);
    user.edits.clear();
    user.enter(knob, "1 kHz");
    assert_eq!(changed(&user.edits), ["Filter Frequency"]);
    user.edits.clear();
    user.scroll(user.dial(knob), 1.0);
    assert_eq!(changed(&user.edits), ["Filter Frequency"]);
    assert!((user.value("Mod Wheel Amount 1") - 0.2).abs() < 1e-6);
}

#[test]
fn a_knob_that_nothing_moves_has_no_ends() {
    let mut user = on_filter();
    // Set to another knob, and switched off.
    set(&mut user, WHEEL, Target::Resonance, 0.5);
    set(&mut user, Mover::Lfo, Target::FilterFrequency, 0.5);
    user.automate("LFO On", 0.0);
    for step in 0..=100 {
        let at = on_arc(&user, Knob::FILTER_FREQUENCY, f64::from(step) / 100.0);
        let response = user.move_to(at);
        assert_eq!(response.redraw, Redraw::Parts(vec![]));
        assert_eq!(user.view().pointed, None);
    }
}

#[test]
fn the_pointer_shows_the_ends_of_one_knob_and_draws_only_that() {
    let knob = Knob::FILTER_FREQUENCY;
    let mut user = on_filter();
    set(&mut user, WHEEL, Target::FilterFrequency, 0.2);
    set(&mut user, Mover::Lfo, Target::Resonance, 0.2);
    let only = Redraw::Parts(vec![Part::Knob(knob)]);
    assert_eq!(user.move_to(user.dial(knob)).redraw, only);
    let seen = user.view().pointed.unwrap();
    assert_eq!((seen.knob, seen.mover, seen.dragged), (knob, None, false));
    let end = on_arc(&user, knob, led(0.2));
    assert_eq!(user.move_to(end).redraw, only);
    assert_eq!(pointed(&user), Some(WHEEL));
    assert_eq!(user.give(Input::PointerLeft).redraw, only);
    assert_eq!(user.view().pointed, None);

    // While it is turned, the pointer may cross others.
    user.press(user.dial(knob));
    user.move_to(user.dial(Knob::FILTER_RESONANCE));
    assert_eq!(user.view().pointed.map(|seen| seen.knob), Some(knob));
    user.release();
    assert_eq!(
        user.view().pointed.map(|seen| seen.knob),
        Some(Knob::FILTER_RESONANCE)
    );
}

#[test]
fn a_source_the_host_takes_away_is_let_go_in_one_gesture() {
    let knob = Knob::FILTER_FREQUENCY;
    let mut user = on_filter();
    set(&mut user, WHEEL, Target::FilterFrequency, 0.2);
    user.press(on_arc(&user, knob, led(0.2)));
    user.move_to(on_arc(&user, knob, 0.8));
    assert!(user.view().pointed.unwrap().dragged);
    user.automate("Mod Wheel Target 1", 0.0);
    assert_eq!(user.view().pointed, None);
    user.give(Input::FocusLost);
    assert!(user.all_ended());
    assert!(
        matches!(user.edits.last(), Some(Edit::End(id)) if *id == matrix_amount(MatrixSource::ModWheel, 0))
    );
}

/// The end of a source on a ratio snaps to whole ratios as it is dragged.
#[test]
fn an_end_on_a_ratio_leads_from_one_whole_ratio_to_another() {
    let coarse = |ratio: f64| ratio / 48.0;
    let mut user = User::new();
    user.click(OPERATORS[0]);
    user.automate("A Coarse", 2.0);
    set(&mut user, WHEEL, Target::RatioA, 0.25);
    // The beginning of a drag is as long as a step.
    let to = coarse(12.0) + BEGINNING;
    pull(&mut user, Knob::Coarse, coarse(6.0), to);
    assert_eq!(user.value("Mod Wheel Amount 1"), 10.0 / 16.0);
    // As far as Coarse goes, which is more than an amount of 100 % leads to from here.
    pull(&mut user, Knob::Coarse, coarse(12.0), 1.0);
    assert_eq!(user.value("Mod Wheel Amount 1"), 1.0);
    assert_eq!(user.value("A Coarse"), 2.0);
    user.automate("A Coarse", 40.0);
    user.automate("Mod Wheel Amount 1", 0.25);
    pull(&mut user, Knob::Coarse, coarse(44.0), 1.0 + BEGINNING);
    assert_eq!(user.value("Mod Wheel Amount 1"), 8.0 / 16.0);
}

/// The end of the LFO's steps is where the highest of them leads, not where a level of 100 % would.
#[test]
fn the_end_of_steps_is_where_the_highest_one_leads() {
    let coarse = |ratio: f64| ratio / 48.0;
    let mut user = User::new();
    user.click(OPERATORS[0]);
    user.automate("A Coarse", 2.0);
    set(&mut user, Mover::Lfo, Target::RatioA, 0.5);
    user.automate("LFO Steps On", 1.0);
    user.automate("LFO Step 3", 0.5);
    // The beginning of a drag is as long as a step.
    pull(
        &mut user,
        Knob::Coarse,
        coarse(6.0),
        coarse(8.0) + BEGINNING,
    );
    assert_eq!(user.value("LFO Amount"), 0.75);
    // Steps that are all at 0 lead nowhere, whatever the amount.
    user.automate("LFO Step 3", 0.0);
    pull(&mut user, Knob::Coarse, coarse(2.0), coarse(8.0));
    assert_eq!(user.value("LFO Amount"), 0.75);
}

/// The wheel at -50 % halves the height of a new sound, wherever the knob stands, and takes half of
/// the whole height away from one of asd.4op 0.1.0.
#[test]
fn the_volume_reaches_as_far_as_the_rules_of_the_sound_say() {
    let mut user = User::new();
    user.automate("Gain", -3.0);
    set(&mut user, WHEEL, Target::Volume, -0.5);
    user.click(MAIN);
    let half = 10f64.powf(-3.0 / 20.0) - 0.5;
    for (rules, to_db) in [
        (Rules::NEWEST, -3.0 + 20.0 * 0.5f64.log10()),
        (Rules::FIRST, 20.0 * half.log10()),
        (Rules::NEWEST, -3.0 + 20.0 * 0.5f64.log10()),
    ] {
        user.automate("Mod Wheel Amount 1", -0.5);
        let before = user.view();
        user.controls.show_rules(rules);
        if before.patch.rules != rules {
            let redraw = Redraw::between(&before, &user.view());
            assert_eq!(redraw, Redraw::Parts(vec![Part::Knob(Knob::VOLUME)]));
        }
        let place = |db: f64| (db + 48.0) / 54.0;
        user.move_to(on_arc(&user, Knob::VOLUME, place(to_db)));
        assert_eq!(pointed(&user), Some(WHEEL), "{rules:?}");

        // Dragged to -12 dB, the end stays under the pointer.
        pull(&mut user, Knob::VOLUME, place(to_db), place(-12.0));
        let amount = user.value("Mod Wheel Amount 1") as f32;
        let led = moved(id("Gain"), -3.0, amount, rules);
        assert!(
            (led + 12.0).abs() < 54.0 * (BEGINNING + 2e-3),
            "{rules:?}: {led}"
        );
    }
}
