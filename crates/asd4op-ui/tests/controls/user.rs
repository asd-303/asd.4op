//! A user in front of the screen, and a host that keeps the values.

use asd4op_engine::NUM_OPS;
use asd4op_engine::params::{PARAMS, param, time_to_ms};
use asd4op_ui::{
    Accent, Button, Controls, Edit, Input, Key, Knob, Modifiers, Part, Point, Response, Vec2, View,
    area,
};
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

pub const NONE: Modifiers = Modifiers {
    shift: false,
    alt: false,
    control: false,
};
pub const SHIFT: Modifiers = Modifiers {
    shift: true,
    ..NONE
};
pub const CONTROL: Modifiers = Modifiers {
    control: true,
    ..NONE
};
pub const ALT: Modifiers = Modifiers { alt: true, ..NONE };

/// Operators A to D in the graph of algorithm 4, the one a new asd.4op starts with.
pub const OPERATORS: [Point; NUM_OPS] = [
    Point::new(146.0, 278.0),
    Point::new(76.0, 190.0),
    Point::new(146.0, 190.0),
    Point::new(216.0, 190.0),
];
pub const ON: Point = Point::new(742.0, 80.0);
pub const FIXED: Point = Point::new(800.0, 80.0);
pub const RETRIGGER: Point = Point::new(880.0, 80.0);
pub const PREVIOUS: Point = Point::new(44.0, 470.0);
pub const ALGORITHM_NAME: Point = Point::new(146.0, 470.0);
pub const NEXT: Point = Point::new(248.0, 470.0);
pub const FILTER: Point = Point::new(40.0, 522.0);
pub const LFO: Point = Point::new(73.0, 522.0);
pub const PITCH: Point = Point::new(107.0, 522.0);
pub const MATRIX: Point = Point::new(155.0, 522.0);
pub const MAIN: Point = Point::new(202.0, 522.0);
pub const GLOBAL: Point = Point::new(247.0, 522.0);
/// The switch of a page.
pub const PAGE_ON: Point = Point::new(900.0, 80.0);
pub const LOGO: Point = Point::new(39.0, 29.0);
/// Nothing is here, whatever is shown.
pub const EMPTY: Point = Point::new(600.0, 30.0);

/// The middle of an algorithm's tile while the sheet is open.
pub fn tile(number: u8) -> Point {
    let (column, row) = ((number - 1) % 4, (number - 1) / 4);
    Point::new(
        284.0 + 163.0 * (f64::from(column) + 0.5),
        56.0 + 256.0 / 3.0 * (f64::from(row) + 0.5),
    )
}

pub fn id(name: &str) -> usize {
    let def = PARAMS.iter().find(|def| def.name == name);
    def.unwrap_or_else(|| panic!("no parameter {name}")).id
}

pub struct User {
    pub controls: Controls,
    /// By id, as the plugin keeps them: with the precision of `f32`.
    values: BTreeMap<usize, f64>,
    pub edits: Vec<Edit>,
    /// The last input finished a change of drawn levels.
    pub drawing_done: bool,
    open: Vec<usize>,
    now: Instant,
}

impl User {
    pub fn new() -> Self {
        Self {
            controls: Controls::new(Accent::Acid),
            values: PARAMS
                .iter()
                .map(|d| (d.id, f64::from(d.default as f32)))
                .collect(),
            edits: Vec::new(),
            drawing_done: false,
            open: Vec::new(),
            now: Instant::now(),
        }
    }

    pub fn value(&self, name: &str) -> f64 {
        self.values[&id(name)]
    }

    pub fn milliseconds(&self, name: &str) -> f64 {
        time_to_ms(self.value(name))
    }

    /// A change that does not come from the screen, such as automation.
    pub fn automate(&mut self, name: &str, value: f64) {
        self.values.insert(id(name), f64::from(value as f32));
    }

    pub fn view(&self) -> View {
        self.controls.view(&|id| self.values[&id])
    }

    pub fn text(&self, knob: Knob) -> String {
        self.view().readouts[knob].text.clone()
    }

    /// The text being typed.
    /// The level being typed for a bar of a drawn wave, and whether all of it is selected.
    pub fn typing_bar(&self) -> Option<(String, bool)> {
        let typing = self.view().bar?.typing?;
        Some((typing.text, typing.selected))
    }

    /// Whether the keys go to the screen.
    pub fn is_typing(&self) -> bool {
        self.controls.is_typing(&|id| self.values[&id])
    }

    pub fn typing(&self) -> Option<String> {
        Some(self.view().readouts.typing?.text)
    }

    /// Whether every parameter that began to change has ended too.
    pub fn all_ended(&self) -> bool {
        self.open.is_empty()
    }

    /// Passes an input on and carries out the edits, as strict as a host may be.
    pub fn give(&mut self, input: Input) -> Response {
        let response = self.controls.handle(input, &|id| self.values[&id]);
        for edit in &response.edits {
            match *edit {
                Edit::Begin(id) => {
                    assert!(!self.open.contains(&id), "{} began twice", param(id).name);
                    self.open.push(id);
                }
                Edit::Set(id, value) => {
                    let def = param(id);
                    assert!(self.open.contains(&id), "{} set outside", def.name);
                    assert!((def.min..=def.max).contains(&value), "{} {value}", def.name);
                    assert!(!def.kind.is_stepped() || value.fract() == 0.0);
                    self.values.insert(id, f64::from(value as f32));
                }
                Edit::End(id) => {
                    let open = self.open.iter().position(|o| *o == id);
                    self.open.remove(open.expect("ended without a beginning"));
                }
            }
        }
        self.edits.extend(&response.edits);
        self.drawing_done = response.drawing_done;
        response
    }

    pub fn press_with(&mut self, at: Point, modifiers: Modifiers) -> Response {
        self.give(Input::Press {
            at,
            button: Button::Left,
            modifiers,
            time: self.now,
        })
    }

    pub fn press(&mut self, at: Point) -> Response {
        self.press_with(at, NONE)
    }

    pub fn move_with(&mut self, at: Point, modifiers: Modifiers) -> Response {
        self.give(Input::Move { at, modifiers })
    }

    pub fn move_to(&mut self, at: Point) -> Response {
        self.move_with(at, NONE)
    }

    pub fn release(&mut self) -> Response {
        self.give(Input::Release {
            button: Button::Left,
        })
    }

    pub fn wait(&mut self, milliseconds: u64) {
        self.now += Duration::from_millis(milliseconds);
    }

    /// Lets the controls know what time it is.
    pub fn pass_time(&mut self) -> Response {
        self.give(Input::TimePassed { now: self.now })
    }

    pub fn scroll_with(&mut self, at: Point, steps: f64, modifiers: Modifiers) -> Response {
        self.give(Input::Scroll {
            at,
            steps,
            modifiers,
            time: self.now,
        })
    }

    pub fn scroll(&mut self, at: Point, steps: f64) -> Response {
        self.scroll_with(at, steps, NONE)
    }

    /// A click long after the one before.
    pub fn click(&mut self, at: Point) -> Response {
        self.wait(5000);
        let response = self.press(at);
        self.release();
        response
    }

    pub fn double_click(&mut self, at: Point) {
        self.click(at);
        self.wait(150);
        self.press(at);
        self.release();
    }

    /// Drags in small steps, first over the distance that tells a drag from a click. That
    /// part changes nothing, so `by` is what counts.
    pub fn drag_with(&mut self, from: Point, by: (f64, f64), modifiers: Modifiers) {
        self.wait(5000);
        self.press_with(from, modifiers);
        let way = Vec2::new(by.0, by.1);
        let length = way.hypot();
        let start = from + way * (3.0 / length);
        self.move_with(start, modifiers);
        for step in 1..=10 {
            self.move_with(start + way * (f64::from(step) / 10.0), modifiers);
        }
        self.release();
    }

    pub fn drag(&mut self, from: Point, by: (f64, f64)) {
        self.drag_with(from, by, NONE);
    }

    /// The middle of a knob's dial.
    pub fn dial(&self, knob: Knob) -> Point {
        let area = area(Part::Knob(knob), &self.view()).expect("the knob is shown");
        Point::new(area.center().x, area.y0 + 48.0)
    }

    pub fn number(&self, knob: Knob) -> Point {
        let dial = self.dial(knob);
        Point::new(dial.x, dial.y + 40.0)
    }

    pub fn key_with(&mut self, key: Key, modifiers: Modifiers) -> Response {
        self.give(Input::Key { key, modifiers })
    }

    pub fn key(&mut self, key: Key) -> Response {
        self.key_with(key, NONE)
    }

    /// Writes a text letter by letter.
    pub fn write(&mut self, text: &str) {
        for letter in text.chars() {
            let response = self.key(Key::Text(letter.to_string()));
            assert!(response.used, "{letter:?} went to the host");
        }
    }

    /// Double-clicks a knob's number, writes a text and presses Enter.
    pub fn enter(&mut self, knob: Knob, text: &str) {
        self.double_click(self.number(knob));
        self.write(text);
        self.key(Key::Enter);
    }
}

/// One whole change of a parameter: a beginning, values, and one end.
#[track_caller]
pub fn assert_one_change(edits: &[Edit], name: &str) {
    let id = id(name);
    let own: Vec<&Edit> = edits
        .iter()
        .filter(|edit| match edit {
            Edit::Begin(i) | Edit::Set(i, _) | Edit::End(i) => *i == id,
        })
        .collect();
    let [Edit::Begin(_), sets @ .., Edit::End(_)] = &own[..] else {
        panic!("{name}: {own:?}");
    };
    assert!(!sets.is_empty(), "{name} has no values");
    assert!(sets.iter().all(|e| matches!(e, Edit::Set(..))), "{own:?}");
}

/// The names of the parameters that changed, each once.
pub fn changed(edits: &[Edit]) -> Vec<&'static str> {
    let begun = edits.iter().filter_map(|edit| match edit {
        Edit::Begin(id) => Some(param(*id).name),
        _ => None,
    });
    begun.collect()
}
