//! A key held over asd.4op's window on X11 is one press for the host. The events here are made up, in
//! the order in which an X server was seen to send them, so nothing here needs one.
//! `src/held_key_on_x11.rs` has the same with a real server.
#![cfg(target_os = "linux")]

use asd4op_clap::key_events::KeyEvents;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{KEY_PRESS_EVENT, KEY_RELEASE_EVENT, KeyPressEvent};

const Z: u8 = 52;
const X: u8 = 53;

fn event(down: bool, detail: u8, time: u32) -> Event {
    let key = |response_type| KeyPressEvent {
        response_type,
        detail,
        time,
        ..KeyPressEvent::default()
    };
    if down {
        Event::KeyPress(key(KEY_PRESS_EVENT))
    } else {
        Event::KeyRelease(key(KEY_RELEASE_EVENT))
    }
}

/// asd.4op's own view of the keys: it is told of one more release before every press.
#[derive(Default)]
struct Keys {
    events: KeyEvents,
    /// What goes on to the host: whether down, which key and when.
    host: Vec<(bool, u8, u32)>,
}

impl Keys {
    fn follow(&mut self, down: bool) {
        let (key, repeated) = self.events.next(down, None).expect("a key event");
        if !repeated {
            self.host.push((down, key.detail, key.time));
        }
    }

    fn press(&mut self, key: u8, time: u32) {
        self.events.add(event(false, key, time));
        self.events.add(event(true, key, time));
        self.follow(true);
    }

    fn release(&mut self, key: u8, time: u32) {
        self.events.add(event(false, key, time));
        self.follow(false);
    }

    /// Both halves come at once, and baseview tells of each.
    fn repeat(&mut self, key: u8, time: u32) {
        self.events.add(event(false, key, time));
        self.events.add(event(true, key, time));
        self.follow(false);
        self.follow(true);
    }
}

#[test]
fn a_held_key_is_one_press_and_one_release() {
    let mut keys = Keys::default();
    keys.press(Z, 0);
    for time in [660, 700, 740] {
        keys.repeat(Z, time);
    }
    keys.release(Z, 750);
    assert_eq!(keys.host, [(true, Z, 0), (false, Z, 750)]);
}

#[test]
fn quick_presses_of_a_key_are_all_told() {
    let mut keys = Keys::default();
    let mut expected = Vec::new();
    for time in [0, 31, 62] {
        keys.press(Z, time);
        keys.release(Z, time + 30);
        expected.extend([(true, Z, time), (false, Z, time + 30)]);
    }
    assert_eq!(keys.host, expected);
}

#[test]
fn a_press_already_waiting_behind_a_release_is_no_repeat() {
    let mut keys = Keys::default();
    keys.press(Z, 0);
    // asd.4op was busy, so four events wait: a release, and a press with the additional release.
    for (down, key, time) in [(false, Z, 30), (false, Z, 31), (true, Z, 31)] {
        keys.events.add(event(down, key, time));
    }
    keys.follow(false);
    keys.follow(true);
    // Another key pressed in the same moment is none either.
    for (down, key, time) in [(false, Z, 60), (true, X, 60)] {
        keys.events.add(event(down, key, time));
    }
    keys.follow(false);
    keys.follow(true);
    let expected = [
        (true, Z, 0),
        (false, Z, 30),
        (true, Z, 31),
        (false, Z, 60),
        (true, X, 60),
    ];
    assert_eq!(keys.host, expected);
}

/// While the pointer is elsewhere, the host gets the keys and asd.4op hears nothing of them.
#[test]
fn a_key_that_was_let_go_elsewhere_can_be_pressed_again() {
    let mut keys = Keys::default();
    keys.press(Z, 0);
    keys.repeat(Z, 660);
    // The pointer leaves, the key is let go, the pointer comes back.
    keys.press(Z, 2000);
    keys.release(Z, 2050);
    assert_eq!(keys.host, [(true, Z, 0), (true, Z, 2000), (false, Z, 2050)]);
}

#[test]
fn a_key_pressed_elsewhere_and_held_is_only_let_go_here() {
    let mut keys = Keys::default();
    keys.repeat(Z, 660);
    keys.repeat(Z, 700);
    keys.release(Z, 720);
    assert_eq!(keys.host, [(false, Z, 720)]);
}

#[test]
fn an_event_without_its_counterpart_is_not_told() {
    let mut events = KeyEvents::default();
    assert!(events.next(true, None).is_none(), "sent by a program");
    assert!(events.next(false, None).is_none());
}

/// The host sends a key on to asd.4op's window, and before asd.4op gets to it the user presses
/// another one over the window.
#[test]
fn a_key_that_the_host_sent_is_not_taken_for_another() {
    let mut events = KeyEvents::default();
    events.add(event(false, X, 10));
    events.add(event(true, X, 10));
    assert!(events.next(true, Some(Z)).is_none(), "from the host");
    let (key, repeated) = events.next(true, Some(X)).expect("from the server");
    assert_eq!((key.detail, repeated), (X, false));
}
