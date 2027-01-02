//! The sheet of presets: the categories to choose from, then a page of the names in one, to load a
//! preset, and above them a search. Among all presets the sound of a new asd.4op comes first.

use crate::canvas::{Align, Canvas};
use crate::faces::{BOLD, REGULAR};
use crate::geometry::{Point, Rect};
use crate::layout::display_panel;
use crate::preset_category::PresetCategory;
use crate::preset_field;
use crate::presets::{PresetSheet, SheetContent};
use crate::sheet::{Sheet, TILE_TEXT};
use crate::switch::{HEADER, HEADER_LEFT, HEADER_RIGHT};
use crate::text::{Style, shortened};
use crate::theme::{LABEL, TEXT};
use crate::view::View;

const COLUMNS: usize = 4;
const ROWS: usize = 3;
pub(crate) const PER_PAGE: usize = COLUMNS * ROWS;

/// Room for all categories at once.
const OVERVIEW_COLUMNS: usize = 5;
const OVERVIEW_ROWS: usize = 4;

const HEADER_HEIGHT: f64 = 54.0;
const BASELINE: f64 = 88.0;
const TOP: f64 = 68.0;
const BOTTOM: f64 = 98.0;

const CHEVRON: Style = Style::new(REGULAR, 20.0);
/// The title of a category, which goes back to the overview.
const BACK: Rect = Rect::new(HEADER_LEFT - 12.0, TOP, 392.0, BOTTOM);
/// From the chevron of that title to its text.
const BACK_INDENT: f64 = 16.0;

const PREVIOUS_PAGE: Rect = Rect::new(496.0, TOP, 526.0, BOTTOM);
const PAGE_NUMBER_X: f64 = 551.0;
const NEXT_PAGE: Rect = Rect::new(576.0, TOP, 606.0, BOTTOM);
const SEARCH: Rect = Rect::new(640.0, TOP, HEADER_RIGHT, BOTTOM);

/// Kept free on both sides of a name in its tile.
const TILE_MARGIN: f64 = 10.0;

/// The parts of the header that are on the screen, in two rows for a narrow one.
pub(crate) fn header_rows(view: &View) -> [Vec<Rect>; 2] {
    let mut title = vec![BACK];
    if view.presets.sheet.pages > 1 {
        title.push(Rect::new(PREVIOUS_PAGE.x0, TOP, NEXT_PAGE.x1, BOTTOM));
    }
    // With its frame.
    [title, vec![SEARCH.inflate(6.0, 1.0)]]
}

/// What the user can press.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SheetPart {
    /// In the overview.
    Category(PresetCategory),
    /// The way back there.
    Overview,
    /// The sound of a new asd.4op.
    NewSound,
    /// A preset on the page that is shown.
    Preset(usize),
    PreviousPage,
    NextPage,
    Search,
}

pub(crate) fn tiles(view: &View) -> Sheet {
    let sheet = &view.presets.sheet;
    let mut below_header = display_panel(view);
    below_header.y0 += HEADER_HEIGHT;
    let (tiles, columns, rows) = if sheet.content == SheetContent::Overview {
        let categories = PresetCategory::offered(sheet.has_own).len();
        (categories, OVERVIEW_COLUMNS, OVERVIEW_ROWS)
    } else {
        let tiles = usize::from(sheet.new_sound) + sheet.names.len();
        match tiles.min(PER_PAGE) {
            // There is room for a text instead.
            0 => (0, 1, 1),
            tiles => (tiles, COLUMNS, ROWS),
        }
    };
    Sheet::in_grid(view, below_header, tiles, columns, rows)
}

pub(crate) fn part_at(at: Point, view: &View) -> Option<SheetPart> {
    let sheet = &view.presets.sheet;
    let turns = sheet.pages > 1;
    let is_category = matches!(sheet.content, SheetContent::Category(_));
    let buttons = [
        (BACK, SheetPart::Overview, is_category),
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
    let tile = tiles(view).tile_at(at)?;
    if sheet.content == SheetContent::Overview {
        let categories = PresetCategory::offered(sheet.has_own);
        return Some(SheetPart::Category(categories[tile]));
    }
    let before = usize::from(sheet.new_sound);
    Some(
        tile.checked_sub(before)
            .map_or(SheetPart::NewSound, SheetPart::Preset),
    )
}

pub(crate) fn draw_presets(canvas: &mut Canvas, view: &View) {
    if view.presets.sheet.content == SheetContent::Overview {
        draw_overview(canvas, view);
    } else {
        draw_names(canvas, view);
    }
    draw_header(canvas, view);
}

fn draw_overview(canvas: &mut Canvas, view: &View) {
    let sheet = &view.presets.sheet;
    let categories = PresetCategory::offered(sheet.has_own);
    let names: Vec<&str> = categories.iter().map(|category| category.name()).collect();
    let current = sheet.current_category;
    let chosen = categories
        .iter()
        .position(|category| Some(*category) == current);
    // What is the user's stands out here as it does among the presets.
    draw_tiles(canvas, view, &names, chosen, |index| {
        categories[index] != PresetCategory::Mine
    });
}

fn draw_names(canvas: &mut Canvas, view: &View) {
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
    // Darker, so that the few of the user stand out among them.
    draw_tiles(canvas, view, &names, chosen, |index| {
        let is_new = sheet.new_sound && index == 0;
        !is_new && sheet.factory.iter().any(|name| name == names[index])
    });
    if names.is_empty() {
        let middle = tiles(view).grid().center();
        let at = (middle.x, middle.y + 5.0);
        canvas.text("nothing found", at, Align::Centre, HEADER, LABEL);
    }
}

fn draw_tiles(
    canvas: &mut Canvas,
    view: &View,
    names: &[&str],
    chosen: Option<usize>,
    is_darker: impl Fn(usize) -> bool,
) {
    tiles(view).draw(canvas, view, chosen, |canvas, index, tile, ink| {
        let is_chosen = Some(index) == chosen;
        let face = if is_chosen { BOLD } else { REGULAR };
        let style = Style::new(face, 14.0);
        let room = tile.width() - 2.0 * TILE_MARGIN;
        let name = shortened(canvas.fonts(), names[index], style, room);
        let ink = if is_darker(index) && !is_chosen {
            LABEL
        } else {
            ink
        };
        let at = (tile.center().x, tile.center().y + 5.0);
        canvas.text(&name, at, Align::Centre, style, ink);
    });
}

fn draw_header(canvas: &mut Canvas, view: &View) {
    let sheet: &PresetSheet = &view.presets.sheet;
    let (title, left) = if let SheetContent::Category(category) = sheet.content {
        let at = (HEADER_LEFT, BASELINE + 1.0);
        canvas.text("‹", at, Align::Left, CHEVRON, TEXT);
        (category.name(), HEADER_LEFT + BACK_INDENT)
    } else {
        ("presets", HEADER_LEFT)
    };
    let title = sheet.problem.map_or(title, |problem| problem.text());
    canvas.text(title, (left, BASELINE), Align::Left, TILE_TEXT, TEXT);

    if sheet.pages > 1 {
        for (text, area) in [("‹", PREVIOUS_PAGE), ("›", NEXT_PAGE)] {
            let at = (area.center().x, BASELINE + 1.0);
            canvas.text(text, at, Align::Centre, CHEVRON, TEXT);
        }
        let number = format!("{} / {}", sheet.page + 1, sheet.pages);
        let at = (PAGE_NUMBER_X, BASELINE);
        canvas.text(&number, at, Align::Centre, HEADER, LABEL);
    }

    let accent = view.accent.colour();
    preset_field::draw(canvas, SEARCH, &sheet.search, "search", accent);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::faces::embedded_fonts;
    use crate::layout::DISPLAY_WIDTH;
    use crate::presets::PresetProblem;

    #[test]
    fn every_text_of_the_header_fits_its_place() {
        let fonts = embedded_fonts();
        let left = HEADER_LEFT + BACK_INDENT;
        for text in PresetProblem::ALL.map(PresetProblem::text) {
            let width = fonts.width(text, TILE_TEXT);
            assert!(left + width < PREVIOUS_PAGE.x0, "{text}: {width}");
        }
        assert!(HEADER_LEFT + fonts.width("‹", CHEVRON) < left);
        for name in PresetCategory::offered(true)
            .into_iter()
            .map(PresetCategory::name)
        {
            let width = fonts.width(name, TILE_TEXT);
            assert!(left + width < BACK.x1, "all of {name} can be pressed");
        }
        let widest = fonts.width("88 / 88", HEADER);
        assert!(widest < NEXT_PAGE.x0 - PREVIOUS_PAGE.x1 + 6.0, "{widest}");
    }

    #[test]
    fn every_category_has_a_tile_that_its_name_fits() {
        let fonts = embedded_fonts();
        let categories = PresetCategory::offered(true);
        assert_eq!(categories.len(), OVERVIEW_COLUMNS * OVERVIEW_ROWS);
        let room = DISPLAY_WIDTH / OVERVIEW_COLUMNS as f64 - 2.0 * TILE_MARGIN;
        for name in categories.into_iter().map(PresetCategory::name) {
            let width = fonts.width(name, Style::new(BOLD, 14.0));
            assert!(width < room, "{name}: {width} of {room}");
        }
    }
}
