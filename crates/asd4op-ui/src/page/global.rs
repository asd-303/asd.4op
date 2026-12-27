//! The global page: what shapes the whole sound. The soft top, the shaper's curve with its drive and
//! dry/wet, the unison, and transpose, the voices and where notes stand between left and right.

use crate::canvas::{Align, Canvas};
use crate::envelope::{PLOT_LEFT, PLOT_RIGHT};
use crate::geometry::Point;
use crate::layout::{PANEL_RADIUS, display_panel};
use crate::page::{Content, Press};
use crate::path::BezPath;
use crate::switch::{
    HEADER_BASELINE, HEADER_LEFT, draw_row, draw_switches, row_end, switch_at, switch_in_row,
};
use crate::text::{Face, Fonts, Style};
use crate::theme::{LABEL, LINE, PANEL, TEXT};
use crate::view::{Knob, View};
use asd4op_engine::params::{SHAPER_CURVE, SHAPER_ON, SOFT_TOP};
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

/// What the panel draws: the shaper, and whether the soft top is on.
fn shown(view: &View) -> (Shaper, bool) {
    let global = &view.patch.global;
    (global.shaper, global.soft_top)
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

/// The switches in the header: the curves, of which one is always on, and the shaper's own.
const SWITCHES: [&str; 4] = ["soft", "hard", "fold", "shaper"];
const SHAPER_SWITCH: usize = ShaperCurve::ALL.len();

fn press(at: Point, _: &View, fonts: &Fonts) -> Option<Press> {
    let (lefts, right) = soft_top_ends(fonts);
    if switch_in_row(at, lefts, right, HEADER_BASELINE).is_some() {
        return Some(Press::Flip(SOFT_TOP));
    }
    match switch_at(at, fonts, SWITCHES)? {
        SHAPER_SWITCH => Some(Press::Flip(SHAPER_ON)),
        number => Some(Press::Set(SHAPER_CURVE, number as f64)),
    }
}

const TITLE: Style = Style::new(Face::Medium, 14.0);
/// The middle of the plot, where the input and the output are 0.
const MIDDLE: f64 = 204.0;
/// From the middle to full height.
const SWING: f64 = 80.0;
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
    let (shaper, soft_top) = shown(view);
    let accent = view.accent.colour();
    let [soft, hard, fold] = ShaperCurve::ALL.map(|curve| shaper.curve == curve);
    draw_switches(canvas, SWITCHES, [soft, hard, fold, shaper.on], accent);
    let (lefts, _) = soft_top_ends(canvas.fonts());
    draw_row(
        canvas,
        lefts,
        SOFT_TOP_SWITCH,
        [soft_top],
        accent,
        HEADER_BASELINE,
    );

    for y in [MIDDLE - SWING, MIDDLE + SWING] {
        canvas.horizontal(PLOT_LEFT, PLOT_RIGHT, y, 1.0, LINE);
    }
    canvas.horizontal(PLOT_LEFT, PLOT_RIGHT, MIDDLE, 1.0, LABEL);
    let centre = 0.5 * (PLOT_LEFT + PLOT_RIGHT);
    canvas.vertical(centre, MIDDLE - SWING, MIDDLE + SWING, 1.0, LINE);

    let ink = view.ink(shaper.on);
    let line = curve(&shaper);
    let width = canvas.accent_width();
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
    use crate::switch::lefts;

    #[test]
    fn the_header_has_room_for_all_switches() {
        let fonts = Fonts::new();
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
