//! The filter page: how loud the filter leaves each frequency, and what it is set with.

use crate::canvas::{Align, Canvas};
use crate::envelope::{self, Owner, PLOT_LEFT, PLOT_RIGHT};
use crate::geometry::{Point, Rect};
use crate::layout::{PANEL_RADIUS, display_panel};
use crate::page::{Content, ON_SWITCH, Press, Slider};
use crate::path::BezPath;
use crate::switch::{HEADER_BASELINE, HEADER_LEFT, draw_switches, switch_at};
use crate::text::{Face, Fonts, Style};
use crate::theme::{LABEL, LINE, PANEL, TEXT};
use crate::view::{Knob, View};
use asd4op_engine::env::{EnvParams, EnvShape};
use asd4op_engine::params::{FILTER_ON, FILTER_STEEP, FILTER_TYPE};
use asd4op_engine::{FILTER_HZ_MAX, FILTER_HZ_MIN, FilterPatch, FilterType};

pub(super) const CONTENT: Content = Content {
    name: "filter",
    knob_rows: |_| [ENVELOPE, FILTER],
    targets: &[],
    on: Some(FILTER_ON),
    draw,
    differs,
    envelope: |view| view.filter_envelope.then_some(Owner::Filter),
    sliders,
    press,
};

const ENVELOPE: &[Knob] = &[
    Knob::FILTER_ATTACK,
    Knob::FILTER_DECAY,
    Knob::FILTER_SUSTAIN,
    Knob::FILTER_RELEASE,
    Knob::FILTER_BY_VELOCITY,
    Knob::FILTER_BY_KEY,
];
const FILTER: &[Knob] = &[
    Knob::FILTER_FREQUENCY,
    Knob::FILTER_RESONANCE,
    Knob::FILTER_DRIVE,
    Knob::FILTER_ENVELOPE,
];

fn differs(before: &View, after: &View) -> bool {
    if after.filter_envelope {
        return before.patch.filter != after.patch.filter;
    }
    // The drive and the envelope are only on their knobs.
    let shown = |view: &View| FilterPatch {
        drive: 0.0,
        env: EnvParams::default(),
        env_shape: EnvShape::default(),
        ..view.patch.filter
    };
    shown(before) != shown(after)
}

fn sliders(view: &View) -> Vec<Slider> {
    if view.filter_envelope {
        envelope::sliders(view, Owner::Filter)
    } else {
        Vec::new()
    }
}

/// The switches in the header: whether the panel shows the envelope, the types, of which one is
/// always on, the slope, and the switch of every page.
const SWITCHES: [&str; 7] = [
    "envelope",
    "low",
    "high",
    "band",
    "notch",
    "24 dB",
    ON_SWITCH[0],
];
const ENVELOPE_SWITCH: usize = 0;
const FIRST_TYPE: usize = 1;
const STEEP: usize = FIRST_TYPE + FilterType::ALL.len();

fn press(at: Point, _: &View, fonts: &Fonts) -> Option<Press> {
    match switch_at(at, fonts, SWITCHES)? {
        ENVELOPE_SWITCH => Some(Press::ShowEnvelope),
        STEEP => Some(Press::Flip(FILTER_STEEP)),
        number if number < STEEP => Some(Press::Set(FILTER_TYPE, (number - FIRST_TYPE) as f64)),
        _ => None,
    }
}

const TITLE: Style = Style::new(Face::Medium, 14.0);
const BASELINE: f64 = 276.0;
const HEIGHT: f64 = 166.0;
/// From the bottom of the plot to its top.
const RANGE_DB: f64 = 60.0;
/// How far up a frequency is that the filter leaves as loud as it was. Full resonance still
/// fits above.
const UNCHANGED: f64 = 0.62;
const STEPS: usize = 302;

/// How far along the plot a frequency is, 0..=1.
fn along(hz: f32) -> f64 {
    let octaves = |hz: f32| f64::from(hz / FILTER_HZ_MIN).log2();
    octaves(hz) / octaves(FILTER_HZ_MAX)
}

fn draw(canvas: &mut Canvas, view: &View) {
    canvas.fill(display_panel(view).to_rounded_rect(PANEL_RADIUS), PANEL);
    let filter = &view.patch.filter;
    let accent = view.accent.colour();
    let title = (HEADER_LEFT, HEADER_BASELINE);
    canvas.text("filter", title, Align::Left, TITLE, TEXT);
    let is = |filter_type| filter.filter_type == filter_type;
    let [low, high, band, notch] = FilterType::ALL.map(is);
    let on = [
        view.filter_envelope,
        low,
        high,
        band,
        notch,
        filter.steep,
        filter.on,
    ];
    draw_switches(canvas, SWITCHES, on, accent);
    if view.filter_envelope {
        envelope::draw_envelope(canvas, view, Owner::Filter, filter.on);
        return;
    }
    draw_grid(canvas);

    // What is too quiet for the plot leaves it through the bottom.
    let top = display_panel(view).y0;
    canvas.begin_clip(Rect::new(PLOT_LEFT, top, PLOT_RIGHT, BASELINE));
    let line = curve(filter);
    let mut below = line.clone();
    below.line_to((PLOT_RIGHT, BASELINE + HEIGHT));
    below.line_to((PLOT_LEFT, BASELINE + HEIGHT));
    below.close_path();
    canvas.fill(below, accent.with_alpha(0.13));
    if filter.envelope != 0.0 {
        // Where the envelope takes it, fainter the further away.
        for (level, opacity) in [(1.0, 0.25), (2.0 / 3.0, 0.4), (1.0 / 3.0, 0.6)] {
            let moved = FilterPatch {
                hz: filter.hz_at(level),
                ..*filter
            };
            canvas.stroke(curve(&moved), TEXT.with_alpha(opacity), 1.25);
        }
    }
    let width = canvas.accent_width();
    if filter.on {
        canvas.glowing_stroke(line, accent, width);
    } else {
        canvas.stroke(line, accent, width);
    }
    canvas.end_clip();
}

fn curve(filter: &FilterPatch) -> BezPath {
    let mut hz: Vec<f32> = (0..=STEPS)
        .map(|step| {
            let octaves = (FILTER_HZ_MAX / FILTER_HZ_MIN).log2();
            FILTER_HZ_MIN * (octaves * step as f32 / STEPS as f32).exp2()
        })
        .collect();
    // The tip of the curve is always a point of it, so it keeps its height while it moves.
    let tip = if filter.hz > FILTER_HZ_MIN {
        filter.hz.min(FILTER_HZ_MAX)
    } else {
        FILTER_HZ_MIN
    };
    let place = hz.partition_point(|hz| *hz < tip);
    hz.insert(place, tip);

    let point = |hz: f32| {
        Point::new(
            PLOT_LEFT + (PLOT_RIGHT - PLOT_LEFT) * along(hz),
            BASELINE - HEIGHT * height(filter.response(hz)),
        )
    };
    let mut path = BezPath::new();
    path.move_to(point(hz[0]));
    for hz in &hz[1..] {
        path.line_to(point(*hz));
    }
    path
}

/// How far up in the plot a loudness is. A little below the plot for all that is quieter.
fn height(gain: f32) -> f64 {
    const LOWEST: f64 = -0.1;
    if gain > 0.0 {
        (UNCHANGED + 20.0 * f64::from(gain).log10() / RANGE_DB).clamp(LOWEST, 1.0)
    } else {
        LOWEST
    }
}

const AXIS: Style = Style::new(Face::Regular, 11.0);
const AXIS_LABELS: [(f32, &str); 6] = [
    (50.0, "50"),
    (100.0, "100"),
    (500.0, "500"),
    (1000.0, "1k"),
    (5000.0, "5k"),
    (10_000.0, "10k Hz"),
];

fn draw_grid(canvas: &mut Canvas) {
    let unchanged = BASELINE - HEIGHT * UNCHANGED;
    canvas.horizontal(PLOT_LEFT, PLOT_RIGHT, unchanged, 1.0, LINE);
    canvas.horizontal(PLOT_LEFT, PLOT_RIGHT, BASELINE, 1.0, LABEL);
    for (hz, label) in AXIS_LABELS {
        let x = PLOT_LEFT + (PLOT_RIGHT - PLOT_LEFT) * along(hz);
        canvas.vertical(x, BASELINE, BASELINE + 6.0, 1.0, LABEL);
        canvas.text(label, (x, BASELINE + 19.0), Align::Centre, AXIS, LABEL);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::switch::lefts;

    #[test]
    fn the_header_has_room_for_all_switches() {
        let fonts = Fonts::new();
        let title = HEADER_LEFT + fonts.width("filter", TITLE);
        assert!(title + 20.0 < lefts(&fonts, SWITCHES)[0]);
        let types = FilterType::ALL.map(FilterType::name);
        assert_eq!(SWITCHES[FIRST_TYPE..STEEP], types);
    }

    #[test]
    fn full_resonance_stays_in_the_plot() {
        for filter_type in FilterType::ALL {
            for steep in [false, true] {
                let filter = FilterPatch {
                    filter_type,
                    steep,
                    resonance: 1.0,
                    ..FilterPatch::default()
                };
                assert!(height(filter.response(filter.hz)) < 0.97);
            }
        }
    }

    #[test]
    fn odd_values_stay_near_the_plot() {
        for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -1.0, 0.0] {
            assert!((-0.1..=1.0).contains(&height(value)), "{value}");
        }
    }
}
