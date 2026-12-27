//! The screen for a phone that is held upright: pieces of the same screen, one below the other, each as
//! large as a thumb needs it. What a piece shows and what a touch on it does is that of the whole screen,
//! at another place and scale.
//!
//! From the top: the preset with the octave of the keys, the names of the pages, one part of the sound,
//! and the keys. The part is what the large panel shows with its knobs below it, or the graph of the
//! operators, or a sheet to choose from.

use crate::canvas::{Align, Canvas};
use crate::controls::CLICK_REACH;
use crate::envelope::owner_shown;
use crate::geometry::{Point, Rect, Size};
use crate::graph;
use crate::input::Input;
use crate::layout::{GRAPH_PANEL, Part, area, display_panel};
use crate::page::{Page, filter, step_bars};
use crate::preset_sheet;
use crate::ratio;
use crate::screen_keyboard::{OCTAVE, UPRIGHT_KEYS};
use crate::strip::{PRESET_ROW, section_style};
use crate::target_sheet;
use crate::theme::{ACCENT_LINE, LABEL, TEXT};
use crate::view::{Display, Knob, View};
use crate::wave;
use asd4op_engine::LfoWave;

/// The size of the whole, in the pixels of a page on a common phone.
pub const UPRIGHT_WIDTH: f64 = 390.0;
pub const UPRIGHT_HEIGHT: f64 = 700.0;

const PRESET_SCALE: f64 = 1.25;
const NAMES_TOP: f64 = 52.0;
const NAMES_SCALE: f64 = 1.17;
const BODY_TOP: f64 = 100.0;
const KEYS_SCALE: f64 = UPRIGHT_WIDTH / UPRIGHT_KEYS.width();
const KEYS_TOP: f64 = UPRIGHT_HEIGHT - UPRIGHT_KEYS.height() * KEYS_SCALE;
const BODY_BOTTOM: f64 = KEYS_TOP - 6.0;

/// The names of the pages, with the lines under them.
const NAMES: Rect = Rect::new(20.0, 504.0, 268.0, 542.0);
const NAMES_LEFT: f64 = UPRIGHT_WIDTH - (NAMES.x1 - NAMES.x0) * NAMES_SCALE - 6.0;
/// The name beside them, which shows the graph.
const OPERATORS: &str = "operators";
const OPERATORS_BUTTON: Rect = Rect::new(0.0, NAMES_TOP, NAMES_LEFT, BODY_TOP);
const OPERATORS_LEFT: f64 = 12.0;

/// The large panel's header and the line of text that some pages have at its bottom, with some room.
const HEADER_Y: (f64, f64) = (64.0, 95.0);
const LOWEST_Y: (f64, f64) = (276.0, 307.0);
/// Text is not made larger than this.
const LARGEST: f64 = 1.15;
/// Between two tiles of a sheet.
const GAP: f64 = 2.0;

/// A part of the screen at its place in the upright one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Piece {
    /// On the screen, in its logical pixels.
    pub(crate) from: Rect,
    /// Where its top left corner is.
    to: Point,
    pub(crate) scale: f64,
}

impl Piece {
    /// The whole screen, as it is.
    pub const WHOLE: Self = Self {
        from: Rect::new(
            0.0,
            0.0,
            crate::WIDTH,
            crate::HEIGHT + crate::KEYBOARD_HEIGHT,
        ),
        to: Point::ORIGIN,
        scale: 1.0,
    };

    /// As large as fits into `room`, but not beyond `largest`, and in its middle.
    fn within(from: Rect, room: Rect, largest: f64) -> Self {
        let scale = (room.width() / from.width())
            .min(room.height() / from.height())
            .min(largest);
        let size = Size::new(from.width() * scale, from.height() * scale);
        let to = Rect::from_center_size(room.center(), size).origin();
        Self { from, to, scale }
    }

    /// Where it is on the upright screen.
    pub(crate) fn area(&self) -> Rect {
        let Self { from, to, scale } = *self;
        Rect::from_origin_size(to, Size::new(from.width() * scale, from.height() * scale))
    }

    /// The point of the screen that a point of the upright one shows, also beyond the piece's edges: a
    /// finger that holds something may go there.
    pub fn place(&self, at: Point) -> Point {
        let way = at - self.to;
        self.from.origin() + way * (1.0 / self.scale)
    }
}

/// What the upright screen consists of.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Arrangement {
    /// The part of it that has the panel's colour.
    pub(crate) panel: Rect,
    pub(crate) pieces: Vec<Piece>,
}

/// Whether the screen shows an operator, and neither a page nor a sheet.
fn is_about_operators(view: &View) -> bool {
    view.targets.is_none() && matches!(view.display, Display::Envelope | Display::Wave)
}

fn shows_random_levels(view: &View) -> bool {
    let is_random = matches!(view.patch.lfo.wave(), LfoWave::Random(_));
    view.display == Display::Page(Page::Lfo) && is_random
}

/// The state of the upright screen that the whole one does not have.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Upright {
    /// The graph takes the place of what the large panel shows, but not of a sheet there.
    shows_graph: bool,
    /// Where an operator of the graph was pressed, until it is let go of or the pointer moves it.
    pressed: Option<Point>,
}

impl Upright {
    /// Whether the name that shows the graph is at a point of the upright screen.
    pub fn is_on_operators(at: Point) -> bool {
        OPERATORS_BUTTON.contains(at)
    }

    /// Shows the graph, or if it is there goes back from it to the operator that is selected.
    pub fn press_operators(&mut self, view: &View) {
        self.shows_graph = !(self.shows_graph && is_about_operators(view));
    }

    /// Goes from the graph to what the user chooses there or with the names of the pages. For every input
    /// on the screen, before the controls get it.
    pub fn follow(&mut self, input: &Input, view: &View) {
        match input {
            Input::Press { at, .. } => {
                let is_operator = self.shows_graph && graph::operator_at(*at, view).is_some();
                self.pressed = is_operator.then_some(*at);
                self.shows_graph &= !NAMES.contains(*at);
            }
            Input::Move { at, .. } => {
                self.pressed = self.pressed.filter(|from| from.distance(*at) < CLICK_REACH);
            }
            Input::Release { .. } => self.shows_graph &= self.pressed.take().is_none(),
            _ => {}
        }
    }

    /// Whether everything has the same place for both views.
    pub fn has_same_places(self, before: &View, after: &View) -> bool {
        self.arrangement(before) == self.arrangement(after)
    }

    /// The piece at a point of the upright screen.
    pub fn piece_at(self, at: Point, view: &View) -> Option<Piece> {
        let pieces = self.arrangement(view).pieces;
        pieces.into_iter().find(|piece| piece.area().contains(at))
    }

    pub(crate) fn arrangement(self, view: &View) -> Arrangement {
        let names = Point::new(NAMES_LEFT, NAMES_TOP);
        let mut pieces = vec![
            Piece {
                from: PRESET_ROW,
                to: Point::new(0.0, 4.0),
                scale: PRESET_SCALE,
            },
            Piece::within(
                OCTAVE,
                Rect::new(PRESET_ROW.width() * PRESET_SCALE, 0.0, 386.0, NAMES_TOP),
                LARGEST,
            ),
            Piece {
                from: NAMES,
                to: names,
                scale: NAMES_SCALE,
            },
            Piece {
                from: UPRIGHT_KEYS,
                to: Point::new(0.0, KEYS_TOP),
                scale: KEYS_SCALE,
            },
        ];
        let mut body = Body::new(&mut pieces);
        let whole = Rect::new(0.0, BODY_TOP, UPRIGHT_WIDTH, BODY_BOTTOM);
        let down_to = |bottom| Rect::new(0.0, BODY_TOP, UPRIGHT_WIDTH, bottom);
        let panel = if view.targets.is_some() {
            body.tiles(target_sheet::sheet(view).tiles(), 3);
            down_to(BODY_TOP)
        } else if view.display == Display::Presets {
            for row in preset_sheet::header_rows(view) {
                // The search is as wide as the screen.
                body.row(&row, 1.35);
            }
            let sheet = preset_sheet::tiles(view);
            if sheet.tiles().next().is_some() {
                let bottom = body.top;
                body.tiles(sheet.tiles(), if sheet.columns() > 4 { 3 } else { 2 });
                down_to(bottom)
            } else {
                // The text that says so.
                let text = Rect::from_center_size(sheet.grid().center(), Size::new(300.0, 60.0));
                body.row(&[text], 1.3);
                whole
            }
        } else if view.display == Display::Algorithms {
            body.tiles(graph::sheet(view).tiles(), 3);
            down_to(BODY_TOP)
        } else if self.shows_graph {
            let graph = Piece::within(GRAPH_PANEL, whole.inflate(0.0, -4.0), LARGEST);
            body.pieces.push(graph);
            graph.area()
        } else {
            down_to(body.panel_and_knobs(view))
        };
        Arrangement { panel, pieces }
    }

    /// Draws what is no piece of the screen, in the logical pixels of the upright one.
    pub(crate) fn draw_operators(self, canvas: &mut Canvas, view: &View) {
        let lit = is_about_operators(view);
        let mut style = section_style(lit);
        style.size *= NAMES_SCALE as f32;
        // On the line of the names beside it.
        let baseline = NAMES_TOP + (525.5 - NAMES.y0) * NAMES_SCALE;
        let colour = if lit { TEXT } else { LABEL };
        canvas.text(
            OPERATORS,
            (OPERATORS_LEFT, baseline),
            Align::Left,
            style,
            colour,
        );
        if lit {
            let width = canvas.fonts().width(OPERATORS, style);
            let thickness = ACCENT_LINE * NAMES_SCALE;
            let y = NAMES_TOP + NAMES.height() * NAMES_SCALE - thickness / 2.0;
            let right = OPERATORS_LEFT + width;
            canvas.horizontal(OPERATORS_LEFT, right, y, thickness, view.accent.colour());
        }
    }
}

/// Fills the room between the names and the keys from the top.
struct Body<'a> {
    pieces: &'a mut Vec<Piece>,
    top: f64,
}

impl<'a> Body<'a> {
    fn new(pieces: &'a mut Vec<Piece>) -> Self {
        Self {
            pieces,
            top: BODY_TOP,
        }
    }

    /// Parts of the screen side by side over the whole width, all at the same scale, which is not beyond
    /// `largest`.
    fn row(&mut self, parts: &[Rect], largest: f64) {
        let width: f64 = parts.iter().map(Rect::width).sum();
        let scale = (UPRIGHT_WIDTH / width).min(largest);
        // What is left over goes between them.
        let free = UPRIGHT_WIDTH - width * scale;
        let gap = free / parts.len().saturating_sub(1).max(1) as f64;
        let height = parts.iter().map(Rect::height).fold(0.0, f64::max);
        let mut left = 0.0;
        for part in parts {
            self.pieces.push(Piece {
                from: *part,
                to: Point::new(left, self.top),
                scale,
            });
            left += part.width() * scale + gap;
        }
        self.top += height * scale;
    }

    /// The tiles of a sheet in so many columns down to the keys.
    fn tiles(&mut self, tiles: impl Iterator<Item = Rect>, columns: usize) {
        // Without the lines between them.
        let tiles: Vec<Rect> = tiles.map(|tile| tile.inflate(-1.0, -1.0)).collect();
        let rows = tiles.len().div_ceil(columns).max(1);
        let width = (UPRIGHT_WIDTH + GAP) / columns as f64;
        let room = BODY_BOTTOM - self.top;
        for (index, tile) in tiles.into_iter().enumerate() {
            let scale = (width - GAP) / tile.width();
            let height = (room / rows as f64).min(tile.height() * scale + GAP);
            // Of a tile that is too high, the middle, where its name is.
            let shown = Size::new(tile.width(), (height - GAP) / scale);
            let (column, row) = (index % columns, index / columns);
            self.pieces.push(Piece {
                from: Rect::from_center_size(tile.center(), shown),
                to: Point::new(width * column as f64, self.top + GAP + height * row as f64),
                scale,
            });
        }
    }

    /// What the large panel shows, with the knobs below it. Returns where the panel ends.
    fn panel_and_knobs(&mut self, view: &View) -> f64 {
        if view.display == Display::Page(Page::Matrix) {
            self.matrix(view);
            return BODY_BOTTOM;
        }
        // The titles of the pages are left out: the names above say it.
        let header: &[(f64, f64)] = match view.display {
            Display::Envelope => &[(294.0, 480.0), (738.0, 924.0)],
            Display::Wave => &[(294.0, 464.0), (722.0, 922.0)],
            Display::Page(Page::Filter) => &[(filter::switches_left(view), 924.0)],
            Display::Page(Page::Lfo) => &[(573.0, 924.0)],
            Display::Page(Page::Main) => &[(618.0, 926.0)],
            Display::Page(Page::Global) => &[(362.0, 446.0), (678.0, 926.0)],
            Display::Page(_) => &[(294.0, 354.0), (870.0, 926.0)],
            Display::Algorithms | Display::Presets => &[],
        };
        let at = |(x0, x1), (y0, y1)| Rect::new(x0, y0, x1, y1);
        let header: Vec<Rect> = header.iter().map(|x| at(*x, HEADER_Y)).collect();
        self.row(&header, LARGEST);

        // Some have a line of text at the bottom.
        let lowest: Vec<Rect> = if owner_shown(view).is_some() {
            vec![at((294.0, 618.0), LOWEST_Y)]
        } else if view.display == Display::Page(Page::Filter) {
            vec![at((294.0, filter::SLOPES_RIGHT), LOWEST_Y)]
        } else if view.display == Display::Page(Page::Global) {
            // The fixed start, on the side of the knobs that it belongs to.
            vec![at((588.0, 926.0), LOWEST_Y)]
        } else if wave::bars(view).is_some() {
            // Beside it the level of a bar, for which the header has no room.
            vec![
                at((294.0, 512.0), (280.0, 310.0)),
                at((462.0, 634.0), HEADER_Y),
            ]
        } else if step_bars(view).is_some() {
            vec![at((294.0, 480.0), LOWEST_Y), at((800.0, 926.0), LOWEST_Y)]
        } else if shows_random_levels(view) {
            vec![at((294.0, 480.0), LOWEST_Y), at((760.0, 926.0), LOWEST_Y)]
        } else {
            Vec::new()
        };
        let panel = display_panel(view);
        let bottom = lowest.first().map_or(panel.y1 - 4.0, |text| text.y0);
        let plot = Rect::new(panel.x0 + 4.0, HEADER_Y.1, panel.x1 - 2.0, bottom);
        self.row(&[plot], LARGEST);
        if !lowest.is_empty() {
            self.row(&lowest, LARGEST);
        }
        // The slider of a loop's length, which only some ways to loop have.
        if owner_shown(view).is_some() && !view.sliders().is_empty() {
            self.row(&[at((632.0, 926.0), LOWEST_Y)], LARGEST);
        }
        // The curves of the saturation, for which the row of the slopes has no room.
        if view.display == Display::Page(Page::Filter)
            && let Some(left) = filter::curves_left(view)
        {
            self.row(&[at((left, 926.0), LOWEST_Y)], LARGEST);
        }
        let panel_bottom = self.top + 4.0;
        self.top += 8.0;
        self.knobs(view);
        panel_bottom
    }

    /// The knobs in rows of three or four.
    fn knobs(&mut self, view: &View) {
        // The middle of a cell, which has more room on the screen than its knob needs.
        let narrow = |cell: Rect| {
            let size = Size::new(cell.width().min(104.0), cell.height());
            Rect::from_center_size(cell.center(), size)
        };
        let knob_area = |knob: Knob| area(Part::Knob(knob), view);
        // Each with how many columns it takes, row by row.
        let mut rows: Vec<Vec<(Rect, usize)>> = Vec::new();
        let [upper, lower] = view.knob_rows();
        for (mover, knob) in view.target_fields().iter().zip(upper) {
            let field = area(Part::Target(*mover), view).map(|field| (field, 2));
            let amount = knob_area(*knob).map(|cell| (narrow(cell), 1));
            rows.push(field.into_iter().chain(amount).collect());
        }
        let mut cells: Vec<(Rect, usize)> = Vec::new();
        let others = if rows.is_empty() { upper } else { &[] };
        for knob in others.iter().chain(lower) {
            let Some(cell) = knob_area(*knob) else {
                continue;
            };
            match (knob, cells.last_mut()) {
                // The ratio is between these two, half in the one and half in the other.
                (Knob::Fine, Some((coarse, columns))) if ratio::area(view).is_some() => {
                    *coarse = Rect::new(coarse.x0, coarse.y0, cell.x1, cell.y1);
                    *columns = 2;
                }
                // Its two names are wider than any knob.
                (Knob::Fm, _) => cells.push((cell, 1)),
                _ => cells.push((narrow(cell), 1)),
            }
        }
        let taken: usize = cells.iter().map(|(_, wide)| wide).sum();
        let columns = if taken <= 6 { 3 } else { 4 };
        let mut left = 0;
        for (cell, wide) in cells {
            if left < wide {
                rows.push(Vec::new());
                left = columns;
            }
            left -= wide;
            if let Some(row) = rows.last_mut() {
                row.push((cell, wide));
            }
        }

        let height = (BODY_BOTTOM - self.top) / rows.len().max(1) as f64;
        let size = Size::new(UPRIGHT_WIDTH / columns as f64, height.min(124.0));
        // One scale for all of them.
        let scale = rows.iter().flatten().fold(1.2, |scale: f64, (cell, wide)| {
            let room = size.width * *wide as f64;
            scale
                .min(room / cell.width())
                .min(size.height / cell.height())
        });
        for (row, cells) in rows.into_iter().enumerate() {
            let mut column = 0;
            for (cell, wide) in cells {
                let origin = Point::new(
                    size.width * column as f64,
                    self.top + size.height * row as f64,
                );
                let room = Size::new(size.width * wide as f64, size.height);
                let room = Rect::from_origin_size(origin, room);
                self.pieces.push(Piece::within(cell, room, scale));
                column += wide;
            }
        }
    }

    /// Each source with its first target, and its second one below.
    fn matrix(&mut self, view: &View) {
        let rows: Vec<Rect> = view.sliders().iter().map(|slider| slider.grip).collect();
        let height = (BODY_BOTTOM - BODY_TOP - 4.0) / rows.len().max(1) as f64;
        for (index, grip) in rows.into_iter().enumerate() {
            // From the line with the target's name to the slider.
            let (top, bottom) = (grip.y0 - 30.0, grip.y1);
            let scale = height / (bottom - top);
            // The name of the source stands on the left of its first target.
            let left = if index % 2 == 0 { 296.0 } else { grip.x0 - 4.0 };
            let from = Rect::new(left, top, grip.x1 + 4.0, bottom);
            let right = UPRIGHT_WIDTH - 24.0;
            self.pieces.push(Piece {
                from,
                to: Point::new(
                    right - from.width() * scale,
                    BODY_TOP + 2.0 + height * index as f64,
                ),
                scale,
            });
        }
        self.top = BODY_BOTTOM;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Controls;
    use crate::input::{Button, Modifiers};
    use crate::instant::Instant;
    use crate::layout::parts;
    use crate::screen::Screen;
    use crate::theme::Accent;
    use asd4op_engine::params;

    fn views() -> Vec<View> {
        let new = |id| params::param(id).in_new_sound();
        let mut controls = Controls::new(Accent::default());
        controls.show_keyboard(true);
        let operator = controls.view(&new);
        let others = Page::ALL.iter().copied().map(Display::Page);
        let displays = others.chain([Display::Wave, Display::Algorithms, Display::Presets]);
        let mut views: Vec<View> = displays
            .map(|display| View {
                display,
                ..operator.clone()
            })
            .collect();
        controls.choose_target(params::LFO_TARGET);
        views.push(controls.view(&new));
        // With a second row of switches, and with the text about random levels.
        for page in [Page::Filter, Page::Lfo] {
            let mut view = View {
                display: Display::Page(page),
                ..operator.clone()
            };
            view.patch.filter.saturation = 0.5;
            view.patch.lfo.random = Some(asd4op_engine::Random::Held);
            views.push(view);
        }
        views.push(operator);
        views
    }

    fn uprights() -> [Upright; 2] {
        let graph = Upright {
            shows_graph: true,
            pressed: None,
        };
        [Upright::default(), graph]
    }

    #[test]
    fn every_piece_has_a_place_of_its_own_on_the_screen() {
        let screen = Rect::new(0.0, 0.0, UPRIGHT_WIDTH, UPRIGHT_HEIGHT).inflate(0.01, 0.01);
        for view in views() {
            for upright in uprights() {
                let pieces = upright.arrangement(&view).pieces;
                for (place, piece) in pieces.iter().enumerate() {
                    let (area, name) = (piece.area(), (view.display, place));
                    assert_eq!(area.intersect(screen), area, "{name:?} is on the screen");
                    for other in &pieces[place + 1..] {
                        let both = area.intersect(other.area());
                        let overlap = both.width().min(both.height());
                        assert!(overlap < 0.01, "{name:?} covers {overlap} of {other:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_finger_reaches_every_knob() {
        for view in views() {
            let pieces = Upright::default().arrangement(&view).pieces;
            let is_sheet = view.targets.is_some()
                || matches!(view.display, Display::Algorithms | Display::Presets);
            for knob in view.knobs().filter(|_| !is_sheet) {
                let centre = crate::layout::knob_centre(knob, &view).unwrap();
                let piece = pieces.iter().find(|piece| piece.from.contains(centre));
                let piece = piece.unwrap_or_else(|| panic!("{:?} lacks {knob:?}", view.display));
                // The dial is 56 across.
                assert!(56.0 * piece.scale > 40.0, "{knob:?} {}", piece.scale);
                let back = piece.place(piece.area().center());
                assert!(back.distance(piece.from.center()) < 1e-9);
            }
        }
    }

    #[test]
    fn nothing_moves_while_the_saturation_is_turned_up() {
        let mut views = views().into_iter();
        let filter = |view: &View| view.display == Display::Page(Page::Filter);
        let off = views.find(filter).unwrap();
        let mut on = off.clone();
        on.patch.filter.saturation = 0.5;
        assert!(Upright::default().has_same_places(&off, &on));
    }

    #[test]
    fn the_graph_gives_way_to_what_is_chosen_in_it() {
        let view = views().pop().unwrap();
        let at = graph::operator_centres(view.patch.algorithm)[0];
        let press = |at| Input::Press {
            at,
            button: Button::Left,
            modifiers: Modifiers::default(),
            time: Instant::now(),
        };
        let release = Input::Release {
            button: Button::Left,
        };
        let mut upright = Upright::default();
        upright.press_operators(&view);
        assert!(upright.shows_graph);
        // Turning up its level is no choice.
        upright.follow(&press(at), &view);
        let modifiers = Modifiers::default();
        let up = Point::new(at.x, at.y - 40.0);
        upright.follow(&Input::Move { at: up, modifiers }, &view);
        upright.follow(&release, &view);
        assert!(upright.shows_graph);
        upright.follow(&press(at), &view);
        upright.follow(&release, &view);
        assert!(!upright.shows_graph);

        upright.press_operators(&view);
        upright.follow(&press(NAMES.center()), &view);
        assert!(!upright.shows_graph);
    }

    #[test]
    fn a_part_that_is_drawn_again_looks_as_with_all_the_rest() {
        for scale in [1.0, 1.37, 3.0] {
            let mut screen = Screen::upright(scale);
            for view in views() {
                for upright in uprights() {
                    screen.draw_upright(&view, upright);
                    let all = screen.pixels().to_vec();
                    for part in parts(&view) {
                        screen.draw_upright_part(&view, upright, part);
                        // By so much shapes may be rounded differently, as on the whole screen.
                        let near = |(a, b): (&u8, &u8)| a.abs_diff(*b) <= 4;
                        let same = screen.pixels().iter().zip(&all).all(near);
                        assert!(same, "{:?} {part:?} at {scale}", view.display);
                    }
                }
            }
        }
    }
}
