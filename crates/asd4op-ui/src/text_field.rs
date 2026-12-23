//! A line of text that the user types: what the keys do to it, and how it looks.

use crate::canvas::{Align, Canvas};
use crate::input::{Key, Modifiers};
use crate::text::Style;
use crate::theme::{Colour, ON_ACCENT, TEXT};
use vello_cpu::kurbo::Rect;

const LONGEST_TEXT: usize = 24;

/// Kept free on both sides of the text.
pub(crate) const MARGIN: f64 = 4.0;
/// From the middle of the field to the baseline of the text.
pub(crate) const BASELINE: f64 = 5.0;

/// Does what a key does to a text. While the text is `selected`, all of it, the next letter
/// takes its place.
pub(crate) fn edit(text: &mut String, selected: &mut bool, key: &Key, modifiers: Modifiers) {
    match key {
        Key::Text(letters) if !modifiers.control => write(text, selected, letters),
        Key::Backspace | Key::Delete if *selected => {
            text.clear();
            *selected = false;
        }
        Key::Backspace => {
            text.pop();
        }
        Key::Left | Key::Right => *selected = false,
        Key::Text(_) | Key::Delete | Key::Enter | Key::Escape | Key::Tab | Key::Other => {}
    }
}

/// Puts letters at the end, or in place of the selected text.
fn write(text: &mut String, selected: &mut bool, letters: &str) {
    let mut letters = letters.chars().filter(|l| !l.is_control()).peekable();
    if letters.peek().is_none() {
        return;
    }
    if *selected {
        text.clear();
        *selected = false;
    }
    let room = LONGEST_TEXT.saturating_sub(text.chars().count());
    text.extend(letters.take(room));
}

/// Draws a text that is being typed, over the field's background. It stands where `align` says
/// until it is too long.
pub(crate) fn draw(
    canvas: &mut Canvas,
    field: Rect,
    align: Align,
    text: &str,
    selected: bool,
    style: Style,
    accent: Colour,
) {
    let room = field.inset((-MARGIN, 0.0));
    let width = canvas.fonts().width(text, style);
    let right = match align {
        Align::Left => room.x0 + width,
        Align::Centre => field.center().x + width / 2.0,
        Align::Right => room.x1,
    };
    // The end of a text that is too long stays visible, because that is where it grows.
    let right = right.min(room.x1);
    let selected = selected && !text.is_empty();
    canvas.begin_clip(room);
    if selected {
        let text = Rect::new(right - width, field.y0 + 2.0, right, field.y1 - 2.0);
        canvas.fill_rect(text, accent);
    }
    let colour = if selected { ON_ACCENT } else { TEXT };
    let at = (right, field.center().y + BASELINE);
    canvas.text(text, at, Align::Right, style, colour);
    canvas.end_clip();
    if !selected {
        let (top, bottom) = (field.y0 + 3.0, field.y1 - 3.0);
        canvas.vertical(right + 1.0, top, bottom, 1.0, TEXT);
    }
}
