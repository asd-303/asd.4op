//! Reads what is needed out of a TrueType font file: which glyph a letter has, how wide it is and
//! its outline. The files are embedded in the plugin and never change, so this only knows what is
//! in them, and a test goes through all of it. The format:
//! <https://learn.microsoft.com/en-us/typography/opentype/spec/otff>

use crate::geometry::{Point, Vec2};
use crate::path::BezPath;

/// The numbers in a part of the file. `None` outside of it.
#[derive(Clone, Copy)]
struct Table(&'static [u8]);

impl Table {
    fn byte(self, at: usize) -> Option<u8> {
        self.0.get(at).copied()
    }

    fn u16(self, at: usize) -> Option<u16> {
        let bytes = self.0.get(at..)?.first_chunk()?;
        Some(u16::from_be_bytes(*bytes))
    }

    fn i16(self, at: usize) -> Option<i16> {
        let bytes = self.0.get(at..)?.first_chunk()?;
        Some(i16::from_be_bytes(*bytes))
    }

    fn u32(self, at: usize) -> Option<usize> {
        let bytes = self.0.get(at..)?.first_chunk()?;
        usize::try_from(u32::from_be_bytes(*bytes)).ok()
    }

    fn from(self, start: usize) -> Option<Self> {
        self.0.get(start..).map(Self)
    }

    /// The table with a name, out of the whole file.
    fn named(self, name: &[u8; 4]) -> Option<Self> {
        const HEADER: usize = 12;
        const ENTRY: usize = 16;
        let count = usize::from(self.u16(4)?);
        let entry = (0..count)
            .map(|i| HEADER + i * ENTRY)
            .find(|entry| self.0.get(*entry..entry + 4) == Some(name))?;
        let (start, length) = (self.u32(entry + 8)?, self.u32(entry + 12)?);
        self.0.get(start..start + length).map(Self)
    }
}

/// A letter's shape, by its number in the font.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Glyph(u16);

impl Glyph {
    /// What is shown for a letter that the font does not have.
    pub(crate) const MISSING: Self = Self(0);
}

#[derive(Clone, Copy)]
pub(crate) struct Font {
    letters: Table,
    metrics: Table,
    /// How many glyphs have a width of their own. The others are as wide as the last of those.
    widths: usize,
    places: Table,
    /// Whether the numbers in `places` have 4 bytes, not 2.
    has_long_places: bool,
    outlines: Table,
    /// The size of the numbers in the file: this many are as long as the font's size.
    pub(crate) units_per_size: u16,
}

impl Font {
    /// `None` if the file lacks something that this needs.
    pub(crate) fn new(file: &'static [u8]) -> Option<Self> {
        let file = Table(file);
        let head = file.named(b"head")?;
        Some(Self {
            letters: letters(file.named(b"cmap")?)?,
            metrics: file.named(b"hmtx")?,
            widths: file.named(b"hhea")?.u16(34)?.into(),
            places: file.named(b"loca")?,
            has_long_places: head.i16(50)? == 1,
            outlines: file.named(b"glyf")?,
            units_per_size: head.u16(18)?,
        })
    }

    pub(crate) fn glyph(&self, letter: char) -> Glyph {
        self.find(letter).unwrap_or(Glyph::MISSING)
    }

    /// Looks a letter up in the segments of letters whose glyphs follow each other.
    fn find(&self, letter: char) -> Option<Glyph> {
        let letter = u16::try_from(u32::from(letter)).ok()?;
        let table = self.letters;
        // The table has a list of each: ends, starts, differences and places of further glyphs.
        let length = usize::from(table.u16(6)?);
        let (ends, starts) = (14, 16 + length);
        let (differences, further) = (starts + length, starts + 2 * length);
        let mut offsets = (0..length).step_by(2);
        let i = offsets.find(|i| table.u16(ends + i).is_some_and(|end| letter <= end))?;
        let start = table.u16(starts + i)?;
        if letter < start {
            return None;
        }
        let difference = table.u16(differences + i)?;
        let place = further + i;
        let number = match table.u16(place)? {
            0 => letter,
            offset => {
                let at = place + usize::from(offset) + 2 * usize::from(letter - start);
                table.u16(at).filter(|number| *number != 0)?
            }
        };
        Some(Glyph(number.wrapping_add(difference)))
    }

    /// From the start of a glyph to that of the next, in the file's units.
    pub(crate) fn width(&self, glyph: Glyph) -> u16 {
        let place = usize::from(glyph.0).min(self.widths.saturating_sub(1));
        self.metrics.u16(place * 4).unwrap_or(0)
    }

    /// The free space at the left of a glyph.
    fn left_space(&self, glyph: Glyph) -> Option<i16> {
        let glyph = usize::from(glyph.0);
        self.metrics.i16(match glyph.checked_sub(self.widths) {
            None => glyph * 4 + 2,
            Some(further) => self.widths * 4 + further * 2,
        })
    }

    /// Adds a glyph's outline to `path`, in the file's units, where up is positive. `None` if it
    /// has something that this does not know; then a part of it may be missing.
    pub(crate) fn outline(&self, glyph: Glyph, path: &mut BezPath) -> Option<()> {
        let mut parts = Vec::new();
        let start = self.parts(glyph, Vec2::ZERO, &mut parts)?;
        for (part, offset) in parts {
            simple_outline(part, offset - start, path)?;
        }
        Some(())
    }

    /// The bytes of a glyph's outline, or `None` in the option if there is nothing to see.
    fn bytes(&self, glyph: Glyph) -> Option<Option<Table>> {
        let place = |i: usize| {
            if self.has_long_places {
                self.places.u32(i * 4)
            } else {
                self.places.u16(i * 2).map(|half| usize::from(half) * 2)
            }
        };
        let glyph = usize::from(glyph.0);
        let (start, end) = (place(glyph)?, place(glyph + 1)?);
        if start == end {
            return Some(None);
        }
        self.outlines.from(start).map(Some)
    }

    /// Collects the outlines that a glyph is made of, each with where it goes: a letter with an
    /// accent is made of the letter and the accent. Returns where the glyph starts.
    fn parts(&self, glyph: Glyph, offset: Vec2, parts: &mut Vec<(Table, Vec2)>) -> Option<Vec2> {
        const HAS_WORDS: u16 = 1;
        const HAS_OFFSET: u16 = 1 << 1;
        const HAS_SCALE: u16 = 1 << 3 | 1 << 6 | 1 << 7;
        const HAS_MORE: u16 = 1 << 5;
        const GIVES_METRICS: u16 = 1 << 9;

        let Some(table) = self.bytes(glyph)? else {
            return Some(Vec2::ZERO);
        };
        let start = f64::from(table.i16(2)?) - f64::from(self.left_space(glyph)?);
        let mut start = Vec2::new(start, 0.0);
        if table.i16(0)? >= 0 {
            parts.push((table, offset));
            return Some(start);
        }
        let mut at = 10;
        loop {
            let flags = table.u16(at)?;
            let part = Glyph(table.u16(at + 2)?);
            if flags & HAS_OFFSET == 0 || flags & HAS_SCALE != 0 {
                return None;
            }
            let (x, y) = if flags & HAS_WORDS != 0 {
                at += 8;
                (table.i16(at - 4)?, table.i16(at - 2)?)
            } else {
                at += 6;
                let [x, y] = [at - 2, at - 1].map(|at| table.byte(at).map(u8::cast_signed));
                (x?.into(), y?.into())
            };
            let way = Vec2::new(x.into(), y.into());
            let start_of_part = self.parts(part, offset + way, parts)?;
            if flags & GIVES_METRICS != 0 {
                start = start_of_part;
            }
            if flags & HAS_MORE == 0 {
                return Some(start);
            }
        }
    }
}

/// The list of letters that has all of Unicode's first 65536.
fn letters(table: Table) -> Option<Table> {
    const WINDOWS: u16 = 3;
    const UNICODE: u16 = 1;
    let count = usize::from(table.u16(2)?);
    let entry = (0..count).map(|i| 4 + i * 8).find(|entry| {
        table.u16(*entry) == Some(WINDOWS) && table.u16(entry + 2) == Some(UNICODE)
    })?;
    let letters = table.from(table.u32(entry + 4)?)?;
    (letters.u16(0)? == 4).then_some(letters)
}

#[derive(Clone, Copy)]
struct OutlinePoint {
    at: Point,
    /// Whether the outline goes through it. Otherwise it is the arm of a curve.
    is_on: bool,
}

/// Adds an outline that is not made of others.
fn simple_outline(table: Table, offset: Vec2, path: &mut BezPath) -> Option<()> {
    const IS_ON: u8 = 1;
    const REPEATS: u8 = 1 << 3;
    /// The bits for x. Those for y are one further.
    const IS_SHORT: u8 = 1 << 1;
    const IS_SAME_OR_POSITIVE: u8 = 1 << 4;

    let count = usize::from(table.u16(0)?);
    let ends = |contour: usize| table.u16(10 + contour * 2).map(usize::from);
    let points = ends(count.checked_sub(1)?)? + 1;
    let instructions = 10 + count * 2;
    let mut at = instructions + 2 + usize::from(table.u16(instructions)?);

    let mut flags = Vec::with_capacity(points);
    while flags.len() < points {
        let flag = table.byte(at)?;
        at += 1;
        flags.push(flag);
        if flag & REPEATS != 0 {
            let more = usize::from(table.byte(at)?);
            at += 1;
            flags.resize(flags.len() + more, flag);
        }
    }
    let mut places = |axis: u8| {
        let mut place = 0;
        let places = flags.iter().map(|flag| {
            let is_same_or_positive = flag & (IS_SAME_OR_POSITIVE << axis) != 0;
            if flag & (IS_SHORT << axis) != 0 {
                let way = i32::from(table.byte(at)?);
                at += 1;
                place += if is_same_or_positive { way } else { -way };
            } else if !is_same_or_positive {
                place += i32::from(table.i16(at)?);
                at += 2;
            }
            Some(f64::from(place))
        });
        places.collect::<Option<Vec<f64>>>()
    };
    let (x, y) = (places(0)?, places(1)?);
    let points: Vec<OutlinePoint> = flags
        .iter()
        .zip(x.into_iter().zip(y))
        .map(|(flag, (x, y))| OutlinePoint {
            at: Point::new(x, y) + offset,
            is_on: flag & IS_ON != 0,
        })
        .collect();

    let mut start = 0;
    for contour in 0..count {
        let end = ends(contour)? + 1;
        add_contour(points.get(start..end)?, path);
        start = end;
    }
    Some(())
}

/// Adds a closed outline. Between two arms it goes through the middle.
fn add_contour(points: &[OutlinePoint], path: &mut BezPath) {
    let middle = |a: Point, b: Point| a + 0.5 * (b - a);
    let (Some(first), Some(last)) = (points.first(), points.last()) else {
        return;
    };
    let (start, points) = if first.is_on {
        (first.at, &points[1..])
    } else if last.is_on {
        (last.at, &points[..points.len() - 1])
    } else {
        (middle(last.at, first.at), points)
    };
    path.move_to(start);
    let mut arm = None;
    for point in points {
        match (arm, point.is_on) {
            (None, true) => path.line_to(point.at),
            (None, false) => arm = Some(point.at),
            (Some(before), true) => {
                path.quad_to(before, point.at);
                arm = None;
            }
            (Some(before), false) => {
                path.quad_to(before, middle(before, point.at));
                arm = Some(point.at);
            }
        }
    }
    if let Some(arm) = arm {
        path.quad_to(arm, start);
    }
    path.close_path();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::path::PathEl;

    const FACES: [&[u8]; 3] = [
        include_bytes!("../fonts/DMSans-Regular.ttf"),
        include_bytes!("../fonts/DMSans-Medium.ttf"),
        include_bytes!("../fonts/DMSans-Bold.ttf"),
    ];
    const MAKER: &[u8] = include_bytes!("../fonts/MakerName-Bold.ttf");

    fn outline(font: &Font, glyph: Glyph) -> Option<Vec<PathEl>> {
        let mut path = BezPath::new();
        font.outline(glyph, &mut path)?;
        Some(path.elements().to_vec())
    }

    #[test]
    fn every_glyph_that_can_be_typed_has_an_outline() {
        for file in FACES {
            let font = Font::new(file).unwrap();
            let size = if font.has_long_places { 4 } else { 2 };
            for glyph in 0..font.places.0.len() / size - 1 {
                let glyph = Glyph(glyph as u16);
                assert!(outline(&font, glyph).is_some(), "{glyph:?}");
                assert!(font.width(glyph) < 2 * font.units_per_size, "{glyph:?}");
            }
        }
        let maker = Font::new(MAKER).unwrap();
        for letter in "ASD.303".chars() {
            assert!(!outline(&maker, maker.glyph(letter)).unwrap().is_empty());
        }
    }

    #[test]
    fn letters_have_the_glyphs_of_the_file() {
        let font = Font::new(FACES[0]).unwrap();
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
        let font = Font::new(FACES[0]).unwrap();
        let [plain, accent] = ['e', 'é'].map(|e| outline(&font, font.glyph(e)).unwrap());
        assert!(accent.len() > plain.len());
        assert!(plain.iter().all(|element| accent.contains(element)));
        assert_eq!(outline(&font, font.glyph(' ')), Some(vec![]));
    }

    #[test]
    fn a_file_that_ends_too_early_is_no_font() {
        assert!(Font::new(&[]).is_none());
        assert!(Font::new(&FACES[0][..2000]).is_none());
    }
}
