//! The fonts that are embedded for the screen.

use crate::font::Font;
use crate::text::{Face, Fonts};

pub(crate) const REGULAR: Face = Face::new(0);
pub(crate) const MEDIUM: Face = Face::new(1);
pub(crate) const BOLD: Face = Face::new(2);
/// The bold letterform of the maker's name. Only that name is letter-spaced.
pub(crate) const MAKER: Face = Face::new(3).with_letter_spacing(0.06);

/// The font of nearly all text on the screen, as a file. It has all its letters, so a page may write its
/// own text with it.
pub const FONT: &[u8] = include_bytes!("../fonts/DMSans-Regular.ttf");

/// In the order of the faces above.
const FILES: [&[u8]; 4] = [
    FONT,
    include_bytes!("../fonts/DMSans-Medium.ttf"),
    include_bytes!("../fonts/DMSans-Bold.ttf"),
    include_bytes!("../fonts/MakerName-Bold.ttf"),
];

pub(crate) fn embedded_fonts() -> Fonts {
    let font = |file| Font::new(file).expect("the embedded font files are valid");
    Fonts::new(FILES.map(font).into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::font::Glyph;
    use crate::path::{BezPath, PathEl};
    use crate::text::{Style, shortened};

    #[test]
    fn every_letter_on_the_screen_has_a_glyph() {
        let fonts = embedded_fonts();
        let text = "abcdefghijklmnopqrstuvwxyz ABCDT Hz / 0123456789 .,+-−×%°‹›∞…?";
        for face in [REGULAR, MEDIUM, BOLD] {
            let (glyphs, _) = fonts.line(text, Style::new(face, 14.0));
            assert!(glyphs.iter().all(|g| g.glyph != Glyph::MISSING), "{face:?}");
        }
        let (glyphs, _) = fonts.line("ASD.303", Style::new(MAKER, 17.0));
        assert!(glyphs.iter().all(|g| g.glyph != Glyph::MISSING));
    }

    #[test]
    fn a_text_is_only_shortened_when_there_is_no_room() {
        let fonts = embedded_fonts();
        let style = Style::new(REGULAR, 14.0);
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
        let fonts = embedded_fonts();
        let width = |face, size| fonts.width("ASD.303", Style::new(face, size));
        let (small, large) = (width(REGULAR, 10.0), width(REGULAR, 20.0));
        assert!((large - 2.0 * small).abs() < 0.01);
        let (glyphs, spaced) = fonts.line("AA", Style::new(MAKER, 100.0));
        let advance = f64::from(glyphs[1].x);
        assert!((spaced - 2.0 * advance).abs() < 0.01);
    }

    fn outline(font: &Font, glyph: Glyph) -> Option<Vec<PathEl>> {
        let mut path = BezPath::new();
        font.outline(glyph, &mut path)?;
        Some(path.elements().to_vec())
    }

    #[test]
    fn every_glyph_that_can_be_typed_has_an_outline() {
        for file in &FILES[..3] {
            let font = Font::new(file).unwrap();
            assert_ne!(font.glyphs().count(), 0);
            for glyph in font.glyphs() {
                assert!(outline(&font, glyph).is_some(), "{glyph:?}");
                assert!(font.width(glyph) < 2 * font.units_per_size, "{glyph:?}");
            }
        }
        let maker = Font::new(FILES[3]).unwrap();
        for letter in "ASD.303".chars() {
            assert!(!outline(&maker, maker.glyph(letter)).unwrap().is_empty());
        }
    }

    #[test]
    fn letters_have_the_glyphs_of_the_file() {
        let font = Font::new(FILES[0]).unwrap();
        for letter in ['a', 'Z', '0', 'é', 'ß', '…', '−'] {
            assert_ne!(font.glyph(letter), Glyph::MISSING, "{letter}");
        }
        for letter in ['\u{1}', 'Ω', '語', '🎹', '\u{FFFF}'] {
            assert_eq!(font.glyph(letter), Glyph::MISSING, "{letter}");
        }
        assert_eq!(font.width(font.glyph('é')), font.width(font.glyph('e')));
    }

    #[test]
    fn a_letter_with_an_accent_is_the_letter_and_more() {
        let font = Font::new(FILES[0]).unwrap();
        let [plain, accent] = ['e', 'é'].map(|e| outline(&font, font.glyph(e)).unwrap());
        assert!(accent.len() > plain.len());
        assert!(plain.iter().all(|element| accent.contains(element)));
        assert_eq!(outline(&font, font.glyph(' ')), Some(vec![]));
    }

    #[test]
    fn a_file_that_ends_too_early_is_no_font() {
        assert!(Font::new(&[]).is_none());
        assert!(Font::new(&FILES[0][..2000]).is_none());
    }
}
