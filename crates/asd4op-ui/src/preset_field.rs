//! A field that the user types into: the search on the sheet of presets, and the name to save
//! under.

use crate::canvas::{Align, Canvas};
use crate::presets::PresetField;
use crate::switch::HEADER;
use crate::text::shortened;
use crate::text_field::{self, BASELINE, MARGIN};
use crate::theme::{BACKGROUND, Colour, LABEL, TEXT};
use vello_cpu::kurbo::Rect;

/// Keeps the caret of an empty field off the hint beside it.
const HINT_INDENT: f64 = 5.0;

/// `hint` says what the field is for while it is empty.
pub(crate) fn draw(
    canvas: &mut Canvas,
    area: Rect,
    field: &PresetField,
    hint: &str,
    accent: Colour,
) {
    canvas.fill_rect(area, if field.typing { TEXT } else { LABEL });
    let inside = area.inset(-1.0);
    canvas.fill_rect(inside, BACKGROUND);
    // Lower than the frame, so that the selected text and the caret are not much larger than
    // the letters.
    let line = inside.inset((-4.0, -4.0));
    let (left, baseline) = (line.x0 + MARGIN, line.center().y + BASELINE);
    if field.text.is_empty() {
        let at = (left + HINT_INDENT, baseline);
        canvas.text(hint, at, Align::Left, HEADER, LABEL);
    }
    if field.typing {
        let (text, selected) = (&field.text, field.selected);
        text_field::draw(canvas, line, Align::Left, text, selected, HEADER, accent);
    } else {
        let room = line.width() - 2.0 * MARGIN;
        let text = shortened(canvas.fonts(), &field.text, HEADER, room);
        canvas.text(&text, (left, baseline), Align::Left, HEADER, TEXT);
    }
}
