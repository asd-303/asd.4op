//! The sheet of presets: a page of their names to load one, before them the sound of a new asd.4op,
//! and above them a search and the categories.

use crate::canvas::{Align, Canvas};
use crate::category_words;
use crate::geometry::{Point, Rect};
use crate::layout::display_panel;
use crate::preset_category::PresetCategory;
use crate::preset_field;
use crate::presets::PresetSheet;
use crate::sheet::{Sheet, TILE_TEXT};
use crate::switch::{HEADER, HEADER_LEFT, HEADER_RIGHT};
use crate::text::{Face, Style, shortened};
use crate::theme::{LABEL, TEXT};
use crate::view::View;

const COLUMNS: usize = 4;
const ROWS: usize = 3;
pub(crate) const PER_PAGE: usize = COLUMNS * ROWS;

/// With the two lines of categories.
const HEADER_HEIGHT: f64 = 106.0;
const BASELINE: f64 = 88.0;
const TOP: f64 = 68.0;
const BOTTOM: f64 = 98.0;

const PREVIOUS_PAGE: Rect = Rect::new(496.0, TOP, 526.0, BOTTOM);
const PAGE_NUMBER_X: f64 = 551.0;
const NEXT_PAGE: Rect = Rect::new(576.0, TOP, 606.0, BOTTOM);
const SEARCH: Rect = Rect::new(640.0, TOP, HEADER_RIGHT, BOTTOM);

/// Kept free on both sides of a name in its tile.
const TILE_MARGIN: f64 = 10.0;

/// What the user can press.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SheetPart {
    /// The sound of a new asd.4op.
    NewSound,
    /// A preset on the page that is shown.
    Preset(usize),
    PreviousPage,
    NextPage,
    Search,
    Category(PresetCategory),
}

fn tiles(view: &View) -> Sheet {
    let sheet = &view.presets.sheet;
    let tiles = (usize::from(sheet.new_sound) + sheet.names.len()).min(PER_PAGE);
    let mut below_header = display_panel(view);
    below_header.y0 += HEADER_HEIGHT;
    // Without any there is room for a text instead.
    let (columns, rows) = if tiles == 0 { (1, 1) } else { (COLUMNS, ROWS) };
    Sheet::in_grid(view, below_header, tiles, columns, rows)
}

pub(crate) fn part_at(at: Point, view: &View) -> Option<SheetPart> {
    let turns = view.presets.sheet.pages > 1;
    let buttons = [
        (PREVIOUS_PAGE, SheetPart::PreviousPage, turns),
        (NEXT_PAGE, SheetPart::NextPage, turns),
        (SEARCH, SheetPart::Search, true),
    ];
    let button = buttons
        .into_iter()
        .find(|(area, _, shown)| *shown && area.contains(at));
    if let Some((_, part, _)) = button {
        return Some(part);
    }
    if let Some(category) = category_words::category_at(at, &view.presets.sheet) {
        return Some(SheetPart::Category(category));
    }
    let tile = tiles(view).tile_at(at)?;
    let before = usize::from(view.presets.sheet.new_sound);
    Some(
        tile.checked_sub(before)
            .map_or(SheetPart::NewSound, SheetPart::Preset),
    )
}

pub(crate) fn draw_presets(canvas: &mut Canvas, view: &View) {
    let sheet = &view.presets.sheet;
    let new_sound = sheet.new_sound.then_some("new sound");
    let names = new_sound
        .into_iter()
        .chain(sheet.names.iter().map(String::as_str));
    let names: Vec<&str> = names.collect();
    let current = view.presets.current.as_ref();
    let place = sheet.names.iter().position(|name| Some(name) == current);
    let new_is_chosen = sheet.new_sound && view.presets.is_new_sound();
    let chosen = place
        .map(|place| usize::from(sheet.new_sound) + place)
        .or(new_is_chosen.then_some(0));
    let tiles = tiles(view);
    tiles.draw(canvas, view, chosen, |canvas, index, tile, ink| {
        let face = if Some(index) == chosen {
            Face::Bold
        } else {
            Face::Regular
        };
        let style = Style::new(face, 14.0);
        let room = tile.width() - 2.0 * TILE_MARGIN;
        let name = shortened(canvas.fonts(), names[index], style, room);
        // Darker, so that the few of the user stand out among them.
        let is_new = sheet.new_sound && index == 0;
        let is_factory = !is_new && sheet.factory.iter().any(|name| name == names[index]);
        let ink = if is_factory && Some(index) != chosen {
            LABEL
        } else {
            ink
        };
        let at = (tile.center().x, tile.center().y + 5.0);
        canvas.text(&name, at, Align::Centre, style, ink);
    });
    if names.is_empty() {
        let middle = tiles.grid().center();
        let at = (middle.x, middle.y + 5.0);
        canvas.text("nothing found", at, Align::Centre, HEADER, LABEL);
    }
    draw_header(canvas, view, sheet);
}

fn draw_header(canvas: &mut Canvas, view: &View, sheet: &PresetSheet) {
    let title = sheet.problem.map_or("presets", |problem| problem.text());
    canvas.text(title, (HEADER_LEFT, BASELINE), Align::Left, TILE_TEXT, TEXT);

    if sheet.pages > 1 {
        let chevron = Style::new(Face::Regular, 20.0);
        for (text, area) in [("‹", PREVIOUS_PAGE), ("›", NEXT_PAGE)] {
            let at = (area.center().x, BASELINE + 1.0);
            canvas.text(text, at, Align::Centre, chevron, TEXT);
        }
        let number = format!("{} / {}", sheet.page + 1, sheet.pages);
        let at = (PAGE_NUMBER_X, BASELINE);
        canvas.text(&number, at, Align::Centre, HEADER, LABEL);
    }

    let accent = view.accent.colour();
    preset_field::draw(canvas, SEARCH, &sheet.search, "search", accent);
    category_words::draw(canvas, sheet, accent);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::presets::PresetProblem;
    use crate::text::Fonts;

    #[test]
    fn every_text_of_the_header_fits_its_place() {
        let fonts = Fonts::new();
        for text in PresetProblem::ALL.map(PresetProblem::text) {
            let width = fonts.width(text, TILE_TEXT);
            assert!(
                HEADER_LEFT + width < PREVIOUS_PAGE.x0 - 8.0,
                "{text}: {width}"
            );
        }
        let widest = fonts.width("88 / 88", HEADER);
        assert!(widest < NEXT_PAGE.x0 - PREVIOUS_PAGE.x1 + 6.0, "{widest}");
    }
}
