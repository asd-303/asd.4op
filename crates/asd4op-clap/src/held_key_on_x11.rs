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
    InputFocus, KEY_PRESS_EVENT, KEY_RELEASE_EVENT, MOTION_NOTIFY_EVENT, Window, WindowClass,
};
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::rust_connection::RustConnection;
use x11rb::{COPY_DEPTH_FROM_PARENT, CURRENT_TIME};

/// Set in the process that has a server of its own.
const HAS_SERVER: &str = "ASD4OP_TEST_HAS_SERVER";
const NAME: &str = "held_key_on_x11::a_key_reaches_the_host_as_it_is_played";

const Z: u8 = 52;
const FIVE: u8 = 14;
const ENTER: u8 = 36;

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

#[test]
#[ignore = "needs Xvfb"]
fn a_key_reaches_the_host_as_it_is_played() {
    if std::env::var_os(HAS_SERVER).is_some() {
        return check();
    }
    let (_server, display) = Server::start();
    // A process of its own, because the window takes the server from the environment.
    let checked = Command::new(std::env::current_exe().unwrap())
        .args(["--ignored", "--exact", NAME, "--nocapture"])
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
