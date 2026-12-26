//! What the host's window gets while keys are pressed over asd.4op's window, from a real X server.
//! It is started for this test only, and never the user's own, because the keys would go to
//! whatever has the focus there. So Xvfb has to be installed:
//! `cargo test -p asd4op-clap --lib -- --ignored held_key_on_x11`.
//! Its place can be given in the variable `XVFB`.

use crate::live_screen::LiveScreen;
use crate::params::{OP_FEEDBACK, PARAMS, Params};
use crate::preset_folder::PresetFolder;
use crate::settings::SettingsFile;
use crate::window::ScreenWindow;
use baseview::dpi::NativeSize;
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::thread::sleep;
use std::time::Duration;
use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{
    BUTTON_PRESS_EVENT, BUTTON_RELEASE_EVENT, ConnectionExt as _, CreateWindowAux, EventMask,
    InputFocus, KEY_PRESS_EVENT, KEY_RELEASE_EVENT, KeyButMask, KeyPressEvent, MOTION_NOTIFY_EVENT,
    Window, WindowClass,
};
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::rust_connection::RustConnection;
use x11rb::{COPY_DEPTH_FROM_PARENT, CURRENT_TIME};

/// Set in the process that has a server of its own.
const HAS_SERVER: &str = "ASD4OP_TEST_HAS_SERVER";

const Z: u8 = 52;
const FIVE: u8 = 14;
const ENTER: u8 = 36;
const SHIFT: u8 = 50;
/// As many as baseview has a name for.
const KNOWN_KEYS: usize = 144;

/// Longer than a server waits before it repeats a key, which is 660 ms.
const HELD: Duration = Duration::from_millis(900);
/// Enough for an event to go to asd.4op and on to the host.
const PASSING: Duration = Duration::from_millis(100);

/// asd.4op is in the upper part of the host's window, which is higher.
const ASD4OP: (u16, u16) = (960, 560);
const HOST: (u16, u16) = (960, 700);
const OVER_NOTHING: (i16, i16) = (600, 30);
const OVER_FEEDBACK: (i16, i16) = (556, 534);
const OVER_THE_HOST: (i16, i16) = (600, 650);

struct Server(Child);

impl Server {
    fn start() -> (Self, String) {
        let program = std::env::var_os("XVFB").unwrap_or_else(|| "Xvfb".into());
        let mut server = Command::new(program)
            .args(["-displayfd", "1", "-nolisten", "tcp"])
            .args(["-screen", "0", "1280x800x24"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("Xvfb starts");
        let output = server.stdout.take().unwrap();
        let server = Self(server);
        let mut number = String::new();
        BufReader::new(output).read_line(&mut number).unwrap();
        (server, format!(":{}", number.trim()))
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Heard {
    Press,
    Release,
}
use Heard::{Press, Release};

/// A host's window with asd.4op in it, and the user's hands.
struct Desk {
    connection: RustConnection,
    root: Window,
    host: Window,
    params: Arc<Params>,
    window: Option<ScreenWindow>,
}

impl Desk {
    fn new() -> Self {
        let (connection, screen) = RustConnection::connect(None).unwrap();
        let root = connection.setup().roots[screen].root;
        let host = connection.generate_id().unwrap();
        let events = EventMask::KEY_PRESS | EventMask::KEY_RELEASE;
        connection
            .create_window(
                COPY_DEPTH_FROM_PARENT,
                host,
                root,
                0,
                0,
                HOST.0,
                HOST.1,
                0,
                WindowClass::INPUT_OUTPUT,
                0,
                &CreateWindowAux::new().event_mask(events),
            )
            .unwrap()
            .check()
            .unwrap();
        connection.map_window(host).unwrap().check().unwrap();
        let params = Arc::new(Params::of(PARAMS));
        let desk = Self {
            window: None,
            connection,
            root,
            host,
            params,
        };
        desk.connection
            .set_input_focus(InputFocus::PARENT, host, CURRENT_TIME)
            .unwrap()
            .check()
            .unwrap();
        desk.open()
    }

    fn open(self) -> Self {
        let params = Arc::clone(&self.params);
        let parent = clack_extensions::gui::Window::from_x11_handle(self.host.into());
        let size = NativeSize::new(ASD4OP.0.into(), ASD4OP.1.into());
        let screen = || LiveScreen::new(params, SettingsFile::none(), PresetFolder::none());
        let window = ScreenWindow::open(&parent, size, screen).unwrap();
        window.show().unwrap();
        sleep(Duration::from_millis(500));
        Self {
            window: Some(window),
            ..self
        }
    }

    fn act(&self, kind: u8, detail: u8, (x, y): (i16, i16)) {
        self.connection
            .xtest_fake_input(kind, detail, 0, self.root, x, y, 0)
            .unwrap()
            .check()
            .unwrap();
    }

    fn point_at(&self, at: (i16, i16)) {
        self.act(MOTION_NOTIFY_EVENT, 0, at);
        sleep(PASSING);
    }

    fn double_click(&self) {
        for kind in [BUTTON_PRESS_EVENT, BUTTON_RELEASE_EVENT].repeat(2) {
            self.act(kind, 1, (0, 0));
        }
        sleep(PASSING);
    }

    fn press(&self, key: u8) {
        self.act(KEY_PRESS_EVENT, key, (0, 0));
    }

    fn release(&self, key: u8) {
        self.act(KEY_RELEASE_EVENT, key, (0, 0));
    }

    fn hold(&self, key: u8, time: Duration) {
        self.press(key);
        sleep(time);
        self.release(key);
    }

    /// What asd.4op has sent to the host's window, and what the server itself has.
    fn heard(&self) -> (Vec<Heard>, Vec<Heard>) {
        sleep(PASSING);
        // The answer comes after all events so far.
        self.connection.get_input_focus().unwrap().reply().unwrap();
        let (mut sent, mut direct) = (Vec::new(), Vec::new());
        while let Some(event) = self.connection.poll_for_event().unwrap() {
            let heard = match event {
                Event::KeyPress(_) => Press,
                Event::KeyRelease(_) => Release,
                _ => continue,
            };
            if event.sent_event() {
                sent.push(heard);
            } else {
                direct.push(heard);
            }
        }
        (sent, direct)
    }

    /// Has the host send a key event to asd.4op's window, as Reaper does with those it gets.
    fn send(&self, down: bool, key: u8) {
        let inside = self.connection.query_tree(self.host).unwrap();
        let to = inside.reply().unwrap().children[0];
        let pointer = self.connection.query_pointer(self.root).unwrap();
        let event = KeyPressEvent {
            response_type: if down {
                KEY_PRESS_EVENT
            } else {
                KEY_RELEASE_EVENT
            },
            detail: key,
            root: self.root,
            event: to,
            state: pointer.reply().unwrap().mask,
            same_screen: true,
            ..KeyPressEvent::default()
        };
        self.connection
            .send_event(false, to, EventMask::NO_EVENT, event)
            .unwrap()
            .check()
            .unwrap();
    }

    /// The host sends all key events on that it has got from the server.
    /// Returns those that come back: whether down, which key and with what held.
    fn back_from_asd4op(&self) -> Vec<(bool, u8, KeyButMask)> {
        self.connection.get_input_focus().unwrap().reply().unwrap();
        let mut back = Vec::new();
        for wait in [PASSING, Duration::ZERO] {
            while let Some(event) = self.connection.poll_for_event().unwrap() {
                let (down, key) = match &event {
                    Event::KeyPress(key) => (true, key),
                    Event::KeyRelease(key) => (false, key),
                    _ => continue,
                };
                if event.sent_event() {
                    back.push((down, key.detail, key.state));
                } else {
                    self.send(down, key.detail);
                }
            }
            sleep(wait);
            self.connection.get_input_focus().unwrap().reply().unwrap();
        }
        back
    }

    /// A's feedback after typing with `keys` into its number.
    fn typed_feedback(&self, keys: impl FnOnce()) -> f64 {
        self.double_click();
        keys();
        self.hold(ENTER, HELD);
        sleep(PASSING);
        self.params.get(OP_FEEDBACK[0])
    }
}

fn check() {
    let mut desk = Desk::new();
    let stroke = [Press, Release];

    desk.point_at(OVER_THE_HOST);
    desk.hold(Z, HELD);
    let (sent, direct) = desk.heard();
    assert_eq!(sent, [], "asd.4op has nothing to do with it");
    assert!(direct.len() > 2, "the server repeats keys");

    desk.point_at(OVER_NOTHING);
    desk.hold(Z, HELD);
    assert_eq!(desk.heard(), (stroke.to_vec(), vec![]), "held");

    for _ in 0..5 {
        desk.hold(Z, Duration::from_millis(20));
        sleep(Duration::from_millis(5));
    }
    assert_eq!(desk.heard(), (stroke.repeat(5), vec![]), "quick presses");

    desk.press(Z);
    sleep(HELD);
    desk.point_at(OVER_THE_HOST);
    desk.release(Z);
    let (sent, direct) = desk.heard();
    assert_eq!(sent, [Press]);
    assert_eq!(direct.last(), Some(&Release), "let go elsewhere");

    desk.press(Z);
    desk.point_at(OVER_NOTHING);
    sleep(HELD);
    desk.release(Z);
    let (sent, direct) = desk.heard();
    assert_eq!(direct.last(), Some(&Press));
    assert_eq!(sent, [Release], "pressed elsewhere");

    // The user begins to type while the key is held: its repeats are text, but the note ends.
    desk.point_at(OVER_FEEDBACK);
    desk.press(Z);
    desk.double_click();
    sleep(HELD);
    desk.release(Z);
    assert_eq!(desk.heard(), (stroke.to_vec(), vec![]), "typing begins");
    desk.hold(ENTER, HELD);
    assert_eq!(desk.heard(), (vec![], vec![]), "typing ends");

    let once = desk.typed_feedback(|| desk.hold(FIVE, Duration::from_millis(20)));
    let repeated = desk.typed_feedback(|| desk.hold(FIVE, HELD));
    assert!(
        once > 0.0 && repeated > once,
        "{once}, {repeated}: repeats are text"
    );
    assert_eq!(
        desk.heard(),
        (vec![], vec![]),
        "typed text is not the host's"
    );

    desk.press(Z);
    sleep(HELD);
    desk.window = None;
    desk.release(Z);
    let (sent, direct) = desk.heard();
    assert_eq!(sent, [Press]);
    assert_eq!(direct.last(), Some(&Release), "the window has closed");
}

/// Some hosts have a focus of their own inside their window. While that is on the plugin, they send
/// the keys that they get on to its window, and take those that come back for themselves. If none
/// came back, the keys would stop as soon as the pointer leaves asd.4op's window.
fn check_keys_sent_by_the_host() {
    let desk = Desk::new();
    let none = KeyButMask::default();
    let quick = Duration::from_millis(20);

    desk.point_at(OVER_NOTHING);
    desk.hold(Z, quick);
    assert_eq!(desk.heard(), (vec![Press, Release], vec![]), "over asd.4op");
    desk.point_at(OVER_THE_HOST);
    desk.hold(Z, quick);
    let stroke = [(true, Z, none), (false, Z, none)];
    assert_eq!(desk.back_from_asd4op(), stroke, "outside");

    // Held while the pointer goes out, and in.
    desk.point_at(OVER_NOTHING);
    desk.press(Z);
    desk.point_at(OVER_THE_HOST);
    desk.release(Z);
    let halves = [(true, Z, none), (false, Z, none)];
    assert_eq!(desk.back_from_asd4op(), halves, "let go outside");
    desk.press(Z);
    assert_eq!(desk.back_from_asd4op(), halves[..1], "pressed outside");
    desk.point_at(OVER_NOTHING);
    desk.release(Z);
    assert_eq!(desk.back_from_asd4op(), halves[1..], "let go inside");

    // The host sends these itself.
    desk.press(SHIFT);
    desk.heard();
    desk.send(true, Z);
    desk.send(false, Z);
    let shift = KeyButMask::SHIFT;
    let shifted = [(true, Z, shift), (false, Z, shift)];
    assert_eq!(desk.back_from_asd4op(), shifted, "with Shift");
    desk.release(SHIFT);
    desk.heard();
    let mut back = Vec::new();
    for key in 8..=u8::MAX {
        desk.send(true, key);
        desk.send(false, key);
        sleep(Duration::from_millis(5));
    }
    while let more @ [_, ..] = &desk.back_from_asd4op()[..] {
        back.extend_from_slice(more);
    }
    assert_eq!(back.len(), 2 * KNOWN_KEYS);
    let mut last = 0;
    for stroke in back.chunks(2) {
        let key = stroke[0].1;
        assert_eq!(stroke, [(true, key, none), (false, key, none)]);
        assert!(key > last, "{key} after {last}: each is itself");
        last = key;
    }
    assert!(
        [9, 91, 94, 225]
            .iter()
            .all(|key| back.contains(&(true, *key, none)))
    );

    // Text is not the host's, whoever has sent the keys.
    desk.point_at(OVER_FEEDBACK);
    desk.double_click();
    desk.send(true, FIVE);
    desk.send(false, FIVE);
    desk.hold(ENTER, quick);
    assert_eq!(desk.back_from_asd4op(), [], "typed");
    assert!(desk.params.get(OP_FEEDBACK[0]) > 0.0);

    // A host that sends on also what comes back does not get it again and again.
    desk.point_at(OVER_THE_HOST);
    desk.send(true, Z);
    let mut rounds = 0;
    for _ in 0..500 {
        sleep(Duration::from_millis(1));
        while let Some(event) = desk.connection.poll_for_event().unwrap() {
            assert!(matches!(event, Event::KeyPress(_)));
            rounds += 1;
            desk.send(true, Z);
        }
    }
    assert!((1..10).contains(&rounds), "{rounds} rounds");
}

/// Runs the test `name` again, in a process of its own with a server of its own, because the window
/// takes the server from the environment. There it does the `check`.
fn with_a_server(name: &str, check: fn()) {
    if std::env::var_os(HAS_SERVER).is_some() {
        return check();
    }
    let (_server, display) = Server::start();
    let checked = Command::new(std::env::current_exe().unwrap())
        .args(["--ignored", "--exact", "--nocapture"])
        .arg(format!("held_key_on_x11::{name}"))
        .env(HAS_SERVER, "yes")
        .env("DISPLAY", display)
        .env_remove("WAYLAND_DISPLAY")
        .output()
        .unwrap();
    let output = String::from_utf8_lossy(&checked.stdout);
    let errors = String::from_utf8_lossy(&checked.stderr);
    // Without a test of that name it would succeed too.
    let passed = checked.status.success() && output.contains("1 passed");
    assert!(passed, "{output}{errors}");
}

#[test]
#[ignore = "needs Xvfb"]
fn a_key_reaches_the_host_as_it_is_played() {
    with_a_server("a_key_reaches_the_host_as_it_is_played", check);
}

#[test]
#[ignore = "needs Xvfb"]
fn a_key_that_the_host_sends_comes_back() {
    with_a_server(
        "a_key_that_the_host_sends_comes_back",
        check_keys_sent_by_the_host,
    );
}
