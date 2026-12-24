//! The keyboard on the screen and its wheels, together with the host's.

use crate::rig::*;
use asd4op_clap::params::{Params, matrix_amount, matrix_target};
use asd4op_engine::{MatrixSource, Target};
use asd4op_ui::{Input, Point, Vec2};
use clack_host::events::Match;
use clack_host::events::event_types::{MidiEvent, NoteOffEvent, NoteOnEvent};
use clack_host::prelude::*;
use std::sync::Arc;
use std::time::{Duration, Instant};

const FULL: (u16, u16) = (960, 640);
const HIDDEN: (u16, u16) = (960, 560);
/// The small keyboard in the strip.
const SIGN: Point = Point::new(823.0, 30.0);
/// Middle C, where its velocity is 0.6, and the D and E above it.
const C: Point = Point::new(610.0, 591.0);
const D: Point = Point::new(632.5, 591.0);
const E: Point = Point::new(655.0, 591.0);
const VELOCITY: f64 = 0.6;
const BEND: Point = Point::new(38.0, 591.0);
const MOD_WHEEL: Point = Point::new(122.0, 622.0);
const WHEEL_WAY: f64 = 62.0;
const LIME: u32 = 0xFFBF_FF00;

struct Rig {
    host: Host,
    params: Arc<Params>,
    screen: TestScreen,
    settings: TestSettings,
}

impl Rig {
    fn new() -> Self {
        let settings = TestSettings::new();
        settings.file().save_keyboard(true);
        let (host, params) = playing();
        let screen = TestScreen::new(&params, settings.file(), FULL);
        Self {
            host,
            params,
            screen,
            settings,
        }
    }

    /// One in which a wheel moves the pitch.
    fn with_wheel(source: MatrixSource) -> Self {
        let rig = Self::new();
        rig.params
            .set(matrix_target(source, 0), Target::Pitch.number().into());
        rig.params.set(matrix_amount(source, 0), 0.5);
        rig
    }

    fn block(&mut self, events: &EventBuffer) -> Vec<f32> {
        let (sound, sent) = self.host.block(events);
        assert_eq!(sent, [], "the host hears nothing of what is played");
        sound
    }

    fn blocks(&mut self, count: usize) -> Vec<f32> {
        let none = EventBuffer::new();
        (0..count).flat_map(|_| self.block(&none)).collect()
    }

    /// Whether a key is held: once it is up, the first sound is over within its longest release.
    fn sounds_on(&mut self) -> bool {
        self.blocks(3000);
        self.blocks(10).iter().any(|sample| *sample != 0.0)
    }

    fn is_lit(&mut self, key: Point) -> bool {
        self.screen.update();
        let (x, y) = (key.x as usize, key.y as usize + 15);
        self.screen.pixels[y * usize::from(FULL.0) + x] == LIME
    }
}

fn on(key: u16) -> EventBuffer {
    let mut events = EventBuffer::new();
    let note = Pckn::new(0u16, 0u16, key, Match::All);
    events.push(&NoteOnEvent::new(0, note, VELOCITY));
    events
}

fn off(key: u16) -> EventBuffer {
    let mut events = EventBuffer::new();
    let note = Pckn::new(0u16, 0u16, key, Match::All);
    events.push(&NoteOffEvent::new(0, note, 0.0));
    events
}

fn midi(data: [u8; 3]) -> EventBuffer {
    let mut events = EventBuffer::new();
    events.push(&MidiEvent::new(0, 0, data));
    events
}

#[test]
fn a_key_is_one_note_like_one_of_the_host() {
    let (mut screen, mut host) = (Rig::new(), Rig::new());
    screen.screen.press(C);
    let mut played = screen.blocks(100);
    screen.screen.release();
    played.extend(screen.blocks(3000));

    let mut expected = host.block(&on(60));
    expected.extend(host.blocks(99));
    expected.extend(host.block(&off(60)));
    expected.extend(host.blocks(2999));
    assert!(expected.iter().any(|sample| *sample != 0.0));
    assert!(played == expected, "sample for sample");
    assert!(!screen.sounds_on());
}

#[test]
fn a_drag_is_like_overlapping_notes() {
    let (mut screen, mut host) = (Rig::new(), Rig::new());
    screen.screen.press(C);
    let mut played = screen.blocks(20);
    screen.screen.move_to(D);
    played.extend(screen.blocks(20));

    let mut expected = host.block(&on(60));
    expected.extend(host.blocks(19));
    let mut both = on(62);
    let note = Pckn::new(0u16, 0u16, 60u16, Match::All);
    both.push(&NoteOffEvent::new(0, note, 0.0));
    expected.extend(host.block(&both));
    expected.extend(host.blocks(19));
    assert!(played == expected);
    screen.screen.release();
    assert!(!screen.sounds_on());
}

/// The host may play blocks that are longer than a click.
#[test]
fn a_click_within_one_block_is_heard_and_ends() {
    let mut rig = Rig::new();
    rig.screen.click(C);
    assert!(rig.is_lit(C) || rig.blocks(1).iter().any(|sample| *sample != 0.0));
    assert!(rig.blocks(4).iter().any(|sample| *sample != 0.0));
    assert!(!rig.sounds_on());
    // Several keys in one block: the last one that is held counts, and none is left behind.
    rig.screen.press(C);
    rig.screen.move_to(D);
    rig.screen.move_to(E);
    assert!(rig.sounds_on());
    rig.screen.release();
    assert!(!rig.sounds_on());
}

#[test]
fn closing_the_window_or_hiding_the_keyboard_lets_go() {
    let mut rig = Rig::with_wheel(MatrixSource::Bend);
    rig.screen.press(C);
    assert!(rig.sounds_on());
    rig.host.close_window();
    assert!(!rig.sounds_on());

    let mut rig = Rig::new();
    rig.screen.press(C);
    rig.blocks(1);
    // The release went to another window.
    rig.screen.press(SIGN);
    assert!(!rig.sounds_on());
}

#[test]
fn a_bent_wheel_springs_back_when_the_window_closes() {
    let (mut closed, mut untouched) = (
        Rig::with_wheel(MatrixSource::Bend),
        Rig::with_wheel(MatrixSource::Bend),
    );
    closed.screen.press(BEND);
    closed.screen.move_to(BEND - Vec2::new(0.0, WHEEL_WAY));
    closed.blocks(100);
    untouched.blocks(100);
    closed.host.close_window();
    closed.blocks(100);
    untouched.blocks(100);
    assert!(closed.block(&on(60)) == untouched.block(&on(60)));
    assert!(closed.blocks(50) == untouched.blocks(50));
}

/// The wheels of the screen and those of a controller at the same places, while a note sounds.
#[test]
fn the_wheels_sound_as_those_of_a_controller() {
    for (source, press, by, message) in [
        (MatrixSource::ModWheel, MOD_WHEEL, WHEEL_WAY, [0xB0, 1, 127]),
        (MatrixSource::Bend, BEND, WHEEL_WAY, [0xE0, 0x7F, 0x7F]),
        (MatrixSource::Bend, BEND, -WHEEL_WAY, [0xE0, 0, 0]),
    ] {
        let (mut screen, mut host) = (Rig::with_wheel(source), Rig::with_wheel(source));
        let mut still = Rig::with_wheel(source);
        for rig in [&mut screen, &mut host, &mut still] {
            rig.block(&on(60));
        }
        screen.screen.press(press);
        screen.screen.move_to(press - Vec2::new(0.0, by));
        let mut expected = host.block(&midi(message));
        expected.extend(host.blocks(50));
        let turned = screen.blocks(51);
        assert!(turned == expected, "{source:?}");
        assert!(turned != still.blocks(51), "{source:?} is heard");
        screen.screen.release();
        if source == MatrixSource::Bend {
            // It springs back.
            expected = host.block(&midi([0xE0, 0, 0x40]));
            expected.extend(host.blocks(50));
            assert!(screen.blocks(51) == expected);
        }
    }
}

#[test]
fn the_last_wheel_moved_counts() {
    let source = MatrixSource::ModWheel;
    let (mut both, mut host) = (Rig::with_wheel(source), Rig::with_wheel(source));
    both.screen.press(MOD_WHEEL);
    both.screen.move_to(MOD_WHEEL - Vec2::new(0.0, WHEEL_WAY));
    both.screen.release();
    both.blocks(100);
    both.block(&midi([0xB0, 1, 32]));
    host.blocks(100);
    host.block(&midi([0xB0, 1, 32]));
    assert!(both.block(&on(60)) == host.block(&on(60)));

    // The screen follows, and goes on from there: a quarter of the way more.
    both.screen.update();
    both.screen.press(MOD_WHEEL);
    both.screen
        .move_to(MOD_WHEEL - Vec2::new(0.0, 0.75 * WHEEL_WAY));
    both.blocks(1);
    host.block(&midi([0xB0, 1, 127]));
    assert!(both.blocks(50) == host.blocks(50));
    // The controller puts its wheels back.
    both.block(&midi([0xB0, 121, 0]));
    host.block(&midi([0xB0, 121, 0]));
    assert!(both.blocks(50) == host.blocks(50));
}

#[test]
fn a_key_held_on_both_keyboards_sounds_until_both_let_go() {
    for screen_first in [true, false] {
        let mut rig = Rig::new();
        rig.block(&on(60));
        rig.screen.press(C);
        rig.blocks(1);
        if screen_first {
            rig.screen.release();
        } else {
            rig.block(&off(60));
        }
        assert!(rig.sounds_on(), "screen first: {screen_first}");
        assert!(rig.is_lit(C));
        if screen_first {
            rig.block(&off(60));
        } else {
            rig.screen.release();
        }
        assert!(!rig.sounds_on(), "screen first: {screen_first}");
        assert!(!rig.is_lit(C));
    }
}

#[test]
fn keys_of_the_host_light_up_even_if_they_are_short() {
    let mut rig = Rig::new();
    assert!(!rig.is_lit(C));
    rig.block(&on(60));
    assert!(rig.is_lit(C) && !rig.is_lit(D));
    rig.block(&off(60));
    assert!(!rig.is_lit(C), "it may sound on, but it is up");
    // A drum's key is up before the screen looks.
    rig.block(&on(62));
    rig.block(&off(62));
    assert!(rig.is_lit(D));
    assert!(!rig.is_lit(D));
    rig.block(&on(60));
    rig.block(&midi([0xB0, 123, 0]));
    rig.is_lit(C);
    assert!(!rig.is_lit(C), "all keys are up");
}

#[test]
fn a_project_loaded_while_a_key_is_held_leaves_it_to_the_player() {
    let mut rig = Rig::new();
    let project = rig.host.save();
    rig.screen.press(C);
    rig.blocks(1);
    rig.host.load(&project);
    assert!(rig.sounds_on());
    rig.screen.update();
    rig.screen.release();
    assert!(!rig.sounds_on());
}

#[test]
fn nothing_is_played_late_after_a_pause() {
    let mut rig = Rig::new();
    rig.screen.press(C);
    rig.blocks(1);
    assert!(rig.is_lit(C));
    rig.host.pause();
    rig.screen.release();
    assert!(!rig.is_lit(C));
    rig.screen.click(D);
    rig.host.resume();
    assert!(rig.blocks(10).iter().all(|sample| *sample == 0.0));
    // A key that is still held is what wakes a host that has gone to sleep.
    rig.host.pause();
    rig.screen.press(E);
    rig.host.resume();
    assert!(rig.sounds_on());
    rig.screen.release();
    assert!(!rig.sounds_on());
}

#[test]
fn it_is_remembered_for_all_of_asd4op_but_not_in_the_project() {
    let settings = TestSettings::new();
    let (mut host, params) = playing();
    let before = host.save();
    let mut screen = TestScreen::new(&params, settings.file(), HIDDEN);
    assert_same_picture(&screen.pixels, &picture_of(&params, &untouched()));
    screen.click(SIGN);
    assert!(settings.file().load().keyboard);
    assert_eq!(host.save(), before);

    let rig = Rig::new();
    let mut other = Rig::new();
    assert!(rig.settings.file().load().keyboard);
    other.screen.click(SIGN);
    assert!(!other.settings.file().load().keyboard);
}

/// The window gets its new size a moment after the click, or never.
#[test]
fn the_screen_waits_for_room_and_makes_do_without() {
    let settings = TestSettings::new();
    let (_host, params) = playing();
    let mut screen = TestScreen::new(&params, settings.file(), HIDDEN);
    let start = Instant::now();
    let after = |ms| start + Duration::from_millis(ms);
    screen.click(SIGN);
    screen.live.pass_time(after(0));
    screen.live.pass_time(after(150));
    screen.update();
    assert_same_picture(&screen.pixels, &picture_of(&params, &untouched()));
    let at_the_top = screen.live.place(0.0, 0.0);
    assert_eq!(at_the_top, Point::ORIGIN);

    // The host does not give it: all of the screen is there, smaller and in the middle.
    screen.live.pass_time(after(200));
    assert!(screen.update());
    assert_eq!(screen.live.place(60.0, 0.0), Point::ORIGIN);
    assert_eq!(screen.live.place(900.0, 560.0), Point::new(960.0, 640.0));
    // Hidden again it is the screen of before.
    let sign = Point::new(60.0 + SIGN.x * 0.875, SIGN.y * 0.875);
    screen.click(screen.live.place(sign.x, sign.y));
    screen.live.pass_time(after(300));
    screen.live.pass_time(after(500));
    assert!(screen.update());
    assert_same_picture(&screen.pixels, &picture_of(&params, &untouched()));

    // The host gives it: shown at once, at the size of before.
    screen.click(SIGN);
    screen.live.resize(FULL.0, FULL.1);
    assert_eq!(screen.live.place(960.0, 640.0), Point::new(960.0, 640.0));
    screen.live.handle(Input::PointerLeft);
}
