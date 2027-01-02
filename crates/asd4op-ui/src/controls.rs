//! The screen's controls: what pointer, wheel and keys do.

use crate::envelope::{
    Corner, EnvelopeKnobs, Owner, Switch, corner_at, loop_at, loop_param, owner_shown, switch_at,
};
use crate::faces::embedded_fonts;
use crate::fm_switch;
use crate::geometry::{Point, Vec2};
use crate::graph::{Stepper, algorithm_at, operator_at, stepper_at};
use crate::input::{Button, Edit, Input, Key, Modifiers, Redraw, Response};
use crate::instant::Instant;
use crate::knob::number_area;
use crate::layout::{Part, area, knob_centre};
use crate::operator_tabs::tab_at;
use crate::page::{ON_SWITCH, Press as PagePress, Slider, step_bars, step_level, step_param};
use crate::preset_sheet;
use crate::presets::{PresetProblem, PresetRequest, Presets, SavedSound};
use crate::range::{End, PointedKnob, Pull, end_at, ends};
use crate::save_panel;
use crate::screen_keyboard::{KeyboardPart, Play, Played, ScreenKeyboard, Wheel};
use crate::strip::{
    COLOURS, KEYBOARD_BUTTON, LOGO, PresetButton, colour_at, page_at, preset_button_at,
};
use crate::switch;
use crate::target_field::field_at;
use crate::target_sheet::target_at;
use crate::text::Fonts;
use crate::text_field;
use crate::theme::Accent;
use crate::value::shown_by;
use crate::version_line;
use crate::view::{
    Copying, Display, Knob, PointedBar, Readout, Readouts, Selection, TextField, Typing, View,
};
use crate::wave::{self as wave_page, Press as WavePress, level_text, parse_level};
use asd4op_engine::params::{
    self, ALGORITHM, FILTER_LADDER, FILTER_TYPE, OP_EXTRA_BASE, OP_WAVE_BASE, operator_params,
};
use asd4op_engine::reach::Mover;
use asd4op_engine::wave::{self, MAX_PARTIALS, starting_levels};
use asd4op_engine::{FilterType, Levels, NUM_ALGORITHMS, NUM_OPS, Phases, Rules};
use std::time::Duration;

/// How far the pointer may move during a click. Beyond it, it drags.
pub(crate) const CLICK_REACH: f64 = 3.0;
const DOUBLE_CLICK_TIME: Duration = Duration::from_millis(400);

/// The way that turns a knob from one end to the other.
const KNOB_WAY: f64 = 180.0;
/// The same for the level ring around an operator.
const RING_WAY: f64 = 150.0;
/// Shift makes the steps of drags and of the wheel this much smaller.
const FINE: f64 = 0.1;
/// How far a notch of the wheel turns a knob, as a share of the whole way.
const NUDGE: f64 = 0.01;
/// A wheel that rests this long has stopped turning. Between two pushes of a finger is less.
const WHEEL_PAUSE: Duration = Duration::from_millis(500);

/// The state of the screen that is not part of the sound: what is selected, open, dragged or
/// typed. The values themselves stay with the caller, who passes them in by parameter id.
pub struct Controls {
    fonts: Fonts,
    selected: usize,
    display: Display,
    /// What an open sheet of algorithms or presets lies over, to go back to.
    behind: Display,
    /// The parameter that the sheet of targets is open for.
    choosing: Option<usize>,
    colours_open: bool,
    /// The browser could not be opened since the colours are open.
    shows_address: bool,
    accent: Accent,
    presets: Presets,
    /// The filter page shows the filter's envelope.
    filter_envelope: bool,
    /// The poles that the ladder had when the user last chose another kind of filter.
    poles: u8,
    /// What the input just handled asks for.
    request: Option<PresetRequest>,
    /// The levels of the operators' drawn waves, as the caller last showed them.
    drawn: [Levels; NUM_OPS],
    /// The phases of their partials, shown likewise.
    phases: [Phases; NUM_OPS],
    /// The rules of the sound, as the caller last showed them.
    rules: Rules,
    /// New levels that the input just handled gives an operator.
    new_drawn: Option<(usize, Levels)>,
    /// New phases that come with these levels.
    new_phases: Option<(usize, Phases)>,
    /// The input just handled finished a change of drawn levels.
    drawing_done: bool,
    /// The input just handled was a click on the link to the downloads.
    opens_downloads: bool,
    typing: Option<Typing>,
    drag: Option<Drag>,
    alt_press: Option<AltPress>,
    turn: Option<Turn>,
    /// The last press, if it can be the first of a double-click.
    pressed: Option<SpotPress>,
    /// Where the pointer is, while it is over the window.
    pointer: Option<Point>,
    drawing: Option<Drawing>,
    step_drawing: Option<StepDrawing>,
    /// The last press on a bar, to tell a double-click.
    bar_pressed: Option<BarPress>,
    bar_typing: Option<BarTyping>,
    keyboard: ScreenKeyboard,
    /// What the input just handled plays.
    plays: Vec<Play>,
    /// The input just handled asks for the keyboard, or for the room it takes.
    wants_keyboard: Option<bool>,
}

/// Something that a double-click has a meaning for, apart from the bars of a drawn wave. An operator
/// in the graph is not one: some stand at level 0 in a new asd.4op, so going back there would
/// silence them, while the user may only have clicked twice to select one.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Spot {
    Number(Knob),
    Dial(Knob),
    Corner(Owner, Corner),
    /// The end of what a source does to a knob.
    End(Knob, Mover),
    /// The bar of one of the LFO's steps.
    Step(usize),
    /// The modulation wheel beside the keyboard.
    ModWheel,
    /// The link to the downloads.
    Downloads,
    /// A sound on the sheet of presets, which closes when it is loaded.
    Sound,
}

#[derive(Clone, Copy)]
struct SpotPress {
    spot: Spot,
    at: Point,
    time: Instant,
}

/// The press that is handled now.
#[derive(Clone, Copy)]
struct Press {
    at: Point,
    time: Instant,
    /// The press before it, if that can be the first of a double-click.
    earlier: Option<SpotPress>,
}

impl Press {
    /// Whether it is the second one of a double-click on what it is on.
    fn is_second_on(&self, spot: Spot) -> bool {
        self.earlier.is_some_and(|earlier| {
            earlier.spot == spot
                && earlier.at.distance(self.at) <= CLICK_REACH
                && self.time.saturating_duration_since(earlier.time) <= DOUBLE_CLICK_TIME
        })
    }
}

/// A press on the bars of a drawn wave that is held: each bar the pointer crosses takes the
/// level of its height.
struct Drawing {
    operator: usize,
    last: Point,
    /// A level has changed since the press.
    changed: bool,
}

/// A press on the bars of the LFO's steps that is held. It draws like one on a drawn wave, but
/// each level is a parameter.
struct StepDrawing {
    last: Point,
    /// The parameters that have begun to change, and their latest values.
    begun: Vec<(usize, f64)>,
}

struct BarPress {
    operator: usize,
    place: usize,
    at: Point,
    time: Instant,
    /// The bar's level before the press.
    before: f32,
}

/// A level that is being typed for a bar.
struct BarTyping {
    operator: usize,
    place: usize,
    field: TextField,
}

/// A press that is held. It becomes a drag once the pointer has moved far enough.
struct Drag {
    grip: Grip,
    from: Point,
    last: Point,
    moving: bool,
    /// The way since the drag began, with the parts made with Shift counted less.
    travel: Vec2,
    /// The parameters that have begun to change, and their latest values.
    begun: Vec<(usize, f64)>,
    /// It is on an operator in the graph, and letting go without a drag opens that.
    opens_operator: bool,
}

/// A press on an operator with Alt that is held. Let go where it was, it switches the operator on or
/// off, and on another operator it copies the first one there.
struct AltPress {
    operator: usize,
    from: Point,
    last: Point,
    moving: bool,
}

impl AltPress {
    fn move_to(&mut self, at: Point) {
        self.last = at;
        self.moving |= at.distance(self.from) >= CLICK_REACH;
    }

    /// The operator on its way, once the press is no click any more.
    fn copying(&self, view: &View) -> Option<Copying> {
        self.moving.then(|| Copying {
            from: self.operator,
            to: operator_at(self.last, view).filter(|to| *to != self.operator),
            at: self.last,
        })
    }
}

/// One turn of the wheel over a knob, from its first notch until the wheel rests.
struct Turn {
    param: usize,
    latest: Instant,
    /// The parameter has begun to change.
    begun: bool,
    /// The part of a step that a stepped parameter has not made yet.
    rest: f64,
}

/// What is dragged, with the values at the press.
enum Grip {
    /// Changes one parameter, by this share of its range for each pixel to the right and down.
    Slider {
        param: usize,
        start: f64,
        per_pixel: Vec2,
    },
    Corner {
        corner: Corner,
        owner: Owner,
        start: EnvelopeKnobs,
    },
    /// The end of what a source does to a knob, with the amount at the press.
    End { pull: Pull, start: f64 },
}

impl Grip {
    /// The parameters it can change, each with the value at the press and the one after
    /// `travel`.
    fn values(&self, travel: Vec2) -> Vec<(usize, f64, f64)> {
        match *self {
            Grip::End { ref pull, start } => {
                vec![(pull.end.mover.amount_param(), start, pull.amount(start))]
            }
            Grip::Slider {
                param,
                start,
                per_pixel,
            } => {
                vec![(param, start, turned(param, start, travel.dot(per_pixel)))]
            }
            Grip::Corner {
                corner,
                owner,
                start,
            } => {
                let end = start.dragged(corner, travel);
                let changes = owner.params().into_iter().zip(start.values());
                let changes = changes.zip(end.values());
                changes
                    .map(|((param, start), end)| (param, start, end))
                    .collect()
            }
        }
    }
}

impl Drag {
    fn new(grip: Grip, from: Point) -> Self {
        Self {
            grip,
            from,
            last: from,
            moving: false,
            travel: Vec2::ZERO,
            begun: Vec::new(),
            opens_operator: false,
        }
    }

    fn move_to(&mut self, at: Point, fine: bool, edits: &mut Vec<Edit>) {
        let step = if self.moving {
            at - self.last
        } else {
            let way = at - self.from;
            if way.hypot() < CLICK_REACH {
                return;
            }
            self.moving = true;
            // Without this the value would jump by the way that was only a click so far.
            way * (1.0 - CLICK_REACH / way.hypot())
        };
        self.last = at;
        let share = if fine { FINE } else { 1.0 };
        self.travel += step * share;
        if let Grip::End { pull, .. } = &mut self.grip {
            pull.follow(at - step, at, share);
        }

        for (param, start, value) in self.grip.values(self.travel) {
            set_held(&mut self.begun, param, start, value, edits);
        }
    }
}

/// Sets a parameter during a press that is held, which began with it at `start`. `begun` holds the
/// parameters that have begun to change since then, with their latest values.
fn set_held(
    begun: &mut Vec<(usize, f64)>,
    param: usize,
    start: f64,
    value: f64,
    edits: &mut Vec<Edit>,
) {
    let (start, value) = (settled(param, start), settled(param, value));
    match begun.iter_mut().find(|(id, _)| *id == param) {
        Some((_, latest)) if *latest == value => {}
        Some((_, latest)) => {
            *latest = value;
            edits.push(Edit::Set(param, value));
        }
        None if start == value => {}
        None => {
            begun.push((param, value));
            edits.extend([Edit::Begin(param), Edit::Set(param, value)]);
        }
    }
}

/// The nearest value the parameter can have, or its first choice for one that does nothing.
fn settled(param: usize, value: f64) -> f64 {
    let def = params::param(param);
    let value = def.sanitize(value);
    let value = if def.kind.is_stepped() {
        value.round()
    } else {
        value
    };
    params::choices(param).map_or(value, |choices| choices[place_in(choices, value)])
}

/// Which of the choices a value is. One that does nothing counts as the first, which is off.
fn place_in(choices: &[f64], value: f64) -> usize {
    let same = |choice: &f64| *choice == value.round();
    choices.iter().position(same).unwrap_or(0)
}

/// Where a value is on the way of its knob, 0..=1. Choices are as far from each other as there is
/// room for.
fn position(param: usize, value: f64) -> f64 {
    let def = params::param(param);
    match params::choices(param) {
        Some(choices) => {
            place_in(choices, value) as f64 / choices.len().saturating_sub(1).max(1) as f64
        }
        None => (value - def.min) / (def.max - def.min),
    }
}

/// The value that lies so far from another one, as a share of the knob's way.
fn turned(param: usize, start: f64, share: f64) -> f64 {
    let def = params::param(param);
    match params::choices(param) {
        Some(choices) => {
            let steps = share * choices.len().saturating_sub(1) as f64;
            stepped(param, start, steps.round())
        }
        None => start + share * (def.max - def.min),
    }
}

/// The value so many whole steps from another one.
fn stepped(param: usize, start: f64, steps: f64) -> f64 {
    let Some(choices) = params::choices(param) else {
        return start + steps;
    };
    let last = choices.len().saturating_sub(1) as f64;
    choices[(place_in(choices, start) as f64 + steps).clamp(0.0, last) as usize]
}

/// Adds a whole change of a parameter from `old`, unless that is the value already.
fn change(edits: &mut Vec<Edit>, param: usize, old: f64, value: f64) {
    let value = settled(param, value);
    // The plugin keeps values as `f32`, so a default comes back from it a little off.
    if value as f32 != old as f32 {
        edits.extend([
            Edit::Begin(param),
            Edit::Set(param, value),
            Edit::End(param),
        ]);
    }
}

/// The edits of several whole changes, so that all of them are held at the same time. That makes them one
/// change for the host.
fn as_one_change(mut changes: Vec<Edit>) -> Vec<Edit> {
    let order = |edit: &Edit| match edit {
        Edit::Begin(_) => 0,
        Edit::Set(..) => 1,
        Edit::End(_) => 2,
    };
    changes.sort_by_key(order);
    changes
}

/// Puts a parameter back to where it stands in a new sound.
fn reset(edits: &mut Vec<Edit>, param: usize, values: &dyn Fn(usize) -> f64) {
    let new = params::param(param).in_new_sound();
    change(edits, param, values(param), new);
}

impl Controls {
    /// `accent` is the colour the user has picked before.
    pub fn new(accent: Accent) -> Self {
        Self {
            fonts: embedded_fonts(),
            selected: 0,
            display: Display::default(),
            behind: Display::default(),
            choosing: None,
            colours_open: false,
            shows_address: false,
            accent,
            presets: Presets::default(),
            filter_envelope: false,
            poles: 4,
            request: None,
            drawn: [wave::sine_levels(); NUM_OPS],
            phases: [[0.0; MAX_PARTIALS]; NUM_OPS],
            rules: Rules::default(),
            new_drawn: None,
            new_phases: None,
            drawing_done: false,
            opens_downloads: false,
            typing: None,
            drag: None,
            alt_press: None,
            turn: None,
            pressed: None,
            pointer: None,
            drawing: None,
            step_drawing: None,
            bar_pressed: None,
            bar_typing: None,
            keyboard: ScreenKeyboard::default(),
            plays: Vec::new(),
            wants_keyboard: None,
        }
    }

    /// What to come back to later. The sheets are only passing: they count as what is behind them.
    pub fn selection(&self) -> Selection {
        let place = self.place();
        Selection {
            operator: self.selected,
            page: match place {
                Display::Page(page) => Some(page),
                _ => None,
            },
            wave: place == Display::Wave,
        }
    }

    /// Goes to a selection. This closes an open sheet, the panel to save too, and ends typing, which
    /// was meant for what was selected before. A drag goes on with the parameters it holds.
    pub fn select(&mut self, selection: Selection) {
        self.selected = selection.operator.min(NUM_OPS - 1);
        self.show(match selection.page {
            Some(page) => Display::Page(page),
            None if selection.wave => Display::Wave,
            None => Display::Envelope,
        });
        self.presets.close_panel();
        self.typing = None;
        self.bar_typing = None;
        self.pressed = None;
        self.bar_pressed = None;
        // The user pressed before this was shown.
        self.alt_press = None;
        if let Some(drag) = &mut self.drag {
            drag.opens_operator = false;
        }
    }

    /// Puts something else on the display, and closes the sheet of targets over it.
    fn show(&mut self, display: Display) {
        self.display = display;
        self.choosing = None;
    }

    /// What is on the display, or behind the sheet there.
    fn place(&self) -> Display {
        match self.display {
            Display::Algorithms | Display::Presets => self.behind,
            shown => shown,
        }
    }

    fn open_sheet(&mut self, sheet: Display) {
        self.behind = self.place();
        self.show(sheet);
    }

    /// Goes back to what was shown before a sheet, whichever it is.
    fn close_sheet(&mut self) {
        self.show(self.place());
    }

    /// Whether a sheet of algorithms, presets or targets is open.
    fn shows_sheet(&self) -> bool {
        self.choosing.is_some() || self.display != self.place()
    }

    /// Shows the selected operator's own display.
    fn open_operator(&mut self) {
        // Its wave, if that of another was shown.
        let display = if self.place() == Display::Wave {
            Display::Wave
        } else {
            Display::Envelope
        };
        self.show(display);
    }

    /// Opens the sheet of targets for a parameter whose value is the number of one. It lies over
    /// the display until one is picked, or the user goes elsewhere.
    pub fn choose_target(&mut self, param: usize) {
        self.choosing = Some(param);
        self.typing = None;
    }

    /// Whether the sheet of presets or the panel to save is open, which need to know the names
    /// there are.
    pub fn needs_preset_names(&self) -> bool {
        self.shows_presets() || self.presets.is_saving()
    }

    fn shows_presets(&self) -> bool {
        self.display == Display::Presets
    }

    /// Closes the sheet of presets, once the sound picked there is loaded. The keys go back to the
    /// host with it: they may be for playing the sound.
    pub fn close_presets(&mut self) {
        if self.shows_presets() {
            self.close_sheet();
        }
    }

    /// Closes the panel to save, once the preset is saved.
    pub fn close_saving(&mut self) {
        self.presets.close_panel();
    }

    /// The levels of the operators' drawn waves, which no parameter holds.
    pub fn show_drawn(&mut self, drawn: [Levels; NUM_OPS]) {
        self.drawn = drawn;
    }

    /// The phases of their partials.
    pub fn show_phases(&mut self, phases: [Phases; NUM_OPS]) {
        self.phases = phases;
    }

    /// Shows the keyboard along the bottom, or hides it. Whatever is held there is let go of: the
    /// caller does the same with what it passed on.
    pub fn show_keyboard(&mut self, shown: bool) {
        self.keyboard.show(shown);
    }

    pub fn shows_keyboard(&self) -> bool {
        self.keyboard.is_shown()
    }

    /// What is played now, by the screen and by the host. Returns whether the screen looks
    /// different with it.
    pub fn show_played(&mut self, played: Played) -> bool {
        self.keyboard.set_played(played)
    }

    /// By which rules the sound sounds, which decides how far sources reach and which times the knobs
    /// have. No parameter holds them, and the user does not change them.
    pub fn show_rules(&mut self, rules: Rules) {
        self.rules = rules;
    }

    /// The presets there are, in the order to show them. If some are factory sounds,
    /// [`Self::set_factory_presets`] has to follow.
    pub fn list_presets(&mut self, names: Vec<String>) {
        self.presets.list(names);
    }

    /// Those of the listed presets that are factory sounds: they are built in, so nothing can be
    /// saved over them, and they cannot be deleted.
    pub fn set_factory_presets(&mut self, names: Vec<String>) {
        self.presets.set_factory(names);
    }

    /// The preset that the sound came from, or `None`, and the sound that was saved, which is
    /// that of a new asd.4op if there is no preset.
    pub fn set_preset(&mut self, name: Option<String>, sound: SavedSound) {
        self.presets.set_current(name, sound);
    }

    /// Whether the strip offers to go back to the sound that a preset has replaced, with
    /// [`PresetRequest::Back`]. The caller has that sound, and knows how long it is worth going
    /// back to.
    pub fn offer_way_back(&mut self, offered: bool) {
        self.presets.offer_way_back(offered);
    }

    /// Shows the address of the downloads in place of the link to them, until the colours close: the
    /// browser could not be opened.
    pub fn show_downloads_address(&mut self) {
        self.shows_address = self.colours_open;
    }

    /// Tells the user, in the panel to save if it is open and else on the sheet, until the next
    /// press or key.
    pub fn show_preset_problem(&mut self, problem: PresetProblem) {
        self.presets.show_problem(problem);
    }

    /// What the screen shows now. `values` gives each parameter's value by its id.
    pub fn view(&self, values: &dyn Fn(usize) -> f64) -> View {
        let value = |id: usize| params::param(id).sanitize(values(id));
        let mut view = View {
            patch: self.rules.patch(value),
            drawn: self.drawn,
            phases: self.phases,
            bar: None,
            step: None,
            point: Vec::new(),
            copying: None,
            pointed: None,
            selected: self.selected,
            display: self.display,
            targets: self.choosing.map(|id| params::target(value(id))),
            choosing: self.choosing,
            colours_open: self.colours_open,
            version: env!("CARGO_PKG_VERSION"),
            shows_address: self.colours_open && self.shows_address,
            accent: self.accent,
            readouts: Readouts::default(),
            presets: self
                .presets
                .view(self.shows_presets(), values, &self.drawn, &self.phases),
            filter_envelope: self.filter_envelope,
            keyboard: self.keyboard.view(),
        };
        view.bar = self.pointed_bar(&view);
        view.step = self.pointed_step(&view);
        let sliders = view.sliders().into_iter().map(|slider| slider.knob);
        let switches = view.switches().iter().copied();
        for knob in view.knobs().chain(sliders).chain(switches) {
            let id = knob.param(self.selected);
            let def = params::param(id);
            // The other choices may be of a newer asd.4op. Those are kept, and say so.
            let shown = if knob == Knob::Sync {
                settled(id, value(id))
            } else {
                value(id)
            };
            view.readouts[knob] = Readout {
                position: position(id, shown) as f32,
                text: shown_by(self.rules, def.shown_as, shown),
            };
        }
        // The host can take a knob off the screen, for example by fixing the frequency.
        let typing = self.typing.clone().filter(|t| view.can_type(t.knob));
        view.readouts.typing = typing;
        view.copying = (self.alt_press.as_ref()).and_then(|press| press.copying(&view));
        view.point = self
            .pointed_corner(&view)
            .map_or(Vec::new(), |(owner, corner)| {
                owner.readouts_of(corner, self.rules, value)
            });
        view.pointed = self.pointed_knob(&view);
        view
    }

    /// Whether something is being typed, so that keys are needed. `values` is as for
    /// [`Self::view`].
    pub fn is_typing(&self, values: &dyn Fn(usize) -> f64) -> bool {
        if self.presets.is_naming() || self.searches_presets() {
            return true;
        }
        if self.typing.is_none() && self.bar_typing.is_none() {
            return false;
        }
        let view = self.view(values);
        view.readouts.typing.is_some() || view.bar.is_some_and(|bar| bar.typing.is_some())
    }

    /// The knob that the pointer is on or drags something of, if a source is set to it.
    fn pointed_knob(&self, view: &View) -> Option<PointedKnob> {
        if self.presets.is_saving() || self.draws() || self.alt_press.is_some() {
            return None;
        }
        let (knob, mover, dragged) = match &self.drag {
            Some(Drag {
                grip: Grip::End { pull, .. },
                moving,
                ..
            }) => (pull.knob, Some(pull.end.mover), *moving),
            // The pointer may cross other knobs while it turns this one.
            Some(drag) => (knob_at(drag.from, view)?, None, false),
            None => {
                let at = self.pointer?;
                let knob = knob_at(at, view)?;
                let end = end_at(at, view, knob);
                (knob, end.map(|end| end.mover), false)
            }
        };
        // The host can take the knob off the screen or the source off the knob.
        if !view.can_change(knob) {
            return None;
        }
        let ends = ends(view, knob);
        let is_there = |mover| ends.iter().any(|end| end.mover == mover);
        (!ends.is_empty() && mover.is_none_or(is_there)).then_some(PointedKnob {
            knob,
            mover,
            dragged,
        })
    }

    /// The point of an envelope that the pointer is on or drags.
    fn pointed_corner(&self, view: &View) -> Option<(Owner, Corner)> {
        if self.presets.is_saving() || self.draws() || self.alt_press.is_some() {
            return None;
        }
        let shown = owner_shown(view)?;
        match &self.drag {
            Some(drag) => match drag.grip {
                Grip::Corner { corner, owner, .. } => (owner == shown).then_some((owner, corner)),
                Grip::Slider { .. } | Grip::End { .. } => None,
            },
            None => corner_at(self.pointer?, view, shown).map(|corner| (shown, corner)),
        }
    }

    /// The bar that the pointer is on, or whose level is typed, if it plays.
    fn pointed_bar(&self, view: &View) -> Option<PointedBar> {
        if self.presets.is_saving() {
            // The panel lies over the bars, and takes every press.
            return None;
        }
        let bars = wave_page::bars(view)?;
        let operator = view.operator();
        let (place, typing) = match &self.bar_typing {
            Some(typing) if typing.operator == operator => (typing.place, Some(&typing.field)),
            _ => match &self.drawing {
                Some(drawing) => (bars.place_at(drawing.last.x), None),
                None => {
                    let at = self.pointer.filter(|at| bars.reach(*at))?;
                    (bars.place_at(at.x), None)
                }
            },
        };
        let plays = view.patch.ops[operator].wave.series.contains(place + 1);
        (place < bars.count && plays).then(|| PointedBar {
            place,
            value: level_text(view.drawn[operator][place]),
            typing: typing.cloned(),
        })
    }

    /// The step of the LFO whose bar the pointer is on or draws.
    fn pointed_step(&self, view: &View) -> Option<usize> {
        if self.presets.is_saving() || self.drag.is_some() {
            return None;
        }
        let bars = step_bars(view)?;
        let at = match &self.step_drawing {
            Some(drawing) => drawing.last,
            None => self.pointer.filter(|at| bars.reach(*at))?,
        };
        Some(bars.place_at(at.x))
    }

    /// Whether a press on bars is held.
    fn draws(&self) -> bool {
        self.drawing.is_some() || self.step_drawing.is_some()
    }

    /// Gives the steps from where the pointer was to `at` the levels of its way.
    fn draw_steps_to(
        &mut self,
        at: Point,
        view: &View,
        values: &dyn Fn(usize) -> f64,
        edits: &mut Vec<Edit>,
    ) {
        let (Some(drawing), Some(bars)) = (&mut self.step_drawing, step_bars(view)) else {
            return;
        };
        let is_away = |press: SpotPress| at.distance(press.at) > CLICK_REACH;
        if self.pressed.is_some_and(is_away) {
            // A stroke is not the first click of two.
            self.pressed = None;
        }
        for (place, y) in bars.drawn_between(drawing.last, at) {
            let param = step_param(place);
            let level = step_level(&bars, y);
            set_held(&mut drawing.begun, param, values(param), level, edits);
        }
        drawing.last = at;
    }

    /// A press on the bars of the LFO's steps: sets the one there and begins to draw, or as the
    /// second of a double-click puts it back to 0.
    fn press_steps(
        &mut self,
        press: Press,
        place: usize,
        view: &View,
        values: &dyn Fn(usize) -> f64,
        edits: &mut Vec<Edit>,
    ) {
        if self.is_double_click(press, Spot::Step(place)) {
            reset(edits, step_param(place), values);
            return;
        }
        self.step_drawing = Some(StepDrawing {
            last: press.at,
            begun: Vec::new(),
        });
        self.draw_steps_to(press.at, view, values, edits);
    }

    /// Gives an operator another drawn wave as a whole, in one step.
    fn replace_drawn(&mut self, operator: usize, levels: Levels, phases: Phases) {
        let has_phases = self.phases[operator] == phases;
        if self.drawn[operator] == levels && has_phases {
            return;
        }
        self.drawn[operator] = levels;
        self.new_drawn = Some((operator, levels));
        if !has_phases {
            self.phases[operator] = phases;
            self.new_phases = Some((operator, phases));
        }
        self.drawing_done = true;
    }

    /// Gives a bar of the selected operator's drawn wave a level, if its partial plays.
    /// Returns whether the level changed.
    fn set_level(&mut self, view: &View, place: usize, level: f32) -> bool {
        let operator = self.selected;
        let plays = view.patch.ops[operator].wave.series.contains(place + 1);
        let Some(old) = self.drawn[operator].get_mut(place) else {
            return false;
        };
        if !plays || *old == level {
            return false;
        }
        *old = level;
        self.new_drawn = Some((operator, self.drawn[operator]));
        true
    }

    /// Draws from where the pointer was to `at`.
    fn draw_to(&mut self, at: Point, view: &View) {
        let Some(drawing) = &self.drawing else {
            return;
        };
        let bars = wave_page::bars(view).filter(|_| drawing.operator == self.selected);
        let Some(bars) = bars else {
            return;
        };
        let mut changed = false;
        for (place, y) in bars.drawn_between(drawing.last, at) {
            changed |= self.set_level(view, place, bars.level_at(y));
        }
        if let Some(drawing) = &mut self.drawing {
            drawing.last = at;
            drawing.changed |= changed;
        }
    }

    /// A press on the bars of a drawn wave: sets the bar there and begins to draw, or on a
    /// second press soon after the first, begins to type its level instead.
    fn press_bars(&mut self, at: Point, time: Instant, view: &View) {
        let Some(bars) = wave_page::bars(view) else {
            return;
        };
        let (operator, place) = (self.selected, bars.place_at(at.x));
        let double = self.bar_pressed.take().filter(|earlier| {
            earlier.operator == operator
                && earlier.place == place
                && earlier.at.distance(at) <= CLICK_REACH
                && time.saturating_duration_since(earlier.time) <= DOUBLE_CLICK_TIME
        });
        let plays = view.patch.ops[operator].wave.series.contains(place + 1);
        if let Some(earlier) = double
            && plays
        {
            // The first click of the two meant to type, not to set a level.
            self.drawing_done |= self.set_level(view, place, earlier.before);
            self.typing = None;
            self.bar_typing = Some(BarTyping {
                operator,
                place,
                field: TextField {
                    text: level_text(earlier.before),
                    selected: true,
                },
            });
            return;
        }
        let before = self.drawn[operator][place];
        let changed = self.set_level(view, place, bars.level_at(at.y));
        self.bar_pressed = Some(BarPress {
            operator,
            place,
            at,
            time,
            before,
        });
        self.drawing = Some(Drawing {
            operator,
            last: at,
            changed,
        });
    }

    /// Sets the level that is typed, unless the text is the one shown for the level already.
    fn take_typed_level(&mut self, view: &View) {
        let Some(typing) = &self.bar_typing else {
            return;
        };
        let (operator, place) = (typing.operator, typing.place);
        let current = self.drawn[operator][place];
        let text = &typing.field.text;
        if *text == level_text(current) || operator != self.selected {
            return;
        }
        if let Some(level) = parse_level(text) {
            self.drawing_done |= self.set_level(view, place, level);
        }
    }

    /// What a key does while a bar's level is typed.
    fn type_level(&mut self, key: Key, modifiers: Modifiers, view: &View) {
        match key {
            Key::Enter => {
                self.take_typed_level(view);
                self.bar_typing = None;
            }
            Key::Tab => {
                self.take_typed_level(view);
                let next = self.bar_typing.as_ref().and_then(|typing| {
                    let bars = wave_page::bars(view)?;
                    let series = view.patch.ops[typing.operator].wave.series;
                    let mut later = typing.place + 1..bars.count;
                    later.find(|place| series.contains(place + 1))
                });
                match (next, &mut self.bar_typing) {
                    (Some(place), Some(typing)) => {
                        typing.place = place;
                        typing.field = TextField {
                            text: level_text(self.drawn[typing.operator][place]),
                            selected: true,
                        };
                    }
                    _ => self.bar_typing = None,
                }
            }
            Key::Escape => self.bar_typing = None,
            _ => {
                if let Some(typing) = &mut self.bar_typing {
                    let field = &mut typing.field;
                    text_field::edit(&mut field.text, &mut field.selected, &key, modifiers);
                }
            }
        }
    }

    /// Whether a press at a point takes hold of something, which goes on until it is let go of: a key, a
    /// wheel, a knob, a point or bars. Any other press does all it does at once. On a touch screen a
    /// finger may also want to move the page, and only holds do not leave it that.
    pub fn takes_hold_at(&self, at: Point, values: &dyn Fn(usize) -> f64) -> bool {
        if self.presets.is_saving() || self.colours_open {
            return false;
        }
        if let Some(part) = self.keyboard.part_at(at) {
            return matches!(part, KeyboardPart::Key { .. } | KeyboardPart::Wheel(_));
        }
        let view = self.view(values);
        if let Some(knob) = knob_at(at, &view) {
            return knob != Knob::Fm;
        }
        operator_at(at, &view).is_some()
            || owner_shown(&view).is_some_and(|owner| corner_at(at, &view, owner).is_some())
            || wave_page::bars(&view).is_some_and(|bars| bars.reach(at))
            || step_bars(&view).is_some_and(|bars| bars.reach(at))
    }

    /// The key of the keyboard at a point, and how hard it is hit there.
    pub fn key_at(&self, at: Point) -> Option<(u8, f32)> {
        match self.keyboard.part_at(at)? {
            KeyboardPart::Key { key, velocity } => Some((key, velocity)),
            _ => None,
        }
    }

    /// Whether a turn of the wheel goes on. It ends by itself some time after the last notch,
    /// which the controls only notice with [`Input::TimePassed`].
    pub fn wheel_turns(&self) -> bool {
        self.turn.is_some()
    }

    /// Acts on something the user did. `values` gives each parameter's value by its id, as
    /// for [`Self::view`]; the caller then carries out the edits.
    ///
    /// The response says what this input made different. For what the host changes, compare
    /// two views with [`Redraw::between`].
    pub fn handle(&mut self, input: Input, values: &dyn Fn(usize) -> f64) -> Response {
        let before = self.view(values);
        self.typing = before.readouts.typing.clone();
        // The host can take the bar away, for example with fewer partials or another series.
        if before.bar.as_ref().is_none_or(|bar| bar.typing.is_none()) {
            self.bar_typing = None;
        }
        let mut edits = Vec::new();
        let used = match input {
            Input::Press {
                at,
                button: Button::Left,
                modifiers,
                time,
            } if at.is_finite() => {
                self.pointer = Some(at);
                // The release of an earlier press may have gone to another window.
                self.release(&mut edits);
                self.end_turn(&mut edits);
                self.press(at, modifiers, time, &before, values, &mut edits);
                true
            }
            Input::Move { at, modifiers } if at.is_finite() => {
                let play = self.keyboard.move_to(at, modifiers.shift);
                self.plays.extend(play);
                let is_away = |press: SpotPress| at.distance(press.at) > CLICK_REACH;
                if self.keyboard.is_held() && self.pressed.is_some_and(is_away) {
                    // A drag is not the first click of two.
                    self.pressed = None;
                }
                // While it plays, it points at nothing else.
                self.pointer = (!self.keyboard.is_held()).then_some(at);
                if let Some(drag) = &mut self.drag {
                    drag.move_to(at, modifiers.shift, &mut edits);
                }
                self.draw_to(at, &before);
                self.draw_steps_to(at, &before, values, &mut edits);
                if let Some(press) = &mut self.alt_press {
                    press.move_to(at);
                }
                self.drag.is_some()
                    || self.draws()
                    || self.alt_press.is_some()
                    || self.keyboard.is_held()
            }
            Input::Release {
                button: Button::Left,
            } => {
                if let Some(press) = self.alt_press.take() {
                    self.end_alt_press(&press, &before, values, &mut edits);
                    true
                } else {
                    let is_click = |drag: &Drag| drag.opens_operator && !drag.moving;
                    let opens = self.drag.as_ref().is_some_and(is_click);
                    let used = self.release(&mut edits);
                    if opens {
                        self.open_operator();
                    }
                    used
                }
            }
            Input::Scroll {
                at,
                steps,
                modifiers,
                time,
            } if at.is_finite() && steps.is_finite() => {
                self.end_rested_turn(time, &mut edits);
                if !self.presets.is_saving()
                    && self.keyboard.part_at(at) == Some(KeyboardPart::Wheel(Wheel::Mod))
                {
                    let play = self.keyboard.scroll(steps, modifiers.shift);
                    self.plays.extend(play);
                }
                let param = self.under_wheel(at, &before);
                if let Some(param) = param {
                    self.scroll(param, steps, modifiers.shift, time, values, &mut edits);
                }
                param.is_some() || !self.plays.is_empty()
            }
            Input::Press { .. }
            | Input::Move { .. }
            | Input::Release { .. }
            | Input::Scroll { .. } => false,
            Input::Key { key, modifiers } => self.key(key, modifiers, &before, values, &mut edits),
            Input::TimePassed { now } => {
                self.end_rested_turn(now, &mut edits);
                false
            }
            Input::FocusLost => {
                self.release(&mut edits);
                self.end_turn(&mut edits);
                self.typing = None;
                self.bar_typing = None;
                self.presets.stop_typing();
                false
            }
            Input::PointerLeft => {
                self.pointer = None;
                self.plays.extend(self.keyboard.leave());
                false
            }
        };

        let after = self.view(&|id| {
            let latest = edits.iter().rev().find_map(|edit| match edit {
                Edit::Set(param, value) if *param == id => Some(*value),
                _ => None,
            });
            latest.unwrap_or_else(|| values(id))
        });
        Response {
            edits,
            accent: (after.accent != before.accent).then_some(after.accent),
            preset: self.request.take(),
            drawn: self.new_drawn.take(),
            phases: self.new_phases.take(),
            drawing_done: std::mem::take(&mut self.drawing_done),
            played: std::mem::take(&mut self.plays),
            keyboard: self.wants_keyboard.take(),
            opens_downloads: std::mem::take(&mut self.opens_downloads),
            redraw: Redraw::between(&before, &after),
            used,
        }
    }

    /// Lets go of what is held. Returns whether something was.
    fn release(&mut self, edits: &mut Vec<Edit>) -> bool {
        if self.keyboard.is_held() {
            self.plays.extend(self.keyboard.release());
            return true;
        }
        // Where the pointer let go of it is not known, so nothing is copied or switched.
        if self.alt_press.take().is_some() {
            return true;
        }
        if let Some(drawing) = self.drawing.take() {
            self.drawing_done |= drawing.changed;
            return true;
        }
        if let Some(drawing) = self.step_drawing.take() {
            edits.extend(drawing.begun.iter().map(|(param, _)| Edit::End(*param)));
            return true;
        }
        let Some(drag) = self.drag.take() else {
            return false;
        };
        edits.extend(drag.begun.iter().map(|(param, _)| Edit::End(*param)));
        if drag.moving {
            self.pressed = None;
        }
        true
    }

    /// Lets go of an operator pressed with Alt.
    fn end_alt_press(
        &mut self,
        press: &AltPress,
        view: &View,
        values: &dyn Fn(usize) -> f64,
        edits: &mut Vec<Edit>,
    ) {
        match press.copying(view) {
            None => self.flip(OP_EXTRA_BASE[press.operator], values, edits),
            Some(Copying {
                from, to: Some(to), ..
            }) => self.copy_operator(from, to, values, edits),
            Some(Copying { to: None, .. }) => {}
        }
    }

    /// Gives an operator every setting of another, and its drawn wave.
    fn copy_operator(
        &mut self,
        from: usize,
        to: usize,
        values: &dyn Fn(usize) -> f64,
        edits: &mut Vec<Edit>,
    ) {
        let mut changes = Vec::new();
        for (from, to) in operator_params(from).zip(operator_params(to)) {
            change(&mut changes, to, values(to), values(from));
        }
        edits.extend(as_one_change(changes));
        self.replace_drawn(to, self.drawn[from], self.phases[from]);
    }

    fn end_turn(&mut self, edits: &mut Vec<Edit>) {
        if let Some(turn) = self.turn.take()
            && turn.begun
        {
            edits.push(Edit::End(turn.param));
        }
    }

    fn end_rested_turn(&mut self, now: Instant, edits: &mut Vec<Edit>) {
        let rested = |turn: &Turn| now.saturating_duration_since(turn.latest) >= WHEEL_PAUSE;
        if self.turn.as_ref().is_some_and(rested) {
            self.end_turn(edits);
        }
    }

    /// The parameter that the wheel changes when it turns at a point.
    fn under_wheel(&self, at: Point, view: &View) -> Option<usize> {
        if self.typing.is_some()
            || self.drag.is_some()
            || self.step_drawing.is_some()
            || self.alt_press.is_some()
            || self.presets.is_saving()
        {
            return None;
        }
        Some(knob_at(at, view)?.param(self.selected))
    }

    fn scroll(
        &mut self,
        param: usize,
        steps: f64,
        fine: bool,
        time: Instant,
        values: &dyn Fn(usize) -> f64,
        edits: &mut Vec<Edit>,
    ) {
        if self.turn.as_ref().is_some_and(|turn| turn.param != param) {
            self.end_turn(edits);
        }
        let turn = self.turn.get_or_insert(Turn {
            param,
            latest: time,
            begun: false,
            rest: 0.0,
        });
        turn.latest = time;

        let def = params::param(param);
        // The host may have moved the value since the last notch.
        let old = settled(param, values(param));
        let new = if def.kind.is_stepped() {
            turn.rest += steps;
            // Ten tenths are a little less than one.
            let whole = (turn.rest + 1e-6 * turn.rest.signum()).trunc();
            turn.rest -= whole;
            stepped(param, old, whole)
        } else {
            old + steps * (def.max - def.min) * NUDGE * if fine { FINE } else { 1.0 }
        };
        let value = settled(param, new);
        if value != old {
            if !turn.begun {
                turn.begun = true;
                edits.push(Edit::Begin(param));
            }
            edits.push(Edit::Set(param, value));
        }
    }

    fn press(
        &mut self,
        at: Point,
        modifiers: Modifiers,
        time: Instant,
        view: &View,
        values: &dyn Fn(usize) -> f64,
        edits: &mut Vec<Edit>,
    ) {
        let earlier = self.pressed.take();
        let press = Press { at, time, earlier };
        if press.is_second_on(Spot::Sound) {
            // It would fall on what the sheet lay over, and could change the sound just loaded.
            return;
        }
        let was_searching = self.presets.settle();
        if self.presets.is_saving() {
            // Outside of it a press only closes the panel, so that nothing else changes.
            self.request = self.presets.press_panel(save_panel::part_at(at));
            return;
        }
        let knob = knob_at(at, view);
        let on_number = knob.is_some_and(|knob| on_number(at, knob, view));

        if let Some(typing) = &mut self.typing {
            if on_number && knob == Some(typing.knob) {
                typing.selected = false;
                return;
            }
            self.typing = None;
        }
        if let Some(typing) = &mut self.bar_typing {
            if wave_page::readout_field(&self.fonts, typing.place).contains(at) {
                typing.field.selected = false;
                return;
            }
            self.bar_typing = None;
        }

        if self.colours_open {
            if version_line::AREA.contains(at) {
                let is_link = version_line::is_link(at, view, &self.fonts);
                // Two clicks would open the page twice.
                self.opens_downloads = is_link && !self.is_double_click(press, Spot::Downloads);
                return;
            }
            if COLOURS.contains(at) {
                if let Some(accent) = colour_at(at) {
                    self.accent = accent;
                    self.colours_open = false;
                }
                return;
            }
            self.colours_open = false;
        } else if LOGO.contains(at) {
            self.colours_open = true;
            self.shows_address = false;
            return;
        }

        if let Some(part) = self.keyboard.part_at(at) {
            self.press_keyboard(press, part);
        } else if KEYBOARD_BUTTON.contains(at) {
            self.wants_keyboard = Some(!self.keyboard.is_shown());
        } else if let Some(button) = preset_button_at(at, view, &self.fonts) {
            self.press_preset_button(button);
        } else if let Some(knob) = knob
            && let Some(end) = end_at(at, view, knob)
        {
            self.press_end(press, knob, end, view, values, edits);
        } else if knob == Some(Knob::Fm) {
            if let Some(kind) = fm_switch::kind_at(at, view, &self.fonts) {
                let param = Knob::Fm.param(self.selected);
                change(edits, param, values(param), kind as f64);
            }
        } else if let Some(knob) = knob {
            let param = knob.param(self.selected);
            let spot = if on_number {
                Spot::Number(knob)
            } else {
                Spot::Dial(knob)
            };
            if self.is_double_click(press, spot) {
                if !on_number {
                    reset(edits, param, values);
                    return;
                }
                self.typing = Some(Typing {
                    knob,
                    text: view.readouts[knob].text.clone(),
                    selected: true,
                });
                return;
            }
            let per_pixel = match slider(knob, view) {
                // The handle stays under the pointer.
                Some(slider) => Vec2::new(1.0 / slider.way, 0.0),
                None => Vec2::new(1.0, -1.0) / KNOB_WAY,
            };
            self.slide(param, per_pixel, at, values);
        } else if let Some(operator) = operator_at(at, view) {
            if modifiers.alt {
                self.alt_press = Some(AltPress {
                    operator,
                    from: at,
                    last: at,
                    moving: false,
                });
            } else {
                self.selected = operator;
                let per_pixel = Vec2::new(0.0, -1.0) / RING_WAY;
                self.slide(Knob::Level.param(operator), per_pixel, at, values);
                if let Some(drag) = &mut self.drag {
                    drag.opens_operator = true;
                }
            }
        } else if let Some(stepper) = stepper_at(at) {
            let number = settled(ALGORITHM, values(ALGORITHM));
            let last = NUM_ALGORITHMS as f64;
            match stepper {
                Stepper::Name if self.display == Display::Algorithms => {
                    self.close_sheet();
                }
                Stepper::Name => self.open_sheet(Display::Algorithms),
                Stepper::Previous => {
                    let previous = if number <= 1.0 { last } else { number - 1.0 };
                    change(edits, ALGORITHM, number, previous);
                }
                Stepper::Next => {
                    let next = if number >= last { 1.0 } else { number + 1.0 };
                    change(edits, ALGORITHM, number, next);
                }
            }
        } else if let Some(mover) = field_at(at, view) {
            let param = mover.target_param();
            if self.choosing == Some(param) {
                self.choosing = None;
            } else {
                self.choose_target(param);
            }
        } else if let Some(page) = page_at(at, view, &self.fonts) {
            self.show(Display::Page(page));
        } else {
            self.press_display(press, was_searching, view, values, edits);
        }
    }

    fn press_keyboard(&mut self, press: Press, part: KeyboardPart) {
        let is_wheel = part == KeyboardPart::Wheel(Wheel::Mod);
        let play = if is_wheel && self.is_double_click(press, Spot::ModWheel) {
            Some(self.keyboard.reset_mod_wheel())
        } else {
            self.keyboard.press(part, press.at)
        };
        self.plays.extend(play);
    }

    /// A press on the end of what a source does to a knob: takes hold of it, or as the second of
    /// a double-click sets the source's amount to 0.
    fn press_end(
        &mut self,
        press: Press,
        knob: Knob,
        end: End,
        view: &View,
        values: &dyn Fn(usize) -> f64,
        edits: &mut Vec<Edit>,
    ) {
        let param = end.mover.amount_param();
        if self.is_double_click(press, Spot::End(knob, end.mover)) {
            change(edits, param, values(param), 0.0);
        } else if let Some(pull) = Pull::new(knob, end, view) {
            let start = settled(param, values(param));
            self.drag = Some(Drag::new(Grip::End { pull, start }, press.at));
        }
    }

    /// Whether a press completes a double-click on what it is on. If not, it may be the first of
    /// one.
    fn is_double_click(&mut self, press: Press, spot: Spot) -> bool {
        let double = press.is_second_on(spot);
        if !double {
            let Press { at, time, .. } = press;
            self.pressed = Some(SpotPress { spot, at, time });
        }
        double
    }

    /// A press on the large panel, if that is where it is.
    fn press_display(
        &mut self,
        press: Press,
        was_searching: bool,
        view: &View,
        values: &dyn Fn(usize) -> f64,
        edits: &mut Vec<Edit>,
    ) {
        let at = press.at;
        if let Some(param) = self.choosing {
            if let Some(target) = target_at(at, view) {
                let old = settled(param, values(param));
                change(edits, param, old, target.number().into());
                self.choosing = None;
            }
            return;
        }
        match self.display {
            Display::Page(page) => {
                let content = page.content();
                if let Some(param) = content.on
                    && switch::switch_at(at, &self.fonts, ON_SWITCH).is_some()
                {
                    self.flip(param, values, edits);
                    return;
                }
                if let Some(owner) = (content.envelope)(view)
                    && self.press_envelope(press, owner, view, values, edits)
                {
                    return;
                }
                if let Some(bars) = step_bars(view)
                    && bars.reach(at)
                {
                    self.press_steps(press, bars.place_at(at.x), view, values, edits);
                    return;
                }
                match (page.content().press)(at, view, &self.fonts) {
                    Some(PagePress::Flip(param)) => self.flip(param, values, edits),
                    Some(PagePress::Set(param, value)) => {
                        let old = match params::choices(param) {
                            Some(_) => values(param),
                            None => settled(param, values(param)),
                        };
                        change(edits, param, old, value);
                    }
                    Some(PagePress::SetAll(all)) => {
                        for (param, value) in all {
                            change(edits, param, settled(param, values(param)), value);
                        }
                    }
                    Some(PagePress::FilterType(filter_type)) => {
                        self.leave_ladder(filter_type, view, values, edits);
                    }
                    Some(PagePress::Ladder) => {
                        if view.patch.filter.ladder == 0 {
                            let old = values(FILTER_LADDER);
                            change(edits, FILTER_LADDER, old, self.poles.into());
                        }
                    }
                    Some(PagePress::ChooseTarget(param)) => self.choose_target(param),
                    Some(PagePress::ShowEnvelope) => self.filter_envelope = !self.filter_envelope,
                    None => {}
                }
            }
            Display::Presets => {
                if let Some(part) = preset_sheet::part_at(at, view) {
                    self.request = self.presets.press_sheet(part, was_searching);
                    if self.request.is_some() {
                        let Press { at, time, .. } = press;
                        let spot = Spot::Sound;
                        self.pressed = Some(SpotPress { spot, at, time });
                    }
                }
            }
            Display::Algorithms => {
                if let Some(number) = algorithm_at(at, view) {
                    change(edits, ALGORITHM, values(ALGORITHM), number.into());
                    self.close_sheet();
                }
            }
            Display::Wave => {
                let operator = self.selected;
                if let Some(display) = tab_at(at, &self.fonts, operator) {
                    self.show(display);
                    return;
                }
                match wave_page::press(at, view, &self.fonts) {
                    Some(WavePress::Shape(shape)) => {
                        let param = OP_WAVE_BASE[operator];
                        change(
                            edits,
                            param,
                            settled(param, values(param)),
                            shape.number().into(),
                        );
                    }
                    Some(WavePress::StartFrom(shape)) => {
                        self.replace_drawn(operator, starting_levels(shape), [0.0; MAX_PARTIALS]);
                    }
                    None if wave_page::bars(view).is_some_and(|bars| bars.reach(at)) => {
                        self.press_bars(at, press.time, view);
                    }
                    None => {}
                }
            }
            Display::Envelope => {
                let operator = self.selected;
                if let Some(display) = tab_at(at, &self.fonts, operator) {
                    self.show(display);
                    return;
                }
                if self.press_envelope(press, Owner::Operator(operator), view, values, edits) {
                    return;
                }
                if let Some(switch) = switch_at(at, &self.fonts) {
                    let param = OP_EXTRA_BASE[operator]
                        + match switch {
                            Switch::On => 0,
                            Switch::Fixed => 1,
                            Switch::Retrigger => 5,
                        };
                    self.flip(param, values, edits);
                }
            }
        }
    }

    /// Has the filter be one of its types. A number of poles that is not known here goes too.
    fn leave_ladder(
        &mut self,
        filter_type: FilterType,
        view: &View,
        values: &dyn Fn(usize) -> f64,
        edits: &mut Vec<Edit>,
    ) {
        let poles = view.patch.filter.ladder;
        if poles > 0 {
            self.poles = poles;
        }
        let mut changes = Vec::new();
        change(&mut changes, FILTER_LADDER, values(FILTER_LADDER), 0.0);
        let old = settled(FILTER_TYPE, values(FILTER_TYPE));
        change(&mut changes, FILTER_TYPE, old, filter_type as u8 as f64);
        edits.extend(as_one_change(changes));
    }

    /// A press on an envelope's corners or on its way to loop. Returns whether it was there.
    fn press_envelope(
        &mut self,
        press: Press,
        owner: Owner,
        view: &View,
        values: &dyn Fn(usize) -> f64,
        edits: &mut Vec<Edit>,
    ) -> bool {
        let at = press.at;
        if let Some(corner) = corner_at(at, view, owner) {
            if self.is_double_click(press, Spot::Corner(owner, corner)) {
                for param in owner.params_of(corner) {
                    reset(edits, param, values);
                }
                return true;
            }
            let start = owner.params().map(|param| settled(param, values(param)));
            let grip = Grip::Corner {
                corner,
                owner,
                start: EnvelopeKnobs::new(start, owner, view),
            };
            self.drag = Some(Drag::new(grip, at));
            true
        } else if let Some(number) = loop_at(at, &self.fonts) {
            let param = loop_param(owner);
            change(edits, param, settled(param, values(param)), number as f64);
            true
        } else {
            false
        }
    }

    fn press_preset_button(&mut self, button: PresetButton) {
        self.request = match button {
            PresetButton::Previous => Some(PresetRequest::Previous),
            PresetButton::Next => Some(PresetRequest::Next),
            PresetButton::Name if self.shows_presets() => {
                self.close_sheet();
                None
            }
            PresetButton::Name => {
                self.open_sheet(Display::Presets);
                Some(self.presets.open_sheet())
            }
            PresetButton::Save => Some(self.presets.open_panel()),
            PresetButton::Back => Some(PresetRequest::Back),
        };
    }

    fn searches_presets(&self) -> bool {
        self.shows_presets() && self.presets.is_searching()
    }

    fn slide(&mut self, param: usize, per_pixel: Vec2, at: Point, values: &dyn Fn(usize) -> f64) {
        let grip = Grip::Slider {
            param,
            start: settled(param, values(param)),
            per_pixel,
        };
        self.drag = Some(Drag::new(grip, at));
    }

    fn flip(&self, param: usize, values: &dyn Fn(usize) -> f64, edits: &mut Vec<Edit>) {
        let old = settled(param, values(param));
        change(edits, param, old, 1.0 - old);
    }

    /// Returns whether the screen has a use for the key.
    fn key(
        &mut self,
        key: Key,
        modifiers: Modifiers,
        view: &View,
        values: &dyn Fn(usize) -> f64,
        edits: &mut Vec<Edit>,
    ) -> bool {
        // A parameter that is held must not begin to change a second time.
        if self.drag.is_some() || self.step_drawing.is_some() || self.alt_press.is_some() {
            return false;
        }
        if key == Key::Escape && self.colours_open {
            self.colours_open = false;
            return true;
        }
        if self.presets.is_saving() && key == Key::Escape {
            self.presets.close_panel();
            return true;
        }
        if self.presets.is_naming() {
            self.request = self.presets.name_key(&key, modifiers);
            return true;
        }
        if self.searches_presets() {
            if key == Key::Escape && !self.presets.has_search() {
                self.close_sheet();
                return true;
            }
            self.request = self.presets.search_key(&key, modifiers);
            return true;
        }
        if self.bar_typing.is_some() {
            self.type_level(key, modifiers, view);
            return true;
        }
        let Some(typing) = &mut self.typing else {
            if key == Key::Escape && self.shows_sheet() {
                self.close_sheet();
                return true;
            }
            return false;
        };
        match key {
            Key::Enter => {
                let param = typing.knob.param(self.selected);
                let kind = params::param(param).shown_as;
                // The number shown is rounded, so leaving it as it is must not set it.
                if !typing.selected
                    && typing.text != view.readouts[typing.knob].text
                    && let Some(value) = self.rules.parse_value(kind, &typing.text)
                    && params::choices(param).is_none_or(|choices| choices.contains(&value))
                {
                    change(edits, param, values(param), value);
                }
                self.typing = None;
            }
            Key::Escape => self.typing = None,
            _ => text_field::edit(&mut typing.text, &mut typing.selected, &key, modifiers),
        }
        true
    }
}

/// The knob at a point, if the user can change it now.
fn knob_at(at: Point, view: &View) -> Option<Knob> {
    let there = |knob: &Knob| area(Part::Knob(*knob), view).is_some_and(|area| area.contains(at));
    let mut knobs = view.knobs();
    knobs
        .find(|knob| view.can_change(*knob) && there(knob))
        .or_else(|| {
            let sliders = view.sliders().into_iter();
            let mut there = sliders.filter(|slider| slider.contains(at));
            there.next().map(|slider| slider.knob)
        })
}

fn slider(knob: Knob, view: &View) -> Option<Slider> {
    let mut sliders = view.sliders().into_iter();
    sliders.find(|slider| slider.knob == knob)
}

/// Whether a point is on a knob's number.
fn on_number(at: Point, knob: Knob, view: &View) -> bool {
    let slider = slider(knob, view).and_then(|slider| slider.number);
    let area = slider.or_else(|| Some(number_area(knob_centre(knob, view)?)));
    area.is_some_and(|area| area.contains(at))
}
