//! The point of an envelope under the pointer says what it is set to.

use crate::envelope::FILTER_ENVELOPE;
use crate::user::*;
use asd4op_engine::params::ms_to_time;
use asd4op_ui::{Part, Point, Redraw, Vec2};

fn texts(user: &User) -> Vec<(&'static str, String)> {
    user.view().point
}

/// Where a time and a level are in the plot of an envelope whose operator is at 0 dB.
fn held(ms: f64, level: f64) -> Point {
    let x = 308.0 + 390.0 * (ms / 10_000.0).cbrt();
    Point::new(x, 246.0 - 136.0 * level)
}

fn released(ms: f64, level: f64) -> Point {
    let x = 718.0 + 190.0 * (ms / 10_000.0).cbrt();
    Point::new(x, 246.0 - 136.0 * level)
}

#[test]
fn every_point_of_an_operators_envelope_reads_its_values() {
    let mut user = User::new();
    user.automate("A Attack", ms_to_time(100.0));
    user.automate("A Decay", ms_to_time(900.0));
    user.automate("A Release", ms_to_time(300.0));
    user.automate("A Initial", 0.25);
    user.automate("A Peak", 0.8);
    user.automate("A Sustain", 0.5);
    user.automate("A End", 0.1);
    user.automate("A Decay Curve", 0.0);
    for (at, expected) in [
        (held(0.0, 0.25), vec![("initial", "25 %")]),
        (
            held(100.0, 0.8),
            vec![("peak", "80 %"), ("attack", "100.0 ms")],
        ),
        (
            held(1000.0, 0.5),
            vec![("sustain", "50 %"), ("decay", "900.0 ms")],
        ),
        (Point::new(714.0, 178.0), vec![("sustain", "50 %")]),
        (
            released(300.0, 0.1),
            vec![("end", "10 %"), ("release", "300.0 ms")],
        ),
        (held(550.0, 0.65), vec![("decay curve", "0 %")]),
        (held(3000.0, 0.9), vec![]),
    ] {
        user.move_to(at);
        let expected: Vec<_> = expected
            .into_iter()
            .map(|(name, value)| (name, value.to_string()))
            .collect();
        assert_eq!(texts(&user), expected);
    }
}

#[test]
fn the_values_follow_a_drag_and_go_when_the_pointer_does() {
    let mut user = User::new();
    user.automate("A Attack", ms_to_time(100.0));
    let peak = held(100.0, 1.0);
    let response = user.move_to(peak);
    assert_eq!(response.redraw, Redraw::Parts(vec![Part::Display]));
    user.press(peak);
    user.move_to(peak + Vec2::new(0.0, 3.0));
    // The pointer is faster than the point, and past another one, but still holds the first.
    user.move_to(peak + Vec2::new(0.0, 3.0 + 27.2));
    assert_eq!(texts(&user)[0], ("peak", "80 %".to_string()));
    user.move_to(Point::new(400.0, 500.0));
    assert_eq!(texts(&user)[0], ("peak", "0 %".to_string()));
    user.release();
    assert_eq!(texts(&user), []);
    // Nor behind a sheet, or while something else is dragged over it.
    user.move_to(held(0.0, 0.0));
    assert_eq!(texts(&user).len(), 1);
    user.press(OPERATORS[0]);
    user.move_to(held(0.0, 0.0));
    assert_eq!(texts(&user), []);
    user.release();
    user.click(ALGORITHM_NAME);
    user.move_to(held(0.0, 0.0));
    assert_eq!(texts(&user), []);
}

#[test]
fn the_filters_and_the_pitchs_points_read_too() {
    let mut user = User::new();
    user.click(FILTER);
    user.automate("Filter Attack", ms_to_time(80.0));
    user.move_to(held(80.0, 1.0));
    assert_eq!(texts(&user), [], "the page shows the response");
    user.click(FILTER_ENVELOPE);
    user.move_to(held(80.0, 1.0));
    let expected = [("peak", "100 %"), ("attack", "80.0 ms")];
    assert_eq!(texts(&user), expected.map(|(n, v)| (n, v.to_string())));

    user.click(PITCH);
    user.automate("Pitch Attack", ms_to_time(80.0));
    user.automate("Pitch Amount", 12.0);
    let x = held(80.0, 0.0).x;
    user.move_to(Point::new(x, 178.0 - 34.0));
    let expected = [("amount", "+12.0 st"), ("attack", "80.0 ms")];
    assert_eq!(texts(&user), expected.map(|(n, v)| (n, v.to_string())));
}
