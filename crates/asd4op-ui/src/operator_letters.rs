//! Where the letters of the operators stand on the envelope page, each above its own curve: at its
//! peak, or as little to the right of it as keeps it clear of the other letters, and of the line and
//! the points of the selected envelope.

use crate::envelope::PLOT_RIGHT;
use crate::geometry::{Point, Rect};

/// From the middle of a letter to its sides, and from its baseline to its top.
const HALF_WIDTH: f64 = 4.5;
const HEIGHT: f64 = 8.5;
/// From a letter's baseline to its curve.
const ABOVE: f64 = 6.0;
/// Between the middle of a letter and that of a point, or of another letter. As a letter comes closer
/// it first gives way by nothing and then by more and more, so it does not jump.
const FROM_POINT: f64 = 12.0;
const FROM_LETTER: f64 = 14.0;
/// From the middle of the selected envelope's line to a letter.
const LINE_ROOM: f64 = 4.0;
/// A letter whose curve runs just under the selected line stands above both. Further away from its
/// curve it would seem to belong to that line.
const HIGHEST_LIFT: f64 = 16.0;
/// Between two places that are tried.
const STEP: f64 = 0.5;

/// An envelope with a letter: its line from left to right, and its peak.
pub(crate) struct Curve {
    pub(crate) line: Vec<Point>,
    pub(crate) peak: Point,
}

/// The middle of the baseline of each curve's letter, given the selected envelope's line and points.
pub(crate) fn places(curves: &[Curve], selected: &[Point], points: &[Point]) -> Vec<Point> {
    // What the letters keep away from, and how far.
    let mut taken: Vec<(Point, f64)> = points.iter().map(|at| (*at, FROM_POINT)).collect();
    let mut places = Vec::with_capacity(curves.len());
    for curve in curves {
        let place = place(curve, selected, &taken);
        taken.push((middle(place), FROM_LETTER));
        places.push(place);
    }
    places
}

/// The room of a letter, in which no other line runs through it.
pub(crate) fn room(place: Point) -> Rect {
    Rect::new(
        place.x - HALF_WIDTH,
        place.y - HEIGHT - 0.5,
        place.x + HALF_WIDTH,
        place.y + 1.5,
    )
}

fn middle(place: Point) -> Point {
    Point::new(place.x, place.y - HEIGHT / 2.0)
}

/// Always tried to the right, so that a letter does not change sides while two curves are nearly the
/// same.
fn place(curve: &Curve, selected: &[Point], taken: &[(Point, f64)]) -> Point {
    let end = curve.line.last().map_or(curve.peak.x, |end| end.x);
    let right = (end - HALF_WIDTH).min(PLOT_RIGHT - HALF_WIDTH);
    let steps = ((right - curve.peak.x) / STEP).max(0.0) as usize;
    let mut places = (0..=steps).filter_map(|step| {
        let x = curve.peak.x + STEP * step as f64;
        let (top, _) = heights(&curve.line, x)?;
        let own = Point::new(x, top - ABOVE);
        let lifted = heights(selected, x)
            .map(|(top, _)| Point::new(x, top - LINE_ROOM))
            .filter(|lifted| (0.0..=HIGHEST_LIFT).contains(&(own.y - lifted.y)));
        [Some(own), lifted]
            .into_iter()
            .flatten()
            .find(|place| is_clear(*place, selected, taken))
    });
    let at_peak = Point::new(curve.peak.x, curve.peak.y - ABOVE);
    places.next().unwrap_or(at_peak)
}

fn is_clear(place: Point, selected: &[Point], taken: &[(Point, f64)]) -> bool {
    let is_off_line = heights(selected, place.x).is_none_or(|(top, bottom)| {
        place.y <= top - LINE_ROOM || place.y - HEIGHT >= bottom + LINE_ROOM
    });
    let is_away = |(at, room): &(Point, f64)| at.distance(middle(place)) >= *room;
    is_off_line && taken.iter().all(is_away)
}

/// The top and the bottom of a line over the width of a letter at `x`.
fn heights(line: &[Point], x: f64) -> Option<(f64, f64)> {
    let (left, right) = (x - HALF_WIDTH, x + HALF_WIDTH);
    let mut found: Option<(f64, f64)> = None;
    for pair in line.windows(2) {
        let (from, to) = (pair[0], pair[1]);
        if to.x < left || from.x > right {
            continue;
        }
        let way = to.x - from.x;
        let at = |x: f64| from.y + (to.y - from.y) * ((x - from.x) / way);
        let ends = if way > 0.0 {
            [at(left.max(from.x)), at(right.min(to.x))]
        } else {
            [from.y, to.y]
        };
        for y in ends {
            let (top, bottom) = found.unwrap_or((y, y));
            found = Some((top.min(y), bottom.max(y)));
        }
    }
    found
}
