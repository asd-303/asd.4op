//! The line under the open colours: the version, and the way to a newer one.

use crate::canvas::{Align, Canvas};
use crate::faces::REGULAR;
use crate::geometry::{Point, Rect};
use crate::layout::GRAPH_PANEL;
use crate::text::{Fonts, Style};
use crate::theme::{LABEL, LINE, PANEL, TEXT};
use crate::view::View;

/// The page with the newest version. The caller opens it when a [`Response`](crate::Response)
/// says so.
pub const DOWNLOADS: &str = "https://asd303.dev/#download";

/// Over the top of the graph's panel, under the colours.
pub(crate) const AREA: Rect = Rect::new(GRAPH_PANEL.x0, 72.0, GRAPH_PANEL.x1, 104.0);
/// What the line covers: also what the graph has under the colours, but not its panel's round corners.
const COVER: Rect = Rect::new(AREA.x0, 62.0, AREA.x1, AREA.y1);

const STYLE: Style = Style::new(REGULAR, 13.0);
const LEFT: f64 = AREA.x0 + 12.0;
const RIGHT: f64 = AREA.x1 - 12.0;
const BASELINE: f64 = 92.0;
const LINK: &str = "newer versions";
/// How far around the link a click still counts.
const REACH: f64 = 8.0;

/// As people type it into a browser.
fn address() -> &'static str {
    DOWNLOADS.trim_start_matches("https://")
}

/// Whether the link is at a point.
pub(crate) fn is_link(at: Point, view: &View, fonts: &Fonts) -> bool {
    let left = RIGHT - fonts.width(LINK, STYLE);
    let area = Rect::new(left - REACH, AREA.y0, RIGHT + REACH, AREA.y1);
    !view.shows_address && area.contains(at)
}

pub(crate) fn draw(canvas: &mut Canvas, view: &View) {
    canvas.fill_rect(COVER, PANEL);
    canvas.horizontal(AREA.x0, AREA.x1, AREA.y1 - 0.5, 1.0, LINE);
    canvas.text(view.version, (LEFT, BASELINE), Align::Left, STYLE, LABEL);
    let text = if view.shows_address { address() } else { LINK };
    canvas.text(text, (RIGHT, BASELINE), Align::Right, STYLE, TEXT);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::faces::embedded_fonts;

    #[test]
    fn the_longest_version_leaves_room_for_the_address() {
        let fonts = embedded_fonts();
        let version = fonts.width("10.20.30", STYLE);
        for text in [LINK, address()] {
            let left = RIGHT - fonts.width(text, STYLE);
            assert!(LEFT + version + REACH < left, "{text}");
        }
    }
}
