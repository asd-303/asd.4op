//! The envelopes' loops, their times by velocity and key, the filter's envelope, and the time of
//! all envelopes.

use crate::user::*;
use asd4op_engine::Looping;
use asd4op_engine::params::{ENV_BASE, FILTER_ENV, ms_to_time, param};
use asd4op_ui::{Knob, Point};

/// Off, free, beats, sync and one shot, in the row under the envelope.
pub const LOOPS: [Point; 5] = [at(312.0), at(361.0), at(416.0), at(480.0), at(539.0)];
/// The line of the loop's length, from end to end.
const LENGTH: (f64, f64) = (695.0, 811.0);
/// Shows the filter's envelope on its page.
pub const FILTER_ENVELOPE: Point = Point::new(520.0, 80.0);

const fn at(x: f64) -> Point {
    Point::new(x, 291.0)
}

fn length_knob(base: usize, synced: bool) -> Knob {
    let param = base + if synced { 8 } else { 7 };
    Knob::OfPage {
        param,
        name: "length",
    }
}

#[test]
fn a_click_picks_how_an_envelope_loops() {
    let mut user = User::new();
    user.click(OPERATORS[1]);
    for (number, switch) in [3, 1, 4, 2, 0].map(|n| (n, LOOPS[n])) {
        user.edits.clear();
        user.click(switch);
        assert_one_change(&user.edits, "B Loop");
        assert_eq!(user.view().patch.ops[1].env_shape.looping.number(), number);
        // One of them is always on.
        user.edits.clear();
        user.click(switch);
        assert_eq!(user.edits, []);
    }
}

#[test]
fn a_loop_that_follows_the_song_has_a_length() {
    let mut user = User::new();
    user.click(OPERATORS[0]);
    let line = Point::new((LENGTH.0 + LENGTH.1) / 2.0, 291.0);
    // No length without such a loop.
    user.drag(line, (30.0, 0.0));
    assert_eq!(user.edits, []);
    user.click(LOOPS[2]);
    user.edits.clear();
    // From one beat, in the middle, to the end: 16 beats.
    user.drag(line, (LENGTH.1 - line.x + 10.0, 0.0));
    assert_eq!(changed(&user.edits), ["A Loop Beats"]);
    assert_eq!(
        user.view().patch.ops[0].env_shape.looping,
        Looping::Beats(16.0)
    );
    assert_eq!(user.text(length_knob(ENV_BASE[0], false)), "16.0 beats");
    // The steps of the song, typed.
    user.click(LOOPS[3]);
    user.edits.clear();
    let number = Point::new(880.0, 291.0);
    user.double_click(number);
    user.write("1/8 T");
    user.key(asd4op_ui::Key::Enter);
    assert_eq!(changed(&user.edits), ["A Loop Step"]);
    let third = 1.0 / 3.0;
    assert_eq!(
        user.view().patch.ops[0].env_shape.looping,
        Looping::Synced(third)
    );
    assert_eq!(user.text(length_knob(ENV_BASE[0], true)), "1/8 T");
}

#[test]
fn the_times_by_velocity_and_key_have_knobs() {
    let mut user = User::new();
    user.click(OPERATORS[3]);
    user.enter(Knob::ByVelocity, "50");
    user.enter(Knob::ByKey, "-25 %");
    let shape = user.view().patch.ops[3].env_shape;
    assert_eq!((shape.time_by_velocity, shape.time_by_key), (0.5, -0.25));
    assert_eq!(user.text(Knob::ByKey), "−25 %");
}

#[test]
fn the_filter_page_shows_its_envelope_with_points_and_a_loop() {
    let mut user = User::new();
    user.click(FILTER);
    user.edits.clear();
    user.click(FILTER_ENVELOPE);
    assert!(user.view().filter_envelope);
    // Only what is shown.
    assert_eq!(user.edits, []);
    // The end, which the filter's envelope draws at full height.
    let release = user.milliseconds("Filter Release");
    let end = Point::new(718.0 + 190.0 * (release / 10_000.0).cbrt(), 246.0);
    user.drag(end, (0.0, -68.0));
    assert_eq!(changed(&user.edits), ["Filter End"]);
    assert!((user.value("Filter End") - 0.5).abs() < 1e-6);
    user.edits.clear();
    user.click(LOOPS[1]);
    assert_one_change(&user.edits, "Filter Loop");
    user.enter(Knob::FILTER_BY_KEY, "100");
    assert_eq!(user.view().patch.filter.env_shape.time_by_key, 1.0);
    // And back to the response, where the points are not.
    user.click(FILTER_ENVELOPE);
    assert!(!user.view().filter_envelope);
    user.edits.clear();
    user.click(LOOPS[3]);
    assert_eq!(user.edits, []);
    let loop_param = ENV_BASE[FILTER_ENV] + 6;
    assert_eq!(
        user.value(asd4op_engine::params::param(loop_param).name),
        1.0
    );
}

#[test]
fn the_main_page_has_the_time_of_every_envelope() {
    let mut user = User::new();
    user.click(MAIN);
    user.enter(Knob::ENVELOPE_TIME, "50 %");
    assert!((user.view().patch.envelope_time - 0.5).abs() < 1e-6);
    assert_eq!(user.text(Knob::ENVELOPE_TIME), "50.0 %");
}

/// Where a time and a level are on the pitch page.
fn pitch_point(held_ms: f64, semitones: f64) -> Point {
    let x = 308.0 + 390.0 * (held_ms / 10_000.0).cbrt();
    Point::new(x, pitch_y(semitones))
}

fn pitch_y(semitones: f64) -> f64 {
    178.0 - 68.0 * (semitones / 96.0).cbrt()
}

#[test]
fn the_first_drag_on_a_new_pitch_envelope_sets_the_amount_and_the_attack() {
    let mut user = User::new();
    user.click(PITCH);
    user.edits.clear();
    user.drag(pitch_point(0.0, 0.0), (20.0, -30.0));
    assert_eq!(changed(&user.edits), ["Pitch Attack", "Pitch Amount"]);
    assert!(user.value("Pitch Amount") > 5.0);
}

/// From a new sound to the kick with nothing but its points.
#[test]
fn the_points_of_the_pitch_envelope_set_its_levels_times_and_curves() {
    let mut user = User::new();
    user.click(PITCH);
    // The attack is 0 at first, and the first two points lie on each other.
    user.enter(Knob::PITCH_ATTACK, "3 ms");
    let decay = user.milliseconds("Pitch Decay");
    let release = user.milliseconds("Pitch Release");
    let end_x = 718.0 + 190.0 * (release / 10_000.0).cbrt();
    let near = |actual: f64, expected: f64| assert!((actual - expected).abs() < 0.02, "{actual}");

    for (from, to, changes) in [
        (pitch_point(0.0, 0.0), 24.0, "Pitch Initial"),
        (pitch_point(3.0, 0.0), 60.0, "Pitch Amount"),
        (pitch_point(3.0 + decay, 0.0), 12.0, "Pitch Sustain"),
        (Point::new(end_x, pitch_y(0.0)), -5.0, "Pitch End"),
    ] {
        user.edits.clear();
        user.drag(from, (0.0, pitch_y(to) - from.y));
        assert_eq!(changed(&user.edits), [changes]);
        near(user.value(changes), to);
    }
    // At note-off there is only the sustain.
    user.edits.clear();
    user.drag(
        Point::new(714.0, pitch_y(12.0)),
        (30.0, pitch_y(1.0) - pitch_y(12.0)),
    );
    assert_eq!(changed(&user.edits), ["Pitch Sustain"]);
    near(user.value("Pitch Sustain"), 1.0);
    // Sideways are the times.
    user.edits.clear();
    let from = pitch_point(3.0, 60.0);
    user.drag(from, (pitch_point(20.0, 60.0).x - from.x, 0.0));
    assert_eq!(changed(&user.edits), ["Pitch Attack"]);
    near(user.milliseconds("Pitch Attack"), 20.0);
    user.edits.clear();
    user.drag(Point::new(end_x, pitch_y(-5.0)), (20.0, 0.0));
    assert_eq!(changed(&user.edits), ["Pitch Release"]);
    // The middle of the attack, which rises: up bends it so that most of the way goes first.
    user.edits.clear();
    let start = 390.0 * (20.0f64 / 10_000.0).cbrt();
    let middle = Point::new(308.0 + start * 0.5f64.cbrt(), pitch_y(42.0));
    user.drag(middle, (0.0, -30.0));
    assert_eq!(changed(&user.edits), ["Pitch Attack Curve"]);
    near(user.value("Pitch Attack Curve"), 0.5);
}

#[test]
fn the_pitch_page_has_the_row_of_the_loop() {
    let mut user = User::new();
    user.click(PITCH);
    // One shot at first.
    user.edits.clear();
    user.click(LOOPS[4]);
    assert_eq!(user.edits, []);
    user.click(LOOPS[2]);
    assert_one_change(&user.edits, "Pitch Loop");
    user.edits.clear();
    user.double_click(Point::new(880.0, 291.0));
    user.write("2");
    user.key(asd4op_ui::Key::Enter);
    assert_eq!(changed(&user.edits), ["Pitch Loop Beats"]);
    user.click(LOOPS[3]);
    user.edits.clear();
    user.double_click(Point::new(880.0, 291.0));
    user.write("1/8");
    user.key(asd4op_ui::Key::Enter);
    assert_eq!(changed(&user.edits), ["Pitch Loop Step"]);
    let looping = user.view().patch.pitch_envelope.looping;
    assert_eq!(looping, Looping::Synced(0.5));
}

#[test]
fn a_double_click_on_a_point_puts_back_what_it_moves() {
    let mut user = User::new();
    user.click(PITCH);
    user.automate("Pitch Attack", ms_to_time(20.0));
    user.automate("Pitch Amount", 12.0);
    user.automate("Pitch Sustain", 5.0);
    user.edits.clear();
    user.double_click(pitch_point(20.0, 12.0));
    assert_eq!(changed(&user.edits), ["Pitch Attack", "Pitch Amount"]);
    assert_one_change(&user.edits, "Pitch Attack");
    assert_one_change(&user.edits, "Pitch Amount");
    for name in ["Pitch Attack", "Pitch Amount"] {
        let default = param(id(name)).default;
        assert_eq!(user.value(name), f64::from(default as f32), "{name}");
    }
    assert_eq!(user.value("Pitch Sustain"), 5.0, "another point's");
}
