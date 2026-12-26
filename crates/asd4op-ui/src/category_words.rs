//! The words above the tiles of the sheet of presets that choose a category, the one chosen
//! underlined.

use crate::canvas::{Align, Canvas};
use crate::geometry::{Point, Rect};
use crate::preset_category::{PRESET_KINDS, PresetCategory};
use crate::presets::PresetSheet;
use crate::switch::{HEADER, HEADER_LEFT, HEADER_RIGHT};
use crate::theme::{ACCENT_LINE, Colour, LABEL, TEXT};

/// They stand in columns, because lines of words with other gaps in each look restless.
const COLUMNS: usize = 10;
const COLUMN_WIDTH: f64 = (HEADER_RIGHT - HEADER_LEFT) / COLUMNS as f64;
const TOP: f64 = 104.0;
const LINE_HEIGHT: f64 = 27.0;
/// From the top of a line to the baseline of its words.
const BASELINE: f64 = 17.0;
/// How far to the left of a word a press still counts for it.
const REACH: f64 = 9.0;

/// The words with their categories. `has_own` is whether the user has saved a preset.
fn words(has_own: bool) -> impl Iterator<Item = (&'static str, PresetCategory)> {
    let mine = has_own.then_some(("mine", PresetCategory::Mine));
    let kinds = PRESET_KINDS.map(|kind| (kind, PresetCategory::Kind(kind)));
    [("all", PresetCategory::All)]
        .into_iter()
        .chain(mine)
        .chain(kinds)
}

/// Where a word can be pressed.
fn place(index: usize) -> Rect {
    let (column, line) = ((index % COLUMNS) as f64, (index / COLUMNS) as f64);
    let left = HEADER_LEFT + column * COLUMN_WIDTH - REACH;
    let top = TOP + line * LINE_HEIGHT;
    Rect::new(left, top, left + COLUMN_WIDTH, top + LINE_HEIGHT)
}

/// The category whose word is at a point.
pub(crate) fn category_at(at: Point, sheet: &PresetSheet) -> Option<PresetCategory> {
    let mut places = words(sheet.has_own).enumerate();
    let (_, (_, category)) = places.find(|(index, _)| place(*index).contains(at))?;
    Some(category)
}

pub(crate) fn draw(canvas: &mut Canvas, sheet: &PresetSheet, accent: Colour) {
    for (index, (word, category)) in words(sheet.has_own).enumerate() {
        let place = place(index);
        let (left, baseline) = (place.x0 + REACH, place.y0 + BASELINE);
        let is_chosen = category == sheet.category;
        let colour = if is_chosen { TEXT } else { LABEL };
        canvas.text(word, (left, baseline), Align::Left, HEADER, colour);
        if is_chosen {
            let right = left + canvas.fonts().width(word, HEADER);
            canvas.horizontal(left, right, baseline + 7.0, ACCENT_LINE, accent);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::Fonts;

    #[test]
    fn every_word_fits_its_place_and_is_pressed_there() {
        let fonts = Fonts::new();
        for has_own in [false, true] {
            let sheet = PresetSheet {
                has_own,
                ..PresetSheet::default()
            };
            for (index, (word, category)) in words(has_own).enumerate() {
                let place = place(index);
                let left = place.x0 + REACH;
                let right = left + fonts.width(word, HEADER);
                assert!(right <= place.x1 - 8.0, "{word}: {right} of {place:?}");
                assert!(right <= HEADER_RIGHT, "{word}");
                for x in [left, right] {
                    for y in [place.y0 + 1.0, place.y1 - 1.0] {
                        let pressed = category_at(Point::new(x, y), &sheet);
                        assert_eq!(pressed, Some(category), "{word}");
                    }
                }
            }
            let after_the_last = place(words(has_own).count()).center();
            assert_eq!(category_at(after_the_last, &sheet), None);
        }
    }
}
