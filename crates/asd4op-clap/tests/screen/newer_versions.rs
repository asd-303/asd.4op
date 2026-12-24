//! The link to the downloads. No browser is started here: the tests say what runs in its place.

use crate::rig::*;
use asd4op_clap::settings::SettingsFile;
use asd4op_clap::system_opener::SystemOpener;
use asd4op_ui::{Controls, DOWNLOADS, Point};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const FULL: (u16, u16) = (960, 560);
const LINK: Point = Point::new(210.0, 84.0);

/// What was to be opened, in order.
type Opened = Arc<Mutex<Vec<String>>>;

/// Runs cargo with this argument instead, as a program that every system with the tests has.
fn running(argument: &'static str) -> (SystemOpener, Opened) {
    let opened = Opened::default();
    let list = Arc::clone(&opened);
    let opener = SystemOpener::with(move |what| {
        let what = what.to_str().unwrap().to_string();
        list.lock().unwrap().push(what);
        let mut command = Command::new(env!("CARGO"));
        command
            .arg(argument)
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        command
    });
    (opener, opened)
}

/// The screen with the colours open, and what was opened from it.
fn screen_with(opener: SystemOpener) -> TestScreen {
    let (_host, params) = playing();
    let mut screen = TestScreen::new(&params, SettingsFile::none(), FULL);
    screen.live = screen.live.opening_with(opener);
    screen.click(LOGO);
    screen.update();
    screen
}

/// Lets time pass as the window does, until the picture changes or `longest` is over.
fn changes_within(screen: &mut TestScreen, longest: Duration) -> bool {
    let start = Instant::now();
    while start.elapsed() < longest {
        screen.live.pass_time(Instant::now());
        if screen.update() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    false
}

/// The picture with the address in the link's place.
fn picture_with_address() -> Vec<u32> {
    let (_host, params) = playing();
    let mut controls: Controls = untouched();
    let press = asd4op_ui::Input::Press {
        at: LOGO,
        button: asd4op_ui::Button::Left,
        modifiers: asd4op_ui::Modifiers::default(),
        time: Instant::now(),
    };
    controls.handle(press, &|id| params.get(id));
    controls.show_downloads_address();
    picture_of(&params, &controls)
}

#[test]
fn nothing_is_opened_without_a_click() {
    let (opener, opened) = running("--version");
    let mut screen = screen_with(opener);
    for place in [OPERATOR_A, OPERATOR_B, ALGORITHM_NAME, LOGO, AMBER, LOGO] {
        screen.click(place);
        screen.move_to(LINK);
        screen.live.pass_time(Instant::now());
    }
    assert!(opened.lock().unwrap().is_empty());
}

#[test]
fn a_click_opens_the_downloads_and_nothing_else() {
    let (opener, opened) = running("--version");
    let mut screen = screen_with(opener);
    screen.click(LINK);
    assert!(!changes_within(&mut screen, Duration::from_millis(300)));
    assert_eq!(*opened.lock().unwrap(), [DOWNLOADS]);
}

#[test]
fn the_address_is_shown_when_the_browser_cannot_be_opened() {
    let (opener, opened) = running("--no-such-option");
    let mut screen = screen_with(opener);
    screen.click(LINK);
    assert!(changes_within(&mut screen, Duration::from_secs(10)));
    assert_same_picture(&screen.pixels, &picture_with_address());
    assert_eq!(opened.lock().unwrap().len(), 1);
}

#[test]
fn the_address_is_shown_when_no_program_can_be_started() {
    for opener in [
        SystemOpener::with(|_| Command::new("/nowhere/at-all")),
        SystemOpener::none(),
    ] {
        let mut screen = screen_with(opener);
        screen.click(LINK);
        assert!(screen.update());
        assert_same_picture(&screen.pixels, &picture_with_address());
    }
}
