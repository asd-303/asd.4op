//! The operator's wave: its tab, the choice of its shape, its settings, and the shapes a drawn
//! wave starts from.

use crate::user::*;
use asd4op_engine::wave::{sine_levels, starting_levels};
use asd4op_engine::{NUM_OPS, Shape};
use asd4op_ui::{Display, Knob, Point, Redraw};

pub const ENVELOPE_TAB: Point = Point::new(360.0, 80.0);
pub const WAVE_TAB: Point = Point::new(424.0, 80.0);
/// Sine, saw, square, triangle, noise and drawn.
pub const SHAPES: [Point; 6] = [
    Point::new(740.0, 80.0),
    Point::new(772.0, 80.0),
    Point::new(804.0, 80.0),
    Point::new(836.0, 80.0),
    Point::new(868.0, 80.0),
    Point::new(900.0, 80.0),
];
/// Under the levels of a drawn wave: sine, saw, square and triangle.
pub const STARTS: [Point; 4] = [
    Point::new(402.0, 294.0),
    Point::new(434.0, 294.0),
    Point::new(466.0, 294.0),
    Point::new(498.0, 294.0),
];

fn on_the_wave_of(operator: usize) -> User {
    let mut user = User::new();
    user.click(OPERATORS[operator]);
    user.click(WAVE_TAB);
    assert_eq!(user.view().display, Display::Wave);
    user
}

fn shape_name(operator: usize) -> String {
    format!("{} Shape", ["A", "B", "C", "D"][operator])
}

#[test]
fn the_tabs_go_from_the_envelope_to_the_wave_and_back() {
    let mut user = User::new();
    assert_eq!(user.view().display, Display::Envelope);
    let response = user.click(WAVE_TAB);
    assert_eq!(user.view().display, Display::Wave);
    assert_eq!(response.redraw, Redraw::All);
    user.click(ENVELOPE_TAB);
    assert_eq!(user.view().display, Display::Envelope);
    assert_eq!(user.edits, []);
}

#[test]
fn a_click_on_a_shape_picks_it_for_the_selected_operator() {
    for operator in 0..NUM_OPS {
        for (number, at) in SHAPES.into_iter().enumerate().rev() {
            let mut user = on_the_wave_of(operator);
            user.click(at);
            assert_eq!(user.value(&shape_name(operator)), number as f64);
            let others = (0..NUM_OPS).filter(|other| *other != operator);
            for other in others {
                assert_eq!(user.value(&shape_name(other)), 0.0);
            }
        }
    }
}

#[test]
fn each_shape_shows_its_own_settings() {
    let mut user = on_the_wave_of(1);
    let upper = |user: &User| {
        let view = user.view();
        let mut knobs: Vec<Knob> = view_knobs(&view);
        knobs.truncate(knobs.len() - 4);
        knobs
    };
    let panel = |user: &User| asd4op_ui::area(asd4op_ui::Part::Display, &user.view());
    let height = panel(&user);
    for (shape, knobs) in [
        (Shape::Sine, vec![Knob::Phase]),
        (Shape::Saw, vec![Knob::Harmonics, Knob::Phase]),
        (Shape::Square, vec![Knob::Harmonics, Knob::Phase]),
        (Shape::Triangle, vec![Knob::Harmonics, Knob::Phase]),
        (Shape::Noise, vec![Knob::Phase]),
        (
            Shape::Drawn,
            vec![Knob::Partials, Knob::Series, Knob::Phase],
        ),
    ] {
        user.click(SHAPES[usize::from(shape.number())]);
        assert_eq!(upper(&user), knobs, "{}", shape.name());
        let places: Vec<Point> = knobs.iter().map(|knob| user.dial(*knob)).collect();
        assert!(places.iter().all(|at| at.y == places[0].y));
        assert!(places.windows(2).all(|pair| pair[0].x < pair[1].x));
        assert_eq!(panel(&user), height, "{}", shape.name());
    }
    assert_eq!(user.text(Knob::Partials), "64");
    assert_eq!(user.text(Knob::Series), "all");
    user.click(SHAPES[1]);
    assert_eq!(user.text(Knob::Harmonics), "512");
}

/// The knobs on the screen, from left to right and top to bottom.
fn view_knobs(view: &asd4op_ui::View) -> Vec<Knob> {
    let all = [
        Knob::Harmonics,
        Knob::Partials,
        Knob::Series,
        Knob::Phase,
        Knob::Coarse,
        Knob::Fine,
        Knob::Frequency,
        Knob::Multiplier,
        Knob::Level,
        Knob::Feedback,
        Knob::Attack,
    ];
    all.into_iter()
        .filter(|knob| asd4op_ui::area(asd4op_ui::Part::Knob(*knob), view).is_some())
        .collect()
}

#[test]
fn a_drawn_wave_starts_from_the_partials_of_a_shape() {
    let mut user = on_the_wave_of(2);
    user.click(SHAPES[5]);
    for (shape, at) in [Shape::Sine, Shape::Saw, Shape::Square, Shape::Triangle]
        .into_iter()
        .zip(STARTS)
        .rev()
    {
        user.edits.clear();
        let response = user.click(at);
        assert_eq!(
            response.drawn,
            Some((2, starting_levels(shape))),
            "{}",
            shape.name()
        );
        assert_eq!(user.view().drawn[2], starting_levels(shape));
        assert_eq!(user.edits, [], "no parameter changes");
    }
    // Only a drawn wave has them.
    user.click(SHAPES[1]);
    assert_eq!(user.click(STARTS[1]).drawn, None);
}

#[test]
fn the_screen_shows_the_levels_it_is_given() {
    let mut user = on_the_wave_of(0);
    let mut drawn = [sine_levels(); NUM_OPS];
    drawn[3] = starting_levels(Shape::Saw);
    user.controls.show_drawn(drawn);
    assert_eq!(user.view().drawn, drawn);
}

#[test]
fn another_operator_shows_its_wave_too() {
    let mut user = on_the_wave_of(0);
    user.click(OPERATORS[3]);
    assert_eq!(user.view().display, Display::Wave);
    assert_eq!(user.view().selected, 3);
    user.click(SHAPES[2]);
    assert_eq!(user.value("D Shape"), 2.0);
}
