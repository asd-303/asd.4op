//! The LFO's random levels on its page: an example of them, since every note has its own.

use super::lfo::{Line, SWING};
use super::lfo_steps::{CAPTION_BASELINE, length_text};
use crate::canvas::{Align, Canvas};
use crate::envelope::{PLOT_LEFT, PLOT_RIGHT, number_or_zero};
use crate::geometry::{Point, Rect};
use crate::switch::HEADER;
use crate::theme::{ACCENT_LINE, LABEL, LINE};
use crate::view::View;
use asd4op_engine::{LfoWave, Random};

const PLOT: Rect = Rect::new(PLOT_LEFT, 112.0, PLOT_RIGHT, 272.0);

/// The example is the same each time. This one uses the height well.
const SEED: u32 = 5;
const LEVELS: usize = 12;
/// Of each way between two levels that is not a straight line.
const PARTS: usize = 24;
const NOTE: &str = "every note has its own";

/// What the page says of the rate, while it shows random levels.
pub(super) fn shown_of(view: &View) -> Option<String> {
    let is_random = matches!(view.patch.lfo.wave(), LfoWave::Random(_));
    is_random.then(|| length_text(view, "level"))
}

/// The ends of the straight parts of the example, from 0 to [`LEVELS`] cycles to the right, and
/// -1..=1 upwards.
fn wave(random: Random, phase: f32) -> Vec<Point> {
    let phase = if phase.is_finite() {
        f64::from(phase / 360.0).rem_euclid(1.0)
    } else {
        0.0
    };
    let parts = match random {
        Random::Held => 1,
        Random::Smooth => PARTS,
    };
    let last = LEVELS as f64;
    let inner = (1..=parts * (LEVELS + 1))
        .map(|part| part as f64 / parts as f64 - phase)
        .filter(|x| *x > 0.0 && *x < last);
    let mut ends = vec![0.0];
    ends.extend(inner);
    ends.push(last);
    let of_part = |part: &[f64]| {
        // Just inside, so that both ends of a jump are there.
        let inside = 1e-6 * (part[1] - part[0]);
        [(part[0], inside), (part[1], -inside)]
            .map(|(x, by)| Point::new(x, random.at(SEED, x + by + phase).into()))
    };
    ends.windows(2).flat_map(of_part).collect()
}

/// Draws the example with the amount of the target.
pub(super) fn draw_random(
    canvas: &mut Canvas,
    view: &View,
    random: Random,
    amount: f64,
    line: Line,
) {
    let middle = PLOT.center().y;
    for y in [PLOT.y0, middle, PLOT.y1] {
        canvas.horizontal(PLOT.x0, PLOT.x1, y, 1.0, LINE);
    }
    let width = canvas.whole_width(ACCENT_LINE);
    let points = wave(random, view.patch.lfo.phase).into_iter().map(|place| {
        let x = PLOT.x0 + PLOT.width() * place.x / LEVELS as f64;
        let y = middle - SWING * PLOT.height() * amount * number_or_zero(place.y as f32);
        match random {
            // On whole pixels.
            Random::Held => Point::new(
                canvas.line_position(x, width),
                canvas.line_position(y, width),
            ),
            Random::Smooth => Point::new(x, y),
        }
    });
    let points: Vec<Point> = points.collect();
    line.draw(canvas, &points, PLOT.y1);
    let texts = [
        (PLOT.x0, Align::Left, length_text(view, "level")),
        (PLOT.x1, Align::Right, NOTE.to_string()),
    ];
    for (x, align, text) in texts {
        canvas.text(&text, (x, CAPTION_BASELINE), align, HEADER, LABEL);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_example_shows_that_the_levels_go_up_and_down() {
        let levels = wave(Random::Held, 0.0);
        assert_eq!(levels.len(), 2 * LEVELS);
        let highest = levels.iter().fold(-1.0, |most: f64, at| most.max(at.y));
        let lowest = levels.iter().fold(1.0, |least: f64, at| least.min(at.y));
        assert!(highest > 0.8 && lowest < -0.8, "{lowest} to {highest}");
        for pair in levels.chunks(2) {
            assert_eq!(pair[0].y, pair[1].y);
        }
    }

    #[test]
    fn it_begins_at_the_phase() {
        let levels = wave(Random::Held, 0.0);
        let later = wave(Random::Held, 90.0);
        assert_eq!((later[0].x, later[1].x), (0.0, 0.75));
        assert_eq!(later[1].y, levels[1].y);
        assert_eq!(later[2].y, levels[2].y);
        assert_eq!(wave(Random::Smooth, 360.0), wave(Random::Smooth, 0.0));
    }
}
