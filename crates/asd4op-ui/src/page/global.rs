//! The global page: what shapes the whole sound. The soft top, the shaper's curve with its drive and
//! dry/wet, the unison with its fixed start, and transpose, the voices and where notes stand between left
//! and right.

use crate::canvas::{Align, Canvas};
use crate::envelope::{LOOP_BASELINE, PLOT_LEFT, PLOT_RIGHT};
use crate::faces::MEDIUM;
use crate::geometry::Point;
use crate::layout::{PANEL_RADIUS, display_panel};
use crate::page::{Content, Press};
use crate::path::BezPath;
use crate::switch::{
    HEADER, HEADER_BASELINE, HEADER_LEFT, HEADER_RIGHT, draw_row, draw_switch, draw_switches,
    lefts, row_end, switch_at, switch_in_row,
};
use crate::text::{Fonts, Style};
use crate::theme::{ACCENT_LINE, LABEL, LINE, PANEL, TEXT};
use crate::view::{Knob, View};
use asd4op_engine::params::{SHAPER_CURVE, SHAPER_ON, SOFT_TOP, UNISON_FIXED_START};
use asd4op_engine::{Shaper, ShaperCurve};

const NAME: &str = "global";

pub(super) const CONTENT: Content = Content {
    name: NAME,
    knob_rows: |_| [SHAPER_AND_UNISON, GLOBAL],
    targets: &[],
    on: None,
    sliders: |_| Vec::new(),
    switches: &[],
    draw,
    differs: |before, after| shown(before) != shown(after),
    envelope: |_| None,
    press,
};

const SHAPER_AND_UNISON: &[Knob] = &[
    Knob::SHAPER_DRIVE,
    Knob::SHAPER_MIX,
    Knob::UNISON_VOICES,
    Knob::UNISON_DETUNE,
    Knob::UNISON_WIDTH,
];
const GLOBAL: &[Knob] = &[
    Knob::TRANSPOSE,
    Knob::VOICES,
    Knob::PAN,
    Knob::KEY_PAN,
    Knob::RANDOM_PAN,
];

/// What the panel draws: the shaper, whether the soft top is on, and whether the fixed start is, and is
/// heard.
fn shown(view: &View) -> (Shaper, bool, [bool; 2]) {
    let global = &view.patch.global;
    let is_on = global.unison.fixed_start;
    // As the knobs beside it, it does nothing to a note without copies.
    let start = [is_on, is_on && view.is_heard(Knob::UNISON_WIDTH)];
    (global.shaper, global.soft_top, start)
}

/// The switch beside the title. It has nothing to do with the shaper, whose switches are at the other end.
const SOFT_TOP_SWITCH: [&str; 1] = ["soft top"];
/// From the title to it.
const SOFT_TOP_GAP: f64 = 28.0;

/// The left end of that switch, and its right one.
fn soft_top_ends(fonts: &Fonts) -> ([f64; 1], f64) {
    let left = HEADER_LEFT + fonts.width(NAME, TITLE) + SOFT_TOP_GAP;
    let lefts = [left];
    (lefts, row_end(fonts, SOFT_TOP_SWITCH, lefts))
}

/// The switch of the unison, under the plot at the end where its knobs are, with its name before it.
const START_SWITCH: [&str; 1] = ["fixed start"];
const START_BASELINE: f64 = LOOP_BASELINE;
const START_GAP: f64 = 16.0;

/// The switches in the header: the curves, of which one is always on, and the shaper's own.
const SWITCHES: [&str; 4] = ["soft", "hard", "fold", "shaper"];
const SHAPER_SWITCH: usize = ShaperCurve::ALL.len();

fn press(at: Point, _: &View, fonts: &Fonts) -> Option<Press> {
    let (soft_top, right) = soft_top_ends(fonts);
    if switch_in_row(at, soft_top, right, HEADER_BASELINE).is_some() {
        return Some(Press::Flip(SOFT_TOP));
    }
    let start = lefts(fonts, START_SWITCH);
    if switch_in_row(at, start, HEADER_RIGHT, START_BASELINE).is_some() {
        return Some(Press::Flip(UNISON_FIXED_START));
    }
    match switch_at(at, fonts, SWITCHES)? {
        SHAPER_SWITCH => Some(Press::Flip(SHAPER_ON)),
        number => Some(Press::Set(SHAPER_CURVE, number as f64)),
    }
}

const TITLE: Style = Style::new(MEDIUM, 14.0);
/// The middle of the plot, where the input and the output are 0.
const MIDDLE: f64 = 192.0;
/// From the middle to full height.
const SWING: f64 = 76.0;
const STEPS: usize = 400;

fn draw(canvas: &mut Canvas, view: &View) {
    canvas.fill(display_panel(view).to_rounded_rect(PANEL_RADIUS), PANEL);
    canvas.text(
        NAME,
        (HEADER_LEFT, HEADER_BASELINE),
        Align::Left,
        TITLE,
        TEXT,
    );
    let (shaper, soft_top, [fixed_start, is_heard]) = shown(view);
    let accent = view.accent.colour();
    let [soft, hard, fold] = ShaperCurve::ALL.map(|curve| shaper.curve == curve);
    draw_switches(canvas, SWITCHES, [soft, hard, fold, shaper.on], accent);
    let (soft_top_left, _) = soft_top_ends(canvas.fonts());
    draw_row(
        canvas,
        soft_top_left,
        SOFT_TOP_SWITCH,
        [soft_top],
        accent,
        HEADER_BASELINE,
    );
    let [left] = lefts(canvas.fonts(), START_SWITCH);
    let text = if is_heard { TEXT } else { LABEL };
    let inks = fixed_start.then_some((view.ink(is_heard), text));
    draw_switch(canvas, (left, START_BASELINE), START_SWITCH[0], inks);
    let name_ends = (left - START_GAP, START_BASELINE);
    let name = Knob::UNISON_VOICES.name();
    canvas.text(name, name_ends, Align::Right, HEADER, LABEL);

    for y in [MIDDLE - SWING, MIDDLE + SWING] {
        canvas.horizontal(PLOT_LEFT, PLOT_RIGHT, y, 1.0, LINE);
    }
    canvas.horizontal(PLOT_LEFT, PLOT_RIGHT, MIDDLE, 1.0, LABEL);
    let centre = 0.5 * (PLOT_LEFT + PLOT_RIGHT);
    canvas.vertical(centre, MIDDLE - SWING, MIDDLE + SWING, 1.0, LINE);

    let ink = view.ink(shaper.on);
    let line = curve(&shaper);
    let width = canvas.whole_width(ACCENT_LINE);
    if shaper.on {
        canvas.glowing_stroke(line, ink, width);
    } else {
        canvas.stroke(line, ink, width);
    }
}

/// Where the shaper takes each input from one end to the other, dry and wet blended.
fn curve(shaper: &Shaper) -> BezPath {
    let gain = f64::from(shaper.gain());
    let mix = if shaper.mix.is_finite() {
        f64::from(shaper.mix.clamp(0.0, 1.0))
    } else {
        1.0
    };
    let point = |step: usize| {
        let x = 2.0 * step as f64 / STEPS as f64 - 1.0;
        let y = x + mix * (shaper.curve.shape(gain * x) - x);
        let across = PLOT_LEFT + (PLOT_RIGHT - PLOT_LEFT) * 0.5 * (x + 1.0);
        Point::new(across, MIDDLE - SWING * y)
    };
    let mut path = BezPath::new();
    path.move_to(point(0));
    for step in 1..=STEPS {
        path.line_to(point(step));
    }
    path
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::faces::embedded_fonts;

    #[test]
    fn the_header_has_room_for_all_switches() {
        let fonts = embedded_fonts();
        let (_, right) = soft_top_ends(&fonts);
        assert!(right + 40.0 < lefts(&fonts, SWITCHES)[0]);
        assert_eq!(
            SWITCHES[..SHAPER_SWITCH],
            ShaperCurve::ALL.map(ShaperCurve::name)
        );
    }

    #[test]
    fn the_curve_stays_in_the_plot() {
        for curve in ShaperCurve::ALL {
            for (drive, mix) in [(0.0, 1.0), (1.0, 1.0), (1.0, 0.5), (f32::NAN, f32::NAN)] {
                let shaper = Shaper {
                    on: true,
                    curve,
                    drive,
                    mix,
                };
                let path = curve_points(&shaper);
                assert!(
                    path.iter()
                        .all(|p| (MIDDLE - SWING..=MIDDLE + SWING).contains(&p.y))
                );
            }
        }
    }

    fn curve_points(shaper: &Shaper) -> Vec<Point> {
        let path = curve(shaper);
        path.elements()
            .iter()
            .filter_map(|e| e.end_point())
            .collect()
    }
}
