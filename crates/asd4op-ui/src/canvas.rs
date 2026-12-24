//! Drawing with logical coordinates on any scale, with straight lines on whole pixels.

use crate::colour::Colour;
use crate::flatten::{Bounds, Placement};
use crate::geometry::{Rect, Shape, Vec2};
use crate::glow;
use crate::path::BezPath;
use crate::picture::{Painter, Picture};
use crate::screen::PixelArea;
use crate::stroke::{Cap, Join, Stroke, Stroker};
use crate::text::{Fonts, Style};
use crate::theme::ACCENT_LINE;

/// How far a curve may be from its exact shape, in pixels of the picture.
const CURVE_TOLERANCE: f64 = 0.1;
/// The same for the sides of a line.
const STROKE_TOLERANCE: f64 = 0.25;

#[derive(Clone, Copy, Debug)]
pub(crate) enum Align {
    Left,
    Centre,
    Right,
}

/// What drawing needs beside the picture. Kept between pictures, because it reuses its memory.
#[derive(Default)]
pub(crate) struct Tools {
    painter: Painter,
    stroker: Stroker,
}

pub(crate) struct Canvas<'a> {
    tools: &'a mut Tools,
    fonts: &'a Fonts,
    scale: f64,
    /// Where the logical coordinates are in the area.
    placement: Placement,
}

impl<'a> Canvas<'a> {
    /// `origin` is the pixel of the whole screen that the area's top left corner shows.
    pub(crate) fn new(
        area: PixelArea,
        tools: &'a mut Tools,
        fonts: &'a Fonts,
        scale: f64,
        origin: Vec2,
    ) -> Self {
        tools.painter.begin(area);
        let placement = Placement {
            scale: Vec2::new(scale, scale),
            offset: -origin,
        };
        Self {
            tools,
            fonts,
            scale,
            placement,
        }
    }

    fn path(&self, shape: impl Shape) -> BezPath {
        shape.into_path(CURVE_TOLERANCE / self.scale)
    }

    pub(crate) fn fill(&mut self, shape: impl Shape, colour: Colour) {
        let path = self.path(shape);
        self.fill_path(&path, colour);
    }

    fn fill_path(&mut self, path: &BezPath, colour: Colour) {
        let painter = &mut self.tools.painter;
        painter.fill(path.elements(), self.placement, colour);
    }

    /// A line along `shape` with flat ends.
    pub(crate) fn stroke(&mut self, shape: impl Shape, colour: Colour, width: f64) {
        self.stroke_with(shape, colour, Stroke::new(width).with_caps(Cap::Butt));
    }

    pub(crate) fn stroke_with(&mut self, shape: impl Shape, colour: Colour, stroke: Stroke) {
        let path = self.path(shape);
        self.stroke_path(&path, colour, stroke);
    }

    fn stroke_path(&mut self, path: &BezPath, colour: Colour, stroke: Stroke) {
        let Tools { painter, stroker } = &mut *self.tools;
        let outline = stroker.outline(path, stroke, STROKE_TOLERANCE / self.scale.max(1.0));
        painter.fill(outline.elements(), self.placement, colour);
    }

    fn whole_pixels(&self, position: f64) -> f64 {
        (position * self.scale).round() / self.scale
    }

    /// `rect` with its edges moved to the nearest whole pixels.
    pub(crate) fn on_whole_pixels(&self, rect: Rect) -> Rect {
        Rect::new(
            self.whole_pixels(rect.x0),
            self.whole_pixels(rect.y0),
            self.whole_pixels(rect.x1),
            self.whole_pixels(rect.y1),
        )
    }

    /// A rectangle with its edges moved to the nearest whole pixels.
    pub(crate) fn fill_rect(&mut self, rect: Rect, colour: Colour) {
        let Placement { scale, offset } = self.placement;
        // Numbers outside of the picture end at its edge.
        let x = |x: f64| (x * scale.x + offset.x).round() as u16;
        let y = |y: f64| (y * scale.y + offset.y).round() as u16;
        let pixels = Bounds {
            x0: x(rect.x0),
            y0: y(rect.y0),
            x1: x(rect.x1),
            y1: y(rect.y1),
        };
        self.tools.painter.fill_rect(pixels, colour);
    }

    /// The nearest width that is a whole number of pixels, and at least one.
    fn whole_width(&self, width: f64) -> f64 {
        (width * self.scale).round().max(1.0) / self.scale
    }

    pub(crate) fn accent_width(&self) -> f64 {
        self.whole_width(ACCENT_LINE)
    }

    /// The nearest position at which a line of `width` along it has its edges on whole pixels.
    pub(crate) fn line_position(&self, position: f64, width: f64) -> f64 {
        self.whole_pixels(position - width / 2.0) + width / 2.0
    }

    /// Where a horizontal line on whole pixels is. `y` is its middle.
    pub(crate) fn horizontal_line(&self, x0: f64, x1: f64, y: f64, width: f64) -> Rect {
        let width = self.whole_width(width);
        let y = self.line_position(y, width);
        self.on_whole_pixels(Rect::new(x0, y - width / 2.0, x1, y + width / 2.0))
    }

    pub(crate) fn horizontal(&mut self, x0: f64, x1: f64, y: f64, width: f64, colour: Colour) {
        self.fill_rect(self.horizontal_line(x0, x1, y, width), colour);
    }

    /// Where a vertical line on whole pixels is. `x` is its middle.
    pub(crate) fn vertical_line(&self, x: f64, y0: f64, y1: f64, width: f64) -> Rect {
        let width = self.whole_width(width);
        let x = self.line_position(x, width);
        self.on_whole_pixels(Rect::new(x - width / 2.0, y0, x + width / 2.0, y1))
    }

    pub(crate) fn vertical(&mut self, x: f64, y0: f64, y1: f64, width: f64, colour: Colour) {
        self.fill_rect(self.vertical_line(x, y0, y1, width), colour);
    }

    /// The shape of a line along `shape` with flat ends.
    pub(crate) fn outline(&self, shape: impl Shape, width: f64) -> BezPath {
        let path = self.path(shape);
        let flat = Stroke::new(width).with_caps(Cap::Butt);
        let tolerance = CURVE_TOLERANCE / self.scale;
        Stroker::default().outline(&path, flat, tolerance).clone()
    }

    /// A shape that sounds, with its glow. `thickness` is that of the shape at its edge: a thin
    /// one glows less.
    pub(crate) fn glowing_fill(&mut self, shape: impl Shape, colour: Colour, thickness: f64) {
        let path = self.path(shape);
        self.glow(&path, 0.0, thickness, colour);
        self.fill_path(&path, colour);
    }

    /// A line that sounds, with its glow: along `shape`, with flat ends. The glow ends where the
    /// line does. Where that would show, fill the line's [`Self::outline`] instead, which takes
    /// longer.
    pub(crate) fn glowing_stroke(&mut self, shape: impl Shape, colour: Colour, width: f64) {
        let path = self.path(shape);
        self.glow(&path, width, width, colour);
        self.stroke_path(&path, colour, Stroke::new(width).with_caps(Cap::Butt));
    }

    /// The glow on both sides of a line of `width` along `path`.
    fn glow(&mut self, path: &BezPath, width: f64, thickness: f64, colour: Colour) {
        for (reach, opacity) in glow::lines(thickness) {
            // The simplest corners, as a wave has hundreds of them.
            let stroke = Stroke::new(width + 2.0 * reach)
                .with_join(Join::Bevel)
                .with_caps(Cap::Butt);
            self.stroke_path(path, colour.with_alpha(opacity), stroke);
        }
    }

    /// Draws only inside `shape` until [`Self::end_clip`].
    pub(crate) fn begin_clip(&mut self, shape: impl Shape) {
        let path = self.path(shape);
        let painter = &mut self.tools.painter;
        painter.begin_clip(path.elements(), self.placement);
    }

    pub(crate) fn end_clip(&mut self) {
        self.tools.painter.end_clip();
    }

    pub(crate) fn fonts(&self) -> &Fonts {
        self.fonts
    }

    /// One line of text. `x` is its left end, middle or right end, as `align` says.
    pub(crate) fn text(
        &mut self,
        text: &str,
        (x, baseline): (f64, f64),
        align: Align,
        style: Style,
        colour: Colour,
    ) {
        let (glyphs, width) = self.fonts.line(text, style);
        let left = match align {
            Align::Left => x,
            Align::Centre => x - width / 2.0,
            Align::Right => x - width,
        };
        let baseline = self.whole_pixels(baseline) as f32;
        let size = style.size * self.scale as f32;
        let mut outline = BezPath::new();
        for glyph in glyphs {
            let start = Vec2::new((glyph.x + left as f32).into(), baseline.into());
            let scale = self
                .fonts
                .outline(style.face, glyph.glyph, size, &mut outline);
            let placement = Placement {
                // Up is positive in a font.
                scale: Vec2::new(scale, -scale),
                offset: self.placement.offset + self.scale * start,
            };
            let painter = &mut self.tools.painter;
            painter.fill(outline.elements(), placement, colour);
        }
    }

    /// Paints everything that was drawn on its area of the picture. Nothing is to be seen before.
    pub(crate) fn finish(self, picture: &mut Picture) {
        self.tools.painter.finish(picture);
    }
}
