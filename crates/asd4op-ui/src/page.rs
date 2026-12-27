//! The pages for the parts of the sound that are not an operator's, each in a file of its own.

pub(crate) mod filter;
mod global;
mod lfo;
mod lfo_random;
mod lfo_steps;
mod main;
mod matrix;
mod pitch;

use crate::canvas::Canvas;
use crate::envelope::Owner;
use crate::geometry::{Point, Rect};
use crate::text::Fonts;
use crate::theme::{Colour, LABEL, TEXT};
use crate::view::{Knob, View};
use asd4op_engine::heard::Obstacle;
use asd4op_engine::reach::Mover;
use asd4op_engine::{FilterType, Target};
pub use lfo_steps::step_bars;
pub(crate) use lfo_steps::{step_level, step_param};

/// A page, with the number that projects are saved with, which never changes. 0 stands for no page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    /// The summed wave and the volume.
    Main = 1,
    /// The slow wave that moves a target.
    Lfo = 3,
    /// The pitch envelope.
    Pitch = 4,
    /// What the player does moves targets.
    Matrix = 5,
    /// The filter's response, and its envelope's knobs.
    Filter = 2,
    /// The shaper's curve, and what else shapes the whole sound.
    Global = 6,
}

/// The switch at the right end of a page's header.
pub(crate) const ON_SWITCH: [&str; 1] = ["on"];

/// What a page consists of.
pub(crate) struct Content {
    pub(crate) name: &'static str,
    /// The knobs under the large panel. Without an upper row the panel is higher, and without
    /// any it takes all the room.
    pub(crate) knob_rows: fn(&View) -> [&'static [Knob]; 2],
    /// The sources whose targets are set in the upper row, each on the left of the knob of its amount.
    /// Both rows then have two columns for each of them.
    pub(crate) targets: &'static [Mover],
    /// The id of the parameter that turns the page's part of the sound on. It has a switch in
    /// the header, [`ON_SWITCH`].
    pub(crate) on: Option<usize>,
    /// The knobs in the large panel itself, which `draw` draws.
    pub(crate) sliders: fn(&View) -> Vec<Slider>,
    /// The switches there with a number that this asd.4op may not know, which `draw` then shows by the text
    /// of its readout.
    pub(crate) switches: &'static [Knob],
    /// Draws what is in the large panel, the panel itself included.
    pub(crate) draw: fn(&mut Canvas, &View),
    /// Whether two views differ in what `draw` shows, apart from the sliders.
    pub(crate) differs: fn(&View, &View) -> bool,
    /// The envelope that `draw` draws now, whose corners and loop the user can change.
    pub(crate) envelope: fn(&View) -> Option<Owner>,
    /// What a press at a point of the large panel does, apart from the switch [`ON_SWITCH`] and
    /// the envelope.
    pub(crate) press: fn(Point, &View, &Fonts) -> Option<Press>,
}

/// A press on a page's own controls. The parameters are given by their ids.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Press {
    /// Turns a switch.
    Flip(usize),
    /// Chooses a number. One that is not known here is no choice, so any other takes its place.
    Set(usize, f64),
    /// Sets several that belong together.
    SetAll(Vec<(usize, f64)>),
    /// Has the filter be one of its types and no ladder.
    FilterType(FilterType),
    /// Has it be the ladder, with the poles it had last.
    Ladder,
    /// Opens the sheet of targets.
    ChooseTarget(usize),
    /// Shows the envelope of the page's part of the sound instead of what the page shows, or
    /// back.
    ShowEnvelope,
}

/// A knob that is a level line with a handle, in the large panel.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Slider {
    pub(crate) knob: Knob,
    /// Where it can be dragged and the wheel turns it.
    pub(crate) grip: Rect,
    /// Where its number is, if it is shown. A double-click there types another one.
    pub(crate) number: Option<Rect>,
    /// From one end to the other, so that the handle stays under the pointer.
    pub(crate) way: f64,
}

impl Slider {
    pub(crate) fn contains(&self, at: Point) -> bool {
        self.grip.contains(at) || self.number.is_some_and(|number| number.contains(at))
    }
}

/// The name of what a source is set to, with the reason if nothing is heard of it there.
fn target_text(target: Target, obstacle: Option<Obstacle>) -> String {
    match obstacle {
        Some(obstacle) => format!("{}, {}", target.name(), obstacle.name()),
        None => target.name().to_string(),
    }
}

/// The colour of that name: grey says that nothing is heard.
fn target_ink(obstacle: Option<Obstacle>) -> Colour {
    if obstacle.is_some() { LABEL } else { TEXT }
}

impl Page {
    /// The pages there are, in the order of their names under the graph: filter, lfo, pitch,
    /// matrix, main, global.
    pub const ALL: &[Page] = &[
        Page::Filter,
        Page::Lfo,
        Page::Pitch,
        Page::Matrix,
        Page::Main,
        Page::Global,
    ];

    pub(crate) fn content(self) -> &'static Content {
        match self {
            Page::Main => &main::CONTENT,
            Page::Lfo => &lfo::CONTENT,
            Page::Pitch => &pitch::CONTENT,
            Page::Matrix => &matrix::CONTENT,
            Page::Filter => &filter::CONTENT,
            Page::Global => &global::CONTENT,
        }
    }

    pub fn number(self) -> u8 {
        self as u8
    }

    /// The page with a number, if this asd.4op has it.
    pub fn from_number(number: u8) -> Option<Page> {
        let mut pages = Page::ALL.iter().copied();
        pages.find(|page| page.number() == number)
    }
}
