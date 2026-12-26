//! What the caller tells the screen's controls, and what it gets back.

use crate::geometry::Point;
use crate::graph;
use crate::instant::Instant;
use crate::layout::Part;
use crate::presets::PresetRequest;
use crate::range;
use crate::ratio;
use crate::screen_keyboard::{self, Play};
use crate::strip;
use crate::target_field;
use crate::theme::Accent;
use crate::view::{Display, Knob, View};
use crate::wave;
use asd4op_engine::{Levels, OpPatch, Phases};

/// Something the user did. Positions are in logical pixels, those of
/// [`WIDTH`](crate::WIDTH) by [`HEIGHT`](crate::HEIGHT), and may lie outside the window
/// while a button is held.
#[derive(Clone, Debug, PartialEq)]
pub enum Input {
    Press {
        at: Point,
        button: Button,
        modifiers: Modifiers,
        /// Two presses soon after each other are a double-click.
        time: Instant,
    },
    Move {
        at: Point,
        modifiers: Modifiers,
    },
    Release {
        button: Button,
    },
    /// The mouse wheel turned.
    Scroll {
        at: Point,
        /// Notches of the wheel, up being positive. Touchpads give parts of one.
        steps: f64,
        modifiers: Modifiers,
        time: Instant,
    },
    Key {
        key: Key,
        modifiers: Modifiers,
    },
    /// Nothing happened, but it is later now. A wheel does not say when it stops, so this is
    /// needed for as long as [`Controls::wheel_turns`](crate::Controls::wheel_turns).
    TimePassed {
        now: Instant,
    },
    /// The keyboard went elsewhere, or the window closes. Ends a drag, a turn of the wheel, and
    /// typing too.
    FocusLost,
    /// The pointer left the window, so it points at nothing on the screen.
    PointerLeft,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Left,
    /// Any other button. The screen has no use for these.
    Other,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub shift: bool,
    pub alt: bool,
    /// The key that turns letters into shortcuts: Control, or Command on a Mac.
    pub control: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Key {
    /// A key that writes something, a space included.
    Text(String),
    Enter,
    Escape,
    Tab,
    Backspace,
    Delete,
    Left,
    Right,
    Other,
}

/// A step of changing a parameter, given by its id. Every `Set` lies between a `Begin` and an
/// `End` of the same parameter.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Edit {
    Begin(usize),
    /// The value is within the parameter's range, and whole if the parameter is stepped.
    Set(usize, f64),
    End(usize),
}

/// What an [`Input`] led to.
#[derive(Clone, Debug, PartialEq)]
pub struct Response {
    /// To be carried out in this order.
    pub edits: Vec<Edit>,
    /// The accent colour the user has just picked. A personal setting, not part of the sound.
    pub accent: Option<Accent>,
    /// For the caller to carry out after the edits.
    pub preset: Option<PresetRequest>,
    /// New levels for the drawn wave of an operator, which no parameter holds.
    pub drawn: Option<(usize, Levels)>,
    /// New phases for the partials of that wave, only together with levels. Without them the wave
    /// keeps those it has.
    pub phases: Option<(usize, Phases)>,
    /// A change of drawn levels is over: a drag let go, a click, a typed level or a shape to
    /// start from. It is one step of the sound, for the host to undo.
    pub drawing_done: bool,
    /// What the user plays on the keyboard and its wheels, in this order.
    pub played: Vec<Play>,
    /// The user wants the keyboard shown or hidden. The caller does it, with
    /// [`Controls::show_keyboard`](crate::Controls::show_keyboard), once there is room.
    pub keyboard: Option<bool>,
    /// Asks for the page [`DOWNLOADS`](crate::DOWNLOADS) in the browser of the user, who clicked its
    /// link. If that fails, [`Controls::show_downloads_address`](crate::Controls::show_downloads_address)
    /// says so.
    pub opens_downloads: bool,
    pub redraw: Redraw,
    /// The screen had a use for the input. If not, the host may have one.
    pub used: bool,
}

/// How much of the screen has to be drawn again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Redraw {
    /// Everything, with [`Screen::draw`](crate::Screen::draw).
    All,
    /// Only these, each with [`Screen::draw_part`](crate::Screen::draw_part). May be empty.
    Parts(Vec<Part>),
}

impl Redraw {
    /// What to draw again to turn a picture of `before` into one of `after`.
    pub fn between(before: &View, after: &View) -> Self {
        let arrangement = |view: &View| {
            let View {
                selected,
                display,
                targets,
                choosing,
                colours_open,
                accent,
                filter_envelope,
                ..
            } = *view;
            let sheet = targets.is_some();
            let panel = view.presets.saving.is_some();
            (
                selected,
                display,
                (sheet, choosing),
                panel,
                colours_open,
                accent,
                filter_envelope,
                view.knob_rows(),
                view.keyboard.is_some(),
            )
        };
        if arrangement(before) != arrangement(after) {
            return Redraw::All;
        }

        let mut parts = Vec::new();
        if graph::shown_of(before) != graph::shown_of(after) {
            parts.push(Part::Graph);
        }
        let knob = |view: &View, knob: Knob| {
            (
                view.readouts[knob].clone(),
                view.readouts.typing_at(knob).cloned(),
                view.is_heard(knob),
                range::shown_of(view, knob),
            )
        };
        let sliders = after.sliders();
        let mut sliders = sliders.iter().map(|slider| slider.knob);
        if display_differs(before, after) || sliders.any(|s| knob(before, s) != knob(after, s)) {
            parts.push(Part::Display);
        }
        for shown in after.knobs() {
            if knob(before, shown) != knob(after, shown) {
                parts.push(Part::Knob(shown));
            }
        }
        for mover in after.target_fields() {
            if target_field::shown_of(before, *mover) != target_field::shown_of(after, *mover) {
                parts.push(Part::Target(*mover));
            }
        }
        if ratio::shown_of(before) != ratio::shown_of(after) {
            parts.push(Part::Ratio);
        }
        if before.presets.saving != after.presets.saving {
            parts.push(Part::SavePanel);
        }
        if screen_keyboard::shown_of(before) != screen_keyboard::shown_of(after) {
            parts.push(Part::Keyboard);
        }
        let new_address = before.shows_address != after.shows_address;
        if new_address || strip::shown_of_presets(before) != strip::shown_of_presets(after) {
            parts.push(Part::Strip);
        }
        Redraw::Parts(parts)
    }
}

/// Whether the large panel looks different, given that it shows the same page.
fn display_differs(before: &View, after: &View) -> bool {
    if after.targets.is_some() {
        return before.targets != after.targets;
    }
    if before.point != after.point {
        return true;
    }
    let (old, new) = (&before.patch, &after.patch);
    match after.display {
        Display::Envelope => {
            let envelopes = |op: OpPatch| (op.on, op.level, op.env, op.env_shape);
            let switches = |view: &View| view.patch.ops[view.operator()].retrigger;
            old.ops.map(envelopes) != new.ops.map(envelopes) || switches(before) != switches(after)
        }
        Display::Algorithms => old.algorithm != new.algorithm,
        Display::Presets => {
            let shown = |view: &View| {
                let presets = &view.presets;
                (
                    presets.current.clone(),
                    presets.is_new_sound(),
                    presets.sheet.clone(),
                )
            };
            shown(before) != shown(after)
        }
        Display::Page(page) => (page.content().differs)(before, after),
        Display::Wave => wave::differs(before, after),
    }
}
