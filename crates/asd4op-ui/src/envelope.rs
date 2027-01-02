//! The display's envelope page: all four envelopes on one time axis, the switches of the
//! selected operator, and a row with the way its envelope loops. The filter page shows the
//! filter's envelope the same way.

use crate::canvas::{Align, Canvas};
use crate::faces::{MEDIUM, REGULAR};
use crate::geometry::{Circle, Point, Rect, Vec2};
use crate::graph::OPERATOR_NAMES;
use crate::knob::draw_typing;
use crate::layout::{PANEL_RADIUS, display_panel};
use crate::operator_letters::{self, Curve};
use crate::operator_tabs;
use crate::page::Slider;
use crate::path::BezPath;
use crate::switch::{
    self, HEADER, HEADER_BASELINE, HEADER_LEFT, draw_row, draw_switches, lefts_from, row_end,
    switch_in_row,
};
use crate::text::{Fonts, Style};
use crate::theme::{ACCENT_LINE, Colour, LABEL, LINE, PANEL, TEXT};
use crate::value::shown_by;
use crate::view::{Display, Knob, View, unit};
use asd4op_engine::env::{EnvParams, EnvShape, Looping};
use asd4op_engine::params::{
    ENV_BASE, FILTER_ATTACK, FILTER_DECAY, FILTER_ENV, FILTER_RELEASE, FILTER_SUSTAIN, OP_BASE,
    PITCH_AMOUNT, PITCH_ATTACK, PITCH_ATTACK_CURVE, PITCH_DECAY, PITCH_DECAY_CURVE, PITCH_END,
    PITCH_INITIAL, PITCH_LOOP, PITCH_LOOP_BEATS, PITCH_LOOP_STEP, PITCH_RELEASE,
    PITCH_RELEASE_CURVE, PITCH_SUSTAIN, param,
};
use asd4op_engine::{NUM_OPS, OpPatch, Rules};

pub(crate) const PLOT_LEFT: f64 = 308.0;
pub(crate) const PLOT_RIGHT: f64 = 912.0;
pub(crate) const BASELINE: f64 = 246.0;
pub(crate) const HEIGHT: f64 = 136.0;
/// Where the key is let go and the release starts.
const NOTE_OFF: f64 = 714.0;

/// The time at the right end of both axes.
const LONGEST_S: f64 = 10.0;
/// How long the axis is on which the key is held, and the one of the release.
const HELD_WIDTH: f64 = 390.0;
const RELEASE_WIDTH: f64 = 190.0;

/// How far along an axis of `width` a time is. The cube root gives short times room.
fn along(seconds: f64, width: f64) -> f64 {
    width * (seconds / LONGEST_S).clamp(0.0, 1.0).cbrt()
}

/// The time after moving `distance` along an axis of `width`. A time beyond the end of the
/// axis stays as it is until the way leads back from there.
fn moved_along(seconds: f64, distance: f64, width: f64) -> f64 {
    let from = along(seconds, width);
    let to = (from + distance).clamp(0.0, width);
    if to == from {
        seconds
    } else {
        LONGEST_S * (to / width).powi(3)
    }
}

fn held(seconds: f64) -> f64 {
    PLOT_LEFT + along(seconds, HELD_WIDTH)
}

fn released(seconds: f64) -> f64 {
    NOTE_OFF + along(seconds, RELEASE_WIDTH)
}

pub(crate) fn number_or_zero(value: f32) -> f64 {
    if value.is_nan() {
        0.0
    } else {
        f64::from(value)
    }
}

/// How far along its way a segment with a curve is after a share of its time, both 0..=1. As
/// the engine goes: 0 is a straight line, towards 1 most of the way goes first, towards -1 last.
pub(crate) fn progress(curve: f32, share: f64) -> f64 {
    let curve = number_or_zero(curve).clamp(-1.0, 1.0);
    if curve.abs() < 1e-3 {
        return share;
    }
    let nepers = curve.abs() * 1000f64.ln();
    if curve > 0.0 {
        -(-nepers * share).exp_m1() / -(-nepers).exp_m1()
    } else {
        (nepers * share).exp_m1() / nepers.exp_m1()
    }
}

/// Whose envelope.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Owner {
    Operator(usize),
    Filter,
    Pitch,
}

impl Owner {
    /// The ids of what its corners change, in the order of [`EnvelopeKnobs::values`].
    pub(crate) fn params(self) -> [usize; 10] {
        let (base, [attack, decay, sustain, release]) = match self {
            Owner::Operator(x) => {
                let x = x.min(NUM_OPS - 1);
                (ENV_BASE[x], std::array::from_fn(|n| OP_BASE[x] + 3 + n))
            }
            Owner::Filter => (
                ENV_BASE[FILTER_ENV],
                [FILTER_ATTACK, FILTER_DECAY, FILTER_SUSTAIN, FILTER_RELEASE],
            ),
            Owner::Pitch => {
                return [
                    PITCH_ATTACK,
                    PITCH_DECAY,
                    PITCH_SUSTAIN,
                    PITCH_RELEASE,
                    PITCH_INITIAL,
                    PITCH_AMOUNT,
                    PITCH_END,
                    PITCH_ATTACK_CURVE,
                    PITCH_DECAY_CURVE,
                    PITCH_RELEASE_CURVE,
                ];
            }
        };
        let [initial, peak, end, attack_curve, decay_curve, release_curve] =
            std::array::from_fn(|n| base + n);
        [
            attack,
            decay,
            sustain,
            release,
            initial,
            peak,
            end,
            attack_curve,
            decay_curve,
            release_curve,
        ]
    }

    /// The ids of what one of its corners changes, as in [`EnvelopeKnobs::dragged`].
    pub(crate) fn params_of(self, corner: Corner) -> Vec<usize> {
        let [
            attack,
            decay,
            sustain,
            release,
            initial,
            peak,
            end,
            attack_curve,
            decay_curve,
            release_curve,
        ] = self.params();
        match corner {
            Corner::Initial => vec![initial],
            Corner::Peak => vec![attack, peak],
            Corner::Sustain => vec![decay, sustain],
            Corner::NoteOff => vec![sustain],
            Corner::End => vec![release, end],
            Corner::AttackCurve => vec![attack_curve],
            Corner::DecayCurve => vec![decay_curve],
            Corner::ReleaseCurve => vec![release_curve],
        }
    }

    /// What the values of [`Self::params_of`] a corner are called, in the same order.
    fn names_of(self, corner: Corner) -> &'static [&'static str] {
        match corner {
            Corner::Initial => &["initial"],
            // As its knob on the pitch page is.
            Corner::Peak if self == Owner::Pitch => &["attack", "amount"],
            Corner::Peak => &["attack", "peak"],
            Corner::Sustain => &["decay", "sustain"],
            Corner::NoteOff => &["sustain"],
            Corner::End => &["release", "end"],
            Corner::AttackCurve => &["attack curve"],
            Corner::DecayCurve => &["decay curve"],
            Corner::ReleaseCurve => &["release curve"],
        }
    }

    /// What one of its corners is set to, with the level first. `value` gives a parameter's value by
    /// its id, and `rules` are those of the sound.
    pub(crate) fn readouts_of(
        self,
        corner: Corner,
        rules: Rules,
        value: impl Fn(usize) -> f64,
    ) -> Vec<(&'static str, String)> {
        let params = self.params_of(corner).into_iter();
        let named = self.names_of(corner).iter().copied().zip(params);
        let text = |id| shown_by(rules, param(id).shown_as, value(id));
        named.map(|(name, id)| (name, text(id))).rev().collect()
    }

    /// The parameters of its loop: the way, the beats and the step of the song.
    fn loop_params(self) -> [usize; 3] {
        match self {
            Owner::Operator(x) => std::array::from_fn(|n| ENV_BASE[x.min(NUM_OPS - 1)] + 6 + n),
            Owner::Filter => std::array::from_fn(|n| ENV_BASE[FILTER_ENV] + 6 + n),
            Owner::Pitch => [PITCH_LOOP, PITCH_LOOP_BEATS, PITCH_LOOP_STEP],
        }
    }

    /// What the envelope is set to.
    fn envelope(self, view: &View) -> Settings {
        match self {
            Owner::Operator(x) => {
                let op = &view.patch.ops[x.min(NUM_OPS - 1)];
                Settings::new(&op.env, &op.env_shape, unit(op.level))
            }
            Owner::Filter => {
                let filter = &view.patch.filter;
                Settings::new(&filter.env, &filter.env_shape, 1.0)
            }
            Owner::Pitch => {
                let pitch = &view.patch.pitch_envelope;
                Settings {
                    times: [pitch.attack_s, pitch.decay_s, pitch.release_s],
                    levels: [pitch.initial, pitch.amount, pitch.sustain, pitch.end],
                    curves: [pitch.attack_curve, pitch.decay_curve, pitch.release_curve],
                    looping: pitch.looping,
                    scale: Scale::Semitones,
                }
            }
        }
    }
}

/// What an envelope is set to, and how its levels are drawn.
#[derive(Clone, Copy, Debug)]
struct Settings {
    /// Attack, decay and release, in seconds.
    times: [f32; 3],
    /// Initial, peak, sustain and end.
    levels: [f32; 4],
    /// Attack, decay and release.
    curves: [f32; 3],
    looping: Looping,
    scale: Scale,
}

impl Settings {
    /// `height` is that of a level of 1.
    fn new(env: &EnvParams, shape: &EnvShape, height: f64) -> Self {
        Self {
            times: [env.attack_s, env.decay_s, env.release_s],
            levels: [shape.initial, shape.peak, env.sustain, shape.end],
            curves: [shape.attack_curve, shape.decay_curve, shape.release_curve],
            looping: shape.looping,
            scale: Scale::Share(height),
        }
    }
}

/// How high in the plot a level is drawn, 0..=1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Scale {
    /// Levels of 0..=1, as shares of this height.
    Share(f64),
    /// Semitones beside the note, which is in the middle. The cube root gives small movements
    /// room beside large ones, as it does for the times.
    Semitones,
}

/// How far from the note the top and the bottom of the plot are, in semitones.
const FURTHEST_SEMITONES: f64 = 96.0;

impl Scale {
    fn height(self, level: f32) -> f64 {
        match self {
            Scale::Share(height) => unit(level) * height,
            Scale::Semitones => {
                let share = number_or_zero(level) / FURTHEST_SEMITONES;
                (1.0 + share.clamp(-1.0, 1.0).cbrt()) / 2.0
            }
        }
    }

    /// The level after moving it up by a share of the plot's height, chosen so that it follows.
    /// It may lie outside the plot.
    fn raised(self, level: f64, up: f64) -> f64 {
        // At a low height a small way is a large change. Below this one the level no longer
        // keeps up with the pointer.
        const LOWEST_REACH: f64 = 0.1;
        match self {
            Scale::Share(height) => level + up / height.max(LOWEST_REACH),
            // There and back is not exact, so a level that stays is not converted.
            Scale::Semitones if up == 0.0 => level,
            Scale::Semitones => {
                let share = (level / FURTHEST_SEMITONES).cbrt() + 2.0 * up;
                FURTHEST_SEMITONES * share.powi(3)
            }
        }
    }

    /// Which share of the height between two levels is reached after a share of the way.
    fn climbed(self, from: f32, to: f32, share: f64) -> f64 {
        let way = self.height(to) - self.height(from);
        if self == Scale::Semitones && way != 0.0 {
            let (from, to) = (number_or_zero(from), number_or_zero(to));
            let level = (from + (to - from) * share) as f32;
            (self.height(level) - self.height(from as f32)) / way
        } else {
            share
        }
    }
}

/// How many points of each segment the line is drawn through.
const SEGMENT_POINTS: usize = 32;

/// The corners of an envelope on the screen, and the line through them.
#[derive(Clone, Debug)]
struct Corners {
    initial: Point,
    peak: Point,
    sustain: Point,
    end: Point,
    /// Where each segment is half of its time through, which bends it: attack, decay, release.
    bends: [Point; 3],
    path: BezPath,
    /// Where the line ends.
    right: f64,
}

impl Corners {
    /// `snap` moves the height of the sustain to where its line is drawn.
    fn of(settings: &Settings, snap: &dyn Fn(f64) -> f64) -> Self {
        // Corners stay at least this far apart, so each can still be seen and grabbed.
        const APART: f64 = 4.0;
        let [attack, decay, release] = settings.times.map(number_or_zero);
        let [initial_level, peak_level, sustain_level, end_level] = settings.levels;
        let scale = settings.scale;
        let y = |level: f32| BASELINE - scale.height(level) * HEIGHT;
        let initial = Point::new(PLOT_LEFT, y(initial_level));
        let peak = Point::new(held(attack), y(peak_level));
        let sustain_x = held(attack + decay).max(peak.x + APART);
        let sustain = Point::new(sustain_x, snap(y(sustain_level)));
        let note_off = Point::new(NOTE_OFF, sustain.y);
        let end = Point::new(released(release) + APART, y(end_level));

        let mut path = BezPath::new();
        path.move_to(initial);
        let held_axis = |seconds: f64| along(seconds, HELD_WIDTH);
        let release_axis = |seconds: f64| along(seconds, RELEASE_WIDTH);
        type Axis<'a> = &'a dyn Fn(f64) -> f64;
        let segments: [(Point, Point, f64, f64, Axis); 3] = [
            (initial, peak, 0.0, attack, &held_axis),
            (peak, sustain, attack, decay, &held_axis),
            (note_off, end, 0.0, release, &release_axis),
        ];
        let levels = [
            (initial_level, peak_level),
            (peak_level, sustain_level),
            (sustain_level, end_level),
        ];
        let mut bends = [Point::ZERO; 3];
        for (n, (from, to, start, time, axis)) in segments.into_iter().enumerate() {
            let (curve, (from_level, to_level)) = (settings.curves[n], levels[n]);
            if n == 2 {
                path.line_to(note_off);
            }
            // The share of the way from one corner to the other that a share of the time is,
            // on the axis.
            let across = |share: f64| {
                let width = axis(start + time) - axis(start);
                if width > 0.0 {
                    (axis(start + time * share) - axis(start)) / width
                } else {
                    share
                }
            };
            let point = |share: f64| {
                let x = from.x + (to.x - from.x) * across(share);
                let climbed = scale.climbed(from_level, to_level, progress(curve, share));
                Point::new(x, from.y + (to.y - from.y) * climbed)
            };
            for step in 1..=SEGMENT_POINTS {
                path.line_to(point(step as f64 / SEGMENT_POINTS as f64));
            }
            bends[n] = point(0.5);
        }
        let mut right = end.x;
        if scale == Scale::Semitones {
            // The pitch stays there as long as the note sounds.
            right = PLOT_RIGHT;
            path.line_to((right, end.y));
        }
        Self {
            initial,
            peak,
            sustain,
            end,
            bends,
            path,
            right,
        }
    }

    fn of_owner(owner: Owner, view: &View, snap: &dyn Fn(f64) -> f64) -> Self {
        Self::of(&owner.envelope(view), snap)
    }

    /// Every corner that can be dragged, and where it is.
    fn all(&self) -> [(Corner, Point); 8] {
        let [attack, decay, release] = self.bends;
        [
            // Before the initial level, which does nothing without an attack. So where both
            // are at the same place, the peak is dragged away first.
            (Corner::Peak, self.peak),
            (Corner::Initial, self.initial),
            (Corner::Sustain, self.sustain),
            (Corner::NoteOff, Point::new(NOTE_OFF, self.sustain.y)),
            (Corner::End, self.end),
            (Corner::AttackCurve, attack),
            (Corner::DecayCurve, decay),
            (Corner::ReleaseCurve, release),
        ]
    }

    /// The points that the line goes through, from left to right.
    fn line(&self) -> Vec<Point> {
        let ends = self.path.elements().iter();
        ends.filter_map(|element| element.end_point()).collect()
    }

    /// The line, closed along the bottom of the plot so it can be filled.
    fn area(&self) -> BezPath {
        let mut area = self.path.clone();
        area.line_to((self.right, BASELINE));
        area.line_to((PLOT_LEFT, BASELINE));
        area.close_path();
        area
    }
}

/// A corner of the selected envelope.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Corner {
    /// The initial level.
    Initial,
    /// Attack and peak level.
    Peak,
    /// Decay and sustain.
    Sustain,
    /// Only the sustain: the key is always let go at the same place.
    NoteOff,
    /// The release and the end level.
    End,
    /// The middle of a segment, which bends it.
    AttackCurve,
    DecayCurve,
    ReleaseCurve,
}

/// The corner nearest to a point, if it is within reach.
pub(crate) fn corner_at(at: Point, view: &View, owner: Owner) -> Option<Corner> {
    const REACH: f64 = 10.0;
    let corners = Corners::of_owner(owner, view, &|y| y).all();
    corners
        .into_iter()
        .map(|(corner, point)| (corner, point.distance(at)))
        .filter(|(_, distance)| *distance <= REACH)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(corner, _)| corner)
}

/// An envelope as its parameters' values.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct EnvelopeKnobs {
    pub(crate) attack: f64,
    pub(crate) decay: f64,
    pub(crate) sustain: f64,
    pub(crate) release: f64,
    pub(crate) initial: f64,
    pub(crate) peak: f64,
    pub(crate) end: f64,
    pub(crate) curves: [f64; 3],
    /// How the levels are drawn, which no corner changes.
    scale: Scale,
    /// Those of the sound, which say what time a knob stands for.
    rules: Rules,
}

impl EnvelopeKnobs {
    /// `values` holds those of `owner`'s [`Owner::params`], in that order.
    pub(crate) fn new(values: [f64; 10], owner: Owner, view: &View) -> Self {
        let [attack, decay, sustain, release, initial, peak, end, a, d, r] = values;
        Self {
            attack,
            decay,
            sustain,
            release,
            initial,
            peak,
            end,
            curves: [a, d, r],
            scale: owner.envelope(view).scale,
            rules: view.patch.rules,
        }
    }

    /// In the order of [`Owner::params`].
    pub(crate) fn values(&self) -> [f64; 10] {
        let [a, d, r] = self.curves;
        [
            self.attack,
            self.decay,
            self.sustain,
            self.release,
            self.initial,
            self.peak,
            self.end,
            a,
            d,
            r,
        ]
    }

    /// The values after dragging a corner by `travel`, chosen so the corner follows. They may
    /// lie outside the knobs' ranges.
    pub(crate) fn dragged(self, corner: Corner, travel: Vec2) -> Self {
        // The way that bends a segment from straight to the most it can.
        const CURVE_WAY: f64 = 60.0;
        let time = |knob: f64| self.rules.time_to_ms(knob) / 1000.0;
        // Going through seconds and back is not exact, so a time that stays is not converted.
        let knob = |old: f64, seconds: f64| {
            if seconds == time(old) {
                old
            } else {
                self.rules.ms_to_time(seconds * 1000.0)
            }
        };
        let raised = |level: f64| self.scale.raised(level, -travel.y / HEIGHT);
        // Up bends a rising segment so that most of it goes first, and a falling one last.
        let bend = |curve: f64, from: f64, to: f64| {
            let rising = if to >= from { 1.0 } else { -1.0 };
            curve - travel.y / CURVE_WAY * rising
        };
        let mut knobs = self;
        match corner {
            Corner::Initial => knobs.initial = raised(self.initial),
            Corner::Peak => {
                let attack = moved_along(time(self.attack), travel.x, HELD_WIDTH);
                knobs.attack = knob(self.attack, attack);
                knobs.peak = raised(self.peak);
            }
            Corner::Sustain => {
                let peak = time(self.attack);
                let before = peak + time(self.decay);
                let end = moved_along(before, travel.x, HELD_WIDTH);
                if end != before {
                    knobs.decay = knob(self.decay, (end - peak).max(0.0));
                }
                knobs.sustain = raised(self.sustain);
            }
            Corner::NoteOff => knobs.sustain = raised(self.sustain),
            Corner::End => {
                let release = moved_along(time(self.release), travel.x, RELEASE_WIDTH);
                knobs.release = knob(self.release, release);
                knobs.end = raised(self.end);
            }
            Corner::AttackCurve => knobs.curves[0] = bend(self.curves[0], self.initial, self.peak),
            Corner::DecayCurve => knobs.curves[1] = bend(self.curves[1], self.peak, self.sustain),
            Corner::ReleaseCurve => knobs.curves[2] = bend(self.curves[2], self.sustain, self.end),
        }
        knobs
    }
}

/// The envelope whose corners the user can change now.
pub(crate) fn owner_shown(view: &View) -> Option<Owner> {
    match (view.targets, view.display) {
        (None, Display::Envelope) => Some(Owner::Operator(view.operator())),
        (None, Display::Page(page)) => (page.content().envelope)(view),
        _ => None,
    }
}

/// Between what stands in the header on its left and the readout of a point.
const READOUT_GAP: f64 = 28.0;
/// Between a value's name and the value, and from there to the next name.
const READOUT_SPACES: [f64; 2] = [6.0, 16.0];
/// The filter's header is full of switches, so there the two values stand below each other.
const NARROW_READOUT: Style = Style::new(REGULAR, 12.0);
const NARROW_READOUT_GAP: f64 = 16.0;
const NARROW_BASELINES: [f64; 2] = [78.0, 93.0];

/// Where the readout of a point begins, after the title.
fn readout_left(fonts: &Fonts, owner: Owner) -> f64 {
    let after = |title: &str| HEADER_LEFT + fonts.width(title, TITLE);
    match owner {
        Owner::Operator(_) => operator_tabs::right_end(fonts) + READOUT_GAP,
        Owner::Pitch => after("pitch") + READOUT_GAP,
        Owner::Filter => after("filter") + NARROW_READOUT_GAP,
    }
}

const TITLE: Style = Style::new(MEDIUM, 14.0);

/// The values of the point that the pointer is on, in the header.
fn draw_readout(canvas: &mut Canvas, view: &View, owner: Owner) {
    let left = readout_left(canvas.fonts(), owner);
    let narrow = owner == Owner::Filter;
    let style = if narrow { NARROW_READOUT } else { HEADER };
    let [to_value, to_next] = READOUT_SPACES;
    let mut x = left;
    for (line, (name, value)) in view.point.iter().enumerate() {
        let baseline = match (narrow, view.point.len()) {
            (true, 2) => {
                x = left;
                NARROW_BASELINES[line]
            }
            // On the line of the title, which the tabs have a pixel higher.
            _ if matches!(owner, Owner::Operator(_)) => HEADER_BASELINE - 1.0,
            _ => HEADER_BASELINE,
        };
        canvas.text(name, (x, baseline), Align::Left, style, LABEL);
        x += canvas.fonts().width(name, style) + to_value;
        canvas.text(value, (x, baseline), Align::Left, style, TEXT);
        x += canvas.fonts().width(value, style) + to_next;
    }
}

/// The names and the curves of the operators beside the selected one that are on.
fn others(view: &View, selected: usize) -> (Vec<&'static str>, Vec<Curve>) {
    let others = (0..NUM_OPS).filter(|x| *x != selected && view.patch.ops[*x].on);
    let named = others.map(|x| {
        let corners = Corners::of_owner(Owner::Operator(x), view, &|y| y);
        // Its letter stays away from the plot's edge.
        let peak = Point::new(corners.peak.x.max(PLOT_LEFT + 10.0), corners.peak.y);
        let line = corners.line();
        (OPERATOR_NAMES[x], Curve { line, peak })
    });
    named.unzip()
}

/// Where the letters of these curves stand.
fn letters(view: &View, selected: usize, curves: &[Curve]) -> Vec<Point> {
    let own = Corners::of_owner(Owner::Operator(selected), view, &|y| y);
    operator_letters::places(curves, &own.line(), &own.all().map(|(_, at)| at))
}

/// Draws an envelope's panel: the plot of its line and corners, behind it those of the other
/// operators that are on, and the row of its loop. `sounds` gives the line its colour and its glow.
pub(crate) fn draw_envelope(canvas: &mut Canvas, view: &View, owner: Owner, sounds: bool) {
    let ink = view.ink(sounds);
    draw_grid(canvas, owner);
    if let Owner::Operator(selected) = owner {
        let (names, curves) = others(view, selected);
        for curve in &curves {
            let mut path = BezPath::new();
            path.move_to(curve.line[0]);
            curve.line[1..].iter().for_each(|at| path.line_to(*at));
            canvas.stroke(path, TEXT.with_alpha(0.6), 1.25);
        }
        for (name, place) in names.into_iter().zip(letters(view, selected, &curves)) {
            canvas.fill_rect(operator_letters::room(place), PANEL);
            let style = Style::new(REGULAR, 12.0);
            canvas.text(name, (place.x, place.y), Align::Centre, style, TEXT);
        }
    }
    let width = canvas.whole_width(ACCENT_LINE);
    // The sustain's flat line on whole pixels, so it is sharp.
    let corners = Corners::of_owner(owner, view, &|y| canvas.line_position(y, width));
    canvas.fill(corners.area(), ink.with_alpha(0.13));
    if sounds {
        canvas.glowing_stroke(corners.path.clone(), ink, width);
    } else {
        canvas.stroke(corners.path.clone(), ink, width);
    }
    for (corner, point) in corners.all() {
        let bends = matches!(
            corner,
            Corner::AttackCurve | Corner::DecayCurve | Corner::ReleaseCurve
        );
        let circle = Circle::new(point, if bends { 3.5 } else { 4.5 });
        canvas.fill(circle, PANEL);
        canvas.stroke(circle, if bends { LABEL } else { TEXT }, 2.0);
    }
    draw_readout(canvas, view, owner);
    draw_loop_row(canvas, view, owner, ink);
}

pub(crate) fn draw_envelopes(canvas: &mut Canvas, view: &View) {
    canvas.fill(display_panel(view).to_rounded_rect(PANEL_RADIUS), PANEL);
    draw_header(canvas, view);
    let selected = view.operator();
    let sounds = view.patch.ops[selected].on;
    draw_envelope(canvas, view, Owner::Operator(selected), sounds);
}

const AXIS: Style = Style::new(REGULAR, 11.0);

/// The levels that have a line on the pitch page, and what stands at its right end. The furthest
/// below the note is the axis of the times.
const SEMITONE_LINES: [(f32, &str); 4] = [(96.0, "96"), (12.0, "12"), (0.0, "0"), (-12.0, "−12")];

/// Clear of the end's corner, and of the panel's edge.
const LABELS_RIGHT: f64 = 932.0;

fn draw_grid(canvas: &mut Canvas, owner: Owner) {
    if owner == Owner::Pitch {
        for (level, label) in SEMITONE_LINES {
            let y = BASELINE - Scale::Semitones.height(level) * HEIGHT;
            canvas.horizontal(PLOT_LEFT, PLOT_RIGHT, y, 1.0, LINE);
            canvas.text(label, (LABELS_RIGHT, y + 4.0), Align::Right, AXIS, LABEL);
        }
    } else {
        for y in [BASELINE - HEIGHT, BASELINE - HEIGHT / 2.0] {
            canvas.horizontal(PLOT_LEFT, PLOT_RIGHT, y, 1.0, LINE);
        }
    }
    canvas.vertical(NOTE_OFF, BASELINE - HEIGHT, BASELINE, 1.0, LINE);
    canvas.horizontal(PLOT_LEFT, PLOT_RIGHT, BASELINE, 1.0, LABEL);
    for (x, label) in axis_labels() {
        canvas.vertical(x, BASELINE, BASELINE + 6.0, 1.0, LABEL);
        canvas.text(label, (x, BASELINE + 19.0), Align::Centre, AXIS, LABEL);
    }
}

fn axis_labels() -> [(f64, &'static str); 7] {
    [
        (held(0.01), "10 ms"),
        (held(0.1), "0.1"),
        (held(1.0), "1"),
        (held(4.0), "4 s"),
        (NOTE_OFF, "note off"),
        (released(1.0), "1"),
        (released(4.0), "4 s"),
    ]
}

/// The row of the loop, at the bottom of the panel: the ways to loop, and how long the loop is
/// when it follows the song.
pub(crate) const LOOP_BASELINE: f64 = 296.0;
/// The length's line, between its name and its number.
const LENGTH_LEFT: f64 = 640.0;
/// The room for the length's name before its line.
const LENGTH_NAME_WIDTH: f64 = 50.0;
const LENGTH_RIGHT: f64 = 916.0;
const LENGTH_NUMBER_WIDTH: f64 = 100.0;
const HANDLE: f64 = 5.0;

fn loop_lefts(fonts: &Fonts) -> [f64; 5] {
    lefts_from(fonts, Looping::NAMES, HEADER_LEFT)
}

/// The way to loop whose switch is at a point, by its number.
pub(crate) fn loop_at(at: Point, fonts: &Fonts) -> Option<usize> {
    let lefts = loop_lefts(fonts);
    let right = row_end(fonts, Looping::NAMES, lefts);
    switch_in_row(at, lefts, right, LOOP_BASELINE)
}

/// Sets the way to loop, for the controls.
pub(crate) fn loop_param(owner: Owner) -> usize {
    owner.loop_params()[0]
}

fn looping(view: &View, owner: Owner) -> Looping {
    owner.envelope(view).looping
}

/// The slider of the loop's length, while the loop follows the song: in beats, or in steps.
pub(crate) fn sliders(view: &View, owner: Owner) -> Vec<Slider> {
    let [_, beats, step] = owner.loop_params();
    let param = match looping(view, owner) {
        Looping::Beats(_) => beats,
        Looping::Synced(_) => step,
        _ => return Vec::new(),
    };
    let line_left = LENGTH_LEFT + LENGTH_NAME_WIDTH;
    let line_right = LENGTH_RIGHT - LENGTH_NUMBER_WIDTH;
    let y = LOOP_BASELINE - 5.0;
    vec![Slider {
        knob: Knob::OfPage {
            param,
            name: "length",
        },
        grip: Rect::new(line_left, y - 10.0, line_right, y + 10.0),
        number: Some(Rect::new(
            line_right + 8.0,
            y - 10.0,
            LENGTH_RIGHT,
            y + 10.0,
        )),
        way: line_right - line_left - 2.0 * HANDLE,
    }]
}

/// `ink` is the colour of the length's line.
fn draw_loop_row(canvas: &mut Canvas, view: &View, owner: Owner, ink: Colour) {
    let accent = view.accent.colour();
    let number = looping(view, owner).number();
    let lefts = loop_lefts(canvas.fonts());
    let on = std::array::from_fn(|n| n == number);
    draw_row(canvas, lefts, Looping::NAMES, on, accent, LOOP_BASELINE);
    for slider in sliders(view, owner) {
        let Knob::OfPage { name, .. } = slider.knob else {
            continue;
        };
        let at = (LENGTH_LEFT, LOOP_BASELINE);
        canvas.text(name, at, Align::Left, HEADER, LABEL);
        let (left, right) = (slider.grip.x0, slider.grip.x1);
        let y = slider.grip.center().y;
        canvas.horizontal(left, right, y, 1.0, LABEL);
        let readout = &view.readouts[slider.knob];
        let handle = left + HANDLE + slider.way * unit(readout.position);
        let width = canvas.whole_width(ACCENT_LINE);
        canvas.horizontal(left, handle, y, width, ink);
        canvas.fill(Circle::new((handle, y), HANDLE), TEXT);
        let number = slider.number.unwrap_or(slider.grip);
        if let Some(typing) = view.readouts.typing_at(slider.knob) {
            draw_typing(canvas, number, Align::Right, typing, accent);
        } else {
            let at = (LENGTH_RIGHT, LOOP_BASELINE);
            canvas.text(&readout.text, at, Align::Right, HEADER, TEXT);
        }
    }
}

/// A switch in the display's header.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Switch {
    On,
    Fixed,
    Retrigger,
}

/// The switches in the display's header, from left to right.
const SWITCHES: [(Switch, &str); 3] = [
    (Switch::On, "on"),
    (Switch::Fixed, "fixed"),
    (Switch::Retrigger, "retrigger"),
];

/// The switch at a point.
pub(crate) fn switch_at(at: Point, fonts: &Fonts) -> Option<Switch> {
    let index = switch::switch_at(at, fonts, SWITCHES.map(|(_, name)| name))?;
    Some(SWITCHES[index].0)
}

fn draw_header(canvas: &mut Canvas, view: &View) {
    operator_tabs::draw_title(canvas, view);
    let accent = view.accent.colour();
    let op: &OpPatch = &view.patch.ops[view.operator()];
    let names = SWITCHES.map(|(_, name)| name);
    draw_switches(canvas, names, [op.on, op.fixed, op.retrigger], accent);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controls::Controls;
    use crate::faces::embedded_fonts;
    use crate::path::PathEl;
    use crate::theme::Accent;

    #[test]
    fn axis_labels_do_not_touch() {
        let fonts = embedded_fonts();
        let mut end = PLOT_LEFT;
        for (x, label) in axis_labels() {
            let half = fonts.width(label, AXIS) / 2.0;
            assert!(x - half > end, "{label}");
            end = x + half;
        }
        assert!(end < PLOT_RIGHT);
    }

    #[test]
    fn header_fits_between_title_and_switches() {
        let fonts = embedded_fonts();
        let first = switch::lefts(&fonts, SWITCHES.map(|(_, name)| name))[0];
        assert!(operator_tabs::right_end(&fonts) < first);
    }

    #[test]
    fn the_readout_of_every_point_fits_before_the_switches() {
        let fonts = embedded_fonts();
        let filter = ["envelope", "low", "high", "band", "notch", "ladder", "on"];
        for (owner, end) in [
            (
                Owner::Operator(0),
                switch::lefts(&fonts, SWITCHES.map(|(_, name)| name))[0],
            ),
            (Owner::Filter, switch::lefts(&fonts, filter)[0]),
            (Owner::Pitch, switch::lefts(&fonts, ["on"])[0]),
        ] {
            let [to_value, to_next] = READOUT_SPACES;
            let narrow = owner == Owner::Filter;
            let style = if narrow { NARROW_READOUT } else { HEADER };
            for (corner, _) in Corners::of(&settings(), &|y| y).all() {
                for share in [0.0, 0.47, 0.98, 1.0] {
                    let value = |id| {
                        let def = param(id);
                        def.min + share * (def.max - def.min)
                    };
                    let readouts = owner.readouts_of(corner, Rules::NEWEST, value);
                    let widths = readouts.into_iter();
                    let widths = widths.map(|(name, text)| {
                        fonts.width(name, style) + to_value + fonts.width(&text, style)
                    });
                    let widths: Vec<f64> = widths.collect();
                    let width = if narrow {
                        widths.iter().copied().fold(0.0, f64::max)
                    } else {
                        widths.iter().sum::<f64>() + to_next * (widths.len() - 1) as f64
                    };
                    let right = readout_left(&fonts, owner) + width;
                    assert!(
                        right + 12.0 < end,
                        "{owner:?} {corner:?} at {share}: {right}"
                    );
                }
            }
        }
    }

    /// Of an envelope as every new operator has it.
    fn settings() -> Settings {
        Settings::new(&EnvParams::default(), &EnvShape::default(), 1.0)
    }

    #[test]
    fn the_loop_row_fits_beside_the_length() {
        let fonts = embedded_fonts();
        let end = row_end(&fonts, Looping::NAMES, loop_lefts(&fonts));
        assert!(end + 20.0 < LENGTH_LEFT, "{end}");
        let widest = fonts.width("length", HEADER);
        assert!(widest + 8.0 < LENGTH_NAME_WIDTH, "{widest}");
        let line = LENGTH_RIGHT - LENGTH_NUMBER_WIDTH - (LENGTH_LEFT + LENGTH_NAME_WIDTH);
        assert!(line > 60.0, "{line}");
        for text in ["0.062 beats", "16.0 beats", "2 bars D", "1/32 D"] {
            assert!(
                fonts.width(text, HEADER) < LENGTH_NUMBER_WIDTH - 8.0,
                "{text}"
            );
        }
    }

    #[test]
    fn a_curve_goes_from_one_end_to_the_other() {
        for curve in [-1.0, -0.4, 0.0, 0.0001, 0.3, 1.0, f32::NAN] {
            assert!(progress(curve, 0.0).abs() < 1e-9, "{curve}");
            assert!((progress(curve, 1.0) - 1.0).abs() < 1e-9, "{curve}");
        }
        assert!(progress(0.5, 0.5) > 0.5 && progress(-0.5, 0.5) < 0.5);
        assert_eq!(progress(0.0, 0.3), 0.3);
    }

    #[test]
    fn corners_keep_their_order_for_any_times() {
        for time in [0.0, 0.001, 1.0, 10.0, 20.0] {
            for other in [0.0, 0.5, 20.0] {
                let env = EnvParams {
                    attack_s: time,
                    decay_s: other,
                    sustain: 0.5,
                    release_s: time,
                };
                let settings = Settings::new(&env, &EnvShape::default(), 1.0);
                let corners = Corners::of(&settings, &|y| y);
                let x = [corners.peak.x, corners.sustain.x, NOTE_OFF, corners.end.x];
                assert!(PLOT_LEFT <= x[0], "{x:?}");
                assert!(x.is_sorted_by(|a, b| a < b), "{x:?}");
                assert!(x[3] <= PLOT_RIGHT, "{x:?}");
            }
        }
    }

    /// The cube root bends the line, so the corners and the middle of a way are where they
    /// should be only if the levels between them are worked out in semitones.
    #[test]
    fn semitones_are_drawn_from_the_note_in_the_middle() {
        let height = |level: f32| Scale::Semitones.height(level);
        assert_eq!([height(-96.0), height(0.0), height(96.0)], [0.0, 0.5, 1.0]);
        // Both a semitone and the furthest there is can be seen.
        assert!((height(1.0) - height(0.0)) * HEIGHT > 12.0);
        assert!((height(96.0) - height(60.0)) * HEIGHT > 9.0);
        let climbed = Scale::Semitones.climbed(96.0, -96.0, 0.5);
        assert!((climbed - 0.5).abs() < 1e-9);
        let climbed = Scale::Semitones.climbed(0.0, 96.0, 0.125);
        assert!((climbed - 0.5).abs() < 1e-6);
        assert_eq!(Scale::Share(0.3).climbed(0.2, 0.9, 0.4), 0.4);
    }

    #[test]
    fn a_dragged_level_follows_the_pointer() {
        for scale in [Scale::Semitones, Scale::Share(0.5)] {
            for (level, up) in [(0.5, 0.1), (0.0, 0.2), (0.7, -0.05)] {
                let raised = scale.raised(level, up) as f32;
                let moved = scale.height(raised) - scale.height(level as f32);
                assert!((moved - up).abs() < 1e-6, "{scale:?}: {level} by {up}");
            }
            assert_eq!(scale.raised(0.3, 0.0), 0.3);
        }
    }

    #[test]
    fn a_pitch_envelope_stays_in_the_plot_for_any_values() {
        let odd = [-96.0, 96.0, 1e30, f32::NAN, f32::INFINITY];
        for level in odd {
            for time in [0.0, 0.03, 20.0, f32::NAN, f32::INFINITY, -1.0] {
                let settings = Settings {
                    times: [time; 3],
                    levels: [level, -level, 1.0, level],
                    curves: [level; 3],
                    looping: Looping::Off,
                    scale: Scale::Semitones,
                };
                let area = Corners::of(&settings, &|y| y).area();
                for at in area.elements().iter().filter_map(PathEl::end_point) {
                    assert!((PLOT_LEFT..=PLOT_RIGHT).contains(&at.x));
                    assert!((BASELINE - HEIGHT..=BASELINE).contains(&at.y));
                }
            }
        }
    }

    /// Of a new sound, with all operators on. Each value is a share of what it can be: attack, decay,
    /// sustain, release and level.
    fn view_of(ops: [[f32; 5]; NUM_OPS]) -> View {
        let new = |id| param(id).in_new_sound();
        let mut view = Controls::new(Accent::default()).view(&new);
        for (op, values) in view.patch.ops.iter_mut().zip(ops) {
            let [attack, decay, sustain, release, level] = values;
            // Short times are the common ones.
            op.env = EnvParams {
                attack_s: 2.0 * attack.powi(4),
                decay_s: 5.0 * decay.powi(3),
                sustain,
                release_s: 5.0 * release.powi(3),
            };
            (op.on, op.level) = (true, level);
        }
        view
    }

    fn letters_of(view: &View, selected: usize) -> Vec<Point> {
        letters(view, selected, &others(view, selected).1)
    }

    /// The point after so many twentieths of the way between two.
    fn between(pair: &[Point], step: u32) -> Point {
        pair[0] + (pair[1] - pair[0]) * (f64::from(step) / 20.0)
    }

    /// What is wrong with the places of the letters, if anything is.
    fn problem(view: &View, selected: usize) -> Option<String> {
        let own = Corners::of_owner(Owner::Operator(selected), view, &|y| y);
        let (_, curves) = others(view, selected);
        let rooms: Vec<Rect> = letters_of(view, selected)
            .into_iter()
            .map(operator_letters::room)
            .collect();
        for (n, room) in rooms.iter().enumerate() {
            if rooms[..n]
                .iter()
                .any(|other| other.intersect(*room).area() > 0.0)
            {
                return Some(format!("{n} is over another letter"));
            }
            if own
                .all()
                .iter()
                .any(|(_, at)| room.inflate(3.5, 3.5).contains(*at))
            {
                return Some(format!("{n} is over a point"));
            }
            let crossed = own
                .line()
                .windows(2)
                .any(|pair| (0..=20).any(|step| room.contains(between(pair, step))));
            if crossed {
                return Some(format!("{n} is over the line"));
            }
            let feet = Point::new(room.center().x, room.y1);
            let away = curves[n]
                .line
                .windows(2)
                .flat_map(|pair| (0..=20).map(|step| between(pair, step).distance(feet)));
            let away = away.fold(f64::INFINITY, f64::min);
            if away > 22.0 {
                return Some(format!("{n} is {away} from its curve"));
            }
        }
        None
    }

    #[test]
    fn the_letters_of_equal_and_nearly_equal_envelopes_can_be_read() {
        let own = [0.3, 0.5, 0.4, 0.4, 0.8];
        for by in [0.0, 0.002, 0.01, 0.03, 0.06] {
            for n in 0..own.len() {
                let mut ops = [own; NUM_OPS];
                for (x, op) in ops.iter_mut().enumerate() {
                    op[n] += by * x as f32;
                }
                for selected in 0..NUM_OPS {
                    let problem = problem(&view_of(ops), selected);
                    assert_eq!(problem, None, "{n} by {by}, {selected} is selected");
                }
            }
        }
    }

    #[test]
    fn the_letters_of_any_envelopes_can_be_read() {
        let mut state = 1u32;
        let mut random = || {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 8) as f32 / (1 << 24) as f32
        };
        for _ in 0..3000 {
            let ops = std::array::from_fn(|_| std::array::from_fn(|_| random()));
            assert_eq!(problem(&view_of(ops), 1), None, "{ops:?}");
        }
    }

    /// One may have to step around a point or another letter, but nothing jumps to and fro.
    #[test]
    fn the_letters_stay_calm_while_a_value_moves() {
        let own = [0.3, 0.5, 0.4, 0.4, 0.8];
        for n in 0..own.len() {
            for turned in 0..NUM_OPS {
                let mut before: Option<Vec<Point>> = None;
                let mut jumps = 0;
                for step in 0..=1000 {
                    let mut ops = [
                        own,
                        own,
                        [0.4, 0.4, 0.6, 0.3, 0.7],
                        [0.1, 0.3, 0.0, 0.2, 0.5],
                    ];
                    ops[turned][n] = step as f32 / 1000.0;
                    let now = letters_of(&view_of(ops), 1);
                    if let Some(before) = before {
                        let moves = now.iter().zip(&before).map(|(a, b)| a.distance(*b));
                        jumps += moves.filter(|way| *way > 5.0).count();
                    }
                    before = Some(now);
                }
                assert!(jumps <= 6, "{n} of {turned}: {jumps}");
            }
        }
    }
}
