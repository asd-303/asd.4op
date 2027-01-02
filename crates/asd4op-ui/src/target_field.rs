//! The field with the target that a source is set to, which opens the sheet to pick another one. It
//! stands in the upper row of knobs, on the left of the one with the amount.

use crate::canvas::{Align, Canvas};
use crate::geometry::{Point, Rect, Size};
use crate::knob::{NAME, NAME_BASELINE, NUMBER, NUMBER_BASELINE};
use crate::layout::field_centre;
use crate::theme::{LABEL, LINE, ON_ACCENT, TEXT};
use crate::view::View;
use asd4op_engine::Target;
use asd4op_engine::heard::{Heard, Obstacle};
use asd4op_engine::reach::Mover;

const FIELD: Size = Size::new(136.0, 24.0);
/// From the middle of the field to the baseline of the target's name.
const BASELINE: f64 = 5.0;

fn field(mover: Mover, view: &View) -> Option<Rect> {
    Some(Rect::from_center_size(field_centre(mover, view)?, FIELD))
}

/// The source whose field is at a point.
pub(crate) fn field_at(at: Point, view: &View) -> Option<Mover> {
    let mut movers = view.target_fields().iter().copied();
    movers.find(|mover| field(*mover, view).is_some_and(|field| field.contains(at)))
}

/// Everything that a field shows, to tell whether it has changed: the target, what keeps it from
/// being heard, and whether the sheet is open for it.
pub(crate) fn shown_of(view: &View, mover: Mover) -> (Target, Option<Obstacle>, bool) {
    let target = mover.route(&view.patch).target;
    let obstacle = Heard::of(&view.patch).obstacle(mover);
    let is_open = view.choosing == Some(mover.target_param());
    (target, obstacle, is_open)
}

fn name(mover: Mover) -> &'static str {
    // As hosts call them.
    match mover.number() {
        1 => "target",
        _ => "target 2",
    }
}

pub(crate) fn draw(canvas: &mut Canvas, view: &View, mover: Mover) {
    let Some(field) = field(mover, view) else {
        return;
    };
    let (target, obstacle, is_open) = shown_of(view, mover);
    let middle = field.center();
    let mut text = |text: &str, below: f64, style, ink| {
        canvas.text(
            text,
            (middle.x, middle.y + below),
            Align::Centre,
            style,
            ink,
        );
    };
    text(name(mover), NAME_BASELINE, NAME, LABEL);
    if let Some(obstacle) = obstacle {
        text(obstacle.name(), NUMBER_BASELINE, NUMBER, LABEL);
    }
    let (ground, ink) = if is_open {
        (view.accent.colour(), ON_ACCENT)
    } else if obstacle.is_some() || target == Target::None {
        (LINE, LABEL)
    } else {
        (LINE, TEXT)
    };
    canvas.fill_rect(field, ground);
    let at = (middle.x, middle.y + BASELINE);
    canvas.text(target.name(), at, Align::Centre, NUMBER, ink);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::faces::embedded_fonts;

    #[test]
    fn every_target_and_every_reason_fits() {
        let fonts = embedded_fonts();
        for target in Target::working() {
            let width = fonts.width(target.name(), NUMBER);
            assert!(width + 16.0 < FIELD.width, "{}", target.name());
        }
        for obstacle in Obstacle::ALL {
            let width = fonts.width(obstacle.name(), NUMBER);
            assert!(width < FIELD.width, "{}", obstacle.name());
        }
    }
}
