//! The matrix page: what the player does, and the two targets each of it moves.

use crate::canvas::{Align, Canvas};
use crate::faces::{MEDIUM, REGULAR};
use crate::geometry::{Circle, Point, Rect, Size, Vec2};
use crate::knob::draw_typing;
use crate::layout::{PANEL_RADIUS, display_panel};
use crate::page::{Content, Press, Slider, target_ink, target_text};
use crate::switch::{HEADER_BASELINE, HEADER_LEFT};
use crate::text::Fonts;
use crate::text::Style;
use crate::theme::{ACCENT_LINE, LABEL, LINE, PANEL, TEXT};
use crate::view::{Knob, View, unit};
use asd4op_engine::heard::{Heard, Obstacle};
use asd4op_engine::params::{matrix_amount, matrix_target};
use asd4op_engine::reach::Mover;
use asd4op_engine::{MatrixSource, ROUTES, Target};

pub(super) const CONTENT: Content = Content {
    name: "matrix",
    knob_rows: |_| [&[], &[]],
    targets: &[],
    on: None,
    sliders,
    press,
    switches: &[],
    draw,
    differs,
    envelope: |_| None,
};

const TEXT_LEFT: f64 = HEADER_LEFT;
const ROWS_TOP: f64 = 106.0;
const ROW_HEIGHT: f64 = 82.0;

const SLOTS_LEFT: f64 = 420.0;
const SLOT_WIDTH: f64 = 236.0;
const BETWEEN_SLOTS: f64 = 24.0;
/// From the top of a row to that of the line with the target's name, and to the slider's line.
const NAME_TOP: f64 = 18.0;
const NAME_HEIGHT: f64 = 24.0;
const SLIDER_MIDDLE: f64 = 57.0;
/// How far around its line the slider can be grabbed.
const SLIDER_REACH: f64 = 11.0;
const NUMBER_WIDTH: f64 = 76.0;

const HANDLE: f64 = 5.0;
/// The way of the handle's middle leaves room for the handle at both ends.
const HANDLE_INSET: f64 = 6.0;
const HANDLE_WAY: f64 = SLOT_WIDTH - 2.0 * HANDLE_INSET;

const NAME: Style = Style::new(REGULAR, 14.0);

/// Every slot, as its source, its route and its top left corner.
fn slots() -> impl Iterator<Item = (MatrixSource, usize, Point)> {
    let rows = MatrixSource::ALL.into_iter().enumerate();
    rows.flat_map(|(row, source)| {
        (0..ROUTES).map(move |route| {
            let x = SLOTS_LEFT + (SLOT_WIDTH + BETWEEN_SLOTS) * route as f64;
            let y = ROWS_TOP + ROW_HEIGHT * row as f64;
            (source, route, Point::new(x, y))
        })
    })
}

fn name_line(corner: Point) -> Rect {
    let origin = corner + Vec2::new(0.0, NAME_TOP);
    Rect::from_origin_size(origin, Size::new(SLOT_WIDTH, NAME_HEIGHT))
}

fn target(view: &View, source: MatrixSource, route: usize) -> Target {
    view.patch.matrix.0[source as usize][route].target
}

fn slider(view: &View, source: MatrixSource, route: usize, corner: Point) -> Slider {
    let middle = corner.y + SLIDER_MIDDLE;
    let right = corner.x + SLOT_WIDTH;
    let line = name_line(corner);
    let number = Rect::new(right - NUMBER_WIDTH, line.y0 + 2.0, right, line.y1 - 2.0);
    Slider {
        knob: Knob::OfPage {
            param: matrix_amount(source, route),
            name: "amount",
        },
        grip: Rect::new(
            corner.x,
            middle - SLIDER_REACH,
            right,
            middle + SLIDER_REACH,
        ),
        // Without a target there is nothing to tell, and the line is all there to pick one.
        number: (target(view, source, route) != Target::None).then_some(number),
        way: HANDLE_WAY,
    }
}

fn sliders(view: &View) -> Vec<Slider> {
    slots()
        .map(|(source, route, corner)| slider(view, source, route, corner))
        .collect()
}

/// What keeps each slot from being heard.
fn obstacles(view: &View) -> Vec<Option<Obstacle>> {
    let heard = Heard::of(&view.patch);
    slots()
        .map(|(source, route, _)| heard.obstacle(Mover::Matrix(source, route)))
        .collect()
}

fn differs(before: &View, after: &View) -> bool {
    before.patch.matrix != after.patch.matrix || obstacles(before) != obstacles(after)
}

/// A press on the line with a target's name picks another one.
fn press(at: Point, _: &View, _: &Fonts) -> Option<Press> {
    let mut slots = slots();
    let (source, route, _) = slots.find(|(.., corner)| name_line(*corner).contains(at))?;
    Some(Press::ChooseTarget(matrix_target(source, route)))
}

fn draw(canvas: &mut Canvas, view: &View) {
    let panel = display_panel(view);
    canvas.fill(panel.to_rounded_rect(PANEL_RADIUS), PANEL);
    let title = Style::new(MEDIUM, 14.0);
    let at = (HEADER_LEFT, HEADER_BASELINE);
    canvas.text("matrix", at, Align::Left, title, TEXT);
    for (row, source) in MatrixSource::ALL.into_iter().enumerate() {
        let top = ROWS_TOP + ROW_HEIGHT * row as f64;
        let right = SLOTS_LEFT + 2.0 * SLOT_WIDTH + BETWEEN_SLOTS;
        canvas.horizontal(TEXT_LEFT, right, top, 1.0, LINE);
        let at = (TEXT_LEFT, top + ROW_HEIGHT / 2.0 + 5.0);
        canvas.text(source.name(), at, Align::Left, NAME, TEXT);
    }
    for ((source, route, corner), obstacle) in slots().zip(obstacles(view)) {
        draw_slot(canvas, view, (source, route, corner), obstacle);
    }
}

fn draw_slot(
    canvas: &mut Canvas,
    view: &View,
    (source, route, corner): (MatrixSource, usize, Point),
    obstacle: Option<Obstacle>,
) {
    let Slider { knob, number, .. } = slider(view, source, route, corner);
    let accent = view.accent.colour();
    let target = target(view, source, route);
    let ink = match target {
        Target::None => LABEL,
        _ => target_ink(obstacle),
    };
    let name = match target {
        Target::None => "no target".to_string(),
        _ => target_text(target, obstacle),
    };
    let baseline = name_line(corner).center().y + 5.0;
    canvas.text(&name, (corner.x, baseline), Align::Left, NAME, ink);

    let (left, right) = (corner.x, corner.x + SLOT_WIDTH);
    let y = corner.y + SLIDER_MIDDLE;
    let middle = left + SLOT_WIDTH / 2.0;
    canvas.horizontal(left, right, y, 1.0, LABEL);
    canvas.vertical(middle, y - 4.0, y + 4.0, 1.0, LABEL);
    let readout = &view.readouts[knob];
    let handle = left + HANDLE_INSET + HANDLE_WAY * unit(readout.position);
    if let Some(number) = number {
        let (from, to) = (middle.min(handle), middle.max(handle));
        let width = canvas.whole_width(ACCENT_LINE);
        let colour = view.ink(obstacle.is_none());
        canvas.horizontal(from, to, y, width, colour);
        if let Some(typing) = view.readouts.typing_at(knob) {
            draw_typing(canvas, number, Align::Right, typing, accent);
        } else {
            canvas.text(&readout.text, (right, baseline), Align::Right, NAME, TEXT);
        }
    }
    canvas.fill(Circle::new((handle, y), HANDLE), ink);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::faces::embedded_fonts;

    #[test]
    fn the_longest_name_and_number_fit_side_by_side() {
        let fonts = embedded_fonts();
        let room = SLOT_WIDTH - NUMBER_WIDTH;
        let beside_a_number = SLOT_WIDTH - fonts.width("−100 %", NAME) - 12.0;
        for target in Target::working() {
            let name = target.name();
            assert!(fonts.width(name, NAME) < room, "{name}");
            for obstacle in Obstacle::ALL {
                let text = target_text(target, Some(obstacle));
                assert!(fonts.width(&text, NAME) < beside_a_number, "{text}");
            }
        }
        assert!(fonts.width("−100 %", NAME) < NUMBER_WIDTH - 8.0);
        for source in MatrixSource::ALL {
            let room = SLOTS_LEFT - TEXT_LEFT;
            assert!(fonts.width(source.name(), NAME) < room, "{source:?}");
        }
    }
}
