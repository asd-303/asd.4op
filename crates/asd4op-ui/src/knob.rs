//! One knob: name, dial and value.

use crate::canvas::{Align, Canvas};
use crate::faces::REGULAR;
use crate::geometry::{Arc, Circle, Line, Point, Rect, Size, Vec2};
use crate::layout::knob_centre;
use crate::path::BezPath;
use crate::range::{draw_range, pointed_source};
use crate::stroke::{Cap, Stroke};
use crate::text::Style;
use crate::text_field;
use crate::theme::{ACCENT_LINE, Colour, KNOB, LABEL, PANEL, TEXT};
use crate::view::{Knob, Typing, View, unit};
use asd4op_engine::params::{self, Kind};
use std::f64::consts::PI;

/// The dial turns from bottom left, over the top, to bottom right.
pub(crate) const START: f64 = 0.75 * PI;
pub(crate) const TURN: f64 = 1.5 * PI;

const MARKS: usize = 20;
const LONG_MARK_EVERY: usize = 5;

pub(crate) fn on_dial(centre: Point, radius: f64, position: f64) -> Point {
    centre + Vec2::from_angle(START + TURN * position) * radius
}

/// Where the arc of a knob starts: at the left end or, if its values go both ways, at 0. The volume's
/// do not: 0 dB is only one height of many.
fn zero(param: usize) -> f64 {
    let def = params::param(param);
    if def.min < 0.0 && def.max > 0.0 && def.kind != Kind::Db {
        -def.min / (def.max - def.min)
    } else {
        0.0
    }
}

pub(crate) fn draw_knob(canvas: &mut Canvas, view: &View, knob: Knob) {
    let Some(centre) = knob_centre(knob, view) else {
        return;
    };
    let readout = &view.readouts[knob];
    let position = unit(readout.position);
    // Grey says that turning it is not heard now. Its value is kept.
    let is_heard = view.is_heard(knob);
    let (arc_ink, text) = (view.ink(is_heard), if is_heard { TEXT } else { LABEL });
    let source = pointed_source(view, knob);
    let (name, ink) = source.as_ref().map_or((knob.name(), LABEL), |(name, _)| {
        (name, if is_heard { arc_ink } else { TEXT })
    });
    let at = (centre.x, centre.y + NAME_BASELINE);
    canvas.text(name, at, Align::Centre, NAME, ink);

    let mut marks = BezPath::new();
    for i in 0..=MARKS {
        let place = i as f64 / MARKS as f64;
        let outer = if i % LONG_MARK_EVERY == 0 { 27.1 } else { 24.3 };
        marks.move_to(on_dial(centre, 22.4, place));
        marks.line_to(on_dial(centre, outer, place));
    }
    canvas.stroke(marks, LABEL, 1.0);
    canvas.fill(Circle::new(centre, 14.0), KNOB);
    let zero = zero(knob.param(view.operator()));
    if position != zero {
        let turn = TURN * (position - zero);
        let arc = Arc::new(centre, (18.7, 18.7), START + TURN * zero, turn, 0.0);
        let width = canvas.whole_width(ACCENT_LINE);
        canvas.stroke(arc, arc_ink, width);
    }
    draw_range(canvas, view, knob, centre);
    let pointer = Line::new(
        on_dial(centre, 3.7, position),
        on_dial(centre, 10.3, position),
    );
    let round = Stroke::new(2.4).with_caps(Cap::Round);
    canvas.stroke_with(pointer, text, round);

    if let Some(typing) = view.readouts.typing_at(knob) {
        let (field, accent) = (number_area(centre), view.accent.colour());
        draw_typing(canvas, field, Align::Centre, typing, accent);
        return;
    }
    let at = (centre.x, centre.y + NUMBER_BASELINE);
    let number = source.as_ref().map_or(&readout.text, |(_, amount)| amount);
    canvas.text(number, at, Align::Centre, NUMBER, text);
}

pub(crate) const NAME: Style = Style::new(REGULAR, 13.0);
pub(crate) const NUMBER: Style = Style::new(REGULAR, 14.0);
/// From the middle of the dial to the baselines of the name and of the number.
pub(crate) const NAME_BASELINE: f64 = -36.0;
pub(crate) const NUMBER_BASELINE: f64 = 45.0;

/// Where a knob's number is, and the field to type another one in.
pub(crate) fn number_area(centre: Point) -> Rect {
    let middle = centre + Vec2::new(0.0, NUMBER_BASELINE - text_field::BASELINE);
    Rect::from_center_size(middle, Size::new(92.0, 19.0))
}

/// The field with the text that is typed, which stands where `align` says until it is too long.
pub(crate) fn draw_typing(
    canvas: &mut Canvas,
    field: Rect,
    align: Align,
    typing: &Typing,
    accent: Colour,
) {
    canvas.fill_rect(field, PANEL);
    let (text, selected) = (&typing.text, typing.selected);
    text_field::draw(canvas, field, align, text, selected, NUMBER, accent);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::faces::embedded_fonts;
    use crate::value::shown;
    use asd4op_engine::params::{GAIN, TONE};

    #[test]
    fn the_arc_of_the_volume_starts_at_the_left_although_it_goes_above_0_db() {
        assert_eq!(zero(GAIN), 0.0);
        assert_eq!(zero(TONE), 0.5);
    }

    #[test]
    fn the_longest_level_texts_fit_under_the_knob() {
        let room = number_area(Point::ZERO).width() - 2.0 * text_field::MARGIN;
        for level in [0.0, 1.0, 1e-3, 1e-34] {
            let text = shown(Kind::Level, level);
            let width = embedded_fonts().width(&text, NUMBER);
            assert!(width < room, "{text}: {width} of {room}");
        }
    }
}
