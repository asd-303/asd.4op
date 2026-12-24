//! Outlines as straight lines in pixels, which are all that the coverage of pixels needs.
//!
//! The ways to divide a curve are those of vello (<https://github.com/linebender/vello>,
//! Copyright 2020 the Vello Authors, MIT licence), which drew the screen before: Raph Levien's
//! <https://raphlinus.github.io/graphics/curves/2019/12/23/flatten-quadbez.html>. It counts how
//! many lines a parabola needs and where they bend, so few of them come very close.

use crate::coverage::TILE;
use crate::geometry::{Line, Point, Vec2};
use crate::path::PathEl;

/// How far a line may be from the curve it stands for, in pixels.
const TOLERANCE: f64 = SQRT_TOLERANCE * SQRT_TOLERANCE;
const SQRT_TOLERANCE: f64 = 0.5;
/// How much of that is for making parabolas out of a cubic curve.
const PARABOLA_SHARE: f32 = 0.1;
/// The most parabolas that a cubic curve becomes. No curve on the screen comes near.
const MAX_PARABOLAS: usize = 16;

/// A place in pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Pixel {
    pub(crate) x: f32,
    pub(crate) y: f32,
}

impl From<Point> for Pixel {
    fn from(p: Point) -> Self {
        Self {
            x: p.x as f32,
            y: p.y as f32,
        }
    }
}

/// Where an outline is in the picture: every place times `scale`, moved by `offset`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Placement {
    pub(crate) scale: Vec2,
    pub(crate) offset: Vec2,
}

impl Placement {
    fn place(&self, p: Point) -> Point {
        Point::new(
            self.scale.x * p.x + self.offset.x,
            self.scale.y * p.y + self.offset.y,
        )
    }
}

/// The pixels to draw in. What lies outside only matters where it is to the left of them.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Bounds {
    pub(crate) x0: u16,
    pub(crate) y0: u16,
    pub(crate) x1: u16,
    pub(crate) y1: u16,
}

impl Bounds {
    /// Whether a line or curve with these points changes no pixel.
    fn misses(&self, points: &[Point]) -> bool {
        // Coverage is worked out for whole tiles, and those at the top may begin above.
        let top = f64::from(self.y0 / TILE * TILE);
        let (right, bottom) = (f64::from(self.x1), f64::from(self.y1));
        points.iter().all(|p| p.x > right)
            || points.iter().all(|p| p.y < top)
            || points.iter().all(|p| p.y > bottom)
    }

    fn is_left_of(&self, points: &[Point]) -> bool {
        points.iter().all(|p| p.x < f64::from(self.x0))
    }
}

/// Collects the lines of an outline.
struct Pen<'a> {
    lines: &'a mut Vec<[Pixel; 2]>,
    bounds: Bounds,
    /// Where the outline began.
    start: Point,
    at: Point,
}

impl Pen<'_> {
    fn line_to(&mut self, to: Point) {
        if !self.bounds.misses(&[self.at, to]) {
            self.lines.push([self.at.into(), to.into()]);
        }
        self.at = to;
    }

    /// Adds a line without asking whether it is needed.
    fn go_to(&mut self, to: Point) {
        self.lines.push([self.at.into(), to.into()]);
        self.at = to;
    }

    fn close(&mut self) {
        if self.at != self.start {
            self.line_to(self.start);
        }
    }

    fn quad_to(&mut self, p1: Point, p2: Point) {
        let points = [self.at, p1, p2];
        if self.bounds.misses(&points) {
            self.at = p2;
        } else if self.bounds.is_left_of(&points)
            || Line::new(self.at, p2).distance_squared(p1) <= 4.0 * TOLERANCE * TOLERANCE
        {
            self.go_to(p2);
        } else {
            let [p0, p1, p2] = points.map(Point::to_vec2);
            let parabola = Parabola::new(p0, p1, p2);
            let count = (0.5 / SQRT_TOLERANCE * parabola.length).ceil().max(1.0);
            let step = 1.0 / count;
            for i in 1..count as usize {
                let t = parabola.place(i as f64 * step);
                let mt = 1.0 - t;
                let at = p0 * (mt * mt) + (p1 * (mt * 2.0) + p2 * t) * t;
                self.go_to(at.to_point());
            }
            self.go_to(points[2]);
        }
    }

    fn curve_to(&mut self, p1: Point, p2: Point, p3: Point) {
        let points = [self.at, p1, p2, p3];
        if self.bounds.misses(&points) {
            self.at = p3;
            return;
        }
        let chord = Line::new(self.at, p3);
        let away = chord.distance_squared(p1).max(chord.distance_squared(p2));
        if self.bounds.is_left_of(&points) || away <= 16.0 / 9.0 * TOLERANCE * TOLERANCE {
            self.go_to(p3);
            return;
        }
        let start = self.at;
        divide_cubic(points.map(|p| p - start), |x, y| {
            self.go_to(start + Vec2::new(f64::from(x), f64::from(y)));
        });
        self.go_to(p3);
    }
}

/// Fills `lines` with those of an outline. A line that no pixel in `bounds` needs is left out,
/// so what is left may have gaps.
pub(crate) fn flatten(
    outline: &[PathEl],
    placement: Placement,
    bounds: Bounds,
    lines: &mut Vec<[Pixel; 2]>,
) {
    lines.clear();
    let mut pen = Pen {
        lines,
        bounds,
        start: Point::ORIGIN,
        at: Point::ORIGIN,
    };
    for element in outline {
        match *element {
            PathEl::MoveTo(p) => {
                pen.close();
                pen.at = placement.place(p);
                pen.start = pen.at;
            }
            PathEl::LineTo(p) => pen.line_to(placement.place(p)),
            PathEl::QuadTo(p1, p2) => pen.quad_to(placement.place(p1), placement.place(p2)),
            PathEl::CurveTo(p1, p2, p3) => {
                let [p1, p2, p3] = [p1, p2, p3].map(|p| placement.place(p));
                pen.curve_to(p1, p2, p3);
            }
            PathEl::ClosePath => pen.close(),
        }
    }
    pen.close();
    // A value that is not a number would spread over everything.
    if lines.iter().flatten().any(|p| p.x.is_nan() || p.y.is_nan()) {
        lines.clear();
    }
}

/// A quadratic curve as a part of the parabola y = x², where it is known how many lines it
/// needs.
struct Parabola {
    /// How far along the lines have come at the start, and how far they have to go.
    start: f64,
    way: f64,
    /// The same as places on the curve.
    place_start: f64,
    place_scale: f64,
    /// Twice the number of lines times the square root of the tolerance.
    length: f64,
}

impl Parabola {
    fn new(p0: Vec2, p1: Vec2, p2: Vec2) -> Self {
        let (d01, d12) = (p1 - p0, p2 - p1);
        let bend = d01 - d12;
        let cross = (p2 - p0).cross(bend);
        let x0 = d01.dot(bend) * cross.recip();
        let x2 = d12.dot(bend) * cross.recip();
        let scale = (cross / (bend.hypot() * (x2 - x0))).abs();

        /// Close to the integral of (1 + 4x²)^-¼.
        fn integral(x: f64) -> f64 {
            const D: f64 = 0.67;
            x / (1.0 - D + (D.powi(4) + 0.25 * x * x).sqrt().sqrt())
        }
        /// Close to its inverse.
        fn inverse(x: f64) -> f64 {
            const B: f64 = 0.39;
            x * (1.0 - B + (B * B + 0.25 * x * x).sqrt())
        }

        let (start, end) = (integral(x0), integral(x2));
        let length = if scale.is_finite() {
            let way = (end - start).abs();
            let scale = scale.sqrt();
            if x0.signum() == x2.signum() {
                way * scale
            } else {
                // The tightest bend is inside.
                SQRT_TOLERANCE * way / integral(SQRT_TOLERANCE / scale)
            }
        } else {
            0.0
        };
        let place_start = inverse(start);
        Self {
            start,
            way: end - start,
            place_start,
            place_scale: (inverse(end) - place_start).recip(),
            length,
        }
    }

    /// Where on the curve a share of the lines ends.
    fn place(&self, share: f64) -> f64 {
        const B: f64 = 0.39;
        let x = self.start + self.way * share;
        let place = x * (1.0 - B + (B * B + 0.25 * x * x).sqrt());
        (place - self.place_start) * self.place_scale
    }
}

/// `a * b + c`, rounded once. A processor may have this as one step, but not every one does,
/// and the picture should be the same on all of them.
pub(crate) fn fused(a: f32, b: f32, c: f32) -> f32 {
    (f64::from(a) * f64::from(b) + f64::from(c)) as f32
}

type Pair = [f32; 2];

fn each(a: Pair, b: Pair, with: impl Fn(f32, f32) -> f32) -> Pair {
    [with(a[0], b[0]), with(a[1], b[1])]
}

/// A cubic curve as parabolas, with as many lines for all of them together as they need.
/// Everything is relative to the curve's start, where the numbers are small. Tells the points
/// between the lines.
fn divide_cubic(points: [Vec2; 4], mut point: impl FnMut(f32, f32)) {
    let count = parabolas(points);
    let mut places = [[0.0; 2]; MAX_PARABOLAS + 1];
    let mut arms = [[0.0; 2]; MAX_PARABOLAS];
    let [p0, p1, p2, p3] = points.map(|p| [p.x as f32, p.y as f32]);
    points_along([p0, p1, p2, p3], count, &mut places, &mut arms);

    let mut parts = [Part::default(); MAX_PARABOLAS];
    let tolerance = TOLERANCE as f32 * (1.0 - PARABOLA_SHARE);
    let tolerance = tolerance.sqrt();
    for (i, part) in parts[..count].iter_mut().enumerate() {
        // The arm for which the parabola goes through the point in the middle.
        let half = each(arms[i], places[i], |middle, p0| {
            fused(middle, 2.0, p0 * -0.5)
        });
        arms[i] = each(places[i + 1], half, |p2, half| fused(p2, -0.5, half));
        *part = Part::new(places[i], arms[i], places[i + 1], tolerance);
    }
    let parts = &parts[..count];

    let total: f32 = parts.iter().map(|part| part.length).sum();
    let lines = (0.5 * total / tolerance).ceil().max(1.0);
    let step = total / lines;
    let per_step = 1.0 / step;
    let lines = lines as usize;
    let (mut so_far, mut done, mut share_of_first) = (0.0, 0, 0.0);
    for (i, part) in parts.iter().enumerate() {
        so_far += part.length;
        let reached = so_far * per_step;
        let next = 1.0 + reached.floor();
        let end = next as usize;
        if end > done {
            let share = step / part.length;
            let ends = [places[i], arms[i], places[i + 1]];
            // The first is the curve's start, and what comes after the last is its end.
            for (n, at) in part.points(ends, share_of_first * share, share).enumerate() {
                if done + n >= end.min(lines) {
                    break;
                }
                if done + n > 0 {
                    point(at[0], at[1]);
                }
            }
        }
        share_of_first = next - reached;
        done = end;
    }
}

/// How many parabolas stand for a cubic curve.
fn parabolas([p0, p1, p2, p3]: [Vec2; 4]) -> usize {
    let tolerance = f64::from(TOLERANCE as f32 * PARABOLA_SHARE);
    let off = (p2 * 3.0 - p3) - (p1 * 3.0 - p0);
    let off = off.hypot2() / (432.0 * tolerance * tolerance);
    let enough = |count: &usize| off <= (*count as f64).powi(6);
    (1..MAX_PARABOLAS).find(enough).unwrap_or(MAX_PARABOLAS)
}

/// The points between `count` equal parts of a cubic curve, and those in the middle of each.
fn points_along(
    [p0, p1, p2, p3]: [Pair; 4],
    count: usize,
    places: &mut [Pair; MAX_PARABOLAS + 1],
    middles: &mut [Pair; MAX_PARABOLAS],
) {
    let half = 0.5 / count as f32;
    let factors = [0, 1].map(|axis| {
        let [p0, p1, p2, p3] = [p0[axis], p1[axis], p2[axis], p3[axis]];
        [
            fused(p1 - p2, 3.0, p3 - p0),
            fused(p1, -2.0, p0 + p2) * 3.0,
            (p1 - p0) * 3.0,
            p0,
        ]
    });
    let at = |t: f32| factors.map(|[a, b, c, d]| fused(fused(fused(a, t, b), t, c), t, d));
    // Two parts at a time, which decides how the numbers are rounded.
    let mut t = [0.0, 2.0, 1.0, 3.0].map(|halves: f32| halves * half);
    for i in (0..count).step_by(2) {
        places[i] = at(t[0]);
        places[i + 1] = at(t[1]);
        middles[i] = at(t[2]);
        if let Some(middle) = middles.get_mut(i + 1) {
            *middle = at(t[3]);
        }
        t = t.map(|t| t + 4.0 * half);
    }
    places[count] = p3;
}

/// [`Parabola`] for a part of a cubic curve.
#[derive(Clone, Copy, Default)]
struct Part {
    start: f32,
    way: f32,
    place_start: f32,
    place_scale: f32,
    length: f32,
}

impl Part {
    fn new(p0: Pair, p1: Pair, p2: Pair, tolerance: f32) -> Self {
        let d01 = each(p1, p0, |to, from| to - from);
        let d12 = each(p2, p1, |to, from| to - from);
        let bend = each(d01, d12, |a, b| a - b);
        let all = each(d01, d12, |a, b| a + b);
        let cross = fused(bend[0], -all[1], all[0] * bend[1]);
        let dot = |way: Pair| fused(way[1], bend[1], way[0] * bend[0]) / cross;
        let (x0, x2) = (dot(d12), dot(d01));
        let length = fused(bend[1], bend[1], bend[0] * bend[0]).sqrt();
        let scale = (cross / (length * (x2 - x0))).abs().sqrt();

        let (start, end) = (integral(x0), integral(x2));
        let way = end - start;
        let length = if x0.is_sign_negative() || x2.is_sign_negative() {
            // The tightest bend may be inside.
            tolerance * way.abs() / integral(tolerance / scale)
        } else {
            way.abs() * scale
        };
        let place_start = inverse(start);
        let place_scale = 1.0 / (inverse(end) - place_start);
        let is_curved = length.is_finite() && place_scale.is_finite();
        Self {
            start,
            way,
            place_start,
            place_scale,
            length: if is_curved { length } else { 0.0 },
        }
    }

    /// The points on it from a share of it on, a step apart.
    fn points(self, [p0, p1, p2]: [Pair; 3], first: f32, step: f32) -> impl Iterator<Item = Pair> {
        let factors = [0, 1].map(|axis| {
            let [p0, p1, p2] = [p0[axis], p1[axis], p2[axis]];
            [fused(p1, -2.0, p0) + p2, (p1 - p0) * 2.0, p0]
        });
        // Four at a time, which decides how the numbers are rounded.
        let mut four =
            [0.0, 1.0, 2.0, 3.0].map(|i| fused(self.way, fused(i, step, first), self.start));
        let next = 4.0 * step * self.way;
        std::iter::repeat_with(move || {
            let now = four;
            four = four.map(|x| x + next);
            now
        })
        .flatten()
        .map(move |x| {
            let t = (inverse(x) - self.place_start) * self.place_scale;
            factors.map(|[a, b, c]| fused(fused(a, t, b), t, c))
        })
    }
}

/// Close to the integral of (1 + 4x²)^-¼.
fn integral(x: f32) -> f32 {
    const D: f32 = 0.67;
    const D_TO_THE_4: f32 = 0.201_511_2;
    x / (fused(0.25, x * x, D_TO_THE_4).sqrt().sqrt() + (1.0 - D))
}

/// Close to its inverse.
fn inverse(x: f32) -> f32 {
    const B: f32 = 0.39;
    x * ((1.0 - B) + fused(0.25, x * x, B * B).sqrt())
}
