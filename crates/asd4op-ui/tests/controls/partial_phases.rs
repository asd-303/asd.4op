//! The phases of a drawn wave's partials have no control. They stay with the wave while its levels are
//! drawn, and the picture of it shows them.

use crate::user::*;
use crate::wave::{SHAPES, STARTS, WAVE_TAB};
use asd4op_engine::params::PARAMS;
use asd4op_engine::wave::{sine_levels, starting_levels};
use asd4op_engine::{NUM_OPS, Phases, Shape};
use asd4op_ui::{Part, Point, Redraw, SavedSound, bars};

const NO_PHASES: Phases = [0.0; 64];

fn phases() -> Phases {
    std::array::from_fn(|place| 5.5 * place as f32)
}

/// A user on the page of C's drawn wave, whose partials have phases.
fn with_phases() -> User {
    let mut user = User::new();
    user.click(OPERATORS[2]);
    user.click(WAVE_TAB);
    user.click(SHAPES[5]);
    let mut all = [NO_PHASES; NUM_OPS];
    all[2] = phases();
    user.controls.show_phases(all);
    user
}

#[test]
fn drawing_by_hand_leaves_them_as_they_are() {
    let mut user = with_phases();
    let bars = bars(&user.view()).unwrap();
    let response = user.click(Point::new(bars.bar(7).center().x, bars.top(0.5)));
    assert_eq!(response.phases, None);
    assert_eq!(user.view().drawn[2][7], 0.5);
    assert_eq!(user.view().phases[2], phases());
}

#[test]
fn a_shape_to_start_from_has_none() {
    let mut user = with_phases();
    // The levels are those of a sine already.
    let sine = user.click(STARTS[0]);
    assert_eq!(sine.drawn, Some((2, sine_levels())));
    assert_eq!(sine.phases, Some((2, NO_PHASES)));
    assert!(sine.drawing_done);
    assert_eq!(user.view().phases[2], NO_PHASES);
    let again = user.click(STARTS[0]);
    assert_eq!((again.drawn, again.phases), (None, None));
    assert!(!again.drawing_done);
}

#[test]
fn a_copied_operator_has_those_of_the_first() {
    let mut user = with_phases();
    user.press_with(OPERATORS[2], ALT);
    user.move_with(OPERATORS[1], ALT);
    let response = user.release();
    assert_eq!(response.drawn, Some((1, sine_levels())));
    assert_eq!(response.phases, Some((1, phases())));
    assert!(response.drawing_done);
    let expected = [NO_PHASES, phases(), phases(), NO_PHASES];
    assert_eq!(user.view().phases, expected);
}

#[test]
fn the_preset_mark_compares_them() {
    let mut user = with_phases();
    let shown = user.view();
    let saved = SavedSound::Values {
        values: PARAMS.iter().map(|d| (d.id, user.value(d.name))).collect(),
        drawn: Box::new(shown.drawn),
        phases: Box::new(shown.phases),
    };
    user.controls.set_preset(Some("organ".into()), saved);
    assert!(!user.view().presets.changed);
    user.controls.show_phases([NO_PHASES; NUM_OPS]);
    assert!(user.view().presets.changed);
}

#[test]
fn others_draw_the_wave_again() {
    let mut user = with_phases();
    let before = user.view();
    user.controls.show_phases([NO_PHASES; NUM_OPS]);
    let after = user.view();
    let display = Redraw::Parts(vec![Part::Display]);
    assert_eq!(Redraw::between(&before, &after), display);
    // Those of an operator that is not shown do not.
    let mut other = after.clone();
    other.phases[0] = phases();
    assert_eq!(Redraw::between(&after, &other), Redraw::Parts(vec![]));
}

/// The outline of a classic triangle, which needs every other of its partials turned over.
#[test]
fn the_line_of_the_wave_shows_them() {
    use asd4op_engine::Wave;
    use asd4op_engine::wave::outline;
    let wave = |shape| Wave {
        shape,
        harmonics: 64,
        ..Wave::default()
    };
    let turned = std::array::from_fn(|place| if place % 4 == 2 { 180.0 } else { 0.0 });
    let height = 8.0 / std::f32::consts::PI.powi(2);
    let levels = starting_levels(Shape::Triangle).map(|level| level * height);
    let drawn = outline(&wave(Shape::Drawn), &levels, &turned, 300);
    // Phases are those of a drawn wave alone.
    let classic = outline(&wave(Shape::Triangle), &levels, &turned, 300);
    for (n, (drawn, classic)) in drawn.iter().zip(&classic).enumerate() {
        assert!((drawn - classic).abs() < 1e-6, "{n}: {drawn}, {classic}");
        // Up to 1 in a quarter of the cycle, down to -1 in the next half.
        let cycles = n as f32 / 300.0;
        let line = 1.0 - 4.0 * ((cycles + 0.25).fract() - 0.5).abs();
        assert!((drawn - line).abs() < 0.01, "{n}: {drawn}, not {line}");
    }
}
