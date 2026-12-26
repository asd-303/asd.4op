//! The keyboard along the bottom of the screen, with the pitch bend and the modulation wheel beside
//! it. The user can show and hide it.

use crate::canvas::{Align, Canvas};
use crate::geometry::{Circle, Point, Rect};
use crate::layout::{DISPLAY_LEFT, GRAPH_PANEL, HEIGHT, KEYBOARD_HEIGHT, RIGHT, WIDTH};
use crate::text::{Face, Style};
use crate::theme::{BACKGROUND, Colour, KNOB, LABEL, LINE, ON_ACCENT, PANEL, TEXT};
use crate::view::View;
use asd4op_engine::heard::Heard;
use asd4op_engine::reach::Mover;
use asd4op_engine::{MatrixSource, ROUTES};

const TOP: f64 = HEIGHT - 2.0;
const BOTTOM: f64 = HEIGHT + KEYBOARD_HEIGHT - 16.0;
pub(crate) const AREA: Rect = Rect::new(GRAPH_PANEL.x0, TOP, RIGHT, BOTTOM);

/// The keys, from a C to the C four octaves above it.
const KEYS: Rect = Rect::new(DISPLAY_LEFT, TOP, RIGHT, BOTTOM);
const OCTAVES: u8 = 4;
const WHITE_KEYS: u8 = 7 * OCTAVES + 1;
const WHITE_WIDTH: f64 = (KEYS.x1 - KEYS.x0) / WHITE_KEYS as f64;
const BLACK_WIDTH: f64 = 13.0;
const BLACK_BOTTOM: f64 = TOP + 40.0;
/// The keys from a C on that have a black one after them, as places among the white ones.
const BEFORE_BLACK: [u8; 5] = [0, 1, 3, 4, 5];
/// How far each white key of an octave is above its C.
const WHITE_STEPS: [u8; 7] = [0, 2, 4, 5, 7, 9, 11];

const MIDDLE_C: u8 = 60;
/// The lowest key at first, so that middle C is in the middle.
const FIRST_LOWEST: u8 = 36;
/// The highest that leaves room for all keys, as there is none above 127.
const LAST_LOWEST: u8 = 72;

/// How hard a key is hit at its upper end. At its lower end it is 1.
const SOFTEST: f64 = 0.2;

const BEND: Rect = Rect::new(24.0, TOP, 52.0, BOTTOM);
const MOD_WHEEL: Rect = Rect::new(108.0, TOP, 136.0, BOTTOM);
/// From a wheel to its name.
const BESIDE: f64 = 8.0;
/// How thick the mark is that shows where a wheel stands.
const MARK: f64 = 4.0;
/// The way of the mark's middle from one end to the other.
const WHEEL_WAY: f64 = BOTTOM - TOP - MARK;
/// How far a notch of the mouse wheel turns the modulation wheel.
const NOTCH: f64 = 0.05;
/// Shift makes the steps of drags and of the mouse wheel this much smaller.
const FINE: f64 = 0.1;

const NAME: Style = Style::new(Face::Regular, 14.0);
const NAME_BASELINE: f64 = TOP + 16.0;
const OCTAVE_BASELINE: f64 = TOP + 48.0;
const OCTAVE_MIDDLE: f64 = 226.0;
const OCTAVE_DOWN: Rect = Rect::new(184.0, TOP + 26.0, 212.0, BOTTOM);
const OCTAVE_UP: Rect = Rect::new(240.0, TOP + 26.0, 268.0, BOTTOM);
/// The name with the two arrows below it.
pub(crate) const OCTAVE: Rect = Rect::new(OCTAVE_DOWN.x0, TOP + 2.0, OCTAVE_UP.x1, BOTTOM - 8.0);
/// The keys that an upright phone has room for: from middle C, at first, to the E above the next one.
pub(crate) const UPRIGHT_KEYS: Rect = Rect::new(
    KEYS.x0 + 14.0 * WHITE_WIDTH,
    TOP,
    KEYS.x0 + 24.0 * WHITE_WIDTH,
    BOTTOM,
);

/// What is played now, on the screen and on the host's keyboard together.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Played {
    /// The keys that are down, each a bit, from key 0 in the lowest to 127 in the highest.
    pub keys: u128,
    /// -1..=1, 0 while nobody touches it.
    pub bend: f32,
    /// 0..=1.
    pub mod_wheel: f32,
}

/// The keyboard as the screen shows it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KeyboardView {
    /// The key at the left end, a C.
    pub lowest: u8,
    pub played: Played,
}

/// Something the user plays on the screen, for the caller to pass on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Play {
    /// Presses a key, `velocity` 0..=1, and then lets go of the one before, if one is held: like a
    /// finger that slides from key to key.
    Press { key: u8, velocity: f32 },
    /// Lets go of the key.
    LetGo,
    /// Turns the pitch bend wheel, -1..=1.
    Bend(f32),
    /// Turns the modulation wheel, 0..=1.
    ModWheel(f32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Wheel {
    Bend,
    Mod,
}

/// What the pointer is on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum KeyboardPart {
    Key { key: u8, velocity: f32 },
    Wheel(Wheel),
    OctaveDown,
    OctaveUp,
}

/// What the pointer holds.
enum Held {
    Key(u8),
    Wheel {
        wheel: Wheel,
        /// Where the wheel stood at the press.
        start: f64,
        last: Point,
        /// How far it is turned since then, also beyond its ends.
        turned: f64,
        /// Where it was put last, if it was moved at all.
        put: Option<f32>,
    },
}

/// The part of the controls that plays.
pub(crate) struct ScreenKeyboard {
    shown: bool,
    lowest: u8,
    played: Played,
    held: Option<Held>,
}

impl Default for ScreenKeyboard {
    fn default() -> Self {
        Self {
            shown: false,
            lowest: FIRST_LOWEST,
            played: Played::default(),
            held: None,
        }
    }
}

impl ScreenKeyboard {
    pub(crate) fn is_shown(&self) -> bool {
        self.shown
    }

    /// Lets go of what is held without a word: the caller does the same.
    pub(crate) fn show(&mut self, shown: bool) {
        self.shown = shown;
        self.held = None;
    }

    /// Returns whether the screen looks different with it.
    pub(crate) fn set_played(&mut self, played: Played) -> bool {
        let before = self.view();
        self.played = played;
        self.view() != before
    }

    pub(crate) fn view(&self) -> Option<KeyboardView> {
        let mut played = self.played;
        if let Some(Held::Key(key)) = self.held {
            // At once, and not only when the audio thread tells.
            played.keys |= bit(key);
        }
        self.shown.then_some(KeyboardView {
            lowest: self.lowest,
            played,
        })
    }

    pub(crate) fn is_held(&self) -> bool {
        self.held.is_some()
    }

    pub(crate) fn part_at(&self, at: Point) -> Option<KeyboardPart> {
        if !self.shown {
            None
        } else if BEND.contains(at) {
            Some(KeyboardPart::Wheel(Wheel::Bend))
        } else if MOD_WHEEL.contains(at) {
            Some(KeyboardPart::Wheel(Wheel::Mod))
        } else if OCTAVE_DOWN.contains(at) {
            Some(KeyboardPart::OctaveDown)
        } else if OCTAVE_UP.contains(at) {
            Some(KeyboardPart::OctaveUp)
        } else {
            let (key, velocity) = key_at(at, self.lowest)?;
            Some(KeyboardPart::Key { key, velocity })
        }
    }

    pub(crate) fn press(&mut self, part: KeyboardPart, at: Point) -> Option<Play> {
        match part {
            KeyboardPart::Key { key, velocity } => {
                self.held = Some(Held::Key(key));
                Some(Play::Press { key, velocity })
            }
            KeyboardPart::Wheel(wheel) => {
                let start = match wheel {
                    Wheel::Bend => self.played.bend,
                    Wheel::Mod => self.played.mod_wheel,
                };
                self.held = Some(Held::Wheel {
                    wheel,
                    start: start.into(),
                    last: at,
                    turned: 0.0,
                    put: None,
                });
                None
            }
            KeyboardPart::OctaveDown => {
                self.lowest = self.lowest.saturating_sub(12);
                None
            }
            KeyboardPart::OctaveUp => {
                self.lowest = (self.lowest + 12).min(LAST_LOWEST);
                None
            }
        }
    }

    /// The pointer goes to `at` while it may hold something.
    pub(crate) fn move_to(&mut self, at: Point, fine: bool) -> Option<Play> {
        match &mut self.held {
            Some(Held::Key(held)) => {
                if !Rect::new(0.0, 0.0, WIDTH, HEIGHT + KEYBOARD_HEIGHT).contains(at) {
                    return self.leave();
                }
                // Between the keys and the edge of the window the last one goes on.
                let (key, velocity) = key_at(at, self.lowest)?;
                if key == *held {
                    return None;
                }
                *held = key;
                Some(Play::Press { key, velocity })
            }
            Some(Held::Wheel {
                wheel,
                start,
                last,
                turned,
                put,
            }) => {
                let (lowest, way) = match wheel {
                    Wheel::Bend => (-1.0, 2.0),
                    Wheel::Mod => (0.0, 1.0),
                };
                let share = if fine { FINE } else { 1.0 };
                *turned += (last.y - at.y) / WHEEL_WAY * way * share;
                *last = at;
                let position = (*start + *turned).clamp(lowest, 1.0) as f32;
                if put.unwrap_or(*start as f32) == position {
                    return None;
                }
                *put = Some(position);
                let wheel = *wheel;
                Some(self.turn(wheel, position))
            }
            None => None,
        }
    }

    fn turn(&mut self, wheel: Wheel, position: f32) -> Play {
        match wheel {
            Wheel::Bend => {
                self.played.bend = position;
                Play::Bend(position)
            }
            Wheel::Mod => {
                self.played.mod_wheel = position;
                Play::ModWheel(position)
            }
        }
    }

    /// The pointer leaves the window. Whether the button goes up out there, not every system tells,
    /// so a key does not wait for it. A wheel does, as knobs do: its way may lead outside.
    pub(crate) fn leave(&mut self) -> Option<Play> {
        self.held.take_if(|held| matches!(held, Held::Key(_)))?;
        Some(Play::LetGo)
    }

    /// Lets go of what is held. The bend wheel springs back, if it was moved.
    pub(crate) fn release(&mut self) -> Option<Play> {
        match self.held.take()? {
            Held::Key(_) => Some(Play::LetGo),
            Held::Wheel {
                wheel: Wheel::Bend,
                put: Some(_),
                ..
            } => Some(self.turn(Wheel::Bend, 0.0)),
            Held::Wheel { .. } => None,
        }
    }

    /// Puts the modulation wheel back to its lower end.
    pub(crate) fn reset_mod_wheel(&mut self) -> Play {
        self.turn(Wheel::Mod, 0.0)
    }

    /// The mouse wheel turned over the modulation wheel. The bend wheel would not spring back.
    pub(crate) fn scroll(&mut self, steps: f64, fine: bool) -> Option<Play> {
        if matches!(self.held, Some(Held::Wheel { .. })) {
            return None;
        }
        let old = self.played.mod_wheel;
        let way = steps * NOTCH * if fine { FINE } else { 1.0 };
        let position = (f64::from(old) + way).clamp(0.0, 1.0) as f32;
        (position != old).then(|| self.turn(Wheel::Mod, position))
    }
}

fn bit(key: u8) -> u128 {
    1u128.checked_shl(key.into()).unwrap_or(0)
}

/// The white key at a place from the left end, 0 for the lowest.
fn white_key(place: u8, lowest: u8) -> u8 {
    lowest + 12 * (place / 7) + WHITE_STEPS[usize::from(place % 7)]
}

fn white_area(place: u8) -> Rect {
    let left = KEYS.x0 + WHITE_WIDTH * f64::from(place);
    Rect::new(left, KEYS.y0, left + WHITE_WIDTH, KEYS.y1)
}

/// The places of the white keys that have a black one after them.
fn before_black() -> impl Iterator<Item = u8> {
    (0..WHITE_KEYS - 1).filter(|place| BEFORE_BLACK.contains(&(place % 7)))
}

/// The black key after a white one.
fn black_area(place: u8) -> Rect {
    let middle = white_area(place).x1;
    let half = BLACK_WIDTH / 2.0;
    Rect::new(middle - half, KEYS.y0, middle + half, BLACK_BOTTOM)
}

/// The key at a point and how hard it is hit there: the further down, the harder.
fn key_at(at: Point, lowest: u8) -> Option<(u8, f32)> {
    if !KEYS.contains(at) {
        return None;
    }
    let hardness = |area: Rect| {
        let share = (at.y - area.y0) / area.height();
        (SOFTEST + (1.0 - SOFTEST) * share).min(1.0) as f32
    };
    let mut black = before_black().map(|place| (place, black_area(place)));
    if let Some((place, area)) = black.find(|(_, area)| area.contains(at)) {
        return Some((white_key(place, lowest) + 1, hardness(area)));
    }
    let place = ((at.x - KEYS.x0) / WHITE_WIDTH) as u8;
    let place = place.min(WHITE_KEYS - 1);
    Some((white_key(place, lowest), hardness(white_area(place))))
}

/// Whether anything is heard of a wheel.
fn is_heard(view: &View, source: MatrixSource) -> bool {
    let heard = Heard::of(&view.patch);
    (0..ROUTES).any(|route| heard.moves(Mover::Matrix(source, route)))
}

/// What the keyboard's part of the screen shows.
pub(crate) fn shown_of(view: &View) -> impl PartialEq {
    view.keyboard.map(|keyboard| {
        let wheels = [MatrixSource::Bend, MatrixSource::ModWheel];
        (keyboard, wheels.map(|source| is_heard(view, source)))
    })
}

pub(crate) fn draw(canvas: &mut Canvas, view: &View) {
    let Some(KeyboardView { lowest, played }) = view.keyboard else {
        return;
    };
    let accent = view.accent.colour();
    let ink = |source| {
        if is_heard(view, source) {
            accent
        } else {
            LABEL
        }
    };
    let bend = (BEND, played.bend.into(), -1.0, "bend");
    draw_wheel(canvas, bend, ink(MatrixSource::Bend));
    let mod_wheel = (MOD_WHEEL, played.mod_wheel.into(), 0.0, "mod");
    draw_wheel(canvas, mod_wheel, ink(MatrixSource::ModWheel));
    draw_octave(canvas, lowest);

    let is_down = |key| played.keys & bit(key) != 0;
    for place in 0..WHITE_KEYS {
        let key = white_key(place, lowest);
        let area = white_area(place);
        let (colour, mark) = if is_down(key) {
            (accent, ON_ACCENT)
        } else {
            (KNOB, TEXT)
        };
        canvas.fill_rect(area, colour);
        if key == MIDDLE_C {
            let at = Point::new(area.center().x, area.y1 - 9.0);
            canvas.fill(Circle::new(at, 2.5), mark);
        }
    }
    for place in 1..WHITE_KEYS {
        canvas.vertical(white_area(place).x0, KEYS.y0, KEYS.y1, 1.0, BACKGROUND);
    }
    for place in before_black() {
        let area = black_area(place);
        canvas.fill_rect(area, BACKGROUND);
        if is_down(white_key(place, lowest) + 1) {
            // Its dark edge stays, or it would be one with a white key beside it.
            let inside = Rect::new(area.x0 + 1.0, area.y0, area.x1 - 1.0, area.y1 - 1.0);
            canvas.fill_rect(inside, accent);
        }
    }
}

/// A wheel seen from above: a mark where it stands, and the way from where it rests in `ink`.
/// `lowest` is its lower end, and its upper end is 1.
fn draw_wheel(
    canvas: &mut Canvas,
    (area, position, lowest, name): (Rect, f64, f64, &str),
    ink: Colour,
) {
    let y = |position: f64| {
        let share = (position - lowest) / (1.0 - lowest);
        area.y1 - MARK / 2.0 - WHEEL_WAY * share.clamp(0.0, 1.0)
    };
    canvas.fill_rect(area, PANEL);
    // A wheel that rests at its lower end is filled from there.
    let rest = if lowest < 0.0 { y(0.0) } else { area.y1 };
    let mark = y(position);
    if position != 0.0 {
        let way = Rect::new(area.x0, rest.min(mark), area.x1, rest.max(mark));
        canvas.fill_rect(way, ink);
    }
    canvas.horizontal(area.x0, area.x1, mark, MARK, TEXT);
    let at = (area.x1 + BESIDE, NAME_BASELINE);
    canvas.text(name, at, Align::Left, NAME, LABEL);
}

/// How many octaves the keys are above or below where they were at first, and the way to more.
fn draw_octave(canvas: &mut Canvas, lowest: u8) {
    let at = (OCTAVE_MIDDLE, NAME_BASELINE);
    canvas.text("octave", at, Align::Centre, NAME, LABEL);
    let octave = (i16::from(lowest) - i16::from(FIRST_LOWEST)) / 12;
    let number = match octave {
        1.. => format!("+{octave}"),
        0 => "0".to_string(),
        _ => format!("−{}", -octave),
    };
    let at = (OCTAVE_MIDDLE, OCTAVE_BASELINE);
    canvas.text(&number, at, Align::Centre, NAME, TEXT);
    let chevron = Style::new(Face::Regular, 20.0);
    for (text, area, there) in [
        ("‹", OCTAVE_DOWN, lowest > 0),
        ("›", OCTAVE_UP, lowest < LAST_LOWEST),
    ] {
        let at = (area.center().x, OCTAVE_BASELINE + 1.0);
        let colour = if there { TEXT } else { LINE };
        canvas.text(text, at, Align::Centre, chevron, colour);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_key_is_where_it_is_drawn() {
        let mut keys = Vec::new();
        for place in 0..WHITE_KEYS {
            let below = Point::new(white_area(place).center().x, KEYS.y1 - 1.0);
            keys.extend(key_at(below, 36).map(|(key, _)| key));
        }
        for place in before_black() {
            keys.extend(key_at(black_area(place).center(), 36).map(|(key, _)| key));
        }
        keys.sort_unstable();
        assert_eq!(keys, (36..=84).collect::<Vec<u8>>());
        assert_eq!(white_key(WHITE_KEYS - 1, LAST_LOWEST), 120);
    }

    #[test]
    fn a_key_is_louder_further_down() {
        for x in [KEYS.x0 + 4.0, black_area(0).center().x] {
            let hits: Vec<f32> = (TOP as i32..BOTTOM as i32)
                .map_while(|y| key_at(Point::new(x, y.into()), 36))
                .take_while(|(key, _)| Some(*key) == key_at(Point::new(x, TOP), 36).map(|k| k.0))
                .map(|(_, velocity)| velocity)
                .collect();
            assert!((hits[0] - 0.2).abs() < 1e-6);
            assert!(hits.windows(2).all(|pair| pair[0] < pair[1]));
            assert!((0.95..=1.0).contains(&hits[hits.len() - 1]), "{hits:?}");
        }
    }
}
