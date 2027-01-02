//! The ratio that the coarse and the fine knob make together, between the two: fine is a share of
//! coarse and not added to it, so it cannot be read off the two numbers.

use crate::canvas::{Align, Canvas};
use crate::faces::REGULAR;
use crate::geometry::{Rect, Size};
use crate::layout::knob_centre;
use crate::text::Style;
use crate::theme::TEXT;
use crate::view::{Knob, View};
use asd4op_engine::OpPatch;

const NUMBER: Style = Style::new(REGULAR, 12.0);
/// From the middle of the dials to the baseline.
const BASELINE: f64 = 4.0;
/// Room for the longest between the marks of the two dials.
const AREA: Size = Size::new(54.0, 18.0);

/// A ratio with as many of three decimals as it has.
fn number(ratio: f32) -> String {
    let text = format!("{ratio:.3}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// A ratio for the graph, where there is only room for five characters.
pub(crate) fn short(ratio: f32) -> String {
    if ratio < 9.9995 {
        number(ratio)
    } else {
        number((ratio * 100.0).round() / 100.0)
    }
}

/// The text for an operator, if there is one. While fine stands at 0, coarse says it all.
fn text(op: &OpPatch) -> Option<String> {
    (op.fine != 1.0).then(|| format!("× {}", number(op.ratio)))
}

/// The text between the knobs of the selected operator.
pub(crate) fn shown_of(view: &View) -> Option<String> {
    area(view)?;
    text(&view.patch.ops[view.operator()])
}

/// Where the text is, or would be, while the two knobs are on the screen.
pub(crate) fn area(view: &View) -> Option<Rect> {
    let [coarse, fine] = [Knob::Coarse, Knob::Fine].map(|knob| knob_centre(knob, view));
    Some(Rect::from_center_size(coarse?.midpoint(fine?), AREA))
}

pub(crate) fn draw(canvas: &mut Canvas, view: &View) {
    if let (Some(text), Some(area)) = (shown_of(view), area(view)) {
        let at = (area.center().x, area.center().y + BASELINE);
        canvas.text(&text, at, Align::Centre, NUMBER, TEXT);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::faces::embedded_fonts;
    use asd4op_engine::params::{OP_BASE, param, patch};

    #[test]
    fn the_text_is_what_coarse_and_fine_make_together() {
        for (coarse, fine, expected) in [
            (1.0, 0.0, None),
            (1.0, 498.0, Some("× 1.498")),
            (2.0, 498.0, Some("× 2.996")),
            (0.0, 498.0, Some("× 0.749")),
            (3.0, 500.0, Some("× 4.5")),
            (16.0, 1.0, Some("× 16.016")),
            (16.0, 1000.0, Some("× 32")),
        ] {
            let patch = patch(|id| match id {
                id if id == OP_BASE[0] => coarse,
                id if id == OP_BASE[0] + 1 => fine,
                id => param(id).default,
            });
            assert_eq!(text(&patch.ops[0]).as_deref(), expected, "{coarse} {fine}");
        }
    }

    #[test]
    fn a_ratio_is_written_with_up_to_three_decimals() {
        for (ratio, long, in_graph) in [
            (1.0, "1", "1"),
            (0.5, "0.5", "0.5"),
            (1.498, "1.498", "1.498"),
            (0.749, "0.749", "0.749"),
            (10.0, "10", "10"),
            (15.984, "15.984", "15.98"),
            (9.9996, "10", "10"),
            (32.0, "32", "32"),
        ] {
            assert_eq!(
                (number(ratio), short(ratio)),
                (long.into(), in_graph.into())
            );
        }
    }

    #[test]
    fn the_longest_ratio_fits_between_the_knobs() {
        let width = embedded_fonts().width("× 28.888", NUMBER);
        assert!(width < AREA.width, "{width}");
    }
}
