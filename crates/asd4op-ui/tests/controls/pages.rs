//! The pages beside the operators'.

use crate::user::*;
use asd4op_ui::{Display, Knob, Page, Selection};

#[test]
fn the_numbers_in_projects_never_change() {
    assert_eq!(Page::Main.number(), 1);
    assert_eq!(Page::Pitch.number(), 4);
    assert_eq!(Page::Matrix.number(), 5);
    assert_eq!(Page::Lfo.number(), 3);
    assert_eq!(Page::Filter.number(), 2);
    assert_eq!(Page::Global.number(), 6);
    for page in Page::ALL {
        assert_ne!(page.number(), 0, "0 stands for no page");
        assert_eq!(Page::from_number(page.number()), Some(*page));
    }
    assert_eq!(Page::from_number(0), None);
    assert_eq!(Page::from_number(255), None);
}

#[test]
fn every_page_can_be_gone_back_to_with_its_operator() {
    for page in Page::ALL.iter().copied().map(Some).chain([None]) {
        let selection = Selection {
            operator: 2,
            page,
            wave: false,
        };
        let mut user = User::new();
        user.controls.select(selection);
        assert_eq!(user.controls.selection(), selection);
        assert_eq!(user.view().selected, 2);
        let expected = page.map_or(Display::Envelope, Display::Page);
        assert_eq!(user.view().display, expected);
    }
}

#[test]
fn a_knob_that_is_not_shown_reads_as_nothing() {
    let user = User::new();
    assert_ne!(user.text(Knob::Level), "");
    assert_eq!(user.text(Knob::VOLUME), "");
}

#[test]
fn the_pages_stand_in_a_row_in_their_order() {
    let mut user = User::new();
    for (place, page) in [
        (FILTER, Page::Filter),
        (LFO, Page::Lfo),
        (PITCH, Page::Pitch),
        (MATRIX, Page::Matrix),
        (MAIN, Page::Main),
        (GLOBAL, Page::Global),
    ] {
        user.click(place);
        assert_eq!(user.view().display, Display::Page(page));
    }
}

#[test]
fn the_pitch_page_turns_its_envelope_on_and_off() {
    let mut user = User::new();
    user.click(PITCH);
    for (value, on) in [(0.0, false), (1.0, true)] {
        user.edits.clear();
        user.click(PAGE_ON);
        assert_one_change(&user.edits, "Pitch On");
        assert_eq!(user.value("Pitch On"), value);
        assert_eq!(user.view().patch.pitch_envelope.on, on);
    }
    // The main page has nothing to turn off: its switch for glide is in that place.
    user.edits.clear();
    user.click(MAIN);
    user.click(PAGE_ON);
    assert_one_change(&user.edits, "Glide Always");
    assert_eq!(user.edits.len(), 3, "{:?}", user.edits);
}

#[test]
fn the_knobs_of_the_pitch_page_can_be_typed() {
    let mut user = User::new();
    user.click(PITCH);
    for (knob, typed, name, shown) in [
        (Knob::PITCH_AMOUNT, "-24", "Pitch Amount", "−24.0 st"),
        (Knob::PITCH_ATTACK, "5", "Pitch Attack", "5.0 ms"),
        (Knob::PITCH_DECAY, "30 ms", "Pitch Decay", "30.0 ms"),
        (Knob::PITCH_INITIAL, "96", "Pitch Initial", "+96.0 st"),
        (Knob::PITCH_SUSTAIN, "+12 st", "Pitch Sustain", "+12.0 st"),
        (Knob::PITCH_END, "-0.5", "Pitch End", "−0.5 st"),
        (Knob::PITCH_RELEASE, "60", "Pitch Release", "60.0 ms"),
        (
            Knob::PITCH_BY_VELOCITY,
            "50",
            "Pitch Time by Velocity",
            "+50 %",
        ),
        (Knob::PITCH_BY_KEY, "-25", "Pitch Time by Key", "−25 %"),
        (Knob::PITCH_TARGET, "c", "Pitch Target", "C"),
    ] {
        user.edits.clear();
        user.enter(knob, typed);
        assert_one_change(&user.edits, name);
        assert_eq!(user.text(knob), shown);
    }
    assert_eq!(user.value("Pitch Amount"), -24.0);
    assert_eq!(user.value("Pitch Target"), 4.0);
}

#[test]
fn the_wheel_steps_through_the_operators_the_pitch_envelope_moves() {
    let mut user = User::new();
    user.click(PITCH);
    for shown in ["A", "B", "C", "D", "D"] {
        user.scroll(user.dial(Knob::PITCH_TARGET), 1.0);
        assert_eq!(user.text(Knob::PITCH_TARGET), shown);
    }
}
