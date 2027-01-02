//! The title of the large panel while it shows an operator: its letter, then its envelope and
//! its wave, of which the one shown is underlined. A press on the other shows that one.

use crate::canvas::{Align, Canvas};
use crate::faces::MEDIUM;
use crate::geometry::{Point, Rect};
use crate::graph::OPERATOR_NAMES;
use crate::switch::{HEADER, HEADER_BASELINE, HEADER_LEFT};
use crate::text::{Fonts, Style};
use crate::theme::{ACCENT_LINE, LABEL, TEXT};
use crate::view::{Display, View};

const TITLE: Style = Style::new(MEDIUM, 14.0);
/// From the operator's letter to the first tab, and between the tabs.
const GAP: f64 = 18.0;

/// The tabs, in the order they are shown, with the display each shows.
const TABS: [(&str, Display); 2] = [("envelope", Display::Envelope), ("wave", Display::Wave)];

/// Where each tab's name begins and ends.
fn spans(fonts: &Fonts, operator: usize) -> [(f64, f64); 2] {
    let mut left = HEADER_LEFT + fonts.width(OPERATOR_NAMES[operator], TITLE) + GAP;
    TABS.map(|(name, _)| {
        let right = left + fonts.width(name, HEADER);
        let span = (left, right);
        left = right + GAP;
        span
    })
}

/// Where the last tab ends, for any operator.
pub(crate) fn right_end(fonts: &Fonts) -> f64 {
    let ends = (0..OPERATOR_NAMES.len()).map(|operator| spans(fonts, operator)[1].1);
    ends.fold(0.0, f64::max)
}

/// The display of the tab at a point.
pub(crate) fn tab_at(at: Point, fonts: &Fonts, operator: usize) -> Option<Display> {
    let spans = spans(fonts, operator).into_iter().zip(TABS);
    spans
        .map(|((left, right), (_, display))| {
            let reach = Rect::new(left, 66.0, right, 95.0).inflate(GAP / 2.0, 0.0);
            (reach, display)
        })
        .find(|(reach, _)| reach.contains(at))
        .map(|(_, display)| display)
}

pub(crate) fn draw_title(canvas: &mut Canvas, view: &View) {
    let operator = view.operator();
    let name = OPERATOR_NAMES[operator];
    canvas.text(
        name,
        (HEADER_LEFT, HEADER_BASELINE),
        Align::Left,
        TITLE,
        TEXT,
    );
    let baseline = HEADER_BASELINE - 1.0;
    let accent = view.accent.colour();
    for ((left, right), (tab, display)) in spans(canvas.fonts(), operator).into_iter().zip(TABS) {
        let shown = display == view.display;
        let colour = if shown { TEXT } else { LABEL };
        canvas.text(tab, (left, baseline), Align::Left, HEADER, colour);
        if shown {
            canvas.horizontal(left, right, baseline + 7.0, ACCENT_LINE, accent);
        }
    }
}
