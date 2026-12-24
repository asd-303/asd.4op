//! An outline of lines and curves.

use crate::geometry::{Point, Shape};

/// A step of an outline, from where the last one ended.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum PathEl {
    /// Begins a new outline.
    MoveTo(Point),
    LineTo(Point),
    /// A quadratic curve: its arm and its end.
    QuadTo(Point, Point),
    /// A cubic curve: its two arms and its end.
    CurveTo(Point, Point, Point),
    /// A line back to the start of the outline.
    ClosePath,
}

impl PathEl {
    pub(crate) fn end_point(&self) -> Option<Point> {
        match *self {
            Self::MoveTo(end)
            | Self::LineTo(end)
            | Self::QuadTo(_, end)
            | Self::CurveTo(_, _, end) => Some(end),
            Self::ClosePath => None,
        }
    }
}

/// One or more outlines.
#[derive(Clone, Debug, Default)]
pub(crate) struct BezPath(Vec<PathEl>);

impl BezPath {
    pub(crate) const fn new() -> Self {
        Self(Vec::new())
    }

    pub(crate) fn move_to(&mut self, to: impl Into<Point>) {
        self.0.push(PathEl::MoveTo(to.into()));
    }

    pub(crate) fn line_to(&mut self, to: impl Into<Point>) {
        self.0.push(PathEl::LineTo(to.into()));
    }

    pub(crate) fn quad_to(&mut self, arm: impl Into<Point>, to: impl Into<Point>) {
        self.0.push(PathEl::QuadTo(arm.into(), to.into()));
    }

    pub(crate) fn curve_to(
        &mut self,
        first_arm: impl Into<Point>,
        second_arm: impl Into<Point>,
        to: impl Into<Point>,
    ) {
        let (first, second) = (first_arm.into(), second_arm.into());
        self.0.push(PathEl::CurveTo(first, second, to.into()));
    }

    pub(crate) fn close_path(&mut self) {
        self.0.push(PathEl::ClosePath);
    }

    pub(crate) fn elements(&self) -> &[PathEl] {
        &self.0
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn clear(&mut self) {
        self.0.clear();
    }

    pub(crate) fn extend(&mut self, elements: impl IntoIterator<Item = PathEl>) {
        self.0.extend(elements);
    }
}

impl IntoIterator for BezPath {
    type Item = PathEl;
    type IntoIter = std::vec::IntoIter<PathEl>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl Shape for BezPath {
    fn add_to(&self, path: &mut BezPath, _tolerance: f64) {
        path.0.extend_from_slice(&self.0);
    }

    fn into_path(self, _tolerance: f64) -> BezPath {
        self
    }
}
