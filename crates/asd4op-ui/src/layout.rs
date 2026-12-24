//! Where everything is, in logical pixels: the screen is always [`WIDTH`] by [`HEIGHT`] of
//! them, whatever the scale, and [`KEYBOARD_HEIGHT`] higher with the keyboard.

use crate::geometry::{Point, Rect, Size};
use crate::ratio;
use crate::save_panel;
use crate::screen_keyboard;
use crate::version_line;
use crate::view::{Knob, View};
use asd4op_engine::reach::Mover;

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
    /// The field for the target of a source, with its name and why nothing is heard of it.
    Target(Mover),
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
        .chain(view.target_fields().iter().copied().map(Part::Target))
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
            let row = usize::from(!view.knob_rows()[0].contains(&knob));
            cell(knob_centre(knob, view)?, columns(view)[row], 120.0)
        }
        Part::Target(mover) => cell(field_centre(mover, view)?, columns(view)[0], DISPLAY_WIDTH),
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
    let [upper, lower] = view.knob_rows();
    let place = |row: &[Knob]| row.iter().position(|shown| *shown == knob);
    let columns = columns(view);
    if let Some(place) = place(upper) {
        // Beside a field for a target each knob is in the second of two columns.
        let column = if view.target_fields().is_empty() {
            place
        } else {
            2 * place + 1
        };
        return Some(middle_of(column, columns[0], KNOB_ROWS_Y[0]));
    }
    Some(middle_of(place(lower)?, columns[1], KNOB_ROWS_Y[1]))
}

/// The middle of the field for a source's target.
pub(crate) fn field_centre(mover: Mover, view: &View) -> Option<Point> {
    let place = view.target_fields().iter().position(|own| *own == mover)?;
    Some(middle_of(2 * place, columns(view)[0], KNOB_ROWS_Y[0]))
}

/// Into how many columns the upper row and the lower one are divided: as many as they have knobs, or
/// the same for both where the upper one has fields for targets too.
fn columns(view: &View) -> [usize; 2] {
    match view.target_fields().len() {
        0 => view.knob_rows().map(<[Knob]>::len),
        fields => [2 * fields; 2],
    }
}

fn middle_of(column: usize, columns: usize, y: f64) -> Point {
    let x = DISPLAY_LEFT + DISPLAY_WIDTH * (column as f64 + 0.5) / columns as f64;
    Point::new(x, y)
}

/// The area around the middle of a knob or a field, for one of so many in a row. Where the row is full
/// there is less room, and some is left between two of them.
fn cell(centre: Point, columns: usize, widest: f64) -> Rect {
    let half = (DISPLAY_WIDTH / columns as f64 / 2.0 - 4.0).min(widest / 2.0);
    Rect::new(
        centre.x - half,
        centre.y - 48.0,
        centre.x + half,
        centre.y + 50.0,
    )
}
