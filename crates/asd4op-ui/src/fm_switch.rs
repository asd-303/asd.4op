//! The switch of a modulator's FM, in the row of knobs on its wave page: a name for each kind there is,
//! of which one is on.

use crate::canvas::{Align, Canvas};
use crate::geometry::Point;
use crate::knob::{NAME, NAME_BASELINE, NUMBER, NUMBER_BASELINE};
use crate::layout::knob_centre;
use crate::switch::{draw_row, lefts_from, row_end, switch_in_row};
use crate::text::Fonts;
use crate::theme::{LABEL, TEXT};
use crate::view::{Knob, View};
use asd4op_engine::FmKind;

const KINDS: [&str; FmKind::ALL.len()] = ["phase", "up"];

/// From the middle of the dials beside it to the line of the names.
const BASELINE: f64 = 5.0;

/// The left end of each name, in a row around the middle of the switch, and the right end of the last.
fn row(fonts: &Fonts, centre: Point) -> ([f64; KINDS.len()], f64) {
    let from_0 = lefts_from(fonts, KINDS, 0.0);
    let left = centre.x - 0.5 * row_end(fonts, KINDS, from_0);
    let lefts = from_0.map(|own| left + own);
    (lefts, row_end(fonts, KINDS, lefts))
}

/// The number of the kind whose name is at a point.
pub(crate) fn kind_at(at: Point, view: &View, fonts: &Fonts) -> Option<usize> {
    let centre = knob_centre(Knob::Fm, view)?;
    let (lefts, right) = row(fonts, centre);
    switch_in_row(at, lefts, right, centre.y + BASELINE)
}

pub(crate) fn draw(canvas: &mut Canvas, view: &View) {
    let Some(centre) = knob_centre(Knob::Fm, view) else {
        return;
    };
    let name = (centre.x, centre.y + NAME_BASELINE);
    canvas.text(Knob::Fm.name(), name, Align::Centre, NAME, LABEL);
    let text = &view.readouts[Knob::Fm].text;
    let on = KINDS.map(|kind| kind == text);
    let (lefts, _) = row(canvas.fonts(), centre);
    let accent = view.accent.colour();
    draw_row(canvas, lefts, KINDS, on, accent, centre.y + BASELINE);
    if !on.contains(&true) {
        // One from a newer asd.4op, which is kept until another is chosen.
        let at = (centre.x, centre.y + NUMBER_BASELINE);
        canvas.text(text, at, Align::Centre, NUMBER, TEXT);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::faces::embedded_fonts;
    use crate::layout::DISPLAY_WIDTH;

    #[test]
    fn every_kind_has_its_name_and_room_in_the_fullest_row() {
        assert_eq!(KINDS, FmKind::ALL.map(FmKind::name));
        let (lefts, right) = row(&embedded_fonts(), Point::ZERO);
        assert!(right - lefts[0] < DISPLAY_WIDTH / 5.0 - 16.0);
    }
}
