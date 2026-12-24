//! The shape of a line of some width along a path.
//!
//! The steps, and the numbers in them, are those of the stroker in kurbo
//! (<https://github.com/linebender/kurbo>, Copyright 2018 Raph Levien, MIT licence), which drew
//! the screen before, so every line looks as it did.

use crate::geometry::{Arc, Point, Vec2};
use crate::parallel::parallels;
use crate::path::{BezPath, PathEl};
use std::f64::consts::PI;

/// How two parts of a line meet at a corner.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Join {
    /// Cut off straight.
    Bevel,
    Round,
}

/// How a line ends.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Cap {
    /// Exactly at its end.
    Butt,
    /// With half a circle around its end.
    Round,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Stroke {
    width: f64,
    join: Join,
    caps: Cap,
}

impl Stroke {
    pub(crate) const fn new(width: f64) -> Self {
        Self {
            width,
            join: Join::Round,
            caps: Cap::Round,
        }
    }

    pub(crate) const fn with_join(self, join: Join) -> Self {
        Self { join, ..self }
    }

    pub(crate) const fn with_caps(self, caps: Cap) -> Self {
        Self { caps, ..self }
    }
}

/// How far the curves around corners and ends may be off, in logical pixels.
const ROUND_TOLERANCE: f64 = 1e-3;

/// Works out outlines of lines. Kept between them, because it reuses its memory.
#[derive(Debug, Default)]
pub(crate) struct Stroker {
    outline: BezPath,
    /// The two sides of the line that is being followed, both from its start.
    sides: [BezPath; 2],
    start: Place,
    end: Place,
    /// Corners that turn less than this need no join, because it would not be seen.
    smallest_turn: f64,
}

/// A place on the line that is being followed.
#[derive(Debug, Default)]
struct Place {
    at: Point,
    direction: Vec2,
    /// From the line to its second side.
    aside: Vec2,
}

impl Stroker {
    /// The outline of a line along `path`. Curves may be `tolerance` off. A line of no length
    /// is not drawn.
    pub(crate) fn outline(&mut self, path: &BezPath, stroke: Stroke, tolerance: f64) -> &BezPath {
        self.outline.clear();
        self.sides.iter_mut().for_each(BezPath::clear);
        self.smallest_turn = 2.0 * tolerance / stroke.width;
        for element in path.elements() {
            let from = self.end.at;
            match *element {
                PathEl::MoveTo(to) => {
                    self.end_open(stroke);
                    self.start.at = to;
                    self.end.at = to;
                }
                PathEl::LineTo(to) => self.line_to(to, stroke),
                PathEl::QuadTo(arm, to) => {
                    let third = |end: Point| end + (2.0 / 3.0) * (arm - end);
                    self.curve([from, third(from), third(to), to], stroke, tolerance);
                }
                PathEl::CurveTo(p1, p2, to) => self.curve([from, p1, p2, to], stroke, tolerance),
                PathEl::ClosePath => {
                    self.line_to(self.start.at, stroke);
                    self.end_closed(stroke);
                }
            }
        }
        self.end_open(stroke);
        &self.outline
    }

    fn line_to(&mut self, to: Point, stroke: Stroke) {
        if to == self.end.at {
            return;
        }
        let direction = to - self.end.at;
        self.turn(direction, stroke);
        let aside = aside(direction, stroke);
        self.end.at = to;
        self.end.direction = direction;
        self.sides[0].line_to(to - aside);
        self.sides[1].line_to(to + aside);
    }

    fn curve(&mut self, curve: [Point; 4], stroke: Stroke, tolerance: f64) {
        if curve.iter().all(|p| *p == curve[0]) {
            return;
        }
        let [start, end] = end_directions(curve);
        self.turn(start, stroke);
        parallels(curve, 0.5 * stroke.width, tolerance, &mut self.sides);
        self.end.at = curve[3];
        self.end.direction = end;
    }

    /// Goes on in another direction: starts the line, or joins its parts at a corner.
    fn turn(&mut self, direction: Vec2, stroke: Stroke) {
        let at = self.end.at;
        let aside = aside(direction, stroke);
        let [first, second] = &mut self.sides;
        if first.is_empty() {
            first.move_to(at - aside);
            second.move_to(at + aside);
            self.start.direction = direction;
            self.start.aside = aside;
            return;
        }
        let cross = self.end.direction.cross(direction);
        let dot = self.end.direction.dot(direction);
        if dot > 0.0 && cross.abs() < cross.hypot(dot) * self.smallest_turn {
            return;
        }
        match stroke.join {
            Join::Bevel => {
                first.line_to(at - aside);
                second.line_to(at + aside);
            }
            Join::Round => {
                let angle = cross.atan2(dot);
                if angle > 0.0 {
                    second.line_to(at + aside);
                    round(first, at, aside, aside.turn_90(), angle);
                } else {
                    first.line_to(at - aside);
                    round(second, at, -aside, aside.turn_90(), -angle);
                }
            }
        }
    }

    fn end_open(&mut self, stroke: Stroke) {
        let [first, second] = &mut self.sides;
        let Some(end) = second.elements().last().and_then(PathEl::end_point) else {
            return;
        };
        self.outline.extend(first.elements().iter().copied());
        match stroke.caps {
            Cap::Butt => self.outline.line_to(end),
            Cap::Round => {
                let aside = self.end.at - end;
                round(&mut self.outline, self.end.at, aside, aside.turn_90(), PI);
            }
        }
        add_backwards(&mut self.outline, second);
        match stroke.caps {
            Cap::Butt => self.outline.close_path(),
            Cap::Round => {
                let Place { at, aside, .. } = self.start;
                round(&mut self.outline, at, aside, aside.turn_90(), PI);
            }
        }
        first.clear();
        second.clear();
    }

    /// A line without ends: one outline for each side.
    fn end_closed(&mut self, stroke: Stroke) {
        if self.sides[0].is_empty() {
            return;
        }
        self.turn(self.start.direction, stroke);
        let [first, second] = &mut self.sides;
        self.outline.extend(first.elements().iter().copied());
        self.outline.close_path();
        if let Some(end) = second.elements().last().and_then(PathEl::end_point) {
            self.outline.move_to(end);
            add_backwards(&mut self.outline, second);
            self.outline.close_path();
        }
        first.clear();
        second.clear();
    }
}

fn aside(direction: Vec2, stroke: Stroke) -> Vec2 {
    let scale = 0.5 * stroke.width / direction.hypot();
    scale * direction.turn_90()
}

/// A part of a circle that ends at `middle - across`, turning through `angle` towards `along`.
fn round(path: &mut BezPath, middle: Point, across: Vec2, along: Vec2, angle: f64) {
    // On a circle of radius 1 first, with `across` and `along` as its axes.
    let place = |p: Point| {
        Point::new(
            across.x * p.x + along.x * p.y + middle.x,
            across.y * p.x + along.y * p.y + middle.y,
        )
    };
    let arc = Arc::new(Point::ORIGIN, (1.0, 1.0), PI - angle, angle, 0.0);
    for curve in arc.curves(ROUND_TOLERANCE) {
        let [p1, p2, p3] = curve.map(place);
        path.curve_to(p1, p2, p3);
    }
}

/// Adds a side of a line from its end back to its start, without its last point.
fn add_backwards(path: &mut BezPath, side: &BezPath) {
    for pair in side.elements().windows(2).rev() {
        let Some(to) = pair[0].end_point() else {
            continue;
        };
        match pair[1] {
            PathEl::CurveTo(p1, p2, _) => path.curve_to(p2, p1, to),
            PathEl::QuadTo(arm, _) => path.quad_to(arm, to),
            PathEl::MoveTo(_) | PathEl::LineTo(_) | PathEl::ClosePath => path.line_to(to),
        }
    }
}

/// Where a curve sets off to and where it arrives from, also when an arm has no length.
fn end_directions([p0, p1, p2, p3]: [Point; 4]) -> [Vec2; 2] {
    const SHORTEST: f64 = 1e-12;
    let first = |ways: [Vec2; 3]| {
        let long = ways.into_iter().find(|way| way.hypot2() > SHORTEST);
        long.unwrap_or(ways[2])
    };
    [
        first([p1 - p0, p2 - p0, p3 - p0]),
        first([p3 - p2, p3 - p1, p3 - p0]),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::{Circle, Line, Rect, Shape};

    fn ends(path: &BezPath) -> Vec<Point> {
        path.elements()
            .iter()
            .filter_map(PathEl::end_point)
            .collect()
    }

    #[test]
    fn a_line_with_flat_ends_is_a_rectangle() {
        let line = Line::new(Point::new(2.0, 5.0), Point::new(9.0, 5.0)).into_path(0.1);
        let flat = Stroke::new(3.0).with_caps(Cap::Butt);
        let mut stroker = Stroker::default();
        let outline = ends(stroker.outline(&line, flat, 0.1));
        for corner in [(2.0, 3.5), (9.0, 3.5), (9.0, 6.5), (2.0, 6.5)] {
            assert!(outline.contains(&corner.into()), "{outline:?}");
        }
        assert!(
            outline
                .iter()
                .all(|p| Rect::new(2.0, 3.5, 9.1, 6.6).contains(*p))
        );
    }

    /// Both sides of a ring stay at their distance, along the curves too, not only at their ends.
    #[test]
    fn a_ring_is_equally_thick_everywhere() {
        for (radius, width) in [(22.0, 3.0), (18.7, 4.0), (24.4, 12.0), (300.0, 9.0)] {
            let circle = Circle::new((0.0, 0.0), radius).into_path(0.01);
            let mut stroker = Stroker::default();
            let outline = stroker.outline(&circle, Stroke::new(width), 0.05);
            let mut from = Point::ORIGIN;
            for element in outline.elements() {
                if let PathEl::CurveTo(p1, p2, to) = *element {
                    let middle = [from, p1, p2, to].map(Point::to_vec2);
                    let middle = (middle[0] + middle[3] + 3.0 * (middle[1] + middle[2])) / 8.0;
                    for place in [middle.hypot(), to.to_vec2().hypot()] {
                        let off = ((place - radius).abs() - width / 2.0).abs();
                        assert!(off < 0.06, "{off} at {place} for {radius} and {width}");
                    }
                }
                from = element.end_point().unwrap_or(from);
            }
        }
    }

    #[test]
    fn what_has_no_length_is_not_drawn() {
        let mut path = BezPath::new();
        path.move_to((1.0, 1.0));
        path.line_to((1.0, 1.0));
        path.close_path();
        let mut stroker = Stroker::default();
        assert!(stroker.outline(&path, Stroke::new(2.0), 0.1).is_empty());
        assert!(
            stroker
                .outline(&BezPath::new(), Stroke::new(2.0), 0.1)
                .is_empty()
        );
    }
}
