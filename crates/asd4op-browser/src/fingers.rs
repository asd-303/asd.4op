//! Fingers on a touch screen. Each one plays a key, or one of them holds something else, such as a knob.
//!
//! A finger that comes down where nothing can be held may be there to move the page around the screen.
//! What is there is only pressed once the finger goes up again without having done that.

use crate::page::Page;
use asd4op_instrument::live_screen::Zoom;
use asd4op_ui::{Button, Input, Modifiers, Point};

/// How far a finger that means to stay may slip, in the pixels of a page.
const SLIP: f64 = 8.0;
/// How far apart the two taps of a double one may be.
const APART: f64 = 28.0;
const DOUBLE_TAP_MS: f64 = 400.0;

/// A point of the canvas, in its pixels.
type Pixel = (f64, f64);

fn distance(a: Pixel, b: Pixel) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

struct Finger {
    /// The number that the browser gave it.
    id: i32,
    from: Pixel,
    does: Does,
}

#[derive(Clone, Copy)]
enum Does {
    /// Plays a key, from the part of the canvas that shows the keys.
    Key(u8, Zoom),
    /// Holds something. Once it has slipped too far to stay, the way until then does not count.
    Hold(Zoom, Option<Pixel>),
    /// Will press what is there.
    Tap,
    /// Nothing, or it moves the page.
    Idle,
}

/// The fingers that are down, and the last one that came.
#[derive(Default)]
pub struct Fingers {
    down: Vec<Finger>,
    last: Option<(Pixel, f64)>,
}

impl Fingers {
    /// Whether one of them plays a key.
    pub fn play(&self, key: u8) -> bool {
        let is_on = |finger: &Finger| matches!(finger.does, Does::Key(own, _) if own == key);
        self.down.iter().any(is_on)
    }

    /// Whether one of them plays or holds something, so that the page has to stay where it is.
    pub fn hold(&self) -> bool {
        let holds = |finger: &Finger| matches!(finger.does, Does::Key(..) | Does::Hold(..));
        self.down.iter().any(holds)
    }

    fn hold_a_control(&self) -> bool {
        let holds = |finger: &Finger| matches!(finger.does, Does::Hold(..));
        self.down.iter().any(holds)
    }
}

impl Page {
    /// A finger comes down at a pixel of the canvas.
    pub fn put_finger(&mut self, id: i32, at: Pixel, now: f64) {
        self.lift_finger(id, false, now);
        // The second tap of two is meant for the same place.
        let is_second = |last: &(Pixel, f64)| {
            now - last.1 <= DOUBLE_TAP_MS && distance(last.0, at) <= APART * self.density
        };
        let from = self
            .fingers
            .last
            .filter(is_second)
            .map_or(at, |last| last.0);
        self.fingers.last = Some((from, now));

        let zoom = self.live.zoom_at(from.0, from.1);
        let place = zoom.map(|zoom| (zoom, zoom.place(from.0, from.1)));
        let key = place.and_then(|(zoom, at)| Some((zoom, self.live.key_at(at)?)));
        let does = match (key, place) {
            (Some((zoom, (key, velocity))), _) => {
                self.play_key(key, velocity);
                Does::Key(key, zoom)
            }
            // The screen knows one pointer.
            _ if self.fingers.hold_a_control() => Does::Idle,
            (None, Some((zoom, at))) if self.live.takes_hold_at(at) => {
                self.press_at(at, now);
                Does::Hold(zoom, None)
            }
            _ => Does::Tap,
        };
        self.fingers.down.push(Finger { id, from, does });
    }

    pub fn move_finger(&mut self, id: i32, at: Pixel) {
        let slip = SLIP * self.density;
        let Some(place) = self.fingers.down.iter().position(|own| own.id == id) else {
            return;
        };
        let Finger { from, does, .. } = self.fingers.down[place];
        let has_slipped = distance(from, at) > slip;
        self.fingers.down[place].does = match does {
            Does::Key(before, zoom) => match self.live.key_at(zoom.place(at.0, at.1)) {
                Some((key, velocity)) if key != before => {
                    self.play_key(key, velocity);
                    // First, so that this finger does not count as still on it.
                    self.fingers.down[place].does = Does::Key(key, zoom);
                    self.let_go(before);
                    Does::Key(key, zoom)
                }
                _ => does,
            },
            Does::Hold(zoom, None) if has_slipped => {
                Does::Hold(zoom, Some((at.0 - from.0, at.1 - from.1)))
            }
            Does::Hold(zoom, Some(way)) => {
                let at = zoom.place(at.0 - way.0, at.1 - way.1);
                self.point(at);
                does
            }
            Does::Tap if has_slipped => Does::Idle,
            Does::Hold(..) | Does::Tap | Does::Idle => does,
        };
    }

    /// A finger goes up, or the browser takes it to move the page, and then it presses nothing.
    pub fn lift_finger(&mut self, id: i32, presses: bool, now: f64) {
        let Some(place) = self.fingers.down.iter().position(|own| own.id == id) else {
            return;
        };
        let Finger { from, does, .. } = self.fingers.down.remove(place);
        match does {
            Does::Key(key, _) => self.let_go(key),
            Does::Hold(..) => self.release_pointer(),
            Does::Tap if presses && !self.fingers.hold_a_control() => {
                if !self.live.press_operators(from.0, from.1) {
                    let at = self.live.place(from.0, from.1);
                    self.press_at(at, now);
                    self.release_pointer();
                }
            }
            Does::Tap | Does::Idle => {}
        }
    }

    pub fn lift_all_fingers(&mut self) {
        while let Some(finger) = self.fingers.down.last() {
            self.lift_finger(finger.id, false, 0.0);
        }
    }

    fn point(&mut self, at: Point) {
        let modifiers = Modifiers::default();
        self.live.handle(Input::Move { at, modifiers });
    }

    fn press_at(&mut self, at: Point, now: f64) {
        self.point(at);
        self.live.handle(Input::Press {
            at,
            button: Button::Left,
            modifiers: Modifiers::default(),
            time: crate::page::instant(now),
        });
    }

    /// No finger points at anything once it is up.
    fn release_pointer(&mut self) {
        let button = Button::Left;
        self.live.handle(Input::Release { button });
        self.live.handle(Input::PointerLeft);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::messages::LENGTH;

    /// A page on a phone that is held upright, with two pixels for each of the page.
    fn page() -> Page {
        let mut page = Page::new();
        page.resize(780, 1400, true, 2.0);
        page.update(0.0);
        page
    }

    fn notes(page: &Page) -> Vec<(u8, u8)> {
        let numbers = page.played.numbers().as_chunks::<LENGTH>().0;
        numbers.iter().map(|n| (n[0] as u8, n[1] as u8)).collect()
    }

    fn values(page: &mut Page) -> Vec<f32> {
        page.collect_values();
        page.values.clone()
    }

    fn tap(page: &mut Page, at: Pixel, now: f64) {
        page.put_finger(9, at, now);
        page.lift_finger(9, true, now + 50.0);
        page.update(now + 60.0);
    }

    // On the upright screen, in pixels of the canvas.
    const MIDDLE_C: Pixel = (39.0, 1370.0);
    const D: Pixel = (117.0, 1370.0);
    const E: Pixel = (195.0, 1370.0);
    const ATTACK: Pixel = (97.0, 670.0);
    const ATTACK_NUMBER: Pixel = (97.0, 748.0);
    const FILTER: Pixel = (230.0, 144.0);
    const LATER: f64 = 1000.0;

    #[test]
    fn each_finger_plays_its_own_key() {
        let mut page = page();
        page.put_finger(1, MIDDLE_C, 0.0);
        page.put_finger(2, E, 0.0);
        page.put_finger(3, D, 0.0);
        assert_eq!(notes(&page), [(0, 60), (0, 64), (0, 62)]);
        assert!(page.fingers.hold());
        page.lift_finger(2, true, LATER);
        assert_eq!(notes(&page).last(), Some(&(1, 64)));
        // One slides to the key that another one holds, which goes on until both are gone.
        page.played.clear();
        page.move_finger(3, MIDDLE_C);
        assert_eq!(notes(&page), [(0, 60), (1, 62)]);
        page.lift_finger(1, true, LATER);
        assert_eq!(notes(&page).len(), 2);
        page.lift_finger(3, true, LATER);
        assert_eq!(notes(&page).last(), Some(&(1, 60)));
        assert!(!page.fingers.hold());
    }

    #[test]
    fn a_knob_turns_while_a_key_is_held() {
        let mut page = page();
        let before = values(&mut page);
        page.put_finger(1, MIDDLE_C, 0.0);
        page.put_finger(2, ATTACK, 0.0);
        // As far as a finger slips that means to stay.
        page.move_finger(2, (ATTACK.0 + 9.0, ATTACK.1 - 9.0));
        assert_eq!(values(&mut page), before);
        for way in 1..10 {
            page.move_finger(2, (ATTACK.0, ATTACK.1 - 20.0 * f64::from(way)));
        }
        let after = values(&mut page);
        assert_eq!(before.iter().zip(&after).filter(|(a, b)| a != b).count(), 1);
        page.lift_finger(2, true, LATER);
        assert_eq!(notes(&page), [(0, 60)], "the key goes on");
    }

    #[test]
    fn a_finger_that_moves_the_page_presses_nothing() {
        let mut page = page();
        page.put_finger(1, FILTER, 0.0);
        assert!(!page.fingers.hold());
        page.lift_finger(1, false, LATER);
        page.update(LATER);
        assert!(page.areas.is_empty());
        // Nor does one that slips away.
        page.put_finger(1, FILTER, 2.0 * LATER);
        page.move_finger(1, (FILTER.0, FILTER.1 + 40.0));
        page.lift_finger(1, true, 2.0 * LATER);
        page.update(3.0 * LATER);
        assert!(page.areas.is_empty());
        tap(&mut page, FILTER, 4.0 * LATER);
        assert_eq!(page.areas, [0, 0, 780, 1400]);
    }

    #[test]
    fn two_taps_near_each_other_open_the_field_of_a_number() {
        let mut page = page();
        let before = values(&mut page);
        tap(&mut page, ATTACK_NUMBER, LATER);
        assert!(!page.is_typing());
        // Thumbs do not hit the same place twice.
        tap(
            &mut page,
            (ATTACK_NUMBER.0 + 20.0, ATTACK_NUMBER.1 - 14.0),
            LATER + 250.0,
        );
        assert!(page.is_typing());
        assert_eq!(values(&mut page), before);
        page.lose_focus();
        tap(&mut page, ATTACK_NUMBER, 3.0 * LATER);
        tap(&mut page, ATTACK_NUMBER, 5.0 * LATER);
        assert!(!page.is_typing(), "too late for one of two");
    }

    #[test]
    fn no_note_goes_on_once_the_page_has_lost_its_fingers() {
        let mut page = page();
        page.put_finger(1, MIDDLE_C, 0.0);
        page.put_finger(2, ATTACK, 0.0);
        page.lose_focus();
        assert!(!page.fingers.hold());
        assert_eq!(notes(&page), [(0, 60), (1, 60)]);
    }
}
