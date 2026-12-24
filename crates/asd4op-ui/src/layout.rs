//! Where everything is, in logical pixels: the screen is always [`WIDTH`] by [`HEIGHT`] of
//! them, whatever the scale, and [`KEYBOARD_HEIGHT`] higher with the keyboard.

use crate::geometry::{Point, Rect, Size};
use crate::ratio;
use crate::save_panel;
use crate::screen_keyboard;
use crate::version_line;
use crate::view::{Knob, View};

pub const WIDTH: f64 = 960.0;
pub const HEIGHT: f64 = 560.0;
/// How much higher the screen is while it shows the keyboard, which is then below all the rest.
pub const KEYBOARD_HEIGHT: f64 = 80.0;

const LEFT: f64 = 24.0;
pub(crate) const RIGHT: f64 = WIDTH - 24.0;
const PANELS_TOP: f64 = 56.0;

pub(crate) const PANEL_RADIUS: f64 = 6.0;
/// The algorithm graph and, below it, the stepper.
pub(crate) const GRAPH_PANEL: Rect = Rect::new(LEFT, PANELS_TOP, 268.0, 490.0);
pub(crate) const DISPLAY_LEFT: f64 = 284.0;
pub(crate) const DISPLAY_WIDTH: f64 = RIGHT - DISPLAY_LEFT;

/// Between the two rows of knobs.
pub(crate) const DIVIDER_Y: f64 = 433.0;

/// The middles of the dials in the upper and the lower row.
const KNOB_ROWS_Y: [f64; 2] = [372.0, 494.0];

/// A part of the screen that can be drawn on its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// The algorithm graph with its stepper.
    Graph,
    /// The row of section names under the graph.
    Sections,
    /// The large panel on the right.
    Display,
    /// One knob with its name and value.
    Knob(Knob),
    /// The ratio of the operator, between the coarse and the fine knob.
    Ratio,
    /// The panel under "save" in the strip, over the top of the large panel.
    SavePanel,
    /// The keyboard along the bottom, with its wheels.
    Keyboard,
    /// The strip along the top: the logo, or the choice of colours over the version; the preset; and
    /// the maker's name.
    Strip,
}

/// The parts on the screen, back to front.
pub(crate) fn parts(view: &View) -> impl Iterator<Item = Part> {
    [Part::Graph, Part::Sections, Part::Display]
        .into_iter()
        .chain(view.knobs().map(Part::Knob))
        .chain(ratio::shown_of(view).is_some().then_some(Part::Ratio))
        .chain(view.presets.saving.is_some().then_some(Part::SavePanel))
        .chain(view.keyboard.is_some().then_some(Part::Keyboard))
        .chain([Part::Strip])
}

/// The area a part draws in. `None` if the view does not show it.
pub fn area(part: Part, view: &View) -> Option<Rect> {
    Some(match part {
        Part::Graph => GRAPH_PANEL,
        Part::Sections => Rect::new(LEFT, 502.0, GRAPH_PANEL.x1, 542.0),
        Part::Display => display_panel(view),
        Part::Knob(knob) => {
            let centre = knob_centre(knob, view)?;
            // A knob in a full row has less room, and some is left between two of them.
            let rows = view.knob_rows();
            let row = rows.iter().find(|row| row.contains(&knob));
            let half = row.map_or(60.0, |row| half_width(row));
            Rect::new(
                centre.x - half,
                centre.y - 48.0,
                centre.x + half,
                centre.y + 50.0,
            )
        }
        Part::Ratio => return ratio::area(view),
        Part::SavePanel if view.presets.saving.is_some() => save_panel::AREA,
        Part::SavePanel => return None,
        Part::Keyboard if view.keyboard.is_some() => screen_keyboard::AREA,
        Part::Keyboard => return None,
        // The second row of colours and the version reach over the top of the graph's panel.
        Part::Strip if view.colours_open => Rect::new(LEFT, 10.0, RIGHT, version_line::AREA.y1),
        Part::Strip => Rect::new(LEFT, 10.0, RIGHT, 48.0),
    })
}

pub(crate) fn display_panel(view: &View) -> Rect {
    let height = match view.knob_rows() {
        [[], []] => 486.0,
        [[], _] => 342.0,
        _ => 256.0,
    };
    let origin = Point::new(DISPLAY_LEFT, PANELS_TOP);
    Rect::from_origin_size(origin, Size::new(DISPLAY_WIDTH, height))
}

/// Whether there are knobs above the divider.
pub(crate) fn has_upper_row(view: &View) -> bool {
    !view.knob_rows()[0].is_empty()
}

/// The middle of a knob's dial.
pub(crate) fn knob_centre(knob: Knob, view: &View) -> Option<Point> {
    let mut rows = view.knob_rows().into_iter().zip(KNOB_ROWS_Y);
    rows.find_map(|(row, y)| {
        let column = row.iter().position(|shown| *shown == knob)?;
        let from_left = if is_of_operator(row) {
            let steps = |column: usize| {
                let wide = column.min(WIDE_STEPS);
                WIDE_STEP * wide as f64 + NARROW_STEP * (column - wide) as f64
            };
            (DISPLAY_WIDTH - steps(row.len() - 1)) / 2.0 + steps(column)
        } else {
            DISPLAY_WIDTH * (column as f64 + 0.5) / row.len() as f64
        };
        Some(Point::new(DISPLAY_LEFT + from_left, y))
    })
}

/// An operator's knobs are too many to stand evenly: the ratio needs room between the first two. The
/// first three stand this far apart, and the rest closer together.
const WIDE_STEPS: usize = 2;
const WIDE_STEP: f64 = 120.0;
const NARROW_STEP: f64 = 78.5;
/// Half the width of the area that a knob of an operator draws in.
const NARROW_HALF: f64 = 38.0;

/// Whether it is the row with an operator's tuning and level.
fn is_of_operator(row: &[Knob]) -> bool {
    matches!(row, [Knob::Coarse | Knob::Frequency, ..])
}

fn half_width(row: &[Knob]) -> f64 {
    if is_of_operator(row) {
        NARROW_HALF
    } else {
        (DISPLAY_WIDTH / row.len() as f64 / 2.0 - 4.0).min(60.0)
    }
}
