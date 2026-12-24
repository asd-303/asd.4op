//! asd.4op has the keyboard only while something is typed, and then gives it back. This holds on
//! every window system, so the one here is made up.

use crate::rig::*;
use asd4op_clap::keyboard_focus::{FocusSystem, KeyboardFocus};
use asd4op_clap::params::{OP_BASE, OP_EXTRA_BASE};
use asd4op_clap::preset_folder::PresetFolder;
use asd4op_clap::settings::SettingsFile;
use asd4op_ui::{Input, Key, Modifiers, Point, Vec2};
use std::cell::Cell;
use std::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Window {
    Keyboard,
    Mixer,
    Synth,
}

/// The windows of a user who plays notes with the computer's keyboard.
struct Desktop {
    focus: Cell<Window>,
    previous: Cell<Option<Window>>,
    taken: Cell<usize>,
}

impl FocusSystem for Desktop {
    fn take(&self) {
        self.taken.set(self.taken.get() + 1);
        self.previous.set(Some(self.focus.replace(Window::Synth)));
    }

    fn give_back(&self) {
        let previous = self
            .previous
            .take()
            .expect("given back without being taken");
        assert_eq!(self.focus.replace(previous), Window::Synth);
    }

    fn is_lost(&self) -> bool {
        self.focus.get() != Window::Synth
    }
}

struct User {
    screen: TestScreen,
    keyboard: KeyboardFocus<Desktop>,
}

/// The numbers of A's level and feedback.
const LEVEL: Point = Point::new(664.0, 534.0);
const FEEDBACK: Point = Point::new(556.0, 534.0);
const EMPTY: Point = Point::new(600.0, 30.0);

impl User {
    fn new() -> (Host, Self) {
        let (host, params) = playing();
        let desktop = Desktop {
            focus: Cell::new(Window::Keyboard),
            previous: Cell::new(None),
            taken: Cell::new(0),
        };
        let user = Self {
            screen: TestScreen::new(&params, SettingsFile::none(), (960, 560)),
            keyboard: KeyboardFocus::new(desktop),
        };
        (host, user)
    }

    /// Does something on the screen, as the window does with each event.
    fn act(&mut self, act: impl FnOnce(&mut TestScreen)) {
        act(&mut self.screen);
        self.keyboard.follow(self.screen.live.is_typing());
    }

    fn click(&mut self, at: Point) {
        self.act(|screen| screen.press(at));
        self.act(TestScreen::release);
    }

    fn key(&mut self, key: Key) {
        self.act(|screen| {
            screen.key(key);
        });
    }

    /// The system says that asd.4op's window lost the focus.
    fn hear_of_lost_focus(&mut self) {
        if self.keyboard.left() {
            self.act(|screen| {
                screen.live.handle(Input::FocusLost);
            });
        }
    }

    fn focus(&self) -> Window {
        self.keyboard.system().focus.get()
    }

    fn times_taken(&self) -> usize {
        self.keyboard.system().taken.get()
    }
}

#[test]
fn clicks_drags_and_the_wheel_leave_the_keyboard_alone() {
    let (_host, mut user) = User::new();
    for y in (0..560).step_by(20) {
        for x in (0..960).step_by(20) {
            let at = Point::new(x.into(), y.into());
            user.act(|screen| screen.press(at));
            user.act(|screen| screen.move_to(at + Vec2::new(20.0, -20.0)));
            user.act(TestScreen::release);
            user.act(|screen| {
                screen.live.handle(Input::Scroll {
                    at,
                    steps: 1.0,
                    modifiers: Modifiers::default(),
                    time: Instant::now(),
                });
            });
        }
    }
    for key in [Key::Text("a".into()), Key::Enter, Key::Escape, Key::Left] {
        user.key(key);
    }
    assert_eq!(user.focus(), Window::Keyboard);
    assert_eq!(user.times_taken(), 0);
}

#[test]
fn typing_takes_the_keyboard_and_every_end_of_it_gives_it_back() {
    type End = (&'static str, fn(&mut User));
    let ends: [End; 5] = [
        ("Enter", |user| user.key(Key::Enter)),
        ("Escape", |user| user.key(Key::Escape)),
        ("a click on nothing", |user| user.click(EMPTY)),
        ("a click on a control", |user| user.click(OPERATOR_B)),
        ("closing", |user| {
            user.act(|screen| {
                screen.live.handle(Input::FocusLost);
            });
        }),
    ];
    for (name, end) in ends {
        let (_host, mut user) = User::new();
        for times in 1..=2 {
            user.click(LEVEL);
            assert_eq!(user.focus(), Window::Keyboard, "one click");
            user.act(|screen| screen.press(LEVEL));
            assert_eq!(user.focus(), Window::Synth, "the press, not its release");
            user.act(TestScreen::release);
            user.key(Key::Text("5".into()));
            user.click(LEVEL);
            assert_eq!(user.focus(), Window::Synth, "a click into the text");
            end(&mut user);
            assert_eq!(user.focus(), Window::Keyboard, "{name}");
            assert_eq!(user.times_taken(), times);
        }
    }
}

#[test]
fn typing_one_number_after_the_other_still_leads_back() {
    let (_host, mut user) = User::new();
    for number in [LEVEL, FEEDBACK] {
        user.click(number);
        user.click(number);
        assert_eq!(user.focus(), Window::Synth);
    }
    user.key(Key::Enter);
    assert_eq!(user.focus(), Window::Keyboard);
}

#[test]
fn a_user_who_goes_elsewhere_while_typing_stays_there() {
    let (_host, mut user) = User::new();
    user.click(LEVEL);
    user.click(LEVEL);
    user.keyboard.system().focus.set(Window::Mixer);
    user.hear_of_lost_focus();
    assert!(!user.screen.live.is_typing());
    for at in [EMPTY, OPERATOR_B] {
        user.click(at);
    }
    user.key(Key::Enter);
    assert_eq!(user.focus(), Window::Mixer);

    // From now on this is the window that gets it back.
    user.click(LEVEL);
    user.click(LEVEL);
    assert_eq!(user.focus(), Window::Synth);
    user.key(Key::Escape);
    assert_eq!(user.focus(), Window::Mixer);
}

#[test]
fn false_news_of_a_lost_focus_end_neither_typing_nor_a_drag() {
    let (mut host, mut user) = User::new();
    user.click(LEVEL);
    user.click(LEVEL);
    user.hear_of_lost_focus();
    assert!(user.screen.live.is_typing());
    user.key(Key::Escape);

    // During a drag asd.4op does not have the focus, so it cannot lose it either.
    user.act(|screen| screen.press(OPERATOR_B));
    user.act(|screen| screen.move_to(OPERATOR_B - Vec2::new(0.0, 40.0)));
    user.hear_of_lost_focus();
    let level = OP_BASE[1] + 2;
    let sent = host.block(&Default::default()).1;
    assert!(sent.contains(&Sent::Begin(level)) && !sent.contains(&Sent::End(level)));
}

#[test]
fn a_number_that_the_host_takes_off_the_screen_gives_the_keyboard_back() {
    let (_host, params) = playing();
    let (_, mut user) = User::new();
    user.screen = TestScreen::new(&params, SettingsFile::none(), (960, 560));
    // The number of A's coarse, the first of the lower knobs.
    let coarse = Point::new(368.0, 534.0);
    user.click(coarse);
    user.click(coarse);
    assert_eq!(user.focus(), Window::Synth);
    // The frequency becomes a fixed one, which has no coarse.
    params.edit(OP_EXTRA_BASE[0] + 1, 1.0);
    user.act(|_| ());
    assert_eq!(user.focus(), Window::Keyboard);
}

#[test]
fn the_sheet_of_presets_leaves_the_keyboard_alone_until_its_search_is_pressed() {
    const NAME: Point = Point::new(394.0, 30.0);
    const SEARCH: Point = Point::new(778.0, 83.0);
    let ends: [fn(&mut User); 4] = [
        |user| user.key(Key::Enter),
        |user| user.key(Key::Escape),
        |user| user.click(NAME),
        |user| user.click(OPERATOR_B),
    ];
    for end in ends {
        let (_host, mut user) = User::new();
        user.click(NAME);
        assert_eq!(user.focus(), Window::Keyboard, "notes can still be played");
        user.click(SEARCH);
        assert_eq!(user.focus(), Window::Synth);
        user.key(Key::Text("x".into()));
        user.key(Key::Escape);
        assert_eq!(user.focus(), Window::Synth, "only the text is gone");
        end(&mut user);
        assert_eq!(user.focus(), Window::Keyboard);
        assert_eq!(user.times_taken(), 1);
    }
}

#[test]
fn the_panel_to_save_has_the_keyboard_while_it_is_open() {
    const SAVE: Point = Point::new(532.0, 30.0);
    const DELETE: Point = Point::new(748.0, 72.0);
    // Nothing is saved, so nothing is created there.
    let folder = std::env::temp_dir().join(format!("asd4op-focus-{}", std::process::id()));
    let ends: [fn(&mut User); 2] = [|user| user.key(Key::Escape), |user| user.click(EMPTY)];
    for end in ends {
        let (_host, params) = playing();
        let (_, mut user) = User::new();
        let presets = PresetFolder::at(&folder);
        let settings = SettingsFile::none();
        user.screen = TestScreen::with_presets(&params, settings, presets, (960, 560));
        user.click(SAVE);
        user.click(DELETE);
        assert_eq!(user.focus(), Window::Synth, "or Escape would not arrive");
        end(&mut user);
        assert_eq!(user.focus(), Window::Keyboard);
        assert_eq!(user.times_taken(), 1);
    }
    assert!(!folder.exists());
}
