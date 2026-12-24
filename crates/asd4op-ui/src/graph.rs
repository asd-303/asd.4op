//! The algorithm as a graph of operators, and the sheet of all algorithms.

use crate::canvas::{Align, Canvas};
use crate::layout::{GRAPH_PANEL, PANEL_RADIUS};
use crate::sheet::{Sheet, TILE_TEXT};
use crate::text::{Face, Style};
use crate::theme::{BACKGROUND, Colour, KNOB, LABEL, LINE, ON_ACCENT, PANEL, TEXT};
use crate::view::{Copying, Display, View, unit};
use asd4op_engine::algorithm::algorithm;
use asd4op_engine::heard::Heard;
use asd4op_engine::{Algorithm, NUM_ALGORITHMS, NUM_OPS, OpPatch};
use std::f64::consts::{FRAC_PI_2, TAU};
use vello_cpu::kurbo::{Arc, BezPath, Circle, Line, Point, Rect, Shape, Size, Vec2};

pub(crate) const OPERATOR_NAMES: [&str; NUM_OPS] = ["A", "B", "C", "D"];

/// Places of operators A to D in each algorithm's drawing, as columns from the left and rows
/// from the bottom. In the order of the engine's table.
static PLACES: [[(f64, f64); NUM_OPS]; NUM_ALGORITHMS] = [
    [(0.0, 0.0), (0.0, 1.0), (0.0, 2.0), (0.0, 3.0)],
    [(0.5, 0.0), (0.5, 1.0), (0.0, 2.0), (1.0, 2.0)],
    [(0.5, 0.0), (0.0, 1.0), (1.0, 1.0), (1.0, 2.0)],
    [(1.0, 0.0), (0.0, 1.0), (1.0, 1.0), (2.0, 1.0)],
    [(0.0, 0.0), (1.0, 0.0), (0.5, 1.0), (0.5, 2.0)],
    [(0.0, 0.0), (0.0, 1.0), (1.0, 0.0), (1.0, 1.0)],
    [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (1.0, 2.0)],
    [(0.0, 0.0), (1.5, 0.0), (1.0, 1.0), (2.0, 1.0)],
    [(0.0, 0.0), (1.0, 0.0), (2.0, 0.0), (1.0, 1.0)],
    [(0.0, 0.0), (1.0, 0.0), (2.0, 0.0), (2.0, 1.0)],
    [(0.0, 0.0), (1.0, 0.0), (2.0, 0.0), (3.0, 0.0)],
];

/// The places of an algorithm's operators around the middle of its drawing, in units of
/// `spacing`, with y pointing down.
fn places(number: u8, spacing: impl Fn(f64) -> Vec2) -> [Vec2; NUM_OPS] {
    let places = &PLACES[(number as usize).clamp(1, NUM_ALGORITHMS) - 1];
    let last = |of: fn(&(f64, f64)) -> f64| places.iter().map(of).fold(0.0, f64::max);
    let (columns, rows) = (last(|p| p.0), last(|p| p.1));
    let spacing = spacing(columns);
    places.map(|(column, row)| {
        Vec2::new(
            (column - columns / 2.0) * spacing.x,
            (rows / 2.0 - row) * spacing.y,
        )
    })
}

/// Every modulator and the operator it modulates.
fn connections(algorithm: &Algorithm) -> impl Iterator<Item = (usize, usize)> {
    (0..NUM_OPS).flat_map(move |to| {
        (0..NUM_OPS)
            .filter(move |from| algorithm.mods[to] & (1 << from) != 0)
            .map(move |from| (from, to))
    })
}

const DISC_RADIUS: f64 = 20.0;
const RING_RADIUS: f64 = 27.0;
const RING_WIDTH: f64 = 4.0;
/// From the middle of an operator to the outside of its ring.
const OPERATOR_RADIUS: f64 = RING_RADIUS + RING_WIDTH / 2.0;
/// The line that everything heard runs into.
const OUTPUT_Y: f64 = 428.0;
/// How strongly an operator that is off is still visible.
const OFF_OPACITY: f32 = 0.4;

const STEPPER_TOP: f64 = 450.0;
const STEPPER_SIZE: f64 = 40.0;

/// The middle of each operator in the graph.
pub(crate) fn operator_centres(number: u8) -> [Point; NUM_OPS] {
    let middle = Point::new(GRAPH_PANEL.center().x, 234.0);
    // Four operators side by side have to stand closer together to fit.
    let spacing = |columns: f64| Vec2::new(if columns > 2.0 { 58.0 } else { 70.0 }, 88.0);
    places(number, spacing).map(|place| middle + place)
}

/// The operator whose disc or ring is at a point.
pub(crate) fn operator_at(at: Point, view: &View) -> Option<usize> {
    let centres = operator_centres(view.patch.algorithm);
    centres
        .iter()
        .position(|c| c.distance(at) <= OPERATOR_RADIUS)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stepper {
    Previous,
    /// The algorithm's name, which opens and closes the sheet.
    Name,
    Next,
}

pub(crate) fn stepper_at(at: Point) -> Option<Stepper> {
    let row = Rect::new(
        GRAPH_PANEL.x0,
        STEPPER_TOP,
        GRAPH_PANEL.x1,
        STEPPER_TOP + STEPPER_SIZE,
    );
    if !row.contains(at) {
        None
    } else if at.x < row.x0 + STEPPER_SIZE {
        Some(Stepper::Previous)
    } else if at.x < row.x1 - STEPPER_SIZE {
        Some(Stepper::Name)
    } else {
        Some(Stepper::Next)
    }
}

/// The wires' widths, from a modulator that is just heard to one at its full level.
const THINNEST_WIRE: f64 = 1.5;
const THICKEST_WIRE: f64 = 6.0;

/// The loop of an operator's feedback: a circle over the edge of its ring, clear of the wires that
/// come from above and of an operator beside it.
const LOOP_MIDDLE: Vec2 = Vec2::new(22.0, -20.0);
const LOOP_RADIUS: f64 = 8.5;
const LOOP_WIDTH: f64 = 2.5;

/// What the graph says of a sound beside the operators' own settings.
#[derive(Clone, Debug, PartialEq)]
struct Flow {
    /// Every modulator, the operator it modulates, and how wide their wire is if anything is heard
    /// of it.
    wires: Vec<(usize, usize, Option<f64>)>,
    /// Whether each operator has feedback, and whether that is heard.
    feedback: [Option<bool>; NUM_OPS],
    /// The operators that are heard by themselves.
    carriers: [bool; NUM_OPS],
}

impl Flow {
    fn of(view: &View) -> Self {
        let heard = Heard::of(&view.patch);
        let wire = |(from, to): (usize, usize)| {
            let level = unit(view.patch.ops[from].level);
            let width = THINNEST_WIRE + (THICKEST_WIRE - THINNEST_WIRE) * level;
            (from, to, heard.wire(from, to).then_some(width))
        };
        Self {
            wires: connections(view.algorithm()).map(wire).collect(),
            feedback: std::array::from_fn(|x| heard.feedback(x)),
            carriers: std::array::from_fn(|x| heard.carrier(x)),
        }
    }
}

/// Everything that the graph draws, to tell whether it has changed.
pub(crate) fn shown_of(view: &View) -> impl PartialEq + use<> {
    let shown = |op: OpPatch| (op.on, op.level, op.fixed, op.ratio);
    let ops = view.patch.ops.map(shown);
    (view.patch.algorithm, ops, Flow::of(view), view.copying)
}

/// The colour of a line of the graph that something is heard of, or nothing.
fn line_colour(heard: bool) -> Colour {
    if heard { LABEL } else { LINE }
}

/// The part of the loop that is outside of the operator's ring.
fn feedback_loop(centre: Point) -> Arc {
    let away = LOOP_MIDDLE.hypot();
    let reach = OPERATOR_RADIUS;
    let half_hidden =
        (away * away + LOOP_RADIUS * LOOP_RADIUS - reach * reach) / (2.0 * away * LOOP_RADIUS);
    let hidden = 2.0 * half_hidden.acos();
    let inwards = (-LOOP_MIDDLE).atan2();
    Arc::new(
        centre + LOOP_MIDDLE,
        (LOOP_RADIUS, LOOP_RADIUS),
        inwards + hidden / 2.0,
        TAU - hidden,
        0.0,
    )
}

pub(crate) fn draw_graph(canvas: &mut Canvas, view: &View) {
    canvas.fill(GRAPH_PANEL.to_rounded_rect(PANEL_RADIUS), PANEL);
    let accent = view.accent.colour();
    let algorithm = view.algorithm();
    let centres = operator_centres(view.patch.algorithm);
    let mut flow = Flow::of(view);

    // Those that carry something lie over the others where they meet.
    flow.wires.sort_by_key(|(.., width)| width.is_some());
    for (from, to, width) in flow.wires {
        let below = Vec2::new(0.0, OPERATOR_RADIUS);
        let wire = Line::new(centres[from] + below, centres[to] - below);
        let colour = line_colour(width.is_some());
        canvas.stroke(wire, colour, width.unwrap_or(THINNEST_WIRE));
    }
    for (centre, heard) in centres.iter().zip(flow.feedback) {
        if let Some(heard) = heard {
            canvas.stroke(feedback_loop(*centre), line_colour(heard), LOOP_WIDTH);
        }
    }
    let width = canvas.accent_width();
    let (left, right) = (GRAPH_PANEL.x0 + 20.0, GRAPH_PANEL.x1 - 20.0);
    let output = canvas.horizontal_line(left, right, OUTPUT_Y, width);
    let (mut sounding, mut silent) = (BezPath::new(), BezPath::new());
    for (x, centre) in centres.iter().enumerate() {
        if algorithm.carriers & (1 << x) != 0 {
            let top = centre.y + OPERATOR_RADIUS;
            let line = canvas.vertical_line(centre.x, top, OUTPUT_Y, width);
            let lines = if flow.carriers[x] {
                &mut sounding
            } else {
                &mut silent
            };
            lines.extend(line.path_elements(0.1));
        }
    }
    // The silent lines come first, so they do not cut into the glow of the output.
    if sounding.is_empty() {
        silent.extend(output.path_elements(0.1));
        canvas.fill(silent, LINE);
    } else {
        canvas.fill(silent, LINE);
        sounding.extend(output.path_elements(0.1));
        canvas.glowing_fill(sounding, accent, width);
    }

    let on_operator = !matches!(view.display, Display::Page(_));
    for (x, centre) in centres.into_iter().enumerate() {
        let selected = on_operator && x == view.operator();
        draw_operator(canvas, x, centre, &view.patch.ops[x], selected, accent);
    }
    if let Some(copying) = &view.copying {
        draw_copying(canvas, copying, &centres);
    }
    draw_stepper(canvas, view);
}

/// The operator that is copied, under the pointer, and a ring around the one it would be copied
/// to.
fn draw_copying(canvas: &mut Canvas, copying: &Copying, centres: &[Point; NUM_OPS]) {
    if let Some(to) = copying.to {
        canvas.stroke(Circle::new(centres[to], RING_RADIUS), TEXT, RING_WIDTH);
    }
    // The pointer may be anywhere, but the graph only draws in its panel.
    let room = GRAPH_PANEL.inset(-COPY_RADIUS);
    let at = Point::new(
        copying.at.x.clamp(room.x0, room.x1),
        copying.at.y.clamp(room.y0, room.y1),
    );
    canvas.fill(Circle::new(at, COPY_RADIUS), TEXT);
    let letter = Style::new(Face::Medium, 14.0);
    let name = OPERATOR_NAMES[copying.from];
    canvas.text(name, (at.x, at.y + 5.0), Align::Centre, letter, BACKGROUND);
}

const COPY_RADIUS: f64 = 12.0;

fn draw_operator(
    canvas: &mut Canvas,
    index: usize,
    centre: Point,
    op: &OpPatch,
    selected: bool,
    accent: Colour,
) {
    canvas.stroke(Circle::new(centre, RING_RADIUS), LINE, RING_WIDTH);
    let level = if op.on { unit(op.level) } else { 0.0 };
    if level > 0.0 {
        let ring = Arc::new(
            centre,
            (RING_RADIUS, RING_RADIUS),
            -FRAC_PI_2,
            level * TAU,
            0.0,
        );
        if selected {
            let ring = canvas.outline(ring, RING_WIDTH);
            canvas.glowing_fill(ring, accent, RING_WIDTH);
        } else {
            canvas.stroke(ring, LABEL, RING_WIDTH);
        }
    }

    let (disc, ink) = if selected {
        (accent, ON_ACCENT)
    } else {
        (KNOB, TEXT)
    };
    // The colours are mixed here, not drawn see-through, so the disc does not shine through
    // its own letter.
    let shown = |colour: Colour| {
        if op.on {
            colour
        } else {
            PANEL.lerp_rect(colour, OFF_OPACITY)
        }
    };
    let circle = Circle::new(centre, DISC_RADIUS);
    if selected && op.on {
        canvas.glowing_fill(circle, accent, 2.0 * DISC_RADIUS);
    } else {
        canvas.fill(circle, shown(disc));
    }
    let ratio = if op.fixed {
        "Hz".to_string()
    } else if op.ratio.fract() == 0.0 {
        format!("{:.0}", op.ratio)
    } else {
        format!("{:.1}", op.ratio)
    };
    let letter = Style::new(Face::Medium, 16.0);
    let small = Style::new(Face::Regular, 11.0);
    let name = OPERATOR_NAMES[index];
    let at = (centre.x, centre.y);
    canvas.text(name, at, Align::Centre, letter, shown(ink));
    let at = (centre.x, centre.y + 12.0);
    canvas.text(&ratio, at, Align::Centre, small, shown(ink));
}

fn draw_stepper(canvas: &mut Canvas, view: &View) {
    let chevron = Style::new(Face::Regular, 22.0);
    let baseline = STEPPER_TOP + 27.0;
    let left = GRAPH_PANEL.x0 + STEPPER_SIZE / 2.0;
    let right = GRAPH_PANEL.x1 - STEPPER_SIZE / 2.0;
    canvas.text("‹", (left, baseline), Align::Centre, chevron, TEXT);
    canvas.text("›", (right, baseline), Align::Centre, chevron, TEXT);
    let number = view.patch.algorithm.clamp(1, NUM_ALGORITHMS as u8);
    let colour = if view.display == Display::Algorithms {
        view.accent.colour()
    } else {
        TEXT
    };
    let name = match view.copying {
        None => format!("algorithm {number}"),
        Some(Copying { from, to, .. }) => {
            let from = OPERATOR_NAMES[from];
            to.map_or(format!("copy {from}"), |to| {
                format!("copy {from} to {}", OPERATOR_NAMES[to])
            })
        }
    };
    canvas.text(
        &name,
        (GRAPH_PANEL.center().x, STEPPER_TOP + 24.0),
        Align::Centre,
        Style::new(Face::Regular, 13.0),
        colour,
    );
}

/// The algorithms' tiles, and one more that carries the maker's mark.
fn sheet(view: &View) -> Sheet {
    Sheet::new(view, NUM_ALGORITHMS + 1, 4)
}

/// The number of the algorithm whose tile is at a point.
pub(crate) fn algorithm_at(at: Point, view: &View) -> Option<u8> {
    let index = sheet(view).tile_at(at)?;
    (index < NUM_ALGORITHMS).then_some(index as u8 + 1)
}

pub(crate) fn draw_sheet(canvas: &mut Canvas, view: &View) {
    let chosen = usize::from(view.patch.algorithm).clamp(1, NUM_ALGORITHMS) - 1;
    sheet(view).draw(canvas, view, Some(chosen), |canvas, index, tile, ink| {
        if index < NUM_ALGORITHMS {
            draw_tile(canvas, tile, index as u8 + 1, ink);
        } else {
            draw_maker_tile(canvas, tile);
        }
    });
}

fn draw_tile(canvas: &mut Canvas, tile: Rect, number: u8, ink: Colour) {
    const NODE: f64 = 11.0;
    let middle = tile.center();
    let at = (middle.x - 45.0, middle.y + 5.0);
    canvas.text(&number.to_string(), at, Align::Centre, TILE_TEXT, ink);

    let middle = middle + Vec2::new(14.0, 0.0);
    let nodes = places(number, |_| Vec2::new(18.0, 17.0)).map(|place| middle + place);
    for (from, to) in connections(algorithm(number)) {
        canvas.stroke(Line::new(nodes[from], nodes[to]), ink, 1.5);
    }
    for node in nodes {
        canvas.fill_rect(Rect::from_center_size(node, Size::new(NODE, NODE)), ink);
    }
}

fn draw_maker_tile(canvas: &mut Canvas, tile: Rect) {
    const NAME: &str = "ASD.303";
    const MARK: f64 = 58.0;
    const GAP: f64 = 12.0;
    canvas.fill_rect(tile, TEXT);
    let width = MARK + GAP + canvas.fonts().width(NAME, TILE_TEXT);
    let left = tile.center().x - width / 2.0;
    let centre = Point::new(left + MARK / 2.0, tile.center().y);
    let at = (left + MARK + GAP, centre.y + 5.0);
    canvas.text(NAME, at, Align::Left, TILE_TEXT, BACKGROUND);

    // The mark is drawn on a grid of 64 units: two rings around two rows of three squares,
    // with a bar between the rows.
    let unit = MARK / 64.0;
    canvas.stroke(Circle::new(centre, 27.0 * unit), BACKGROUND, 5.0 * unit);
    canvas.stroke(Circle::new(centre, 21.0 * unit), BACKGROUND, unit);
    let mut squares = BezPath::new();
    let mut add = |x: f64, y: f64, width: f64, height: f64| {
        let origin = centre + Vec2::new(x, y) * unit;
        let rect = Rect::from_origin_size(origin, Size::new(width, height) * unit);
        squares.extend(rect.path_elements(0.1));
    };
    for y in [-12.0, 5.5] {
        for x in [-11.0, -3.5, 4.0] {
            add(x, y, 6.5, 6.5);
        }
    }
    add(-11.0, -0.8, 21.5, 1.6);
    canvas.fill(squares, BACKGROUND);
}

#[cfg(test)]
mod tests {
    use super::*;
    use vello_cpu::kurbo::ParamCurveNearest;

    #[test]
    fn operators_have_room_in_every_algorithm() {
        for number in 1..=NUM_ALGORITHMS as u8 {
            let centres = operator_centres(number);
            for (i, a) in centres.iter().enumerate() {
                let reach = Circle::new(*a, OPERATOR_RADIUS);
                let bounds = reach.bounding_box();
                assert_eq!(bounds.intersect(GRAPH_PANEL), bounds, "algorithm {number}");
                assert!(bounds.y1 < OUTPUT_Y, "algorithm {number}");
                // The choice of colours hangs over the top of the panel.
                assert!(bounds.y0 > 72.0, "algorithm {number}");
                for b in &centres[i + 1..] {
                    let apart = a.distance(*b);
                    assert!(apart >= 2.0 * OPERATOR_RADIUS, "algorithm {number}");
                }
            }
        }
    }

    #[test]
    fn the_loop_of_the_feedback_touches_nothing_but_its_own_operator() {
        let reach = LOOP_RADIUS + LOOP_WIDTH / 2.0;
        for number in 1..=NUM_ALGORITHMS as u8 {
            let centres = operator_centres(number);
            for (x, centre) in centres.iter().enumerate() {
                let middle = *centre + LOOP_MIDDLE;
                // The choice of colours hangs over the top of the panel.
                assert!(middle.y - reach > 72.0, "algorithm {number}");
                for (_, other) in centres.iter().enumerate().filter(|(y, _)| *y != x) {
                    let apart = middle.distance(*other);
                    assert!(apart > OPERATOR_RADIUS + reach, "algorithm {number}");
                }
                for (from, to) in connections(algorithm(number)) {
                    let below = Vec2::new(0.0, OPERATOR_RADIUS);
                    let wire = Line::new(centres[from] + below, centres[to] - below);
                    let nearest = ParamCurveNearest::nearest(&wire, middle, 0.1);
                    let distance = nearest.distance_sq.sqrt();
                    assert!(distance > reach + THICKEST_WIRE / 2.0, "algorithm {number}");
                }
            }
        }
        // Its ends are on the edge of the ring.
        let ends = feedback_loop(Point::ORIGIN);
        for angle in [ends.start_angle, ends.start_angle + ends.sweep_angle] {
            let end = ends.center + Vec2::from_angle(angle) * LOOP_RADIUS;
            assert!((end.to_vec2().hypot() - OPERATOR_RADIUS).abs() < 1e-9);
        }
    }

    #[test]
    fn modulators_stand_above_what_they_modulate() {
        for number in 1..=NUM_ALGORITHMS as u8 {
            let centres = operator_centres(number);
            for (from, to) in connections(algorithm(number)) {
                let gap = centres[to].y - centres[from].y;
                assert!(gap > 2.0 * OPERATOR_RADIUS, "algorithm {number}");
            }
        }
    }

    #[test]
    fn no_wire_runs_through_another_operator() {
        for number in 1..=NUM_ALGORITHMS as u8 {
            let centres = operator_centres(number);
            for (from, to) in connections(algorithm(number)) {
                let wire = Line::new(centres[from], centres[to]);
                for (x, centre) in centres.iter().enumerate() {
                    if x != from && x != to {
                        let nearest = ParamCurveNearest::nearest(&wire, *centre, 0.1);
                        let distance = nearest.distance_sq.sqrt();
                        assert!(distance >= OPERATOR_RADIUS, "algorithm {number}");
                    }
                }
            }
        }
    }
}
