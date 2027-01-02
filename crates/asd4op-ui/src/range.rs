//! The range of a knob: how far its sources move it, on an arc around its dial, with an end to
//! take hold of for each of them.

use crate::canvas::Canvas;
use crate::geometry::{Arc, Circle, Point, Vec2};
use crate::knob::{START, TURN, on_dial};
use crate::layout::knob_centre;
use crate::theme::{ACCENT_LINE, LABEL, TEXT};
use crate::value::shown;
use crate::view::{Knob, View, unit};
use asd4op_engine::Rules;
use asd4op_engine::params::{Kind, param};
use asd4op_engine::reach::{self, Mover};

/// Outside of the marks of the dial, and under its name.
const RADIUS: f64 = 29.0;
const LINE_WIDTH: f64 = 1.5;
const HANDLE: f64 = 2.5;
const POINTED_HANDLE: f64 = 4.0;
/// How far around a handle a press still takes hold of it.
const HANDLE_REACH: f64 = 6.5;
/// Between two handles, as a share of the dial's turn: about 11 pixels.
const HANDLES_APART: f64 = 0.078;

/// One end of what a source does to a knob. A source that goes both ways has two.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct End {
    pub(crate) mover: Mover,
    pub(crate) amount: f32,
    /// The value of the source that leads there, -1..=1: its highest or its lowest. 0 for a
    /// source that leads nowhere, such as steps that are all at 0.
    pub(crate) way: f64,
    /// On the dial, 0..=1.
    pub(crate) position: f64,
}

/// The knob the pointer is on, if a source is set to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PointedKnob {
    pub knob: Knob,
    /// The source whose end the pointer is on or drags.
    pub mover: Option<Mover>,
    /// The end is being dragged. The others are not shown then.
    pub dragged: bool,
}

/// Where a value of a parameter is on its dial.
fn position(id: usize, value: f64) -> f64 {
    let def = param(id);
    (value - def.min) / (def.max - def.min)
}

fn value(id: usize, position: f64) -> f64 {
    let def = param(id);
    def.min + position * (def.max - def.min)
}

/// The id of a knob's parameter, and the value it stands at.
fn at_rest(view: &View, knob: Knob) -> (usize, f64) {
    let id = knob.param(view.operator());
    (id, value(id, unit(view.readouts[knob].position)))
}

/// The ends of all sources that are set to a knob, also of those whose amount is 0.
pub(crate) fn ends(view: &View, knob: Knob) -> Vec<End> {
    let (id, value) = at_rest(view, knob);
    let mut ends = Vec::new();
    for (mover, amount) in reach::movers(id, &view.patch) {
        let (lowest, highest) = mover.extremes(&view.patch);
        let ways = [highest.max(0.0), lowest.min(0.0)];
        let mut ways: Vec<f32> = ways.into_iter().filter(|way| *way != 0.0).collect();
        if amount == 0.0 {
            // Both ends are in the same place.
            ways.truncate(1);
        }
        if ways.is_empty() {
            ways.push(0.0);
        }
        ends.extend(ways.into_iter().map(|way| {
            let led = reach::moved(id, value, amount * way, view.patch.rules);
            End {
                mover,
                amount,
                way: way.into(),
                position: position(id, led),
            }
        }));
    }
    ends
}

/// Each end with the place of its handle on the dial: where the end is, or as near to it as
/// leaves room between the handles, so that every one of them can be taken hold of.
fn handles(mut ends: Vec<End>) -> Vec<(End, f64)> {
    ends.sort_by(|a, b| a.position.total_cmp(&b.position));
    let gaps = ends.len().saturating_sub(1) as f64;
    let apart = HANDLES_APART.min(1.0 / gaps.max(1.0));
    // Less the room for those before it, the handles only have to be in order. Neighbours that are
    // not share the middle of their places.
    let mut groups: Vec<(f64, usize)> = Vec::new();
    for (i, end) in ends.iter().enumerate() {
        let mut group = (end.position - apart * i as f64, 1);
        while let Some((place, count)) = groups.pop_if(|(place, _)| *place > group.0) {
            let all = count + group.1;
            let sum = place * count as f64 + group.0 * group.1 as f64;
            group = (sum / all as f64, all);
        }
        groups.push(group);
    }
    let places = groups
        .into_iter()
        .flat_map(|(place, count)| std::iter::repeat_n(place, count));
    let last = 1.0 - apart * gaps;
    let places = places.enumerate().map(|(i, place)| {
        // The last one is not rounded past the end of the dial.
        (place.clamp(0.0, last.max(0.0)) + apart * i as f64).min(1.0)
    });
    ends.into_iter().zip(places).collect()
}

/// The end whose handle is at a point, or the nearest of several.
pub(crate) fn end_at(at: Point, view: &View, knob: Knob) -> Option<End> {
    let centre = knob_centre(knob, view)?;
    let away = |place: f64| on_dial(centre, RADIUS, place).distance(at);
    let handles = handles(ends(view, knob)).into_iter();
    let (end, place) = handles.min_by(|(_, a), (_, b)| away(*a).total_cmp(&away(*b)))?;
    (away(place) <= HANDLE_REACH).then_some(end)
}

/// Everything that the range of a knob draws, to tell whether it has changed.
pub(crate) fn shown_of(view: &View, knob: Knob) -> impl PartialEq + use<> {
    (ends(view, knob), pointed(view, knob))
}

fn pointed(view: &View, knob: Knob) -> Option<PointedKnob> {
    view.pointed.filter(|pointed| pointed.knob == knob)
}

/// The name and the amount of the source whose end the pointer is on or drags, which stand in
/// place of the knob's own name and number.
pub(crate) fn pointed_source(view: &View, knob: Knob) -> Option<(String, String)> {
    let mover = pointed(view, knob)?.mover?;
    let ends = ends(view, knob);
    let end = ends.iter().find(|end| end.mover == mover)?;
    let shares_source = |other: &End| other.mover != mover && other.mover.has_source_of(mover);
    let name = if ends.iter().any(shares_source) {
        format!("{} {}", mover.name(), mover.number())
    } else {
        mover.name().to_string()
    };
    Some((name, shown(Kind::SignedPercent, end.amount.into())))
}

pub(crate) fn draw_range(canvas: &mut Canvas, view: &View, knob: Knob, centre: Point) {
    let (id, value) = at_rest(view, knob);
    let Some((low, high)) = reach::whole(id, value, &view.patch) else {
        return;
    };
    let arc = |from: f64, to: f64| {
        let turn = TURN * (to - from);
        Arc::new(centre, (RADIUS, RADIUS), START + TURN * from, turn, 0.0)
    };
    if low < high {
        let whole = arc(position(id, low), position(id, high));
        canvas.stroke(whole, LABEL, LINE_WIDTH);
    }
    let Some(pointed) = pointed(view, knob) else {
        return;
    };

    let ends = ends(view, knob);
    let is_heard = view.is_heard(knob);
    let ink = view.ink(is_heard);
    let is_pointed = |end: &End| pointed.mover == Some(end.mover);
    let from = position(id, value);
    for end in ends.iter().filter(|end| is_pointed(end)) {
        if end.position != from {
            let width = canvas.whole_width(ACCENT_LINE);
            canvas.stroke(arc(from, end.position), ink, width);
        }
    }
    let handles = if pointed.dragged {
        // The end itself is under the pointer.
        let own = ends.into_iter().filter(is_pointed);
        own.map(|end| (end, end.position)).collect()
    } else {
        handles(ends)
    };
    for (end, place) in handles {
        let (radius, colour) = if is_pointed(&end) {
            (POINTED_HANDLE, if is_heard { ink } else { TEXT })
        } else {
            (HANDLE, TEXT)
        };
        canvas.fill(Circle::new(on_dial(centre, RADIUS, place), radius), colour);
    }
}

/// An end that is dragged around its knob, with the values at the press.
pub(crate) struct Pull {
    pub(crate) knob: Knob,
    pub(crate) end: End,
    /// The id of the knob's parameter, and its value.
    id: usize,
    value: f64,
    rules: Rules,
    centre: Point,
    /// How far the pointer has gone around the knob, in turns of the dial.
    turned: f64,
}

impl Pull {
    pub(crate) fn new(knob: Knob, end: End, view: &View) -> Option<Self> {
        let (id, value) = at_rest(view, knob);
        Some(Self {
            knob,
            end,
            id,
            value,
            rules: view.patch.rules,
            centre: knob_centre(knob, view)?,
            turned: 0.0,
        })
    }

    /// Follows the pointer, of whose way only a share counts.
    pub(crate) fn follow(&mut self, from: Point, to: Point, share: f64) {
        let (from, to) = (from - self.centre, to - self.centre);
        // Added up step by step, so that nothing jumps where the dial has its gap.
        self.turned += angle_between(from, to) / TURN * share;
    }

    /// The amount that leads to where the end is now.
    pub(crate) fn amount(&self, start: f64) -> f64 {
        let place = (self.end.position + self.turned).clamp(0.0, 1.0);
        if place == self.end.position || self.end.way == 0.0 {
            // The amount may lead past the limit that the end is cut at.
            return start;
        }
        reach::offset_to(self.id, self.value, value(self.id, place), self.rules) / self.end.way
    }
}

/// From one direction to another the shorter way, clockwise being positive.
fn angle_between(from: Vec2, to: Vec2) -> f64 {
    from.cross(to).atan2(from.dot(to))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn placed(positions: &[f64]) -> Vec<f64> {
        let ends = positions.iter().map(|position| End {
            mover: Mover::Lfo,
            amount: 1.0,
            way: 1.0,
            position: *position,
        });
        let handles = handles(ends.collect()).into_iter();
        handles.map(|(_, place)| place).collect()
    }

    #[test]
    fn handles_with_room_stand_at_their_ends() {
        assert!(placed(&[]).is_empty());
        for position in [0.0, 0.4, 1.0] {
            assert_eq!(placed(&[position]), [position]);
        }
        let far = placed(&[1.0, 0.2, 0.5]);
        for (place, position) in far.iter().zip([0.2, 0.5, 1.0]) {
            assert!((place - position).abs() < 1e-12, "{far:?}");
        }
    }

    #[test]
    fn crowded_handles_stay_apart_and_on_the_dial() {
        let near = placed(&[0.5, 0.5]);
        assert!((near[0] + near[1] - 1.0).abs() < 1e-12, "{near:?}");
        for position in [0.0, 0.03, 0.5, 1.0] {
            // The LFO, the key and the bend wheel go both ways, and all have two routes.
            for count in 2..=18 {
                let places = placed(&vec![position; count]);
                let apart = HANDLES_APART.min(1.0 / (count - 1) as f64);
                for pair in places.windows(2) {
                    assert!((pair[1] - pair[0] - apart).abs() < 1e-9, "{places:?}");
                }
                assert!(places[0] >= 0.0 && places[count - 1] <= 1.0, "{places:?}");
            }
        }
    }

    #[test]
    fn a_way_around_the_knob_is_the_shorter_one() {
        let right = Vec2::new(1.0, 0.0);
        let down = Vec2::new(0.0, 5.0);
        assert!((angle_between(right, down) - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
        assert!((angle_between(down, right) + std::f64::consts::FRAC_PI_2).abs() < 1e-12);
        assert_eq!(angle_between(Vec2::ZERO, right), 0.0);
    }
}
