//! The LFO page: three cycles of its shape, its steps, or an example of its random levels, and
//! everything it is set with.

use super::lfo_random::{self, draw_random};
use super::lfo_steps::{self, draw_steps, step_bars};
use crate::canvas::{Align, Canvas};
use crate::envelope::{PLOT_LEFT, PLOT_RIGHT, number_or_zero};
use crate::faces::{MEDIUM, REGULAR};
use crate::geometry::{Point, Rect, Size, Vec2};
use crate::layout::{PANEL_RADIUS, display_panel};
use crate::page::{Content, ON_SWITCH, Press};
use crate::path::BezPath;
use crate::stroke::Stroke;
use crate::switch::{HEADER_BASELINE, HEADER_LEFT, draw_switches, lefts, switch_at};
use crate::text::{Fonts, Style};
use crate::theme::{ACCENT_LINE, Colour, LABEL, LINE, ON_ACCENT, PANEL, TEXT};
use crate::view::{Knob, View};
use asd4op_engine::heard::Heard;
use asd4op_engine::params::{LFO_ON, LFO_RANDOM, LFO_SHAPE, LFO_STEPS_ON, LFO_SYNC};
use asd4op_engine::reach::Mover;
use asd4op_engine::{Lfo, LfoRate, LfoShape, LfoWave, Random};

pub(super) const CONTENT: Content = Content {
    name: "lfo",
    knob_rows,
    targets: &[Mover::Lfo, Mover::LfoSecond],
    on: Some(LFO_ON),
    sliders: |_| Vec::new(),
    switches: &[],
    draw,
    differs,
    envelope: |_| None,
    press,
};

/// What it moves above, and how it moves below. The steps come last, so that nothing else changes its
/// place with them.
fn knob_rows(view: &View) -> [&'static [Knob]; 2] {
    let lfo = &view.patch.lfo;
    let how: &[Knob] = match (is_synced(lfo), lfo.wave()) {
        (true, LfoWave::Steps) => &[
            Knob::LFO_SYNCED_RATE,
            Knob::LFO_PHASE,
            Knob::LFO_FADE_IN,
            Knob::LFO_STEPS,
        ],
        (true, _) => &[Knob::LFO_SYNCED_RATE, Knob::LFO_PHASE, Knob::LFO_FADE_IN],
        (false, LfoWave::Steps) => &[
            Knob::LFO_RATE,
            Knob::LFO_PHASE,
            Knob::LFO_FADE_IN,
            Knob::LFO_STEPS,
        ],
        (false, _) => &[Knob::LFO_RATE, Knob::LFO_PHASE, Knob::LFO_FADE_IN],
    };
    [&[Knob::LFO_AMOUNT, Knob::LFO_AMOUNT_2], how]
}

fn is_synced(lfo: &Lfo) -> bool {
    matches!(lfo.rate, LfoRate::Synced { .. })
}

/// Whether anything is heard of the LFO, and the amount that its wave is drawn with: the first
/// target's, unless only the second one is heard.
fn drawn_amount(view: &View) -> (bool, f64) {
    let heard = Heard::of(&view.patch);
    let [first, second] = [Mover::Lfo, Mover::LfoSecond].map(|mover| heard.moves(mover));
    let [own, other] = view.patch.lfo.routes().map(|route| route.amount);
    let amount = if second && !first { other } else { own };
    (first || second, number_or_zero(amount).clamp(-1.0, 1.0))
}

fn differs(before: &View, after: &View) -> bool {
    // The rate of a shape and the fade-in are only on their knobs.
    let shown = |view: &View| {
        let lfo = &view.patch.lfo;
        let wave = (lfo.on, lfo.wave(), is_synced(lfo), lfo.phase);
        (wave, drawn_amount(view), lfo_random::shown_of(view))
    };
    shown(before) != shown(after) || lfo_steps::shown_of(before) != lfo_steps::shown_of(after)
}

/// The last one is where every page has it.
const SWITCHES: [&str; 2] = ["sync", ON_SWITCH[0]];
const TITLE: Style = Style::new(MEDIUM, 14.0);
const ROW_TOP: f64 = 68.0;

const TILE: Size = Size::new(32.0, 24.0);
/// Between the waves and the switches.
const WAVES_GAP: f64 = 20.0;

/// The tile of each wave, on the left of the switches.
fn wave_tiles(fonts: &Fonts) -> [(LfoWave, Rect); 7] {
    let [sine, triangle, square, saw] = LfoShape::ALL.map(LfoWave::Shape);
    let [held, smooth] = Random::ALL.map(LfoWave::Random);
    let waves = [sine, triangle, square, saw, held, smooth, LfoWave::Steps];
    let right = lefts(fonts, SWITCHES)[0] - WAVES_GAP;
    let mut x = (right - waves.len() as f64 * TILE.width).round();
    waves.map(|wave| {
        let tile = Rect::from_origin_size((x, ROW_TOP), TILE);
        x += TILE.width;
        (wave, tile)
    })
}

fn press(at: Point, _: &View, fonts: &Fonts) -> Option<Press> {
    if switch_at(at, fonts, SWITCHES) == Some(0) {
        return Some(Press::Flip(LFO_SYNC));
    }
    let mut tiles = wave_tiles(fonts).into_iter();
    let (wave, _) = tiles.find(|(_, tile)| tile.contains(at))?;
    let (steps, random) = match wave {
        LfoWave::Shape(_) => (0.0, 0.0),
        LfoWave::Steps => (1.0, 0.0),
        LfoWave::Random(random) => (0.0, random.number().into()),
    };
    let mut settings = vec![(LFO_STEPS_ON, steps), (LFO_RANDOM, random)];
    if let LfoWave::Shape(shape) = wave {
        settings.insert(0, (LFO_SHAPE, shape.number().into()));
    }
    Some(Press::SetAll(settings))
}

const BASELINE: f64 = 276.0;
const HEIGHT: f64 = 164.0;
const MIDDLE: f64 = BASELINE - HEIGHT / 2.0;
/// At the whole amount, as a share of the plot's height. A little less than half, so the line stays
/// between the grid lines.
pub(super) const SWING: f64 = 0.45;
const CYCLES: f64 = 3.0;

fn draw(canvas: &mut Canvas, view: &View) {
    canvas.fill(display_panel(view).to_rounded_rect(PANEL_RADIUS), PANEL);
    let lfo = &view.patch.lfo;
    let accent = view.accent.colour();
    draw_header(canvas, lfo, accent);
    // Below 0 the wave is upside down.
    let (moves, amount) = drawn_amount(view);
    let line = Line {
        colour: view.ink(moves),
        glows: moves,
    };
    if let Some(bars) = step_bars(view) {
        draw_steps(canvas, view, &bars, line.colour);
        return;
    }
    if let LfoWave::Random(random) = lfo.wave() {
        draw_random(canvas, view, random, amount, line);
        return;
    }
    draw_grid(canvas);
    let width = canvas.whole_width(ACCENT_LINE);
    let points = wave(lfo).into_iter().map(|place| {
        let x = PLOT_LEFT + (PLOT_RIGHT - PLOT_LEFT) * place.x / CYCLES;
        let y = MIDDLE - SWING * HEIGHT * amount * place.y;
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
    let points: Vec<Point> = points.collect();
    line.draw(canvas, &points, BASELINE);
}

/// How the line of a wave looks.
#[derive(Clone, Copy)]
pub(super) struct Line {
    colour: Colour,
    glows: bool,
}

impl Line {
    /// Draws it from point to point across the plot, with the area under it down to `baseline`.
    pub(super) fn draw(self, canvas: &mut Canvas, points: &[Point], baseline: f64) {
        let Some((first, rest)) = points.split_first() else {
            return;
        };
        let mut path = BezPath::new();
        path.move_to(*first);
        rest.iter().for_each(|point| path.line_to(*point));
        let mut below = path.clone();
        below.line_to((PLOT_RIGHT, baseline));
        below.line_to((PLOT_LEFT, baseline));
        below.close_path();
        canvas.fill(below, self.colour.with_alpha(0.13));
        let width = canvas.whole_width(ACCENT_LINE);
        if self.glows {
            canvas.glowing_stroke(path, self.colour, width);
        } else {
            canvas.stroke(path, self.colour, width);
        }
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
    const AXIS: Style = Style::new(REGULAR, 11.0);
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

fn draw_header(canvas: &mut Canvas, lfo: &Lfo, accent: Colour) {
    let title = (HEADER_LEFT, HEADER_BASELINE);
    canvas.text("lfo", title, Align::Left, TITLE, TEXT);
    let chosen = lfo.wave();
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
fn icon(wave: LfoWave, middle: Point) -> BezPath {
    let at = |x: f64, y: f64| middle + Vec2::new(x, y);
    let corners: &[(f64, f64)] = match wave {
        LfoWave::Shape(LfoShape::Sine) => {
            let mut path = BezPath::new();
            path.move_to(at(-10.0, 0.0));
            path.curve_to(at(-7.0, -8.0), at(-3.0, -8.0), at(0.0, 0.0));
            path.curve_to(at(3.0, 8.0), at(7.0, 8.0), at(10.0, 0.0));
            return path;
        }
        LfoWave::Random(Random::Smooth) => {
            let mut path = BezPath::new();
            path.move_to(at(-10.0, 4.0));
            path.curve_to(at(-8.0, 4.0), at(-8.0, -5.0), at(-5.5, -5.0));
            path.curve_to(at(-3.0, -5.0), at(-3.5, 1.0), at(-1.0, 1.0));
            path.curve_to(at(1.0, 1.0), at(1.0, -2.0), at(3.0, -2.0));
            path.curve_to(at(6.0, -2.0), at(5.5, 5.0), at(10.0, 5.0));
            return path;
        }
        LfoWave::Shape(LfoShape::Triangle) => {
            &[(-10.0, 6.0), (-5.0, -6.0), (5.0, 6.0), (10.0, -6.0)]
        }
        LfoWave::Shape(LfoShape::Square) => &[
            (-10.0, 6.0),
            (-10.0, -6.0),
            (0.0, -6.0),
            (0.0, 6.0),
            (10.0, 6.0),
            (10.0, -6.0),
        ],
        LfoWave::Shape(LfoShape::Saw) => &[
            (-10.0, 6.0),
            (-10.0, -6.0),
            (0.0, 6.0),
            (0.0, -6.0),
            (10.0, 6.0),
        ],
        LfoWave::Random(Random::Held) => &[
            (-10.0, 5.0),
            (-6.0, 5.0),
            (-6.0, -3.0),
            (-2.0, -3.0),
            (-2.0, 1.0),
            (2.0, 1.0),
            (2.0, -6.0),
            (6.0, -6.0),
            (6.0, 3.0),
            (10.0, 3.0),
        ],
        LfoWave::Steps => &[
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
    use crate::faces::embedded_fonts;

    #[test]
    fn the_header_has_room_for_everything() {
        let fonts = embedded_fonts();
        let (_, first) = wave_tiles(&fonts)[0];
        assert!(HEADER_LEFT + fonts.width("lfo", TITLE) + 20.0 < first.x0);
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
