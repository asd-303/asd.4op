//! The top strip with the logo, the colours, the preset and the maker's name, and the section
//! names.

use crate::canvas::{Align, Canvas};
use crate::faces::{BOLD, MAKER, MEDIUM, REGULAR};
use crate::geometry::{Circle, Point, Rect, Size, Vec2};
use crate::layout::{Part, RIGHT, area};
use crate::page::Page;
use crate::text::{Fonts, Style, shortened};
use crate::theme::{ACCENT_LINE, Accent, BACKGROUND, Colour, LABEL, LINE, TEXT};
use crate::version_line;
use crate::view::{Display, View};

/// asd.4op's mark: four stones, each resting inside the one before, more solid as they get
/// smaller.
fn draw_stones(canvas: &mut Canvas, origin: Point, size: f64, colour: Colour) {
    // Distance of the middle from the top, radius, and opacity, for a mark of size 64.
    const STONES: [(f64, f64, f32); 4] = [
        (32.0, 30.0, 0.28),
        (39.0, 23.0, 0.38),
        (46.0, 16.0, 0.55),
        (53.0, 9.0, 1.0),
    ];
    let unit = size / 64.0;
    for (y, radius, opacity) in STONES {
        let centre = origin + Vec2::new(32.0, y) * unit;
        canvas.fill(
            Circle::new(centre, radius * unit),
            colour.with_alpha(opacity),
        );
    }
}

const LOGO_ORIGIN: Point = Point::new(24.0, 14.0);
const LOGO_SIZE: f64 = 30.0;

/// The logo with the name beside it.
pub(crate) const LOGO: Rect = Rect::new(20.0, 10.0, 156.0, 48.0);
/// The choice of colours that takes the logo's place, with the room between the colours.
pub(crate) const COLOURS: Rect = Rect::new(20.0, 10.0, 230.0, 72.0);

const COLOURS_PER_ROW: usize = 5;
const COLOUR_SIZE: f64 = 24.0;

fn colour_origin(index: usize) -> Point {
    let column = (index % COLOURS_PER_ROW) as f64;
    let row = (index / COLOURS_PER_ROW) as f64;
    Point::new(26.0 + 44.0 * column, 12.0 + 30.0 * row)
}

/// The colour at a point of the open choice, or the one it is next to.
pub(crate) fn colour_at(at: Point) -> Option<Accent> {
    const REACH: f64 = 3.0;
    let size = Size::new(COLOUR_SIZE, COLOUR_SIZE);
    let area = |i| Rect::from_origin_size(colour_origin(i), size).inflate(REACH, REACH);
    let index = (0..Accent::ALL.len()).find(|i| area(*i).contains(at))?;
    Some(Accent::ALL[index])
}

const PREVIOUS_PRESET: Rect = Rect::new(284.0, 14.0, 314.0, 48.0);
/// As wide for every name, so that the arrows stay under the pointer.
const PRESET_NAME: Rect = Rect::new(314.0, 14.0, 474.0, 48.0);
const NEXT_PRESET: Rect = Rect::new(474.0, 14.0, 504.0, 48.0);
/// The three of them.
pub(crate) const PRESET_ROW: Rect = Rect::new(
    PREVIOUS_PRESET.x0,
    PREVIOUS_PRESET.y0,
    NEXT_PRESET.x1,
    NEXT_PRESET.y1,
);
const SAVE_LEFT: f64 = 518.0;
/// Far enough from "save" that no one presses the one for the other.
const WAY_BACK_LEFT: f64 = 580.0;
/// The way back to the sound that a preset has replaced.
const WAY_BACK: &str = "back to my changes";
const PRESET_BASELINE: f64 = 34.0;
const PRESET: Style = Style::new(REGULAR, 14.0);

/// A small keyboard, which shows and hides the one along the bottom.
const KEYBOARD_SIGN: Rect = Rect::new(811.0, 22.0, 835.0, 38.0);
/// Where a press on it counts.
pub(crate) const KEYBOARD_BUTTON: Rect = Rect::new(801.0, 14.0, 845.0, 48.0);

fn draw_keyboard_sign(canvas: &mut Canvas, colour: Colour) {
    canvas.fill_rect(KEYBOARD_SIGN, colour);
    let Rect { x0, y0, y1, .. } = KEYBOARD_SIGN;
    for between in [x0 + 8.0, x0 + 16.0] {
        canvas.vertical(between, y0, y1, 1.0, BACKGROUND);
        canvas.vertical(between, y0, y0 + 9.0, 4.0, BACKGROUND);
    }
}

/// What the user can press to get at the presets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PresetButton {
    Previous,
    /// The preset's name, which opens and closes the sheet.
    Name,
    Next,
    /// Opens the panel to save.
    Save,
    /// Goes back to the changes that a preset has replaced.
    Back,
}

/// What the strip shows of the presets.
pub(crate) fn shown_of_presets(view: &View) -> impl PartialEq {
    let presets = &view.presets;
    (
        presets.current.clone(),
        presets.can_save,
        presets.changed,
        presets.way_back,
    )
}

/// Where the strip has one of its words, from its left end.
fn word_area(word: &str, left: f64, fonts: &Fonts) -> Rect {
    let right = left + fonts.width(word, PRESET);
    Rect::new(left, PRESET_NAME.y0, right, PRESET_NAME.y1)
}

pub(crate) fn preset_button_at(at: Point, view: &View, fonts: &Fonts) -> Option<PresetButton> {
    let is_on = |word, left| {
        let area = word_area(word, left, fonts).inflate(SECTION_REACH, 0.0);
        area.contains(at)
    };
    if PREVIOUS_PRESET.contains(at) {
        Some(PresetButton::Previous)
    } else if PRESET_NAME.contains(at) {
        Some(PresetButton::Name)
    } else if NEXT_PRESET.contains(at) {
        Some(PresetButton::Next)
    } else if view.presets.can_save && is_on("save", SAVE_LEFT) {
        Some(PresetButton::Save)
    } else if view.presets.way_back && is_on(WAY_BACK, WAY_BACK_LEFT) {
        Some(PresetButton::Back)
    } else {
        None
    }
}

fn draw_preset(canvas: &mut Canvas, view: &View) {
    let accent = view.accent.colour();
    let chevron = Style::new(REGULAR, 20.0);
    for (text, area) in [("‹", PREVIOUS_PRESET), ("›", NEXT_PRESET)] {
        let at = (area.center().x, PRESET_BASELINE + 1.0);
        canvas.text(text, at, Align::Centre, chevron, TEXT);
    }
    let current = view.presets.current.as_deref();
    let colour = match current {
        _ if view.display == Display::Presets => accent,
        Some(_) => TEXT,
        None => LABEL,
    };
    let room = PRESET_NAME.width() - 8.0;
    let name = shortened(canvas.fonts(), current.unwrap_or("no preset"), PRESET, room);
    let at = (PRESET_NAME.center().x, PRESET_BASELINE);
    canvas.text(&name, at, Align::Centre, PRESET, colour);

    if view.presets.can_save {
        let area = word_area("save", SAVE_LEFT, canvas.fonts());
        let colour = match view.presets.saving {
            Some(_) => accent,
            None if view.presets.changed => TEXT,
            None => LABEL,
        };
        let at = (area.x0, PRESET_BASELINE);
        canvas.text("save", at, Align::Left, PRESET, colour);
        if view.presets.changed {
            let y = area.y1 - ACCENT_LINE / 2.0;
            canvas.horizontal(area.x0, area.x1, y, ACCENT_LINE, accent);
        }
    }
    if view.presets.way_back {
        let at = (WAY_BACK_LEFT, PRESET_BASELINE);
        canvas.text(WAY_BACK, at, Align::Left, PRESET, TEXT);
    }
}

pub(crate) fn draw_strip(canvas: &mut Canvas, view: &View) {
    if view.colours_open {
        version_line::draw(canvas, view);
        for (i, accent) in Accent::ALL.into_iter().enumerate() {
            let origin = colour_origin(i);
            draw_stones(canvas, origin, COLOUR_SIZE, accent.colour());
            if accent == view.accent {
                let below = origin + Vec2::new(3.0, COLOUR_SIZE + 2.0);
                let mark = Rect::from_origin_size(below, Size::new(COLOUR_SIZE - 6.0, 2.0));
                canvas.fill_rect(mark, TEXT);
            }
        }
    } else {
        draw_stones(canvas, LOGO_ORIGIN, LOGO_SIZE, view.accent.colour());
        let name = Style::new(MEDIUM, 22.0);
        canvas.text("asd.4op", (64.0, 36.0), Align::Left, name, TEXT);
    }
    draw_preset(canvas, view);
    let shown = view.keyboard.is_some();
    let colour = if shown { view.accent.colour() } else { LABEL };
    draw_keyboard_sign(canvas, colour);
    let maker = Style::new(MAKER, 17.0);
    let accent = view.accent.colour();
    canvas.text("ASD.303", (RIGHT, 34.0), Align::Right, maker, accent);
}

pub(crate) fn section_style(lit: bool) -> Style {
    let face = if lit { BOLD } else { REGULAR };
    Style::new(face, 14.0)
}

/// The left end and the width of each name in a row, spread from one end to the other. A name
/// alone stands on the left.
fn spread(names: &[&str], row: Rect, fonts: &Fonts) -> Vec<(f64, f64)> {
    // As wide as when it is lit, so that no name moves when another page is shown.
    let widths = names
        .iter()
        .map(|name| fonts.width(name, section_style(true)));
    let widths: Vec<f64> = widths.collect();
    let free = row.width() - widths.iter().sum::<f64>();
    let gap = free / names.len().saturating_sub(1).max(1) as f64;
    let mut left = row.x0;
    let places = widths.into_iter().map(|width| {
        let place = (left, width);
        left += width + gap;
        place
    });
    places.collect()
}

fn page_places(row: Rect, fonts: &Fonts) -> Vec<(Page, f64, f64)> {
    let names: Vec<&str> = Page::ALL.iter().map(|page| page.content().name).collect();
    let places = spread(&names, row, fonts);
    let pages = Page::ALL.iter().copied().zip(places);
    pages
        .map(|(page, (left, width))| (page, left, width))
        .collect()
}

/// How far around a page's name a click still counts.
const SECTION_REACH: f64 = 8.0;

/// The page whose name is at a point.
pub(crate) fn page_at(at: Point, view: &View, fonts: &Fonts) -> Option<Page> {
    let row = area(Part::Sections, view)?;
    let places = page_places(row, fonts);
    // Never into the reach of the name beside it.
    let gap = match &places[..] {
        [(_, left, width), (_, next, _), ..] => next - (left + width),
        _ => f64::INFINITY,
    };
    let reach = SECTION_REACH.min(gap / 2.0);
    let mut places = places.into_iter();
    let (page, ..) = places.find(|(_, left, width)| {
        let (left, right) = (left - reach, left + width + reach);
        Rect::new(left, row.y0, right, row.y1).contains(at)
    })?;
    Some(page)
}

pub(crate) fn draw_sections(canvas: &mut Canvas, view: &View) {
    let Some(row) = area(Part::Sections, view) else {
        return;
    };
    canvas.horizontal(row.x0, row.x1, row.y1 - 0.5, 1.0, LINE);
    for (page, left, width) in page_places(row, canvas.fonts()) {
        let lit = view.display == Display::Page(page);
        let colour = if lit { TEXT } else { LABEL };
        let name = page.content().name;
        canvas.text(name, (left, 525.5), Align::Left, section_style(lit), colour);
        if lit {
            let y = row.y1 - ACCENT_LINE / 2.0;
            canvas.horizontal(left, left + width, y, ACCENT_LINE, view.accent.colour());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::faces::embedded_fonts;
    use crate::layout::GRAPH_PANEL;

    #[test]
    fn the_words_beside_the_preset_stand_apart() {
        let fonts = embedded_fonts();
        let save = word_area("save", SAVE_LEFT, &fonts);
        let back = word_area(WAY_BACK, WAY_BACK_LEFT, &fonts);
        assert!(NEXT_PRESET.x1 <= save.x0 - SECTION_REACH);
        assert!(save.x1 + 2.0 * SECTION_REACH < back.x0);
        let maker = Style::new(MAKER, 17.0);
        let maker = RIGHT - fonts.width("ASD.303", maker);
        assert!(back.x1 + SECTION_REACH < KEYBOARD_BUTTON.x0);
        assert!(KEYBOARD_BUTTON.x1 < maker);
    }

    #[test]
    fn five_names_fill_the_row_and_can_be_told_apart() {
        let names = ["filter", "lfo", "pitch", "matrix", "main"];
        let places = spread(&names, GRAPH_PANEL, &embedded_fonts());
        assert_eq!(places[0].0, GRAPH_PANEL.x0);
        let (left, width) = places[4];
        assert!((left + width - GRAPH_PANEL.x1).abs() < 1e-9);
        for pair in places.windows(2) {
            let gap = pair[1].0 - (pair[0].0 + pair[0].1);
            assert!(gap >= 2.0 * SECTION_REACH, "{gap}");
        }
    }
}
