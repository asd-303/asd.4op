//! The two curves that run beside a curve at a distance, which are the sides of a thick line.
//!
//! No curve of the same kind runs beside another exactly. This looks for one that touches the
//! exact place at both ends and in the middle, estimates how far it is off between them, and
//! halves the curve until that is little enough. The way to do this is that of kurbo's `offset`
//! (<https://github.com/linebender/kurbo>, Copyright 2018 Raph Levien, MIT licence), reduced to
//! curves that never bend tighter than half the line's width. The screen has no others. Such a
//! curve is still drawn, but its inner side may be a little off.

use crate::geometry::{Point, Vec2};
use crate::path::BezPath;

/// Halving more often than this makes no difference that could be seen.
const MAX_DEPTH: usize = 12;

/// A curve through its first and last point, with arms towards the two between them.
#[derive(Clone, Copy)]
struct Cubic([Vec2; 4]);

impl Cubic {
    fn at(&self, t: f64) -> Vec2 {
        let ([p0, p1, p2, p3], mt) = (self.0, 1.0 - t);
        p0 * (mt * mt * mt) + (p1 * (mt * mt * 3.0) + (p2 * (mt * 3.0) + p3 * t) * t) * t
    }

    /// The control points of its direction, which is a quadratic curve.
    fn directions(&self) -> [Vec2; 3] {
        let [p0, p1, p2, p3] = self.0;
        [3.0 * (p1 - p0), 3.0 * (p2 - p1), 3.0 * (p3 - p2)]
    }

    fn direction_at(&self, t: f64) -> Vec2 {
        let ([d0, d1, d2], mt) = (self.directions(), 1.0 - t);
        d0 * (mt * mt) + (d1 * (mt * 2.0) + d2 * t) * t
    }

    fn part(&self, from: f64, to: f64) -> Self {
        let (p0, p3) = (self.at(from), self.at(to));
        let arm = (to - from) * (1.0 / 3.0);
        let p1 = p0 + arm * self.direction_at(from);
        let p2 = p3 - arm * self.direction_at(to);
        Self([p0, p1, p2, p3])
    }
}

/// Adds the curves at `distance` on both sides of `curve` to `sides`.
pub(crate) fn parallels(
    curve: [Point; 4],
    distance: f64,
    tolerance: f64,
    sides: &mut [BezPath; 2],
) {
    let whole = Source::new(curve, distance, tolerance);
    whole.add(&whole.piece(), sides);
}

struct Source {
    curve: Cubic,
    distance: f64,
    tolerance: f64,
    /// Twice the distance times the cross product of the curve's bend and its direction, as the
    /// factors of 1, t and t².
    bend: [f64; 3],
}

/// A part of the curve.
struct Piece {
    from: f64,
    to: f64,
    /// The directions at its ends, with a length of 1.
    ends: [Vec2; 2],
    /// Its bend at its ends times the distance: at 1 it bends as tightly as the line is thick.
    bends: [f64; 2],
    depth: usize,
}

impl Source {
    fn new(curve: [Point; 4], distance: f64, tolerance: f64) -> Self {
        let curve = Cubic(curve.map(Point::to_vec2));
        let [d0, d1, d2] = curve.directions();
        let (d1xd0, d2xd0, d2xd1) = (d1.cross(d0), d2.cross(d0), d2.cross(d1));
        let twice = 2.0 * distance;
        Self {
            curve,
            distance,
            tolerance,
            bend: [
                twice * d1xd0,
                twice * (d2xd0 - 2.0 * d1xd0),
                twice * (d2xd1 - d2xd0 + d1xd0),
            ],
        }
    }

    /// All of it.
    fn piece(&self) -> Piece {
        let [p0, p1, p2, p3] = self.curve.0;
        let [c0, c1, c2] = self.bend;
        // An arm of no length has no direction, so there the next point gives it.
        const SHORTEST: f64 = 1e-12;
        let direction = |ways: [Vec2; 3]| {
            let long = ways.into_iter().find(|way| way.hypot2() > SHORTEST);
            long.unwrap_or(ways[2]).normalize()
        };
        let bend = |direction: Vec2, bend: f64| {
            let length = direction.hypot();
            if length < SHORTEST {
                return 0.0;
            }
            let share = 1.0 / length;
            bend * (share * share * share)
        };
        let [d0, _, d2] = self.curve.directions();
        Piece {
            from: 0.0,
            to: 1.0,
            ends: [
                direction([p1 - p0, p2 - p0, p3 - p0]),
                direction([p3 - p2, p3 - p1, p3 - p0]),
            ],
            bends: [bend(d0, c0), bend(d2, c0 + c1 + c2)],
            depth: 0,
        }
    }

    fn halves(&self, piece: &Piece) -> [Piece; 2] {
        let middle = 0.5 * (piece.from + piece.to);
        let direction = self.curve.direction_at(middle);
        let square = direction.hypot2();
        let [c0, c1, c2] = self.bend;
        let (unit, bend) = if square > 0.0 {
            let bend = ((c2 * middle + c1) * middle + c0) / (square * square.sqrt());
            (direction.normalize(), bend)
        } else {
            (piece.ends[0], 0.0)
        };
        let depth = piece.depth + 1;
        [
            Piece {
                from: piece.from,
                to: middle,
                ends: [piece.ends[0], unit],
                bends: [piece.bends[0], bend],
                depth,
            },
            Piece {
                from: middle,
                to: piece.to,
                ends: [unit, piece.ends[1]],
                bends: [bend, piece.bends[1]],
                depth,
            },
        ]
    }

    fn add(&self, piece: &Piece, sides: &mut [BezPath; 2]) {
        let curve = if piece.depth == 0 {
            self.curve
        } else {
            self.curve.part(piece.from, piece.to)
        };
        let fit = if self.is_nearly_straight(&curve, piece) {
            Some(arc_arms(piece))
        } else {
            let arms = middle_arms(&curve, piece).unwrap_or_else(|| arc_arms(piece));
            (piece.depth >= MAX_DEPTH || self.is_close(&curve, piece, arms)).then_some(arms)
        };
        let Some(arms) = fit else {
            for half in self.halves(piece) {
                self.add(&half, sides);
            }
            return;
        };
        // The first side is the one at the negative distance.
        for (side, distance) in sides.iter_mut().zip([-self.distance, self.distance]) {
            let [p1, p2, p3] = beside(&curve, piece, arms, distance);
            side.curve_to(p1, p2, p3);
        }
    }

    /// Whether the piece turns so little that no curve beside it can be off by more than the
    /// tolerance, for which the ends' directions are enough to know.
    fn is_nearly_straight(&self, curve: &Cubic, piece: &Piece) -> bool {
        let [start, end] = piece.ends;
        let turn = self.distance * self.distance * (end - start).hypot2();
        if turn > self.tolerance * self.tolerance {
            return false;
        }
        let between = curve.0[2] - curve.0[1];
        let length = between.hypot();
        let between = if length > 0.0 {
            between / length
        } else {
            start
        };
        // The ways aside lie between these directions, and the arms' ends around those.
        let asides = [start, between, end].map(Vec2::turn_90);
        let points = aside_curve(piece, arc_arms(piece));
        let furthest = asides
            .iter()
            .flat_map(|aside| points.map(|point| (point - *aside).hypot2()))
            .fold(0.0, f64::max);
        self.distance * furthest.sqrt() <= self.tolerance
    }

    /// Whether the curves with these arms are close to their exact places, on both sides,
    /// judged at a few points between the ends.
    fn is_close(&self, curve: &Cubic, piece: &Piece, arms: [f64; 2]) -> bool {
        /// From where the estimate is likely to be the largest.
        const PLACES: [f64; 8] = [
            0.3125, 0.6875, 0.1875, 0.8125, 0.4375, 0.5625, 0.0625, 0.9375,
        ];
        /// An estimate can be a little too small.
        const SAFETY: f64 = 1.2;
        /// The estimate needs a bend that is nearly the same all along the piece.
        const LARGEST_CHANGE: f64 = 3.0;

        let widths = [-1.0, 1.0].map(|side| piece.bends.map(|bend| 1.0 + side * bend));
        let changes_little = |[start, end]: [f64; 2]| {
            let (least, most) = (start.abs().min(end.abs()), start.abs().max(end.abs()));
            start * end > 0.0 && most <= LARGEST_CHANGE * least
        };
        if !widths.into_iter().all(changes_little) {
            return false;
        }

        let limit = self.tolerance / (SAFETY * self.distance);
        let [d0, d1, d2] = curve.directions();
        let bends = [2.0 * (d1 - d0), 2.0 * (d2 - d1)];
        let points = aside_curve(piece, arms);
        PLACES.into_iter().all(|t| {
            let mt = 1.0 - t;
            let aside = points[0] * (mt * mt * mt)
                + points[1] * (3.0 * mt * mt * t)
                + points[2] * (3.0 * mt * t * t)
                + points[3] * (t * t * t);
            let direction = d0 * (mt * mt) + d1 * (2.0 * mt * t) + d2 * (t * t);
            let square = direction.hypot2();
            let speed = square.sqrt();
            let bend = (bends[0] * mt + bends[1] * t).cross(direction) * self.distance;
            // How far it is aside, and how far it has slipped along the curve, where the bend
            // makes a slip an error too.
            let out = direction.turn_90().dot(aside) * speed;
            let along = direction.dot(aside);
            let slip = 0.5 * bend * along * along;
            [(-1.0, widths[0]), (1.0, widths[1])]
                .into_iter()
                .all(|(side, ends)| {
                    let width = square * speed + side * bend;
                    let scale = square * width;
                    width * ends[0] > 0.0
                        && (out * width - scale + side * slip).abs() <= limit * scale.abs()
                })
        })
    }
}

/// The arms and the end of the curve beside a piece. An arm that would point backwards has no
/// length.
fn beside(curve: &Cubic, piece: &Piece, [a, b]: [f64; 2], distance: f64) -> [Point; 3] {
    let ([p0, p1, p2, p3], [start, end]) = (curve.0, piece.ends);
    let from = p0 + distance * start.turn_90();
    let to = p3 + distance * end.turn_90();
    let first = (p1 - p0).dot(start) + a * distance;
    let second = (p3 - p2).dot(end) - b * distance;
    [
        from + first.max(0.0) * start,
        to - second.max(0.0) * end,
        to,
    ]
    .map(Vec2::to_point)
}

/// The curve that the way aside follows, for a distance of 1.
fn aside_curve(piece: &Piece, [a, b]: [f64; 2]) -> [Vec2; 4] {
    let [start, end] = piece.ends;
    let (first, last) = (start.turn_90(), end.turn_90());
    [first, first + a * start, last + b * end, last]
}

/// Arms for a way aside that turns evenly, as beside a part of a circle.
fn arc_arms(piece: &Piece) -> [f64; 2] {
    let [start, end] = piece.ends;
    let (cos, sin) = (end.dot(start), end.cross(start));
    let half_cos = (0.5 * (1.0 + cos)).max(0.0).sqrt();
    let half_sin = (0.5 * (1.0 - cos)).max(0.0).sqrt().copysign(sin);
    let arm = (4.0 / 3.0) * half_sin / (1.0 + half_cos);
    [arm, -arm]
}

/// Arms with which the curve is exactly in place in the middle, if there are any.
fn middle_arms(curve: &Cubic, piece: &Piece) -> Option<[f64; 2]> {
    const LEAST_TURN: f64 = 1e-9;
    let [start, end] = piece.ends;
    let turn = start.cross(end);
    let direction = curve.direction_at(0.5);
    let length = direction.hypot();
    if turn.abs() < LEAST_TURN || length == 0.0 {
        return None;
    }
    let middle = direction.turn_90() / length;
    let missing = (8.0 / 3.0) * (middle - 0.5 * (start.turn_90() + end.turn_90()));
    Some([missing.cross(end) / turn, start.cross(missing) / turn])
}
