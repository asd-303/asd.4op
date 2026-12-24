//! The selected operator and page come back with the window and with the project.

use crate::rig::*;
use asd4op_clap::params::{OP_BASE, PARAMS, Params, param};
use asd4op_clap::settings::SettingsFile;
use asd4op_engine::Rules;
use asd4op_ui::{Key, Point};
use clack_host::prelude::*;
use std::sync::Arc;

const OPERATOR_C: Point = Point::new(146.0, 190.0);
const OPERATOR_D: Point = Point::new(216.0, 190.0);
const FILTER: Point = Point::new(40.0, 522.0);
const LFO: Point = Point::new(73.0, 522.0);
const PITCH: Point = Point::new(107.0, 522.0);
const MATRIX: Point = Point::new(155.0, 522.0);
const MAIN: Point = Point::new(202.0, 522.0);
const GLOBAL: Point = Point::new(247.0, 522.0);

/// Every place that is remembered, and the clicks that lead there from a new asd.4op.
const PLACES: [([u8; 2], &[Point]); 11] = [
    ([0, 0], &[]),
    ([1, 0], &[OPERATOR_B]),
    ([2, 0], &[OPERATOR_C]),
    ([3, 0], &[OPERATOR_D]),
    ([0, 1], &[MAIN]),
    ([0, 5], &[MATRIX]),
    ([3, 1], &[OPERATOR_D, MAIN]),
    ([1, 3], &[OPERATOR_B, LFO]),
    ([1, 4], &[OPERATOR_B, PITCH]),
    ([1, 2], &[OPERATOR_B, FILTER]),
    ([2, 6], &[OPERATOR_C, GLOBAL]),
];

fn open(params: &Arc<Params>) -> TestScreen {
    TestScreen::new(params, SettingsFile::none(), (960, 560))
}

/// What a new asd.4op shows after these clicks.
fn picture_after(clicks: &[Point]) -> Vec<u32> {
    let (_host, params) = playing();
    let mut screen = open(&params);
    for at in clicks {
        screen.click(*at);
    }
    screen.update();
    screen.pixels
}

/// The sound part of a new asd.4op's state, as asd.4op saved it before it remembered the selection.
fn state_of_defaults() -> Vec<u8> {
    let mut state = b"OPAL\x01\0\0\0".to_vec();
    state.extend((PARAMS.len() as u32).to_le_bytes());
    for def in PARAMS {
        state.extend((def.id as u32).to_le_bytes());
        state.extend((def.in_new_sound() as f32).to_le_bytes());
    }
    state
}

/// The sound of a new asd.4op, which has the newest rules, with these bytes behind it.
fn state_with(rest: &[u8]) -> Vec<u8> {
    let number = Rules::NEWEST.number().to_le_bytes();
    [&state_of_defaults(), &b"RULE\x04\0\0\0"[..], &number, rest].concat()
}

/// How asd.4op read a state before it remembered the selection.
fn read_as_before(state: &[u8]) -> Option<Vec<(u32, f32)>> {
    let word = |at: usize| -> Option<[u8; 4]> { state.get(at..at + 4)?.try_into().ok() };
    if word(0)? != *b"OPAL" || u32::from_le_bytes(word(4)?) > 1 {
        return None;
    }
    let count = u32::from_le_bytes(word(8)?) as usize;
    (0..count)
        .map(|n| {
            let id = u32::from_le_bytes(word(12 + 8 * n)?);
            Some((id, f32::from_le_bytes(word(16 + 8 * n)?)))
        })
        .collect()
}

#[test]
fn a_window_opened_again_shows_what_it_was_left_on() {
    for (_, clicks) in PLACES {
        let (_host, params) = playing();
        let mut screen = open(&params);
        for at in clicks {
            screen.click(*at);
        }
        drop(screen);
        assert_same_picture(&open(&params).pixels, &picture_after(clicks));
    }
}

#[test]
fn a_project_opened_again_shows_what_it_was_left_on() {
    for (bytes, clicks) in PLACES {
        let (mut host, params) = playing();
        let mut screen = open(&params);
        for at in clicks {
            screen.click(*at);
        }
        let project = host.save();
        let expected = state_with(&[b"VIEW\x02\0\0\0", &bytes[..]].concat());
        assert_eq!(project, expected);

        let (mut host, params) = playing();
        host.load(&project);
        assert_eq!(host.save(), project, "also if no window was open");
        assert_same_picture(&open(&params).pixels, &picture_after(clicks));
    }
}

#[test]
fn passing_states_are_not_remembered() {
    let (mut host, params) = playing();
    let mut screen = open(&params);
    screen.click(OPERATOR_B);
    let project = host.save();
    screen.click(ALGORITHM_NAME);
    screen.click(LOGO);
    assert_eq!(host.save(), project);
    assert_same_picture(&open(&params).pixels, &picture_after(&[OPERATOR_B]));

    // The sheet lies over the main page, which is what it goes back to.
    let mut screen = open(&params);
    screen.click(MAIN);
    screen.click(ALGORITHM_NAME);
    let main = picture_after(&[OPERATOR_B, MAIN]);
    assert_same_picture(&open(&params).pixels, &main);
}

#[test]
fn a_loaded_project_moves_the_open_window() {
    let (mut host, params) = playing();
    let mut screen = open(&params);
    for (bytes, clicks) in PLACES {
        let project = state_with(&[b"VIEW\x02\0\0\0", &bytes[..]].concat());
        // From another operator, and from the sheet over the project's own page.
        screen.click(OPERATOR_C);
        host.load(&project);
        screen.update();
        assert_same_picture(&screen.pixels, &picture_after(clicks));
        screen.click(ALGORITHM_NAME);
        screen.update();
        host.load(&project);
        assert!(screen.update());
        assert_same_picture(&screen.pixels, &picture_after(clicks));
        assert_eq!(host.save(), project, "the window keeps to the project");
    }
    // The window goes on from there.
    screen.click(OPERATOR_B);
    assert_eq!(host.save()[state_with(b"").len() + 8..], [1, 0]);
}

#[test]
fn a_number_typed_for_one_operator_does_not_reach_another() {
    let (mut host, params) = playing();
    let mut screen = open(&params);
    let level = Point::new(664.0, 534.0);
    screen.click(level);
    screen.click(level);
    assert!(screen.key(Key::Text("25 %".to_string())));
    host.load(&state_with(b"VIEW\x02\0\0\0\x03\0"));
    assert!(!screen.key(Key::Enter));
    assert!(host.block(&EventBuffer::new()).1.is_empty());
    assert!(!screen.live.is_typing());
}

#[test]
fn selecting_tells_the_host_nothing() {
    let (mut host, params) = playing();
    let sound = params.save();
    let mut screen = open(&params);
    for at in [OPERATOR_B, OPERATOR_D, MAIN, OPERATOR_A, ALGORITHM_NAME] {
        screen.click(at);
        assert!(host.block(&EventBuffer::new()).1.is_empty());
    }
    assert_eq!(params.save(), sound, "the sound alone does not carry it");
    assert_eq!(sound, state_with(b""));
}

#[test]
fn a_project_from_before_loads_on_the_envelope_of_operator_a() {
    // B's level (10) at 0.75, and A's phase (35) at 90 degrees.
    let project = b"OPAL\x01\0\0\0\x02\0\0\0\x0A\0\0\0\0\0\x40\x3F\x23\0\0\0\0\0\xB4\x42";
    let (mut host, params) = playing();
    let mut screen = open(&params);
    screen.click(OPERATOR_D);
    screen.click(MAIN);
    host.load(project);
    for def in PARAMS {
        let expected = match def.id {
            10 => 0.75,
            35 => 90.0,
            _ => f64::from(def.default as f32),
        };
        assert_eq!(params.get(def.id), expected, "{}", def.name);
    }
    screen.update();
    assert_same_picture(&screen.pixels, &picture_of(&params, &untouched()));
    assert_same_picture(&open(&params).pixels, &picture_of(&params, &untouched()));
}

#[test]
fn an_older_version_reads_the_sound_of_a_new_project() {
    let (mut host, params) = playing();
    let mut screen = open(&params);
    screen.click(OPERATOR_D);
    params.edit(OP_BASE[1] + 2, 0.75);
    let entries = read_as_before(&host.save()).expect("a state it accepts");
    assert_eq!(entries.len(), PARAMS.len());
    for (def, (id, value)) in PARAMS.iter().zip(entries) {
        assert_eq!(id as usize, def.id);
        assert_eq!(f64::from(value), params.get(def.id));
    }
}

#[test]
fn a_view_that_cannot_be_read_is_the_default_and_leaves_the_sound() {
    let broken: [&[u8]; 12] = [
        b"V",
        b"VIEW",
        b"VIEW\x02\0\0",
        b"VIEW\x02\0\0\0",
        b"VIEW\x02\0\0\0\x03",
        b"VIEW\x01\0\0\0\x03",
        b"VIEW\0\0\0\0",
        b"VIEW\xFF\xFF\xFF\xFF\x03\x01",
        b"VIEW\x02\0\0\0\x04\0",
        b"VIEW\x02\0\0\0\xFF\x01",
        // The page after the last there is.
        b"VIEW\x02\0\0\0\x03\x07",
        b"view\x02\0\0\0\x03\x01",
    ];
    let level = OP_BASE[1] + 2;
    for rest in broken {
        let (mut host, params) = playing();
        let mut screen = open(&params);
        screen.click(OPERATOR_D);
        params.edit(level, 0.75);
        host.load(&state_with(rest));
        assert_eq!(params.get(level), f64::from(param(level).default as f32));
        screen.update();
        assert_same_picture(&screen.pixels, &picture_of(&params, &untouched()));
        assert_eq!(host.save(), state_with(b"VIEW\x02\0\0\0\0\0"), "{rest:?}");
    }
}

#[test]
fn a_view_from_a_newer_version_keeps_what_is_known() {
    for rest in [
        // Another part before and after it.
        &b"MORE\x03\0\0\0abcVIEW\x02\0\0\0\x03\x01LAST\0\0\0\0"[..],
        // More of the view than this asd.4op knows.
        b"VIEW\x04\0\0\0\x03\x01\x07\x08",
    ] {
        let (mut host, _params) = playing();
        host.load(&state_with(rest));
        assert_eq!(host.save(), state_with(b"VIEW\x02\0\0\0\x03\x01"));
    }
}

const WAVE_TAB: Point = Point::new(424.0, 80.0);

#[test]
fn the_wave_of_an_operator_is_shown_again_with_the_window_and_the_project() {
    let clicks = [OPERATOR_C, WAVE_TAB];
    let (mut host, params) = playing();
    let mut screen = open(&params);
    for at in clicks {
        screen.click(at);
    }
    drop(screen);
    assert_same_picture(&open(&params).pixels, &picture_after(&clicks));

    // Its own byte follows the operator's and the page's.
    let project = host.save();
    assert_eq!(project, state_with(b"VIEW\x03\0\0\0\x02\0\x01"));
    let (mut host, params) = playing();
    host.load(&project);
    assert_eq!(host.save(), project);
    assert_same_picture(&open(&params).pixels, &picture_after(&clicks));

    // Back on the envelope, the view is saved as it was before there was a wave.
    let mut screen = open(&params);
    screen.click(Point::new(360.0, 80.0));
    assert_eq!(host.save(), state_with(b"VIEW\x02\0\0\0\x02\0"));
    // A page has no wave of its own.
    host.load(&state_with(b"VIEW\x03\0\0\0\x02\x01\x01"));
    assert_eq!(host.save(), state_with(b"VIEW\x02\0\0\0\x02\x01"));
}
