//! Fonts, and laying a line of text out as glyphs.

use crate::font::{Font, Glyph};
use crate::path::BezPath;
use std::borrow::Cow;

/// One of the [`Fonts`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Face {
    /// Its place among them.
    place: usize,
    /// Extra space after each letter, for a size of 1.
    letter_spacing: f32,
}

impl Face {
    pub(crate) const fn new(place: usize) -> Self {
        Self {
            place,
            letter_spacing: 0.0,
        }
    }

    /// The same font, with extra space after each letter: this much of its size.
    pub(crate) const fn with_letter_spacing(self, letter_spacing: f32) -> Self {
        Self {
            letter_spacing,
            ..self
        }
    }
}

/// A face at a size in logical pixels.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Style {
    pub(crate) face: Face,
    pub(crate) size: f32,
}

impl Style {
    pub(crate) const fn new(face: Face, size: f32) -> Self {
        Self { face, size }
    }

    fn letter_spacing(self) -> f32 {
        self.face.letter_spacing * self.size
    }
}

/// A glyph in a line of text.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PlacedGlyph {
    pub(crate) glyph: Glyph,
    /// Where it starts, from the start of the line.
    pub(crate) x: f32,
}

/// The fonts that a picture's text may have. Each [`Face`] is a place in this list.
pub(crate) struct Fonts(Vec<Font>);

impl Fonts {
    pub(crate) fn new(fonts: Vec<Font>) -> Self {
        Self(fonts)
    }

    /// Panics if there is no such font.
    fn font(&self, face: Face) -> &Font {
        &self.0[face.place]
    }

    /// Fills `path` with the outline of a glyph, where up is positive, and returns by how much
    /// to scale it for a font of `size`.
    pub(crate) fn outline(&self, face: Face, glyph: Glyph, size: f32, path: &mut BezPath) -> f64 {
        let font = self.font(face);
        path.clear();
        if font.outline(glyph, path).is_none() {
            // Does not happen with a font whose glyphs were all tried. A missing letter would
            // be no reason to stop drawing the screen.
            path.clear();
        }
        f64::from(size / f32::from(font.units_per_size))
    }

    /// The glyphs of `text` on a line starting at 0, and the line's width.
    pub(crate) fn line(&self, text: &str, style: Style) -> (Vec<PlacedGlyph>, f64) {
        let font = self.font(style.face);
        // Widths are whole 64ths of a 65536th of a pixel, as in most programs that show text.
        let units = u64::from(font.units_per_size);
        let scale = (((style.size * 64.0) as u64) << 16).saturating_add(units / 2) / units;
        let mut pen = 0.0;
        let glyphs = text
            .chars()
            .map(|letter| {
                let glyph = font.glyph(letter);
                let placed = PlacedGlyph { glyph, x: pen };
                let width = (scale * u64::from(font.width(glyph)) + 32) / 64;
                pen += width as f32 / 65536.0 + style.letter_spacing();
                placed
            })
            .collect();
        (glyphs, f64::from(pen))
    }

    pub(crate) fn width(&self, text: &str, style: Style) -> f64 {
        self.line(text, style).1
    }
}

/// As much of a text as there is room for, with an ellipsis if that is not all.
pub(crate) fn shortened<'a>(fonts: &Fonts, text: &'a str, style: Style, room: f64) -> Cow<'a, str> {
    let (glyphs, width) = fonts.line(text, style);
    if width <= room {
        return text.into();
    }
    let end = room - fonts.width("…", style);
    // A glyph starts where the text before it ends.
    let fitting = glyphs.iter().rposition(|glyph| f64::from(glyph.x) <= end);
    let start: String = text.chars().take(fitting.unwrap_or(0)).collect();
    format!("{}…", start.trim_end()).into()
}
