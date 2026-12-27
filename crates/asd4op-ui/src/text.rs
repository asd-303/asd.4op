//! The embedded fonts, and laying a line of text out as glyphs.

use crate::font::{Font, Glyph};
use crate::path::BezPath;
use std::borrow::Cow;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Face {
    Regular,
    Medium,
    Bold,
    /// The bold letterform of the maker's name.
    Maker,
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

    /// Extra space after each letter. Only the maker's name is letter-spaced.
    fn letter_spacing(self) -> f32 {
        match self.face {
            Face::Maker => 0.06 * self.size,
            _ => 0.0,
        }
    }
}

/// A glyph in a line of text.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PlacedGlyph {
    pub(crate) glyph: Glyph,
    /// Where it starts, from the start of the line.
    pub(crate) x: f32,
}

pub(crate) struct Fonts {
    regular: Font,
    medium: Font,
    bold: Font,
    maker: Font,
}

/// The font of nearly all text on the screen, as a file. It has all its letters, so a page may write its
/// own text with it.
pub const FONT: &[u8] = include_bytes!("../fonts/DMSans-Regular.ttf");

impl Fonts {
    pub(crate) fn new() -> Self {
        let font = |file| Font::new(file).expect("the embedded font files are valid");
        Self {
            regular: font(FONT),
            medium: font(include_bytes!("../fonts/DMSans-Medium.ttf")),
            bold: font(include_bytes!("../fonts/DMSans-Bold.ttf")),
            maker: font(include_bytes!("../fonts/MakerName-Bold.ttf")),
        }
    }

    fn font(&self, face: Face) -> &Font {
        match face {
            Face::Regular => &self.regular,
            Face::Medium => &self.medium,
            Face::Bold => &self.bold,
            Face::Maker => &self.maker,
        }
    }

    /// Fills `path` with the outline of a glyph, where up is positive, and returns by how much
    /// to scale it for a font of `size`.
    pub(crate) fn outline(&self, face: Face, glyph: Glyph, size: f32, path: &mut BezPath) -> f64 {
        let font = self.font(face);
        path.clear();
        if font.outline(glyph, path).is_none() {
            // A test goes through every glyph, so this does not happen. A missing letter would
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_letter_on_the_screen_has_a_glyph() {
        let fonts = Fonts::new();
        let text = "abcdefghijklmnopqrstuvwxyz ABCDT Hz / 0123456789 .,+-−×%°‹›∞…?";
        for face in [Face::Regular, Face::Medium, Face::Bold] {
            let (glyphs, _) = fonts.line(text, Style::new(face, 14.0));
            assert!(glyphs.iter().all(|g| g.glyph != Glyph::MISSING), "{face:?}");
        }
        let (glyphs, _) = fonts.line("ASD.303", Style::new(Face::Maker, 17.0));
        assert!(glyphs.iter().all(|g| g.glyph != Glyph::MISSING));
    }

    #[test]
    fn a_text_is_only_shortened_when_there_is_no_room() {
        let fonts = Fonts::new();
        let style = Style::new(Face::Regular, 14.0);
        let name = "a long name for a glassy bell";
        let width = fonts.width(name, style);
        assert_eq!(shortened(&fonts, name, style, width), name);
        for room in [20.0, 60.0, 100.0, width - 0.1] {
            let short = shortened(&fonts, name, style, room);
            assert!(fonts.width(&short, style) <= room, "{short}");
            assert!(name.starts_with(short.strip_suffix('…').unwrap()));
        }
        assert_eq!(shortened(&fonts, "WWW", style, 1.0), "…");
    }

    #[test]
    fn width_grows_with_size_and_letter_spacing() {
        let fonts = Fonts::new();
        let width = |face, size| fonts.width("ASD.303", Style::new(face, size));
        let (small, large) = (width(Face::Regular, 10.0), width(Face::Regular, 20.0));
        assert!((large - 2.0 * small).abs() < 0.01);
        let (glyphs, spaced) = fonts.line("AA", Style::new(Face::Maker, 100.0));
        let advance = f64::from(glyphs[1].x);
        assert!((spaced - 2.0 * advance).abs() < 0.01);
    }
}
