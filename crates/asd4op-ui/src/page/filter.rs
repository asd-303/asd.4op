//! The filter page: how loud the filter leaves each frequency, and what it is set with. The saturation
//! after it is here too, and works without it.

use crate::canvas::{Align, Canvas};
use crate::envelope::{self, BASELINE, HEIGHT, LOOP_BASELINE, Owner, PLOT_LEFT, PLOT_RIGHT};
use crate::faces::{MEDIUM, REGULAR};
use crate::geometry::{Point, Rect};
use crate::layout::{PANEL_RADIUS, display_panel};
use crate::page::{Content, ON_SWITCH, Press, Slider};
use crate::path::BezPath;
use crate::switch::{
    HEADER, HEADER_BASELINE, HEADER_LEFT, HEADER_RIGHT, draw_row, draw_switches, lefts, lefts_from,
    row_end, switch_at, switch_in_row,
};
use crate::text::{Fonts, Style};
use crate::theme::{ACCENT_LINE, LABEL, LINE, PANEL, TEXT};
use crate::view::{Knob, View};
use asd4op_engine::env::{EnvParams, EnvShape};
use asd4op_engine::params::{
    FILTER_LADDER, FILTER_ON, FILTER_SATURATION, FILTER_SATURATION_CURVE, FILTER_STEEP,
};
use asd4op_engine::reach::movers;
use asd4op_engine::{FILTER_HZ_MAX, FILTER_HZ_MIN, FilterPatch, FilterType, SaturationCurve};

pub(super) const CONTENT: Content = Content {
    name: "filter",
    knob_rows: |_| [ENVELOPE, FILTER],
    targets: &[],
    on: Some(FILTER_ON),
    switches: &[Knob::FILTER_LADDER, Knob::FILTER_SATURATION_CURVE],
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
    Knob::FILTER_SATURATION,
    Knob::FILTER_ENVELOPE,
];

fn differs(before: &View, after: &View) -> bool {
    if kinds(before) != kinds(after) {
        return true;
    }
    if after.filter_envelope {
        return before.patch.filter != after.patch.filter;
    }
    // The drive, the saturation and the envelope are only on their knobs.
    let shown = |view: &View| FilterPatch {
        drive: 0.0,
        saturation: 0.0,
        env: EnvParams::default(),
        env_shape: EnvShape::default(),
        ..view.patch.filter
    };
    shown(before) != shown(after)
        || saturates(before) != saturates(after)
        || unknown_curve(before) != unknown_curve(after)
}

fn sliders(view: &View) -> Vec<Slider> {
    if view.filter_envelope {
        envelope::sliders(view, Owner::Filter)
    } else {
        Vec::new()
    }
}

/// The switches in the header: whether the panel shows the envelope, the kinds of filter, of which one is
/// always on, and the switch of every page.
const SWITCHES: [&str; 7] = [
    "envelope",
    "low",
    "high",
    "band",
    "notch",
    "ladder",
    ON_SWITCH[0],
];
const ENVELOPE_SWITCH: usize = 0;
const FIRST_TYPE: usize = 1;
const LADDER: usize = FIRST_TYPE + FilterType::ALL.len();

/// The name of the ladder. With a number of poles from a newer asd.4op, which is kept until a kind is
/// chosen, it has that number. The filter then plays as one of the types. Beside the envelope there is no room
/// for it, because the values of its points stand there.
fn ladder_name(view: &View) -> String {
    let poles = &view.readouts[Knob::FILTER_LADDER].text;
    match poles.strip_prefix("off ") {
        Some(number) if !view.filter_envelope => format!("{} {number}", SWITCHES[LADDER]),
        _ => SWITCHES[LADDER].to_string(),
    }
}

/// The names of the header's switches, and which are on.
fn kinds(view: &View) -> ([String; SWITCHES.len()], [bool; SWITCHES.len()]) {
    let filter = &view.patch.filter;
    let mut names = SWITCHES.map(str::to_string);
    names[LADDER] = ladder_name(view);
    let is_ladder = filter.ladder > 0;
    let is = |filter_type| !is_ladder && filter.filter_type == filter_type;
    let [low, high, band, notch] = FilterType::ALL.map(is);
    let envelope = view.filter_envelope;
    let on = [envelope, low, high, band, notch, is_ladder, filter.on];
    (names, on)
}

/// Under the plot, where the envelope has its loop, are the slope and the curve of the saturation. A
/// type has two slopes, and the ladder one for each of its poles.
const ROW_BASELINE: f64 = LOOP_BASELINE;
const SLOPES: [&str; 2] = ["12 dB", "24 dB"];
const POLES: [&str; 4] = ["1", "2", "3", "4 poles"];
const CURVES: [&str; SaturationCurve::ALL.len()] = ["soft", "warm", "hard", "fold"];
/// Between the name of the curves and what follows it.
const CURVES_GAP: f64 = 16.0;

/// The number of the switch at a point of the row, if it is one of these from the left end on.
fn slope_at<const N: usize>(at: Point, fonts: &Fonts, names: [&str; N]) -> Option<usize> {
    let lefts = lefts_from(fonts, names, HEADER_LEFT);
    let right = row_end(fonts, names, lefts);
    switch_in_row(at, lefts, right, ROW_BASELINE)
}

/// Whether the saturation bends anything, now or when a source moves it. Only then its curve matters.
fn saturates(view: &View) -> bool {
    let mut movers = movers(FILTER_SATURATION, &view.patch);
    view.patch.filter.saturation > 0.0 || movers.any(|(_, amount)| amount != 0.0)
}

/// What stands for a curve from a newer asd.4op, which is kept until another is chosen.
fn unknown_curve(view: &View) -> Option<&str> {
    let text = view.readouts[Knob::FILTER_SATURATION_CURVE].text.as_str();
    (!text.is_empty() && !CURVES.contains(&text)).then_some(text)
}

/// Where the header's switches begin, with some room before them.
pub(crate) fn switches_left(view: &View) -> f64 {
    let is_named_by_number = ladder_name(view) != SWITCHES[LADDER];
    if is_named_by_number { 452.0 } else { 480.0 }
}

/// Where the name before the curves begins, with some room, unless the envelope is there. It is the same
/// while they are not shown, so that nothing moves under a finger that turns up the saturation.
pub(crate) fn curves_left(view: &View) -> Option<f64> {
    let is_named_by_number = unknown_curve(view).is_some();
    let left = if is_named_by_number { 528.0 } else { 600.0 };
    (!view.filter_envelope).then_some(left)
}

/// Where the switches of the slope or the poles have ended.
pub(crate) const SLOPES_RIGHT: f64 = 500.0;

fn press(at: Point, view: &View, fonts: &Fonts) -> Option<Press> {
    let (names, _) = kinds(view);
    match switch_at(at, fonts, names.each_ref().map(String::as_str)) {
        Some(ENVELOPE_SWITCH) => return Some(Press::ShowEnvelope),
        Some(LADDER) => return Some(Press::Ladder),
        Some(number) => {
            let filter_type = FilterType::ALL.get(number - FIRST_TYPE)?;
            return Some(Press::FilterType(*filter_type));
        }
        None if view.filter_envelope => return None,
        None => {}
    }
    if view.patch.filter.ladder > 0 {
        if let Some(number) = slope_at(at, fonts, POLES) {
            return Some(Press::Set(FILTER_LADDER, number as f64 + 1.0));
        }
    } else if let Some(number) = slope_at(at, fonts, SLOPES) {
        return Some(Press::Set(FILTER_STEEP, number as f64));
    }
    let curves = lefts(fonts, CURVES);
    let number = switch_in_row(at, curves, HEADER_RIGHT, ROW_BASELINE)?;
    saturates(view).then_some(Press::Set(FILTER_SATURATION_CURVE, number as f64))
}

fn draw_under_plot(canvas: &mut Canvas, view: &View) {
    let accent = view.accent.colour();
    let filter = &view.patch.filter;
    if filter.ladder > 0 {
        let lefts = lefts_from(canvas.fonts(), POLES, HEADER_LEFT);
        let on = std::array::from_fn(|n| n + 1 == usize::from(filter.ladder));
        draw_row(canvas, lefts, POLES, on, accent, ROW_BASELINE);
    } else {
        let lefts = lefts_from(canvas.fonts(), SLOPES, HEADER_LEFT);
        let on = [!filter.steep, filter.steep];
        draw_row(canvas, lefts, SLOPES, on, accent, ROW_BASELINE);
    }
    if !saturates(view) {
        return;
    }
    let unknown = unknown_curve(view);
    let is = |curve| unknown.is_none() && filter.saturation_curve == curve;
    let lefts = lefts(canvas.fonts(), CURVES);
    let on = SaturationCurve::ALL.map(is);
    draw_row(canvas, lefts, CURVES, on, accent, ROW_BASELINE);
    let mut right = lefts[0] - CURVES_GAP;
    if let Some(text) = unknown {
        canvas.text(text, (right, ROW_BASELINE), Align::Right, HEADER, TEXT);
        right -= canvas.fonts().width(text, HEADER) + CURVES_GAP;
    }
    let name = Knob::FILTER_SATURATION.name();
    canvas.text(name, (right, ROW_BASELINE), Align::Right, HEADER, LABEL);
}

const TITLE: Style = Style::new(MEDIUM, 14.0);
/// From the bottom of the plot to its top.
const RANGE_DB: f64 = 60.0;
/// How far up a frequency is that the filter leaves as loud as it was. Full resonance of the types still
/// fits above.
const UNCHANGED: f64 = 0.62;
/// How high the line goes for what is louder than the plot has room for. That is over its top, where the
/// line is cut off.
const HIGHEST: f64 = 1.2;
/// The line is cut off so far over the plot. The glow of all that fits has room there.
const OVER_PLOT: f64 = 8.0;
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
    let (names, on) = kinds(view);
    draw_switches(canvas, names.each_ref().map(String::as_str), on, accent);
    if view.filter_envelope {
        let sounds = view.filter_envelope_is_heard();
        envelope::draw_envelope(canvas, view, Owner::Filter, sounds);
        return;
    }
    draw_grid(canvas);
    draw_under_plot(canvas, view);

    // What is too quiet for the plot leaves it through the bottom, and what is too loud through the top.
    let top = BASELINE - HEIGHT - OVER_PLOT;
    canvas.begin_clip(Rect::new(PLOT_LEFT, top, PLOT_RIGHT, BASELINE));
    let ink = view.ink(filter.on);
    let line = curve(filter);
    let mut below = line.clone();
    below.line_to((PLOT_RIGHT, BASELINE + HEIGHT));
    below.line_to((PLOT_LEFT, BASELINE + HEIGHT));
    below.close_path();
    canvas.fill(below, ink.with_alpha(0.13));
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
    let width = canvas.whole_width(ACCENT_LINE);
    if filter.on {
        canvas.glowing_stroke(line, ink, width);
    } else {
        canvas.stroke(line, ink, width);
    }
    canvas.end_clip();
}

/// The line of the response. Where a ladder sounds by itself its peak has no end, so it goes out of the plot.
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

    let response = filter.responses();
    let point = |hz: f32| {
        Point::new(
            PLOT_LEFT + (PLOT_RIGHT - PLOT_LEFT) * along(hz),
            BASELINE - HEIGHT * height(response(hz)),
        )
    };
    let mut path = BezPath::new();
    path.move_to(point(hz[0]));
    for hz in &hz[1..] {
        path.line_to(point(*hz));
    }
    path
}

/// How far up in the plot a loudness is. A little below the plot for all that is quieter, and over it for
/// what is louder.
fn height(gain: f32) -> f64 {
    const LOWEST: f64 = -0.1;
    if gain > 0.0 {
        (UNCHANGED + 20.0 * f64::from(gain).log10() / RANGE_DB).clamp(LOWEST, HIGHEST)
    } else {
        LOWEST
    }
}

const AXIS: Style = Style::new(REGULAR, 11.0);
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
    use crate::faces::embedded_fonts;
    use asd4op_engine::params::{LAST_LADDER, LAST_SATURATION_CURVE};

    #[test]
    fn the_header_has_room_for_all_switches() {
        let fonts = embedded_fonts();
        let title = HEADER_LEFT + fonts.width("filter", TITLE);
        let unknown = format!("ladder ({LAST_LADDER})");
        let mut names = SWITCHES;
        names[LADDER] = &unknown;
        assert!(title + 20.0 < lefts(&fonts, names)[0]);
        assert_eq!(
            SWITCHES[FIRST_TYPE..LADDER],
            FilterType::ALL.map(FilterType::name)
        );
    }

    #[test]
    fn the_row_under_the_plot_has_room_for_all_switches() {
        let fonts = embedded_fonts();
        let end_of =
            |names: [&str; 4]| row_end(&fonts, names, lefts_from(&fonts, names, HEADER_LEFT));
        let curve = format!("warm ({LAST_SATURATION_CURVE})");
        let texts = ["saturation", &curve].map(|text| fonts.width(text, HEADER) + CURVES_GAP);
        let left = lefts(&fonts, CURVES)[0] - texts.iter().sum::<f64>();
        assert!(end_of(POLES) + 40.0 < left);
        assert_eq!(CURVES, SaturationCurve::ALL.map(SaturationCurve::name));
    }

    /// The upright screen shows the header and the row in pieces.
    #[test]
    fn the_pieces_of_the_switches_cut_nothing_off() {
        let fonts = embedded_fonts();
        let new = |id| asd4op_engine::params::param(id).in_new_sound();
        let mut view = crate::Controls::new(crate::Accent::default()).view(&new);
        view.patch.filter.saturation = 0.5;
        let header_left = |view: &View| {
            let (names, _) = kinds(view);
            lefts(&fonts, names.each_ref().map(String::as_str))[0]
        };
        let name = fonts.width("saturation", HEADER) + CURVES_GAP;
        let curves = lefts(&fonts, CURVES)[0] - name;
        assert!(switches_left(&view) + 4.0 < header_left(&view));
        assert!(curves_left(&view).unwrap() + 4.0 < curves);

        view.readouts[Knob::FILTER_LADDER].text = format!("off ({LAST_LADDER})");
        let unknown = format!("warm ({LAST_SATURATION_CURVE})");
        let number = fonts.width(&unknown, HEADER) + CURVES_GAP;
        view.readouts[Knob::FILTER_SATURATION_CURVE].text = unknown;
        assert!(switches_left(&view) + 4.0 < header_left(&view));
        assert!(curves_left(&view).unwrap() + 4.0 < curves - number);

        let poles = lefts_from(&fonts, POLES, HEADER_LEFT);
        assert!(row_end(&fonts, POLES, poles) + 4.0 < SLOPES_RIGHT);
    }

    #[test]
    fn full_resonance_of_the_types_stays_in_the_plot() {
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

    fn highest(filter: &FilterPatch) -> f64 {
        let path = curve(filter);
        let ends = path.elements().iter().filter_map(|e| e.end_point());
        let top = ends.map(|end| end.y).fold(f64::INFINITY, f64::min);
        (BASELINE - top) / HEIGHT
    }

    #[test]
    fn the_line_leaves_the_plot_at_the_top_while_the_ladder_sounds_by_itself() {
        for ladder in 1..=4 {
            for (resonance, sounds) in [(0.0, false), (0.5, false), (0.7, true), (1.0, true)] {
                let filter = FilterPatch {
                    ladder,
                    resonance,
                    ..FilterPatch::default()
                };
                let over = highest(&filter) > 1.0 + OVER_PLOT / HEIGHT;
                assert_eq!(over, sounds, "{ladder} poles at {resonance}");
            }
        }
    }

    #[test]
    fn odd_values_stay_near_the_plot() {
        for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -1.0, 0.0] {
            assert!((-0.1..=HIGHEST).contains(&height(value)), "{value}");
        }
    }
}
