//! Switches: in the large panel's header, side by side up to its right edge, or in a row of their
//! own.

use crate::canvas::{Align, Canvas};
use crate::faces::REGULAR;
use crate::geometry::{Point, Rect};
use crate::stroke::Stroke;
use crate::text::{Fonts, Style};
use crate::theme::{Colour, LABEL, TEXT};

/// Text in the header: the switches, and beside the title.
pub(crate) const HEADER: Style = Style::new(REGULAR, 14.0);
pub(crate) const HEADER_BASELINE: f64 = 85.0;
pub(crate) const HEADER_LEFT: f64 = 304.0;
pub(crate) const HEADER_RIGHT: f64 = 916.0;

const GAP: f64 = 12.0;
/// From a switch's left end to its text.
const TEXT_INDENT: f64 = 17.0;

/// The left end of each switch in the header.
pub(crate) fn lefts<const N: usize>(fonts: &Fonts, names: [&str; N]) -> [f64; N] {
    let mut right = HEADER_RIGHT;
    let mut lefts = [0.0; N];
    for (left, name) in lefts.iter_mut().zip(names).rev() {
        *left = right - TEXT_INDENT - fonts.width(name, HEADER);
        right = *left - GAP;
    }
    lefts
}

/// The left end of each switch in a row that starts at `left`.
pub(crate) fn lefts_from<const N: usize>(fonts: &Fonts, names: [&str; N], left: f64) -> [f64; N] {
    let mut next = left;
    names.map(|name| {
        let left = next;
        next = left + TEXT_INDENT + fonts.width(name, HEADER) + GAP;
        left
    })
}

/// The right end of the last of the switches in a row.
pub(crate) fn row_end<const N: usize>(fonts: &Fonts, names: [&str; N], lefts: [f64; N]) -> f64 {
    match (lefts.last(), names.last()) {
        (Some(left), Some(name)) => left + TEXT_INDENT + fonts.width(name, HEADER),
        _ => 0.0,
    }
}

/// Which of the switches in the header is at a point.
pub(crate) fn switch_at<const N: usize>(
    at: Point,
    fonts: &Fonts,
    names: [&str; N],
) -> Option<usize> {
    let lefts = lefts(fonts, names);
    switch_in_row(at, lefts, HEADER_RIGHT, HEADER_BASELINE)
}

/// Which of the switches with these left ends, the last ending at `right`, is at a point.
pub(crate) fn switch_in_row<const N: usize>(
    at: Point,
    lefts: [f64; N],
    right: f64,
    baseline: f64,
) -> Option<usize> {
    let row = Rect::new(*lefts.first()?, baseline - 19.0, right, baseline + 10.0);
    if !row.inflate(GAP / 2.0, 0.0).contains(at) {
        return None;
    }
    lefts.iter().rposition(|left| at.x >= left - GAP / 2.0)
}

/// The switches of the header.
pub(crate) fn draw_switches<const N: usize>(
    canvas: &mut Canvas,
    names: [&str; N],
    on: [bool; N],
    accent: Colour,
) {
    let lefts = lefts(canvas.fonts(), names);
    draw_row(canvas, lefts, names, on, accent, HEADER_BASELINE);
}

/// Switches whose left ends are given, on a line of text at `baseline`.
pub(crate) fn draw_row<const N: usize>(
    canvas: &mut Canvas,
    lefts: [f64; N],
    names: [&str; N],
    on: [bool; N],
    accent: Colour,
    baseline: f64,
) {
    for ((left, name), on) in lefts.into_iter().zip(names).zip(on) {
        let inks = on.then_some((accent, TEXT));
        draw_switch(canvas, (left, baseline), name, inks);
    }
}

/// One switch, from its left end on a line of text. One that is on has the colours of its square and of
/// its name.
pub(crate) fn draw_switch(
    canvas: &mut Canvas,
    (left, baseline): (f64, f64),
    name: &str,
    on: Option<(Colour, Colour)>,
) {
    if let Some((ink, _)) = on {
        let square = Rect::new(left, baseline - 10.0, left + 10.0, baseline);
        canvas.fill_rect(square, ink);
    } else {
        let square = Rect::new(left + 1.0, baseline - 9.0, left + 9.0, baseline - 1.0);
        canvas.stroke_with(square, LABEL, Stroke::new(1.5));
    }
    let colour = on.map_or(LABEL, |(_, text)| text);
    let at = (left + TEXT_INDENT, baseline);
    canvas.text(name, at, Align::Left, HEADER, colour);
}
