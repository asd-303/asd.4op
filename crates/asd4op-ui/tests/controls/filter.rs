//! The filter's page.

use crate::user::*;
use asd4op_engine::FilterType;
use asd4op_ui::{Knob, Point};

/// Low, high, band, notch and 24 dB.
pub const SWITCHES: [Point; 5] = [at(600.0), at(655.0), at(715.0), at(780.0), at(840.0)];

const fn at(x: f64) -> Point {
    Point::new(x, 80.0)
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
    for steep in [true, false] {
        user.edits.clear();
        user.click(SWITCHES[4]);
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
