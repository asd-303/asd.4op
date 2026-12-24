//! Points, sizes and the shapes that the screen is made of.
//!
//! How a circle becomes curves is as in kurbo (<https://github.com/linebender/kurbo>, Copyright 2018
//! Raph Levien, MIT licence), which drew the screen before.

use crate::path::{BezPath, PathEl};
use std::f64::consts::{FRAC_PI_2, TAU};
use std::ops::{Add, AddAssign, Div, Mul, Neg, Sub};

/// A place. Down is positive.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

/// A way from one place to another.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec2 {
    pub x: f64,
    pub y: f64,
}

impl Point {
    pub const ZERO: Self = Self::new(0.0, 0.0);
    pub const ORIGIN: Self = Self::ZERO;

    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    /// The way here from the origin.
    pub const fn to_vec2(self) -> Vec2 {
        Vec2::new(self.x, self.y)
    }

    pub const fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }

    pub fn distance(self, other: Self) -> f64 {
        (self - other).hypot()
    }

    pub const fn midpoint(self, other: Self) -> Self {
        Self::new(0.5 * (self.x + other.x), 0.5 * (self.y + other.y))
    }
}

impl Vec2 {
    pub const ZERO: Self = Self::new(0.0, 0.0);

    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    /// The way of length 1 at an angle, in radians, clockwise from the right.
    pub fn from_angle(angle: f64) -> Self {
        let (sin, cos) = angle.sin_cos();
        Self::new(cos, sin)
    }

    pub(crate) const fn to_point(self) -> Point {
        Point::new(self.x, self.y)
    }

    pub const fn dot(self, other: Self) -> f64 {
        self.x * other.x + self.y * other.y
    }

    pub const fn cross(self, other: Self) -> f64 {
        self.x * other.y - self.y * other.x
    }

    /// The length.
    pub fn hypot(self) -> f64 {
        self.hypot2().sqrt()
    }

    /// The angle that [`Self::from_angle`] makes this way from.
    pub(crate) fn atan2(self) -> f64 {
        self.y.atan2(self.x)
    }

    /// The square of the length.
    pub const fn hypot2(self) -> f64 {
        self.dot(self)
    }

    pub(crate) fn normalize(self) -> Self {
        self / self.hypot()
    }

    pub(crate) const fn turn_90(self) -> Self {
        Self::new(-self.y, self.x)
    }
}

impl From<(f64, f64)> for Point {
    fn from((x, y): (f64, f64)) -> Self {
        Self::new(x, y)
    }
}

impl From<(f64, f64)> for Vec2 {
    fn from((x, y): (f64, f64)) -> Self {
        Self::new(x, y)
    }
}

impl Add<Vec2> for Point {
    type Output = Self;

    fn add(self, way: Vec2) -> Self {
        Self::new(self.x + way.x, self.y + way.y)
    }
}

impl AddAssign for Vec2 {
    fn add_assign(&mut self, other: Self) {
        *self = *self + other;
    }
}

impl Sub<Vec2> for Point {
    type Output = Self;

    fn sub(self, way: Vec2) -> Self {
        Self::new(self.x - way.x, self.y - way.y)
    }
}

impl Sub for Point {
    type Output = Vec2;

    fn sub(self, from: Self) -> Vec2 {
        Vec2::new(self.x - from.x, self.y - from.y)
    }
}

impl Add for Vec2 {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self::new(self.x + other.x, self.y + other.y)
    }
}

impl Sub for Vec2 {
    type Output = Self;

    fn sub(self, other: Self) -> Self {
        Self::new(self.x - other.x, self.y - other.y)
    }
}

impl Neg for Vec2 {
    type Output = Self;

    fn neg(self) -> Self {
        Self::new(-self.x, -self.y)
    }
}

impl Mul<f64> for Vec2 {
    type Output = Self;

    fn mul(self, by: f64) -> Self {
        Self::new(self.x * by, self.y * by)
    }
}

impl Mul<Vec2> for f64 {
    type Output = Vec2;

    fn mul(self, way: Vec2) -> Vec2 {
        way * self
    }
}

impl Div<f64> for Vec2 {
    type Output = Self;

    fn div(self, by: f64) -> Self {
        let share = by.recip();
        Self::new(self.x * share, self.y * share)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Size {
    pub(crate) width: f64,
    pub(crate) height: f64,
}

impl Size {
    pub(crate) const fn new(width: f64, height: f64) -> Self {
        Self { width, height }
    }
}

impl Mul<f64> for Size {
    type Output = Self;

    fn mul(self, by: f64) -> Self {
        Self::new(self.width * by, self.height * by)
    }
}

/// A rectangle from (`x0`, `y0`) at its top left to (`x1`, `y1`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

/// How much larger to make a rectangle, at its left and right and at its top and bottom.
#[derive(Clone, Copy, Debug)]
pub struct Margin(f64, f64);

impl From<f64> for Margin {
    fn from(all: f64) -> Self {
        Self(all, all)
    }
}

impl From<(f64, f64)> for Margin {
    fn from((x, y): (f64, f64)) -> Self {
        Self(x, y)
    }
}

impl Rect {
    pub const fn new(x0: f64, y0: f64, x1: f64, y1: f64) -> Self {
        Self { x0, y0, x1, y1 }
    }

    pub(crate) fn from_origin_size(origin: impl Into<Point>, size: Size) -> Self {
        let origin = origin.into();
        let (x, y) = (origin.x + size.width, origin.y + size.height);
        Self::new(origin.x, origin.y, x, y)
    }

    pub(crate) fn from_center_size(center: Point, size: Size) -> Self {
        let half = size * 0.5;
        Self::new(
            center.x - half.width,
            center.y - half.height,
            center.x + half.width,
            center.y + half.height,
        )
    }

    pub const fn width(&self) -> f64 {
        self.x1 - self.x0
    }

    pub const fn height(&self) -> f64 {
        self.y1 - self.y0
    }

    pub const fn area(&self) -> f64 {
        self.width() * self.height()
    }

    pub(crate) const fn origin(&self) -> Point {
        Point::new(self.x0, self.y0)
    }

    pub const fn center(&self) -> Point {
        Point::new(0.5 * (self.x0 + self.x1), 0.5 * (self.y0 + self.y1))
    }

    pub const fn contains(&self, at: Point) -> bool {
        at.x >= self.x0 && at.x < self.x1 && at.y >= self.y0 && at.y < self.y1
    }

    /// Larger by `width` at the left and right, and by `height` at the top and bottom.
    pub(crate) const fn inflate(self, width: f64, height: f64) -> Self {
        Self::new(
            self.x0 - width,
            self.y0 - height,
            self.x1 + width,
            self.y1 + height,
        )
    }

    /// [`Self::inflate`], with one number for all sides or two. Negative ones make it smaller.
    pub(crate) fn inset(self, margin: impl Into<Margin>) -> Self {
        let Margin(x, y) = margin.into();
        self.inflate(x, y)
    }

    /// What both have in common, or an empty rectangle.
    pub(crate) const fn intersect(self, other: Self) -> Self {
        let (x0, y0) = (self.x0.max(other.x0), self.y0.max(other.y0));
        let (x1, y1) = (self.x1.min(other.x1), self.y1.min(other.y1));
        Self::new(x0, y0, x1.max(x0), y1.max(y0))
    }

    /// Grown to whole numbers.
    pub(crate) fn expand(self) -> Self {
        Self::new(
            self.x0.floor(),
            self.y0.floor(),
            self.x1.ceil(),
            self.y1.ceil(),
        )
    }

    pub(crate) const fn scale_from_origin(self, by: f64) -> Self {
        Self::new(self.x0 * by, self.y0 * by, self.x1 * by, self.y1 * by)
    }

    pub(crate) fn to_rounded_rect(self, radius: f64) -> RoundedRect {
        let largest = self.width().min(self.height()) / 2.0;
        RoundedRect {
            rect: self,
            radius: radius.min(largest),
        }
    }
}

/// Something with an outline.
pub(crate) trait Shape {
    /// Adds the outline to `path`. A curve may be `tolerance` away from its exact place.
    fn add_to(&self, path: &mut BezPath, tolerance: f64);

    fn into_path(self, tolerance: f64) -> BezPath
    where
        Self: Sized,
    {
        let mut path = BezPath::new();
        self.add_to(&mut path, tolerance);
        path
    }

    fn path_elements(&self, tolerance: f64) -> impl Iterator<Item = PathEl> {
        let mut path = BezPath::new();
        self.add_to(&mut path, tolerance);
        path.into_iter()
    }
}

impl Shape for Rect {
    fn add_to(&self, path: &mut BezPath, _tolerance: f64) {
        path.move_to((self.x0, self.y0));
        path.line_to((self.x1, self.y0));
        path.line_to((self.x1, self.y1));
        path.line_to((self.x0, self.y1));
        path.close_path();
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Line {
    pub(crate) p0: Point,
    pub(crate) p1: Point,
}

impl Line {
    pub(crate) const fn new(p0: Point, p1: Point) -> Self {
        Self { p0, p1 }
    }

    /// The square of the distance from a point to the nearest one on the line.
    pub(crate) fn distance_squared(&self, from: Point) -> f64 {
        let (line, way) = (self.p1 - self.p0, from - self.p0);
        let along = line.dot(way) / line.hypot2();
        // Not a number for a line of no length.
        let along = if along.is_nan() {
            0.0
        } else {
            along.clamp(0.0, 1.0)
        };
        (way - along * line).hypot2()
    }
}

impl Shape for Line {
    fn add_to(&self, path: &mut BezPath, _tolerance: f64) {
        path.move_to(self.p0);
        path.line_to(self.p1);
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Circle {
    center: Point,
    radius: f64,
}

impl Circle {
    pub(crate) fn new(center: impl Into<Point>, radius: f64) -> Self {
        Self {
            center: center.into(),
            radius,
        }
    }
}

impl Shape for Circle {
    fn add_to(&self, path: &mut BezPath, tolerance: f64) {
        // Four curves with this arm are within 0.02 % of the radius, which is the closest that
        // four can be: http://spencermortensen.com/articles/bezier-circle/
        const FOUR: (usize, f64) = (4, 0.551915024494);
        const ERROR_OF_FOUR: f64 = 1.9608e-4;
        let size = self.radius / tolerance;
        let (count, arm) = if size < 1.0 / ERROR_OF_FOUR {
            FOUR
        } else {
            let count = curves_per_turn(size).ceil();
            (count as usize, 4.0 / 3.0 * (FRAC_PI_2 / count).tan())
        };

        let Point { x, y } = self.center;
        let r = self.radius;
        let step = TAU / count as f64;
        path.move_to((x + r, y));
        for i in 1..=count {
            let end = step * i as f64;
            let (s0, c0) = (end - step).sin_cos();
            // The last curve ends exactly where the first begins.
            let (s1, c1) = if i == count {
                (0.0, 1.0)
            } else {
                end.sin_cos()
            };
            path.curve_to(
                (x + r * (c0 - arm * s0), y + r * (s0 + arm * c0)),
                (x + r * (c1 + arm * s1), y + r * (s1 - arm * c1)),
                (x + r * c1, y + r * s1),
            );
        }
        path.close_path();
    }
}

/// How many curves a circle needs, when its radius is `size` times as long as it may be off.
fn curves_per_turn(size: f64) -> f64 {
    (1.1163 * size).powf(1.0 / 6.0)
}

/// A part of an ellipse. Angles are in radians, clockwise from the right.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Arc {
    pub(crate) center: Point,
    pub(crate) radii: Vec2,
    pub(crate) start_angle: f64,
    pub(crate) sweep_angle: f64,
    pub(crate) x_rotation: f64,
}

impl Arc {
    pub(crate) fn new(
        center: impl Into<Point>,
        radii: impl Into<Vec2>,
        start_angle: f64,
        sweep_angle: f64,
        x_rotation: f64,
    ) -> Self {
        Self {
            center: center.into(),
            radii: radii.into(),
            start_angle,
            sweep_angle,
            x_rotation,
        }
    }

    /// From the middle to the point at an angle.
    fn way_to(&self, angle: f64) -> Vec2 {
        let (sin, cos) = angle.sin_cos();
        let (x, y) = (self.radii.x * cos, self.radii.y * sin);
        let (sin, cos) = self.x_rotation.sin_cos();
        Vec2::new(x * cos - y * sin, x * sin + y * cos)
    }

    /// The curves from the start to the end, each as its two arms and its end.
    pub(crate) fn curves(self, tolerance: f64) -> impl Iterator<Item = [Point; 3]> {
        let size = self.radii.x.max(self.radii.y) / tolerance;
        let per_turn = curves_per_turn(size).max(3.999_999);
        let count = (per_turn * self.sweep_angle.abs() * (1.0 / TAU)).ceil();
        let step = self.sweep_angle / count;
        let arm = 4.0 / 3.0 * (0.25 * step).abs().tan() * self.sweep_angle.signum();
        let (mut angle, mut from) = (self.start_angle, self.way_to(self.start_angle));
        (0..count as usize).map(move |_| {
            let end = angle + step;
            let to = self.way_to(end);
            let curve = [
                from + arm * self.way_to(angle + FRAC_PI_2),
                to - arm * self.way_to(end + FRAC_PI_2),
                to,
            ];
            (angle, from) = (end, to);
            curve.map(|way| self.center + way)
        })
    }
}

impl Shape for Arc {
    fn add_to(&self, path: &mut BezPath, tolerance: f64) {
        path.move_to(self.center + self.way_to(self.start_angle));
        for [p1, p2, p3] in self.curves(tolerance) {
            path.curve_to(p1, p2, p3);
        }
    }
}

/// A rectangle whose corners are quarters of a circle.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RoundedRect {
    rect: Rect,
    radius: f64,
}

impl Shape for RoundedRect {
    fn add_to(&self, path: &mut BezPath, tolerance: f64) {
        let (Rect { x0, y0, x1, y1 }, r) = (self.rect, self.radius);
        // For each corner, clockwise from the top left: the end of the side before it, and the
        // middle of its circle with the angle where it starts.
        let corners = [
            ((x0, y0 + r), (x0 + r, y0 + r), 2.0),
            ((x1 - r, y0), (x1 - r, y0 + r), 3.0),
            ((x1, y1 - r), (x1 - r, y1 - r), 0.0),
            ((x0 + r, y1), (x0 + r, y1 - r), 1.0),
        ];
        path.move_to(corners[0].0);
        for (i, (side_end, middle, quarters)) in corners.into_iter().enumerate() {
            if i > 0 {
                path.line_to(side_end);
            }
            let start = FRAC_PI_2 * quarters;
            for [p1, p2, p3] in Arc::new(middle, (r, r), start, FRAC_PI_2, 0.0).curves(tolerance) {
                path.curve_to(p1, p2, p3);
            }
        }
        path.close_path();
    }
}
