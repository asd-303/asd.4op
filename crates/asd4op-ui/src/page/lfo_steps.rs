//! The LFO's steps on its page: a bar for each, which the user draws up or down from the middle.

use crate::canvas::{Align, Canvas};
use crate::envelope::{PLOT_LEFT, PLOT_RIGHT, number_or_zero};
use crate::faces::REGULAR;
use crate::geometry::Rect;
use crate::page::Page;
use crate::switch::HEADER;
use crate::text::Style;
use crate::theme::{Colour, LABEL, LINE, TEXT};
use crate::value::shown;
use crate::view::{Display, Knob, View};
use crate::wave::Bars;
use asd4op_engine::params::{Kind, LFO_STEP_BASE};
use asd4op_engine::{LfoRate, LfoWave};

const PLOT: Rect = Rect::new(PLOT_LEFT, 112.0, PLOT_RIGHT, 256.0);
const NUMBERS: Style = Style::new(REGULAR, 11.0);
const NUMBERS_BASELINE: f64 = PLOT.y1 + 17.0;
/// The line that says how long a step is, and which one the pointer is on.
pub(super) const CAPTION_BASELINE: f64 = 299.0;
/// How high the bar of a step at 0 is, so that it is there to be seen.
const LEVEL_LINE: f64 = 2.0;

/// The bars, while the page shows them.
pub fn step_bars(view: &View) -> Option<Bars> {
    let lfo = &view.patch.lfo;
    let is_there = view.display == Display::Page(Page::Lfo) && view.targets.is_none();
    (is_there && lfo.wave() == LfoWave::Steps).then(|| Bars {
        plot: PLOT,
        count: lfo.steps.played().len(),
    })
}

/// The id of the parameter that holds a step's level.
pub(crate) fn step_param(place: usize) -> usize {
    LFO_STEP_BASE + place
}

/// The level that a height stands for, in whole percent, as it reads.
pub(crate) fn step_level(bars: &Bars, y: f64) -> f64 {
    let share = (bars.plot.y1 - y) / bars.plot.height();
    ((2.0 * share - 1.0).clamp(-1.0, 1.0) * 100.0).round() / 100.0
}

/// What the page says about the length of `one` part of the wave, such as a step: with the rate as its
/// knob writes it.
pub(super) fn length_text(view: &View, one: &str) -> String {
    match view.patch.lfo.rate {
        LfoRate::Synced { .. } => {
            let length = &view.readouts[Knob::LFO_SYNCED_RATE].text;
            format!("one {one} lasts {length}")
        }
        LfoRate::Free { .. } => {
            let rate = &view.readouts[Knob::LFO_RATE].text;
            format!("{one}s at {rate}")
        }
    }
}

/// Everything that [`draw_steps`] shows, to tell whether it has changed.
pub(super) fn shown_of(view: &View) -> impl PartialEq + use<> {
    let lfo = &view.patch.lfo;
    (lfo.wave() == LfoWave::Steps).then(|| (lfo.steps, length_text(view, "step"), view.step))
}

/// `colour` is that of the bars.
pub(super) fn draw_steps(canvas: &mut Canvas, view: &View, bars: &Bars, colour: Colour) {
    let lfo = &view.patch.lfo;
    let middle = PLOT.center().y;
    for y in [PLOT.y0, middle, PLOT.y1] {
        canvas.horizontal(PLOT_LEFT, PLOT_RIGHT, y, 1.0, LINE);
    }
    for (place, level) in lfo.steps.played().iter().enumerate() {
        let room = bars.bar(place);
        let level = number_or_zero(*level).clamp(-1.0, 1.0);
        let end = middle - PLOT.height() / 2.0 * level;
        let (top, bottom) = if (end - middle).abs() < LEVEL_LINE {
            (middle - LEVEL_LINE / 2.0, middle + LEVEL_LINE / 2.0)
        } else {
            (end.min(middle), end.max(middle))
        };
        let pointed = view.step == Some(place);
        let bar = canvas.on_whole_pixels(Rect::new(room.x0, top, room.x1, bottom));
        canvas.fill_rect(bar, if pointed { TEXT } else { colour });
        let number = (place + 1).to_string();
        let at = (room.center().x, NUMBERS_BASELINE);
        let ink = if pointed { TEXT } else { LABEL };
        canvas.text(&number, at, Align::Centre, NUMBERS, ink);
    }
    let at = (PLOT_LEFT, CAPTION_BASELINE);
    canvas.text(&length_text(view, "step"), at, Align::Left, HEADER, LABEL);
    let pointed = view.step.and_then(|place| {
        let level = lfo.steps.played().get(place)?;
        let level = shown(Kind::SignedPercent, f64::from(*level));
        Some((format!("step {}", place + 1), level))
    });
    if let Some((name, level)) = pointed {
        let at = (PLOT_RIGHT, CAPTION_BASELINE);
        canvas.text(&level, at, Align::Right, HEADER, TEXT);
        // The longest level has room, so that the name stands still.
        let at = (PLOT_RIGHT - 58.0, CAPTION_BASELINE);
        canvas.text(&name, at, Align::Right, HEADER, LABEL);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::faces::embedded_fonts;

    /// Of the piece in which the upright screen shows the text, 186 wide.
    #[test]
    fn the_longest_text_about_the_length_has_room() {
        let fonts = embedded_fonts();
        for text in ["one level lasts 2 bars D", "levels at 20.00 Hz"] {
            assert!(fonts.width(text, HEADER) + 20.0 < 186.0, "{text}");
        }
    }

    #[test]
    fn the_longest_level_has_room() {
        let fonts = embedded_fonts();
        assert!(fonts.width("−100 %", HEADER) + 6.0 < 58.0);
    }
}
