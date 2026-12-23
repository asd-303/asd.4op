//! The ways of playing and glide, on the main page.

use crate::user::*;
use asd4op_engine::VoiceMode;
use asd4op_ui::{Knob, Point};

/// Poly, mono, legato and glide always.
const SWITCHES: [Point; 4] = [at(658.0), at(720.0), at(787.0), at(875.0)];

const fn at(x: f64) -> Point {
    Point::new(x, 80.0)
}

fn on_the_page() -> User {
    let mut user = User::new();
    user.click(MAIN);
    user
}

#[test]
fn a_click_picks_a_way_of_playing() {
    let mut user = on_the_page();
    for mode in [VoiceMode::Legato, VoiceMode::Poly, VoiceMode::Mono] {
        let switch = SWITCHES[mode as usize];
        user.edits.clear();
        user.click(switch);
        assert_one_change(&user.edits, "Voice Mode");
        assert_eq!(user.view().patch.playing.mode, mode);
        // One of them is always on.
        user.edits.clear();
        user.click(switch);
        assert_eq!(user.edits, []);
    }
}

#[test]
fn a_click_lets_every_note_glide_or_only_overlapping_ones() {
    let mut user = on_the_page();
    for always in [true, false] {
        user.edits.clear();
        user.click(SWITCHES[3]);
        assert_one_change(&user.edits, "Glide Always");
        assert_eq!(user.view().patch.playing.glide_always, always);
    }
}

#[test]
fn the_glide_time_can_be_typed() {
    let mut user = on_the_page();
    for (typed, shown) in [("80", "80.0 ms"), ("1.5 s", "1.50 s"), ("0", "0.0 ms")] {
        user.edits.clear();
        user.enter(Knob::GLIDE, typed);
        assert_one_change(&user.edits, "Glide Time");
        assert_eq!(user.text(Knob::GLIDE), shown);
    }
}

#[test]
fn the_page_follows_the_host() {
    let mut user = on_the_page();
    user.automate("Voice Mode", 2.0);
    user.automate("Glide Always", 1.0);
    user.automate("Glide Time", 1.0);
    assert_eq!(user.text(Knob::GLIDE), "2.00 s");
    let playing = user.view().patch.playing;
    assert_eq!(playing.mode, VoiceMode::Legato);
    assert!(playing.glide_always);
    assert!((playing.glide_s - 2.0).abs() < 1e-6, "{}", playing.glide_s);
}
