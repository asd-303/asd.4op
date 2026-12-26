//! Translates the window's events into what the screen's controls take.

use asd4op_ui::{Button, Input, Key, Modifiers, Point};
use baseview::{Event, MouseButton, MouseEvent, ScrollDelta, WindowEvent};
use keyboard_types::{Code, KeyboardEvent, NamedKey};
use std::time::Instant;

/// How far a touchpad scrolls for what a wheel does with one notch.
const PIXELS_OF_A_NOTCH: f64 = 10.0;

/// What has to be remembered from one event to the next.
#[derive(Default)]
pub(crate) struct WindowInput {
    /// Presses do not say where they are.
    pointer: Option<Point>,
    /// Held keys that the screen had a use for.
    kept_keys: Vec<Code>,
}

impl WindowInput {
    /// `place` turns a pixel of the window into a place on the screen.
    pub(crate) fn translate(
        &mut self,
        event: &Event,
        place: impl Fn(f64, f64) -> Point,
    ) -> Option<Input> {
        match event {
            Event::Mouse(event) => self.pointer(event, place),
            Event::Keyboard(event) if event.state.is_down() => Some(Input::Key {
                key: key(&event.key),
                modifiers: modifiers(event.modifiers),
            }),
            Event::Window(WindowEvent::Unfocused) => {
                self.kept_keys.clear();
                Some(Input::FocusLost)
            }
            Event::Window(WindowEvent::WillClose) => Some(Input::FocusLost),
            _ => None,
        }
    }

    fn pointer(&mut self, event: &MouseEvent, place: impl Fn(f64, f64) -> Point) -> Option<Input> {
        match event {
            MouseEvent::CursorMoved {
                position,
                modifiers: held,
            } => {
                let at = place(position.x, position.y);
                self.pointer = Some(at);
                // Also without a button: the screen shows what the pointer is on.
                Some(Input::Move {
                    at,
                    modifiers: modifiers(*held),
                })
            }
            MouseEvent::CursorLeft => Some(Input::PointerLeft),
            MouseEvent::ButtonPressed {
                button: pressed,
                modifiers: held,
            } => {
                let at = self.pointer?;
                Some(Input::Press {
                    at,
                    button: button(*pressed),
                    modifiers: modifiers(*held),
                    time: Instant::now(),
                })
            }
            MouseEvent::ButtonReleased {
                button: released, ..
            } => Some(Input::Release {
                button: button(*released),
            }),
            MouseEvent::WheelScrolled {
                delta,
                modifiers: held,
            } => Some(Input::Scroll {
                at: self.pointer?,
                steps: steps(*delta, held.contains(keyboard_types::Modifiers::SHIFT))?,
                modifiers: modifiers(*held),
                time: Instant::now(),
            }),
            _ => None,
        }
    }

    /// Whether a key event stays here instead of going back to the host. `used` says whether the
    /// screen had a use for it. The release of a key goes where its press went, so that no one sees
    /// half of a keystroke. `repeated` events, of a key that is held, therefore change nothing: also
    /// if a text field has opened or closed since the press.
    pub(crate) fn keeps(&mut self, event: &KeyboardEvent, used: bool, repeated: bool) -> bool {
        if repeated {
            return true;
        }
        let held = self.kept_keys.iter().position(|code| *code == event.code);
        match (event.state.is_down(), held) {
            (true, None) if used => self.kept_keys.push(event.code),
            // Where repeats are not told apart they count as presses, and the first may have closed
            // a text field.
            (true, Some(_)) => return true,
            (true, None) => {}
            (false, Some(index)) => {
                self.kept_keys.swap_remove(index);
                return true;
            }
            (false, None) => return false,
        }
        used
    }
}

/// How far the wheel turned, in notches, or `None` if it only went sideways.
fn steps(delta: ScrollDelta, shift: bool) -> Option<f64> {
    let (x, y, notch) = match delta {
        ScrollDelta::Lines { x, y } => (x, y, 1.0),
        ScrollDelta::Pixels { x, y } => (x, y, PIXELS_OF_A_NOTCH),
    };
    // A Mac turns the wheel sideways while Shift is held.
    let way = if y == 0.0 && shift { x } else { y };
    (way != 0.0).then(|| f64::from(way) / notch)
}

fn button(button: MouseButton) -> Button {
    match button {
        MouseButton::Left => Button::Left,
        _ => Button::Other,
    }
}

fn modifiers(held: keyboard_types::Modifiers) -> Modifiers {
    use keyboard_types::Modifiers as Held;
    let control = if cfg!(target_os = "macos") {
        Held::META
    } else {
        Held::CONTROL
    };
    Modifiers {
        shift: held.contains(Held::SHIFT),
        alt: held.contains(Held::ALT),
        control: held.contains(control),
    }
}

fn key(key: &keyboard_types::Key) -> Key {
    let name = match key {
        keyboard_types::Key::Character(text) => return Key::Text(text.clone()),
        keyboard_types::Key::Named(name) => name,
    };
    match name {
        NamedKey::Enter => Key::Enter,
        NamedKey::Escape => Key::Escape,
        NamedKey::Tab => Key::Tab,
        NamedKey::Backspace => Key::Backspace,
        NamedKey::Delete => Key::Delete,
        NamedKey::ArrowLeft => Key::Left,
        NamedKey::ArrowRight => Key::Right,
        _ => Key::Other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use baseview::dpi::PhysicalPosition;
    use keyboard_types::{KeyState, Modifiers as Held};

    /// A window at 150 %.
    fn place(x: f64, y: f64) -> Point {
        Point::new(x / 1.5, y / 1.5)
    }

    fn moved(x: f64, y: f64) -> Event {
        Event::Mouse(MouseEvent::CursorMoved {
            position: PhysicalPosition::new(x, y),
            modifiers: Held::SHIFT,
        })
    }

    fn pressed(button: MouseButton) -> Event {
        Event::Mouse(MouseEvent::ButtonPressed {
            button,
            modifiers: Held::ALT,
        })
    }

    fn keyboard(state: KeyState, key: keyboard_types::Key, code: Code) -> KeyboardEvent {
        KeyboardEvent {
            state,
            key,
            code,
            ..KeyboardEvent::default()
        }
    }

    #[test]
    fn a_press_is_where_the_pointer_was_last() {
        let mut input = WindowInput::default();
        let press = pressed(MouseButton::Left);
        assert_eq!(input.translate(&press, place), None, "it could be anywhere");
        let moving = input.translate(&moved(300.0, 150.0), place);
        // Nothing is held, but the screen shows what the pointer is on.
        let shift = Modifiers {
            shift: true,
            ..Modifiers::default()
        };
        let hovering = Input::Move {
            at: Point::new(200.0, 100.0),
            modifiers: shift,
        };
        assert_eq!(moving, Some(hovering));
        let at = Point::new(200.0, 100.0);
        let Some(Input::Press {
            at: there,
            button: Button::Left,
            modifiers,
            ..
        }) = input.translate(&press, place)
        else {
            panic!("no press");
        };
        assert_eq!(there, at);
        assert!(modifiers.alt && !modifiers.shift);
        let other = input.translate(&pressed(MouseButton::Right), place);
        assert!(matches!(
            other,
            Some(Input::Press {
                button: Button::Other,
                ..
            })
        ));

        // And while a button is held.
        let release = |button| {
            Event::Mouse(MouseEvent::ButtonReleased {
                button,
                modifiers: Held::empty(),
            })
        };
        input.translate(&release(MouseButton::Right), place);
        let moving = input.translate(&moved(600.0, 150.0), place);
        let expected = Input::Move {
            at: Point::new(400.0, 100.0),
            modifiers: shift,
        };
        assert_eq!(moving, Some(expected));
        let released = input.translate(&release(MouseButton::Left), place);
        let button = Button::Left;
        assert_eq!(released, Some(Input::Release { button }));
        let after = Input::Move {
            at: Point::ORIGIN,
            modifiers: shift,
        };
        assert_eq!(input.translate(&moved(0.0, 0.0), place), Some(after));
        let left = input.translate(&Event::Mouse(MouseEvent::CursorLeft), place);
        assert_eq!(left, Some(Input::PointerLeft));
        // A press after it is still where the pointer was last.
        assert!(matches!(
            input.translate(&press, place),
            Some(Input::Press {
                at: Point::ORIGIN,
                ..
            })
        ));
    }

    #[test]
    fn the_wheel_counts_in_notches_where_the_pointer_is() {
        let lines = |x, y| ScrollDelta::Lines { x, y };
        let pixels = |x, y| ScrollDelta::Pixels { x, y };
        let scrolled =
            |delta, modifiers| Event::Mouse(MouseEvent::WheelScrolled { delta, modifiers });
        let mut input = WindowInput::default();
        let up = scrolled(lines(0.0, 1.0), Held::empty());
        assert_eq!(input.translate(&up, place), None, "it could be anywhere");
        input.translate(&moved(300.0, 150.0), place);
        for (delta, held, expected) in [
            (lines(0.0, 1.0), Held::empty(), Some(1.0)),
            (lines(0.0, -0.5), Held::empty(), Some(-0.5)),
            (pixels(3.0, 5.0), Held::empty(), Some(0.5)),
            (lines(0.0, 1.0), Held::SHIFT, Some(1.0)),
            (lines(-1.0, 0.0), Held::SHIFT, Some(-1.0)),
            (lines(1.0, 0.0), Held::empty(), None),
            (pixels(0.0, 0.0), Held::SHIFT, None),
        ] {
            let steps = match input.translate(&scrolled(delta, held), place) {
                Some(Input::Scroll {
                    at,
                    steps,
                    modifiers,
                    ..
                }) => {
                    assert_eq!(at, Point::new(200.0, 100.0));
                    assert_eq!(modifiers.shift, held.contains(Held::SHIFT));
                    Some(steps)
                }
                None => None,
                other => panic!("{other:?}"),
            };
            assert_eq!(steps, expected, "{delta:?}");
        }
    }

    #[test]
    fn losing_the_focus_and_closing_are_told() {
        let mut input = WindowInput::default();
        let [focused, unfocused, closing] = [
            WindowEvent::Focused,
            WindowEvent::Unfocused,
            WindowEvent::WillClose,
        ]
        .map(Event::Window);
        assert_eq!(input.translate(&focused, place), None);
        let lost = Some(Input::FocusLost);
        assert_eq!(input.translate(&unfocused, place), lost);
        assert_eq!(input.translate(&closing, place), lost);
    }

    #[test]
    fn keys_are_translated_when_pressed_only() {
        use keyboard_types::Key::{Character, Named};
        let mut input = WindowInput::default();
        for (key, expected) in [
            (Character(" ".into()), Key::Text(" ".into())),
            (Named(NamedKey::Enter), Key::Enter),
            (Named(NamedKey::Escape), Key::Escape),
            (Named(NamedKey::ArrowLeft), Key::Left),
            (Named(NamedKey::ArrowUp), Key::Other),
        ] {
            let down = Event::Keyboard(keyboard(KeyState::Down, key.clone(), Code::KeyA));
            let up = Event::Keyboard(keyboard(KeyState::Up, key, Code::KeyA));
            let modifiers = Modifiers::default();
            assert_eq!(
                input.translate(&down, place),
                Some(Input::Key {
                    key: expected,
                    modifiers
                })
            );
            assert_eq!(input.translate(&up, place), None);
        }
    }

    #[test]
    fn a_key_is_released_where_it_was_pressed() {
        let mut input = WindowInput::default();
        let event =
            |state, code| keyboard(state, keyboard_types::Key::Named(NamedKey::Enter), code);
        // Enter closes the text field. While it is still held, the screen has no use for it.
        assert!(input.keeps(&event(KeyState::Down, Code::Enter), true, false));
        assert!(input.keeps(&event(KeyState::Down, Code::Enter), false, false));
        assert!(input.keeps(&event(KeyState::Up, Code::Enter), false, false));
        // A key the screen has no use for is the host's, both ways.
        assert!(!input.keeps(&event(KeyState::Down, Code::Space), false, false));
        assert!(!input.keeps(&event(KeyState::Up, Code::Space), false, false));
        assert!(!input.keeps(&event(KeyState::Up, Code::Enter), false, false));
    }

    #[test]
    fn repeats_do_not_change_whose_a_held_key_is() {
        let event = |state| {
            keyboard(
                state,
                keyboard_types::Key::Character("z".into()),
                Code::KeyZ,
            )
        };
        let [down, up] = [KeyState::Down, KeyState::Up].map(event);
        // A text field closes, or opens, while the key is held.
        for (typed, typed_later) in [(true, false), (false, true)] {
            let mut input = WindowInput::default();
            assert_eq!(input.keeps(&down, typed, false), typed);
            assert!(input.keeps(&up, false, true));
            assert!(input.keeps(&down, typed_later, true));
            let who = "the last release belongs to whoever has the press";
            assert_eq!(input.keeps(&up, false, false), typed, "{who}");
        }
    }
}
