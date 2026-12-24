//! The LFO page: three cycles of its wave or its steps, and everything it is set with.

use super::lfo_steps::{self, draw_steps, step_bars};
use crate::canvas::{Align, Canvas};
use crate::envelope::{PLOT_LEFT, PLOT_RIGHT, number_or_zero};
use crate::geometry::{Point, Rect, Size, Vec2};
use crate::layout::{PANEL_RADIUS, display_panel};
use crate::page::{Content, ON_SWITCH, Press, target_ink, target_text};
use crate::path::BezPath;
use crate::stroke::Stroke;
use crate::switch::{HEADER, HEADER_BASELINE, HEADER_LEFT, draw_switches, lefts, switch_at};
use crate::text::{Face, Fonts, Style};
use crate::theme::{Colour, LABEL, LINE, ON_ACCENT, PANEL, TEXT};
use crate::view::{Knob, View};
use asd4op_engine::heard::{Heard, Obstacle};
use asd4op_engine::params::{LFO_ON, LFO_SHAPE, LFO_STEPS_ON, LFO_SYNC, LFO_TARGET};
use asd4op_engine::reach::Mover;
use asd4op_engine::{Lfo, LfoRate, LfoShape};

pub(super) const CONTENT: Content = Content {
    name: "lfo",
    knob_rows,
    on: Some(LFO_ON),
    sliders: |_| Vec::new(),
    draw,
    differs,
    envelope: |_| None,
    press,
};

fn knob_rows(view: &View) -> [&'static [Knob]; 2] {
    let lfo = &view.patch.lfo;
    let knobs: &[Knob] = match (is_synced(lfo), lfo.steps.on) {
        (true, false) => &[
            Knob::LFO_SYNCED_RATE,
            Knob::LFO_AMOUNT,
            Knob::LFO_PHASE,
            Knob::LFO_FADE_IN,
        ],
        (true, true) => &[
            Knob::LFO_SYNCED_RATE,
            Knob::LFO_STEPS,
            Knob::LFO_AMOUNT,
            Knob::LFO_PHASE,
            Knob::LFO_FADE_IN,
        ],
        (false, false) => &[
            Knob::LFO_RATE,
            Knob::LFO_AMOUNT,
            Knob::LFO_PHASE,
            Knob::LFO_FADE_IN,
        ],
        (false, true) => &[
            Knob::LFO_RATE,
            Knob::LFO_STEPS,
            Knob::LFO_AMOUNT,
            Knob::LFO_PHASE,
            Knob::LFO_FADE_IN,
        ],
    };
    [&[], knobs]
}

fn is_synced(lfo: &Lfo) -> bool {
    matches!(lfo.rate, LfoRate::Synced { .. })
}

/// What keeps the LFO from being heard in its target, and whether it is heard at all: it may be off
/// or have no amount.
fn effect(view: &View) -> (Option<Obstacle>, bool) {
    let heard = Heard::of(&view.patch);
    (heard.obstacle(Mover::Lfo), heard.moves(Mover::Lfo))
}

fn differs(before: &View, after: &View) -> bool {
    // The rate and the fade-in are only on their knobs.
    let shown = |view: &View| {
        let lfo = view.patch.lfo;
        let wave = (lfo.on, lfo.shape, lfo.amount, lfo.phase);
        (wave, lfo.target, is_synced(&lfo), effect(view))
    };
    shown(before) != shown(after) || lfo_steps::shown_of(before) != lfo_steps::shown_of(after)
}

/// The last one is where every page has it.
const SWITCHES: [&str; 2] = ["sync", ON_SWITCH[0]];
const TITLE: Style = Style::new(Face::Medium, 14.0);
const ROW_TOP: f64 = 68.0;
const ROW_HEIGHT: f64 = 24.0;

/// The button with the name of the target, which opens the sheet of targets. It has room for the
/// reason why nothing is heard of it, so that it stays as wide.
const TARGET_LABEL: f64 = 346.0;
const TARGET: Rect = Rect::new(394.0, ROW_TOP, 574.0, ROW_TOP + ROW_HEIGHT);

const TILE: Size = Size::new(32.0, ROW_HEIGHT);
/// Between the shapes and the switches.
const SHAPES_GAP: f64 = 20.0;

/// What the LFO plays: a shape, or steps in place of one.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Wave {
    Shape(LfoShape),
    Steps,
}

/// The tile of each shape and that of the steps, on the left of the switches.
fn wave_tiles(fonts: &Fonts) -> [(Wave, Rect); 5] {
    let [sine, triangle, square, saw] = LfoShape::ALL.map(Wave::Shape);
    let waves = [sine, triangle, square, saw, Wave::Steps];
    let right = lefts(fonts, SWITCHES)[0] - SHAPES_GAP;
    let mut x = (right - waves.len() as f64 * TILE.width).round();
    waves.map(|wave| {
        let tile = Rect::from_origin_size((x, ROW_TOP), TILE);
        x += TILE.width;
        (wave, tile)
    })
}

fn press(at: Point, fonts: &Fonts) -> Option<Press> {
    if TARGET.contains(at) {
        return Some(Press::ChooseTarget(LFO_TARGET));
    }
    if switch_at(at, fonts, SWITCHES) == Some(0) {
        return Some(Press::Flip(LFO_SYNC));
    }
    let mut tiles = wave_tiles(fonts).into_iter();
    let (wave, _) = tiles.find(|(_, tile)| tile.contains(at))?;
    Some(match wave {
        Wave::Shape(shape) => {
            Press::SetBoth([(LFO_SHAPE, shape.number().into()), (LFO_STEPS_ON, 0.0)])
        }
        Wave::Steps => Press::Set(LFO_STEPS_ON, 1.0),
    })
}

const BASELINE: f64 = 352.0;
const HEIGHT: f64 = 236.0;
const MIDDLE: f64 = BASELINE - HEIGHT / 2.0;
/// At the whole amount. A little less than half the height, so the line stays between the grid
/// lines.
const SWING: f64 = HEIGHT * 0.45;
const CYCLES: f64 = 3.0;

fn draw(canvas: &mut Canvas, view: &View) {
    canvas.fill(display_panel(view).to_rounded_rect(PANEL_RADIUS), PANEL);
    let lfo = &view.patch.lfo;
    let accent = view.accent.colour();
    let (obstacle, moves) = effect(view);
    draw_header(canvas, lfo, obstacle, accent);
    // Lime is for what sounds.
    let colour = if moves { accent } else { LABEL };
    if let Some(bars) = step_bars(view) {
        draw_steps(canvas, view, &bars, colour);
        return;
    }
    draw_grid(canvas);

    // Below 0 the wave is upside down.
    let amount = number_or_zero(lfo.amount).clamp(-1.0, 1.0);
    let width = canvas.accent_width();
    let points = wave(lfo).into_iter().map(|place| {
        let x = PLOT_LEFT + (PLOT_RIGHT - PLOT_LEFT) * place.x / CYCLES;
        let y = MIDDLE - SWING * amount * place.y;
        if lfo.shape == LfoShape::Sine {
            Point::new(x, y)
        } else {
            // The straight parts are on whole pixels.
            Point::new(
                canvas.line_position(x, width),
                canvas.line_position(y, width),
            )
        }
    });
    let line: Vec<Point> = points.collect();
    let mut path = BezPath::new();
    path.move_to(line[0]);
    line[1..].iter().for_each(|point| path.line_to(*point));
    let mut below = path.clone();
    below.line_to((PLOT_RIGHT, BASELINE));
    below.line_to((PLOT_LEFT, BASELINE));
    below.close_path();
    canvas.fill(below, colour.with_alpha(0.13));
    if moves {
        canvas.glowing_stroke(path, accent, width);
    } else {
        canvas.stroke(path, colour, width);
    }
}

/// The corners of the wave, or enough of its points if it is round: from 0 to [`CYCLES`] to the
/// right, and -1..=1 upwards.
fn wave(lfo: &Lfo) -> Vec<Point> {
    let phase = if lfo.phase.is_finite() {
        f64::from(lfo.phase / 360.0).rem_euclid(1.0)
    } else {
        0.0
    };
    // The parts of a cycle between which the wave turns or jumps.
    let parts = match lfo.shape {
        LfoShape::Sine => 64,
        LfoShape::Triangle | LfoShape::Square => 2,
        LfoShape::Saw => 1,
    };
    // The place in the cycle at the left end, counted in parts.
    let start = phase * f64::from(parts);
    let inner = (1..=parts * (CYCLES as u32 + 1))
        .map(|part| (f64::from(part) - start) / f64::from(parts))
        .filter(|x| *x > 0.0 && *x < CYCLES);
    let mut ends = vec![0.0];
    ends.extend(inner);
    ends.push(CYCLES);
    let mut points = Vec::with_capacity(2 * ends.len());
    for part in ends.windows(2) {
        // Just inside, so that both ends of a jump are there.
        let inside = 1e-6 * (part[1] - part[0]);
        for (x, look) in [(part[0], part[0] + inside), (part[1], part[1] - inside)] {
            points.push(Point::new(x, lfo.shape.at(look + phase).into()));
        }
    }
    points
}

fn draw_grid(canvas: &mut Canvas) {
    const AXIS: Style = Style::new(Face::Regular, 11.0);
    for y in [BASELINE - HEIGHT, MIDDLE] {
        canvas.horizontal(PLOT_LEFT, PLOT_RIGHT, y, 1.0, LINE);
    }
    canvas.horizontal(PLOT_LEFT, PLOT_RIGHT, BASELINE, 1.0, LABEL);
    for (cycle, label) in ["0", "1", "2", "3 cycles"].into_iter().enumerate() {
        let x = PLOT_LEFT + (PLOT_RIGHT - PLOT_LEFT) * cycle as f64 / CYCLES;
        canvas.vertical(x, BASELINE, BASELINE + 6.0, 1.0, LABEL);
        // The last one would reach out of the panel.
        let (x, align) = if x < PLOT_RIGHT {
            (x, Align::Centre)
        } else {
            (x + 4.0, Align::Right)
        };
        canvas.text(label, (x, BASELINE + 19.0), align, AXIS, LABEL);
    }
}

fn draw_header(canvas: &mut Canvas, lfo: &Lfo, obstacle: Option<Obstacle>, accent: Colour) {
    let baseline = HEADER_BASELINE;
    let title = (HEADER_LEFT, baseline);
    canvas.text("lfo", title, Align::Left, TITLE, TEXT);
    let label = (TARGET_LABEL, baseline);
    canvas.text("target", label, Align::Left, HEADER, LABEL);
    canvas.fill_rect(TARGET, LINE);
    let name = (TARGET.center().x, baseline);
    let (text, ink) = (target_text(lfo.target, obstacle), target_ink(obstacle));
    canvas.text(&text, name, Align::Centre, HEADER, ink);

    let chosen = if lfo.steps.on {
        Wave::Steps
    } else {
        Wave::Shape(lfo.shape)
    };
    for (wave, tile) in wave_tiles(canvas.fonts()) {
        let ink = if wave == chosen {
            canvas.fill_rect(tile, accent);
            ON_ACCENT
        } else {
            LABEL
        };
        canvas.stroke_with(icon(wave, tile.center()), ink, Stroke::new(2.0));
    }
    draw_switches(canvas, SWITCHES, [is_synced(lfo), lfo.on], accent);
}

/// A drawing of the wave, 20 by 12 around a point.
fn icon(wave: Wave, middle: Point) -> BezPath {
    let at = |x: f64, y: f64| middle + Vec2::new(x, y);
    let corners: &[(f64, f64)] = match wave {
        Wave::Shape(LfoShape::Sine) => {
            let mut path = BezPath::new();
            path.move_to(at(-10.0, 0.0));
            path.curve_to(at(-7.0, -8.0), at(-3.0, -8.0), at(0.0, 0.0));
            path.curve_to(at(3.0, 8.0), at(7.0, 8.0), at(10.0, 0.0));
            return path;
        }
        Wave::Shape(LfoShape::Triangle) => &[(-10.0, 6.0), (-5.0, -6.0), (5.0, 6.0), (10.0, -6.0)],
        Wave::Shape(LfoShape::Square) => &[
            (-10.0, 6.0),
            (-10.0, -6.0),
            (0.0, -6.0),
            (0.0, 6.0),
            (10.0, 6.0),
            (10.0, -6.0),
        ],
        Wave::Shape(LfoShape::Saw) => &[
            (-10.0, 6.0),
            (-10.0, -6.0),
            (0.0, 6.0),
            (0.0, -6.0),
            (10.0, 6.0),
        ],
        Wave::Steps => &[
            (-10.0, 2.0),
            (-5.0, 2.0),
            (-5.0, -6.0),
            (0.0, -6.0),
            (0.0, 6.0),
            (5.0, 6.0),
            (5.0, -2.0),
            (10.0, -2.0),
        ],
    };
    let mut path = BezPath::new();
    path.move_to(at(corners[0].0, corners[0].1));
    for (x, y) in &corners[1..] {
        path.line_to(at(*x, *y));
    }
    path
}

#[cfg(test)]
mod tests {
    use super::*;
    use asd4op_engine::Target;

    #[test]
    fn the_header_has_room_for_everything() {
        let fonts = Fonts::new();
        assert!(HEADER_LEFT + fonts.width("lfo", TITLE) + 8.0 < TARGET_LABEL);
        assert!(TARGET_LABEL + fonts.width("target", HEADER) + 4.0 < TARGET.x0);
        for target in Target::working() {
            for obstacle in Obstacle::ALL {
                let text = target_text(target, Some(obstacle));
                assert!(fonts.width(&text, HEADER) + 16.0 < TARGET.width(), "{text}");
            }
        }
        let (_, first) = wave_tiles(&fonts)[0];
        assert!(TARGET.x1 + 20.0 < first.x0);
    }

    fn corners(shape: LfoShape, phase: f32) -> Vec<(f64, f64)> {
        let lfo = Lfo {
            shape,
            phase,
            ..Lfo::default()
        };
        let mut corners: Vec<(f64, f64)> = wave(&lfo)
            .iter()
            .map(|p| ((p.x * 1e3).round() / 1e3, (p.y * 1e3).round() / 1e3 + 0.0))
            .collect();
        corners.dedup();
        corners
    }

    #[test]
    fn three_cycles_begin_at_the_phase() {
        assert_eq!(
            corners(LfoShape::Saw, 0.0),
            [
                (0.0, 1.0),
                (1.0, -1.0),
                (1.0, 1.0),
                (2.0, -1.0),
                (2.0, 1.0),
                (3.0, -1.0)
            ]
        );
        assert_eq!(
            corners(LfoShape::Triangle, 0.0)[..3],
            [(0.0, -1.0), (0.5, 1.0), (1.0, -1.0)]
        );
        let square = corners(LfoShape::Square, 90.0);
        assert_eq!(square[..3], [(0.0, 1.0), (0.25, 1.0), (0.25, -1.0)]);
        assert_eq!(square[square.len() - 1], (3.0, 1.0));
        // A whole turn is none.
        for shape in LfoShape::ALL {
            assert_eq!(corners(shape, 360.0), corners(shape, 0.0));
        }
    }
}
