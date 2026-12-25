//! What the user does on the screen reaches the sound and the host.

use crate::rig::*;
use asd4op_clap::params::{
    ALGORITHM, FILTER_FREQUENCY, OP_BASE, OP_EXTRA_BASE, matrix_amount, matrix_target,
};
use asd4op_clap::settings::SettingsFile;
use asd4op_engine::{MatrixSource, Target};
use asd4op_ui::{Input, Key, Modifiers, Point, Vec2};
use clack_host::prelude::*;
use std::time::{Duration, Instant};

const FULL: (u16, u16) = (960, 560);
/// B's level.
const LEVEL: usize = OP_BASE[1] + 2;

fn check_gesture(sent: &[Sent], id: usize) {
    let [Sent::Begin(first), values @ .., Sent::End(last)] = sent else {
        panic!("{sent:?}");
    };
    assert_eq!((*first, *last), (id, id));
    assert!(!values.is_empty());
    let own = |sent: &Sent| matches!(sent, Sent::Value(other, _) if *other == id);
    assert!(values.iter().all(own), "{sent:?}");
}

#[test]
fn a_drag_is_one_gesture_for_the_host_and_moves_the_picture() {
    let (mut host, params) = playing();
    let mut screen = TestScreen::new(&params, SettingsFile::none(), FULL);
    let before = params.get(LEVEL);
    let mut sent = Vec::new();
    screen.press(OPERATOR_B);
    for step in 1..=10 {
        screen.move_to(OPERATOR_B - Vec2::new(0.0, 5.0 * f64::from(step)));
        assert!(screen.update());
        sent.extend(host.block(&EventBuffer::new()).1);
    }
    screen.release();
    sent.extend(host.block(&EventBuffer::new()).1);

    check_gesture(&sent, LEVEL);
    assert!(params.get(LEVEL) > before);
    let Some(Sent::Value(_, last)) = sent.iter().rev().nth(1) else {
        panic!("{sent:?}");
    };
    assert_eq!(*last, params.get(LEVEL));
}

#[test]
fn closing_or_losing_the_focus_ends_a_drag() {
    let (mut host, params) = playing();
    let mut screen = TestScreen::new(&params, SettingsFile::none(), FULL);
    screen.press(OPERATOR_B);
    screen.move_to(OPERATOR_B - Vec2::new(0.0, 40.0));
    let mut sent = host.block(&EventBuffer::new()).1;
    assert!(!sent.contains(&Sent::End(LEVEL)));
    // The window sends this in both cases.
    screen.live.handle(Input::FocusLost);
    sent.extend(host.block(&EventBuffer::new()).1);
    check_gesture(&sent, LEVEL);

    // The button is still held, but no longer holds anything.
    screen.move_to(OPERATOR_B - Vec2::new(0.0, 80.0));
    assert!(host.block(&EventBuffer::new()).1.is_empty());
}

#[test]
fn a_turn_of_the_wheel_is_one_gesture_for_the_host() {
    let (mut host, params) = playing();
    let mut screen = TestScreen::new(&params, SettingsFile::none(), FULL);
    // A's phase, the first of the two upper knobs beside the wave of a sine.
    screen.click(Point::new(424.0, 80.0));
    let phase = OP_EXTRA_BASE[0] + 4;
    let start = Instant::now();
    let mut sent = Vec::new();
    for notch in 0..5 {
        let time = start + Duration::from_millis(100 * notch);
        screen.live.handle(Input::Scroll {
            at: Point::new(447.0, 372.0),
            steps: 1.0,
            modifiers: Modifiers::default(),
            time,
        });
        screen.live.pass_time(time + Duration::from_millis(33));
        assert!(screen.update());
        sent.extend(host.block(&EventBuffer::new()).1);
    }
    assert!(!sent.contains(&Sent::End(phase)));
    screen.live.pass_time(start + Duration::from_secs(2));
    sent.extend(host.block(&EventBuffer::new()).1);
    check_gesture(&sent, phase);
    assert_eq!(params.get(phase), 18.0);
}

#[test]
fn a_typed_value_reaches_the_host() {
    let (mut host, params) = playing();
    let mut screen = TestScreen::new(&params, SettingsFile::none(), FULL);
    // The level of A, the fourth of the lower knobs.
    let number = Point::new(664.0, 534.0);
    screen.click(number);
    screen.click(number);
    for letter in "25 %".chars() {
        assert!(screen.key(Key::Text(letter.to_string())), "{letter:?}");
    }
    assert!(screen.key(Key::Enter));
    let level = OP_BASE[0] + 2;
    check_gesture(&host.block(&EventBuffer::new()).1, level);
    assert_eq!(params.get(level), 0.25);
    // Nothing is typed now, so these are the host's.
    assert!(!screen.key(Key::Text(" ".to_string())));
    assert!(!screen.key(Key::Enter));
}

#[test]
fn picking_an_algorithm_reaches_the_host() {
    let (mut host, params) = playing();
    let mut screen = TestScreen::new(&params, SettingsFile::none(), FULL);
    screen.click(ALGORITHM_NAME);
    assert!(screen.update());
    assert!(host.block(&EventBuffer::new()).1.is_empty(), "only looking");
    // The first tile of the sheet.
    screen.click(Point::new(365.0, 98.0));
    check_gesture(&host.block(&EventBuffer::new()).1, ALGORITHM);
    assert_eq!(params.get(ALGORITHM), 1.0);
}

#[test]
fn a_double_click_on_a_dial_is_one_gesture_for_the_host() {
    let (mut host, params) = playing();
    let mut screen = TestScreen::new(&params, SettingsFile::none(), FULL);
    // The level of A, the fourth of the lower knobs.
    let (dial, level) = (Point::new(664.0, 494.0), OP_BASE[0] + 2);
    let default = params.get(level);
    params.set(level, 0.25);
    screen.click(dial);
    assert!(host.block(&EventBuffer::new()).1.is_empty(), "one click");
    screen.click(dial);
    let sent = host.block(&EventBuffer::new()).1;
    assert_eq!(
        sent,
        [
            Sent::Begin(level),
            Sent::Value(level, default),
            Sent::End(level)
        ]
    );
    assert_eq!(params.get(level), default);
    // It stands there already.
    screen.click(dial);
    screen.click(dial);
    assert!(host.block(&EventBuffer::new()).1.is_empty());
}

#[test]
fn an_end_of_a_knobs_range_sets_the_amount_of_its_source() {
    let (mut host, params) = playing();
    let (target, amount) = (
        matrix_target(MatrixSource::ModWheel, 0),
        matrix_amount(MatrixSource::ModWheel, 0),
    );
    params.set(FILTER_FREQUENCY, 0.5);
    params.set(target, Target::FilterFrequency.number().into());
    let mut screen = TestScreen::new(&params, SettingsFile::none(), FULL);
    screen.click(Point::new(40.0, 522.0));
    // Without an amount the end is where the knob stands: straight up, in the middle of its way.
    let dial = Point::new(365.5, 494.0);
    let on_arc = |angle: f64| dial + Vec2::from_angle(angle.to_radians()) * 29.0;
    assert!(host.block(&EventBuffer::new()).1.is_empty());

    let mut sent = Vec::new();
    screen.press(on_arc(-90.0));
    for step in 1..=10 {
        screen.move_to(on_arc(-90.0 + 6.0 * f64::from(step)));
        assert!(screen.update());
        sent.extend(host.block(&EventBuffer::new()).1);
    }
    screen.release();
    sent.extend(host.block(&EventBuffer::new()).1);
    check_gesture(&sent, amount);
    // Not quite 60 of 270 degrees, which are ten octaves; the wheel at 100 % moves by five.
    let set = params.get(amount);
    assert!((0.38..0.45).contains(&set), "{set}");
    assert_eq!(params.get(FILTER_FREQUENCY), 0.5);

    let end = on_arc(-90.0 + set * 270.0 * 5.0 / 1000f64.log2());
    screen.click(end);
    screen.click(end);
    let nothing = [
        Sent::Begin(amount),
        Sent::Value(amount, 0.0),
        Sent::End(amount),
    ];
    assert_eq!(host.block(&EventBuffer::new()).1, nothing);
    assert_eq!(params.get(FILTER_FREQUENCY), 0.5);
}
