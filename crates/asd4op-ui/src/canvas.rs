//! Drawing with logical coordinates on any scale, with straight lines on whole pixels.

use crate::glow;
use crate::text::{Fonts, Style};
use crate::theme::{ACCENT_LINE, Colour};
use vello_cpu::kurbo::{self, Affine, BezPath, Cap, Join, Rect, Shape, Stroke, StrokeOpts, Vec2};
use vello_cpu::{RenderContext, Resources};

/// How far a curve may be from its exact shape, in pixels of the picture.
const CURVE_TOLERANCE: f64 = 0.1;

#[derive(Clone, Copy, Debug)]
pub(crate) enum Align {
    Left,
    Centre,
    Right,
}

pub(crate) struct Canvas<'a> {
    context: &'a mut RenderContext,
    resources: &'a mut Resources,
    fonts: &'a Fonts,
    scale: f64,
}

impl<'a> Canvas<'a> {
    /// `origin` is the pixel of the whole picture that the context's top left corner shows.
    pub(crate) fn new(
        context: &'a mut RenderContext,
        resources: &'a mut Resources,
        fonts: &'a Fonts,
        scale: f64,
        origin: Vec2,
    ) -> Self {
        context.reset();
        context.set_transform(Affine::translate(-origin) * Affine::scale(scale));
        Self {
            context,
            resources,
            fonts,
            scale,
        }
    }

    fn path(&self, shape: impl Shape) -> BezPath {
        shape.to_path(CURVE_TOLERANCE / self.scale)
    }

    pub(crate) fn fill(&mut self, shape: impl Shape, colour: Colour) {
        let path = self.path(shape);
        self.context.set_paint(colour);
        self.context.fill_path(&path);
    }

    /// A line along `shape` with flat ends.
    pub(crate) fn stroke(&mut self, shape: impl Shape, colour: Colour, width: f64) {
        self.stroke_with(shape, colour, Stroke::new(width).with_caps(Cap::Butt));
    }

    pub(crate) fn stroke_with(&mut self, shape: impl Shape, colour: Colour, stroke: Stroke) {
        let path = self.path(shape);
        self.context.set_paint(colour);
        self.context.set_stroke(stroke);
        self.context.stroke_path(&path);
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
        let rect = self.on_whole_pixels(rect);
        self.context.set_paint(colour);
        self.context.fill_rect(&rect);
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
        let flat = Stroke::new(width).with_caps(Cap::Butt);
        let tolerance = CURVE_TOLERANCE / self.scale;
        kurbo::stroke(self.path(shape), &flat, &StrokeOpts::default(), tolerance)
    }

    /// A shape that sounds, with its glow. `thickness` is that of the shape at its edge: a thin
    /// one glows less.
    pub(crate) fn glowing_fill(&mut self, shape: impl Shape, colour: Colour, thickness: f64) {
        let path = self.path(shape);
        self.glow(&path, 0.0, thickness, colour);
        self.fill(path, colour);
    }

    /// A line that sounds, with its glow: along `shape`, with flat ends. The glow ends where the
    /// line does. Where that would show, fill the line's [`Self::outline`] instead, which takes
    /// longer.
    pub(crate) fn glowing_stroke(&mut self, shape: impl Shape, colour: Colour, width: f64) {
        let path = self.path(shape);
        self.glow(&path, width, width, colour);
        self.stroke(path, colour, width);
    }

    /// The glow on both sides of a line of `width` along `path`.
    fn glow(&mut self, path: &BezPath, width: f64, thickness: f64, colour: Colour) {
        for (reach, opacity) in glow::lines(thickness) {
            // The simplest corners, as a wave has hundreds of them.
            let stroke = Stroke::new(width + 2.0 * reach).with_join(Join::Bevel);
            self.context.set_paint(colour.with_alpha(opacity));
            self.context.set_stroke(stroke.with_caps(Cap::Butt));
            self.context.stroke_path(path);
        }
    }

    /// Draws only inside `shape` until [`Self::end_clip`].
    pub(crate) fn begin_clip(&mut self, shape: impl Shape) {
        let path = self.path(shape);
        self.context.push_clip_path(&path);
    }

    pub(crate) fn end_clip(&mut self) {
        self.context.pop_clip();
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
        let (mut glyphs, width) = self.fonts.line(text, style);
        let left = match align {
            Align::Left => x,
            Align::Centre => x - width / 2.0,
            Align::Right => x - width,
        };
        let baseline = self.whole_pixels(baseline);
        for glyph in &mut glyphs {
            glyph.x += left as f32;
            glyph.y = baseline as f32;
        }
        self.context.set_paint(colour);
        // An error means one glyph has no outline to draw. The others are drawn, and a
        // missing letter is no reason to stop drawing the screen.
        let _ = self
            .context
            .glyph_run(self.resources, self.fonts.data(style.face))
            .font_size(style.size)
            .hint(false)
            .fill_glyphs(glyphs.into_iter());
    }
}
