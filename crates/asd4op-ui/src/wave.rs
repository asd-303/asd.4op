//! The display's wave page: the selected operator's wave, the choice of its shape, and for a
//! drawn wave the levels of its partials, with shapes to start them from.
//!
//! Each partial of a drawn wave has a bar, which the user draws with the pointer. A bar's height
//! is its partial's amplitude on a linear scale, as a share of that of a full sine: what the
//! screen shows is what sounds.

use crate::canvas::{Align, Canvas};
use crate::envelope::{PLOT_LEFT, PLOT_RIGHT};
use crate::geometry::{Point, Rect, Shape as _, Size, Vec2};
use crate::layout::{PANEL_RADIUS, display_panel};
use crate::operator_tabs;
use crate::path::BezPath;
use crate::stroke::Stroke;
use crate::switch::{HEADER, HEADER_BASELINE, HEADER_RIGHT};
use crate::text::Fonts;
use crate::text_field;
use crate::theme::{ACCENT_LINE, BACKGROUND, LABEL, LINE, ON_ACCENT, PANEL, TEXT};
use crate::view::{Display, PointedBar, View};
use asd4op_engine::params::parse_number;
use asd4op_engine::wave::{MAX_PARTIALS, outline};
use asd4op_engine::{Levels, Shape, Wave};

const ROW_TOP: f64 = 68.0;
const TILE: Size = Size::new(32.0, 24.0);
const PLOT_TOP: f64 = 110.0;
/// Below the plot of a drawn wave: the shapes to start its levels from.
const START_ROW: f64 = 34.0;
/// Below the plot of any other.
const MARGIN: f64 = 24.0;

/// What a press on the page asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Press {
    /// The operator plays this shape.
    Shape(Shape),
    /// The drawn wave takes the levels of this shape's partials.
    StartFrom(Shape),
}

/// The shapes to start a drawn wave from.
const STARTS: [Shape; 4] = [Shape::Sine, Shape::Saw, Shape::Square, Shape::Triangle];

/// The tile of each shape, at the right end of the header.
fn shape_tiles() -> [(Shape, Rect); 6] {
    let left = HEADER_RIGHT - Shape::ALL.len() as f64 * TILE.width;
    Shape::ALL.map(|shape| {
        let x = left + f64::from(shape.number()) * TILE.width;
        (shape, Rect::from_origin_size((x, ROW_TOP), TILE))
    })
}

/// The tiles of the shapes to start from, after their label, under the plot.
fn start_tiles(view: &View, fonts: &Fonts) -> [(Shape, Rect); 4] {
    let top = display_panel(view).y1 - START_ROW + 4.0;
    let left = PLOT_LEFT + fonts.width(START_LABEL, HEADER) + 8.0;
    let mut x = left;
    STARTS.map(|shape| {
        let tile = Rect::from_origin_size((x, top), TILE);
        x += TILE.width;
        (shape, tile)
    })
}

const START_LABEL: &str = "start from";

pub(crate) fn press(at: Point, view: &View, fonts: &Fonts) -> Option<Press> {
    let mut tiles = shape_tiles().into_iter();
    if let Some((shape, _)) = tiles.find(|(_, tile)| tile.contains(at)) {
        return Some(Press::Shape(shape));
    }
    if view.patch.ops[view.operator()].wave.shape != Shape::Drawn {
        return None;
    }
    let mut starts = start_tiles(view, fonts).into_iter();
    let (shape, _) = starts.find(|(_, tile)| tile.contains(at))?;
    Some(Press::StartFrom(shape))
}

/// Whether two views of this page differ in what [`draw`] shows.
pub(crate) fn differs(before: &View, after: &View) -> bool {
    let shown = |view: &View| {
        let x = view.operator();
        let op = &view.patch.ops[x];
        let partials = (view.drawn[x], view.phases[x]);
        (op.wave, op.on, op.phase, partials, view.bar.clone())
    };
    shown(before) != shown(after)
}

/// The bars of a drawn wave's partials, one for each partial it uses.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bars {
    /// Where they stand: a level of 1 reaches its top, and 0 its bottom.
    pub plot: Rect,
    pub count: usize,
}

/// Between two bars.
const BAR_GAP: f64 = 2.0;
/// A press this far above or below the bars still draws, at 1 or 0.
const BAR_REACH: f64 = 3.0;

/// The bars, while the wave page shows a drawn wave.
pub fn bars(view: &View) -> Option<Bars> {
    let op = &view.patch.ops[view.operator()];
    let shown =
        view.display == Display::Wave && view.targets.is_none() && op.wave.shape == Shape::Drawn;
    shown.then(|| bars_of(view))
}

impl Bars {
    fn step(&self) -> f64 {
        self.plot.width() / self.count as f64
    }

    /// The room of a bar, from the top to the bottom, without the gaps beside it.
    pub fn bar(&self, place: usize) -> Rect {
        let left = self.plot.x0 + self.step() * place as f64;
        let right = left + self.step();
        Rect::new(
            left + BAR_GAP / 2.0,
            self.plot.y0,
            right - BAR_GAP / 2.0,
            self.plot.y1,
        )
    }

    /// The bar at `x`, with half of each gap; the first or the last one beyond the ends.
    pub fn place_at(&self, x: f64) -> usize {
        let place = ((x - self.plot.x0) / self.step()).floor();
        place.clamp(0.0, (self.count - 1) as f64) as usize
    }

    /// The bars that a pointer draws on its way from one point to another, each with the height
    /// it leaves there: the bar it comes to with its own, and those that it skipped with that of
    /// the straight way at their middles.
    pub(crate) fn drawn_between(&self, from: Point, to: Point) -> Vec<(usize, f64)> {
        let (start, end) = (self.place_at(from.x), self.place_at(to.x));
        let skipped = if start < end {
            start + 1..end
        } else {
            end + 1..start
        };
        let height = |place: usize| {
            let x = self.bar(place).center().x;
            from.y + (to.y - from.y) * (x - from.x) / (to.x - from.x)
        };
        let skipped = skipped.map(|place| (place, height(place)));
        skipped.chain([(end, to.y)]).collect()
    }

    /// Where the top of a bar is at a level.
    pub fn top(&self, level: f64) -> f64 {
        self.plot.y1 - self.plot.height() * level
    }

    /// The level that a height stands for, in whole tenths of a percent and 0..=1.
    pub fn level_at(&self, y: f64) -> f32 {
        thousandths((self.plot.y1 - y) / self.plot.height())
    }

    /// Whether a press there draws.
    pub(crate) fn reach(&self, at: Point) -> bool {
        self.plot.inflate(0.0, BAR_REACH).contains(at)
    }
}

/// The nearest level in whole tenths of a percent, 0..=1. The pointer and typing both give
/// these, so a level is the same number whichever way it was set, and its readout is exact.
pub(crate) fn thousandths(level: f64) -> f32 {
    let level = if level.is_nan() {
        0.0
    } else {
        level.clamp(0.0, 1.0)
    };
    ((level * 1000.0).round() / 1000.0) as f32
}

/// How a level reads.
pub(crate) fn level_text(level: f32) -> String {
    format!("{:.1} %", f64::from(level) * 100.0)
}

/// The level in a typed text, a percentage with or without its sign, or `None` if it is none.
pub(crate) fn parse_level(text: &str) -> Option<f32> {
    let number = text.trim().trim_end_matches('%').trim_end();
    parse_number(number).map(|percent| thousandths(percent / 100.0))
}

/// From the end of the tabs to the readout of a bar.
const READOUT_GAP: f64 = 28.0;
/// From the bar's name to its level.
const READOUT_SPACE: f64 = 10.0;

fn readout_name(place: usize) -> String {
    format!("harmonic {}", place + 1)
}

/// Where the level of a bar is read, and typed: right of the tabs, in the header.
pub(crate) fn readout_field(fonts: &Fonts, place: usize) -> Rect {
    let left = operator_tabs::right_end(fonts) + READOUT_GAP;
    let value = left + fonts.width(&readout_name(place), HEADER) + READOUT_SPACE;
    let middle = HEADER_BASELINE - 1.0 - text_field::BASELINE;
    Rect::new(
        value - text_field::MARGIN,
        middle - 9.5,
        value + 76.0,
        middle + 9.5,
    )
}

/// Where the plot ends at the bottom.
fn plot_bottom(view: &View) -> f64 {
    let below = match view.patch.ops[view.operator()].wave.shape {
        Shape::Drawn => START_ROW,
        _ => MARGIN,
    };
    display_panel(view).y1 - below
}

pub(crate) fn draw(canvas: &mut Canvas, view: &View) {
    canvas.fill(display_panel(view).to_rounded_rect(PANEL_RADIUS), PANEL);
    operator_tabs::draw_title(canvas, view);
    let x = view.operator();
    let op = &view.patch.ops[x];
    let accent = view.accent.colour();
    let own = view.ink(op.on);
    for (shape, tile) in shape_tiles() {
        let ink = if shape == op.wave.shape {
            canvas.fill_rect(tile, accent);
            ON_ACCENT
        } else {
            LABEL
        };
        canvas.stroke_with(icon(shape, tile.center()), ink, Stroke::new(2.0));
    }

    let bottom = plot_bottom(view);
    let middle = (PLOT_TOP + bottom) / 2.0;
    for y in [PLOT_TOP, middle] {
        canvas.horizontal(PLOT_LEFT, PLOT_RIGHT, y, 1.0, LINE);
    }
    canvas.horizontal(PLOT_LEFT, PLOT_RIGHT, bottom, 1.0, LABEL);

    let drawn = op.wave.shape == Shape::Drawn;
    let mut covered = BezPath::new();
    if drawn {
        let bars = bars_of(view);
        covered = draw_bars(canvas, view, &bars, &op.wave, &view.drawn[x]);
        if let Some(pointed) = &view.bar {
            draw_readout(canvas, pointed, accent);
        }
        canvas.text(
            START_LABEL,
            (PLOT_LEFT, display_panel(view).y1 - START_ROW + 21.0),
            Align::Left,
            HEADER,
            LABEL,
        );
        for (shape, tile) in start_tiles(view, canvas.fonts()) {
            canvas.stroke_with(icon(shape, tile.center()), TEXT, Stroke::new(2.0));
        }
    }

    // A drawn wave once, over its partials; any other twice, from its phase.
    let cycles = if drawn { 1 } else { 2 };
    let points = 300 * cycles;
    let cycle = outline(&op.wave, &view.drawn[x], &view.phases[x], 300);
    let start = if drawn {
        0
    } else {
        (f64::from(op.phase / 360.0).rem_euclid(1.0) * 300.0) as usize
    };
    // The bars give a drawn wave's levels, so its line only has to show the shape: it is made
    // to fit when its partials together peak above 1.
    let fit = if drawn {
        let peak = cycle.iter().fold(0.0f32, |peak, v| peak.max(v.abs()));
        1.0 / f64::from(peak).max(1.0)
    } else {
        1.0
    };
    let swing = (bottom - PLOT_TOP) * 0.45;
    let width = canvas.whole_width(ACCENT_LINE);
    let mut line = BezPath::new();
    for n in 0..=points {
        let value = f64::from(cycle[(start + n) % cycle.len()]);
        let at = Point::new(
            PLOT_LEFT + (PLOT_RIGHT - PLOT_LEFT) * n as f64 / points as f64,
            middle - swing * (value * fit).clamp(-1.2, 1.2),
        );
        if n == 0 {
            line.move_to(at);
        } else {
            line.line_to(at);
        }
    }
    if drawn {
        // Solid bars in front would hide it, so it runs across them: dark over a bar, grey
        // elsewhere.
        canvas.stroke(line.clone(), LABEL, width);
        if !covered.is_empty() {
            canvas.begin_clip(covered);
            canvas.stroke(line, BACKGROUND, width);
            canvas.end_clip();
        }
        return;
    }
    let mut below = line.clone();
    below.line_to((PLOT_RIGHT, bottom));
    below.line_to((PLOT_LEFT, bottom));
    below.close_path();
    canvas.fill(below, own.with_alpha(0.13));
    if op.on {
        canvas.glowing_stroke(line, own, width);
    } else {
        canvas.stroke(line, own, width);
    }
}

/// The bars of the page's operator, whether or not they can be drawn now.
fn bars_of(view: &View) -> Bars {
    Bars {
        plot: Rect::new(PLOT_LEFT, PLOT_TOP, PLOT_RIGHT, plot_bottom(view)),
        count: usize::from(view.patch.ops[view.operator()].wave.partials).clamp(1, MAX_PARTIALS),
    }
}

/// A solid bar for each partial that sounds, as high as its level; the one that is pointed at
/// in near-white. A partial that the series leaves out sounds at no level, so its bar is empty.
/// Returns the shape of the bars.
fn draw_bars(
    canvas: &mut Canvas,
    view: &View,
    bars: &Bars,
    wave: &Wave,
    levels: &Levels,
) -> BezPath {
    let pointed = view.bar.as_ref().map(|bar| bar.place);
    let own = view.ink(view.patch.ops[view.operator()].on);
    let mut covered = BezPath::new();
    for (place, level) in levels.iter().enumerate().take(bars.count) {
        if !wave.series.contains(place + 1) {
            continue;
        }
        let column = bars.bar(place);
        let top = bars.top(f64::from(level.clamp(0.0, 1.0)));
        let bar = canvas.on_whole_pixels(Rect::new(column.x0, top, column.x1, column.y1));
        if bar.height() <= 0.0 {
            continue;
        }
        let colour = if pointed == Some(place) { TEXT } else { own };
        canvas.fill_rect(bar, colour);
        covered.extend(bar.path_elements(0.0));
    }
    covered
}

/// The bar's name and its exact level, or the field where it is typed.
fn draw_readout(canvas: &mut Canvas, pointed: &PointedBar, accent: crate::theme::Colour) {
    let field = readout_field(canvas.fonts(), pointed.place);
    let baseline = HEADER_BASELINE - 1.0;
    let name_end = field.x0 + text_field::MARGIN - READOUT_SPACE;
    canvas.text(
        &readout_name(pointed.place),
        (name_end, baseline),
        Align::Right,
        HEADER,
        LABEL,
    );
    match &pointed.typing {
        Some(typing) => {
            canvas.fill_rect(field, BACKGROUND);
            let (text, selected) = (&typing.text, typing.selected);
            text_field::draw(canvas, field, Align::Left, text, selected, HEADER, accent);
        }
        None => {
            let left = field.x0 + text_field::MARGIN;
            canvas.text(&pointed.value, (left, baseline), Align::Left, HEADER, TEXT);
        }
    }
}

/// A drawing of the shape, 20 by 12 around a point.
fn icon(shape: Shape, middle: Point) -> BezPath {
    // In a box of 24 by 16, whose middle is at (12, 8).
    let at = |(x, y): (f64, f64)| middle + Vec2::new(x - 12.0, y - 8.0);
    let mut path = BezPath::new();
    let corners: &[(f64, f64)] = match shape {
        Shape::Sine => {
            path.move_to(at((2.0, 8.0)));
            path.curve_to(at((5.0, 0.0)), at((9.0, 0.0)), at((12.0, 8.0)));
            path.curve_to(at((15.0, 16.0)), at((19.0, 16.0)), at((22.0, 8.0)));
            return path;
        }
        Shape::Saw => &[
            (2.0, 14.0),
            (2.0, 2.0),
            (12.0, 14.0),
            (12.0, 2.0),
            (22.0, 14.0),
        ],
        Shape::Square => &[
            (2.0, 14.0),
            (2.0, 2.0),
            (12.0, 2.0),
            (12.0, 14.0),
            (22.0, 14.0),
            (22.0, 2.0),
        ],
        Shape::Triangle => &[(2.0, 14.0), (7.0, 2.0), (17.0, 14.0), (22.0, 2.0)],
        Shape::Noise => &[
            (2.0, 9.0),
            (4.0, 4.0),
            (6.0, 12.0),
            (8.0, 6.0),
            (10.0, 14.0),
            (12.0, 2.0),
            (14.0, 11.0),
            (16.0, 5.0),
            (18.0, 13.0),
            (20.0, 7.0),
            (22.0, 9.0),
        ],
        // A pencil over a line.
        Shape::Drawn => {
            let pencil = [
                (5.0, 14.0),
                (6.5, 10.0),
                (15.0, 1.5),
                (18.0, 4.5),
                (9.5, 13.0),
            ];
            path.move_to(at(pencil[0]));
            pencil[1..]
                .iter()
                .for_each(|corner| path.line_to(at(*corner)));
            path.close_path();
            path.move_to(at((14.0, 14.0)));
            path.line_to(at((21.0, 14.0)));
            return path;
        }
    };
    path.move_to(at(corners[0]));
    corners[1..]
        .iter()
        .for_each(|corner| path.line_to(at(*corner)));
    path
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::faces::embedded_fonts;

    #[test]
    fn a_level_is_typed_with_a_point_or_a_comma() {
        for text in ["12.5", "12,5", " 12,5 % "] {
            assert_eq!(parse_level(text), Some(0.125), "{text}");
        }
        assert_eq!(parse_level("1,2,5"), None);
        assert_eq!(parse_level("nan"), None);
    }

    #[test]
    fn the_shapes_leave_room_for_the_tabs() {
        let fonts = embedded_fonts();
        let (_, first) = shape_tiles()[0];
        assert!(operator_tabs::right_end(&fonts) + 20.0 < first.x0);
    }
}
