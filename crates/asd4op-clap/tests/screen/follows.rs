//! The screen follows the host and the project, and draws nothing while nothing happens.

use crate::rig::*;
use asd4op_clap::params::{ALGORITHM, OP_BASE, OP_LEVEL_BY_KEY, OP_SYNC, PARAMS};
use asd4op_clap::preset_folder::PresetFolder;
use asd4op_clap::settings::SettingsFile;
use asd4op_ui::Point;
use clack_host::prelude::*;

const FULL: (u16, u16) = (960, 560);
/// A's level.
const LEVEL: usize = OP_BASE[0] + 2;

#[test]
fn automation_reaches_the_picture() {
    let (mut host, params) = playing();
    let mut screen = TestScreen::new(&params, SettingsFile::none(), FULL);
    let before = screen.pixels.clone();
    host.block(&automation(LEVEL, 0.25));
    assert!(screen.update());
    assert_ne!(screen.pixels, before);
    assert_same_picture(&screen.pixels, &picture_of(&params, &untouched()));

    host.block(&automation(ALGORITHM, 9.0));
    assert!(screen.update());
    assert_same_picture(&screen.pixels, &picture_of(&params, &untouched()));
}

/// The operator that restarts A is a value like any other: automated, saved, and there again.
#[test]
fn the_leader_of_an_operator_is_automated_saved_and_loaded() {
    let (mut host, params) = playing();
    let sync = OP_SYNC[0];
    let mut screen = TestScreen::new(&params, SettingsFile::none(), FULL);
    // The tab of A's wave.
    screen.click(Point::new(424.0, 80.0));
    screen.update();
    let without = screen.pixels.clone();
    assert_eq!(params.patch().leaders()[0], None);

    host.block(&automation(sync, 3.0));
    assert_eq!(params.patch().leaders()[0], Some(2));
    assert!(screen.update());
    assert_ne!(screen.pixels, without);
    let project = host.save();

    host.block(&automation(sync, 0.0));
    assert_eq!(params.patch().leaders()[0], None);
    assert!(screen.update());
    assert_same_picture(&screen.pixels, &without);
    host.load(&project);
    assert_eq!(params.get(sync), 3.0);
    assert_eq!(params.patch().leaders()[0], Some(2));
}

#[test]
fn a_loaded_project_reaches_the_picture() {
    let (mut host, params) = playing();
    let empty = host.save();
    for def in PARAMS {
        let far = if def.default == def.max {
            def.min
        } else {
            def.max
        };
        host.block(&automation(def.id, far));
    }
    let moved = host.save();
    host.load(&empty);

    let mut screen = TestScreen::new(&params, SettingsFile::none(), FULL);
    let at_first = screen.pixels.clone();
    host.load(&moved);
    assert!(screen.update());
    assert_ne!(screen.pixels, at_first);
    assert_same_picture(&screen.pixels, &picture_of(&params, &untouched()));
    host.load(&empty);
    assert!(screen.update());
    assert_same_picture(&screen.pixels, &at_first);
}

#[test]
fn an_idle_screen_draws_nothing() {
    let (mut host, params) = playing();
    let mut screen = TestScreen::new(&params, SettingsFile::none(), FULL);
    for _ in 0..3 {
        assert!(!screen.update());
        host.block(&EventBuffer::new());
        // The same value again, the same project again, and a pointer passing by.
        host.block(&automation(LEVEL, params.get(LEVEL)));
        assert!(!screen.update());
        let project = host.save();
        host.load(&project);
        assert!(!screen.update());
        screen.move_to(Point::new(300.0, 300.0));
        assert!(!screen.update());
    }
}

#[test]
fn a_moved_knob_draws_only_what_shows_it() {
    let (mut host, params) = playing();
    let mut screen = TestScreen::new(&params, SettingsFile::none(), FULL);
    // A's level by key, which only its knob shows.
    host.block(&automation(OP_LEVEL_BY_KEY[0], 0.5));
    let changed = screen.live.update();
    let [area] = changed[..] else {
        panic!("{changed:?}");
    };
    // A knob has 120 by 98 pixels, which may begin and end within one.
    assert!(area.width <= 122 && area.height <= 100, "{area:?}");
}

#[test]
fn a_window_of_any_size_shows_the_whole_screen_in_its_middle() {
    let (mut host, params) = playing();
    let background = 0xFF19_1816;
    for (size, picture, corner) in [
        ((1920, 1120), 1920, (0, 0)),
        ((1032, 602), 1032, (0, 0)),
        ((768, 448), 768, (0, 0)),
        ((600, 350), 600, (0, 0)),
        ((1200, 560), 960, (120u16, 0u16)),
        ((960, 701), 960, (0, 70)),
    ] {
        let mut screen = TestScreen::new(&params, SettingsFile::none(), size);
        let width = usize::from(size.0);
        assert!(screen.pixels.iter().all(|pixel| pixel >> 24 == 0xFF));
        assert_eq!(screen.pixels[0], background, "{size:?}");
        // The graph's panel begins 24 pixels from the left of the screen.
        let scale = f64::from(picture) / 960.0;
        let row = usize::from(corner.1) + (300.0 * scale) as usize;
        let margin = screen.pixels[row * width..]
            .iter()
            .take_while(|pixel| **pixel == background)
            .count();
        let expected = f64::from(corner.0) + 24.0 * scale;
        assert!((margin as f64 - expected).abs() <= 1.0, "{size:?} {margin}");

        // The pointer finds its way back.
        let x = f64::from(corner.0) + 480.0 * scale;
        let y = f64::from(corner.1) + 280.0 * scale;
        let place = screen.live.place(x, y);
        assert!(place.distance(Point::new(480.0, 280.0)) < 1e-6);

        // Drawing parts keeps to their places.
        host.block(&automation(LEVEL, 0.25));
        assert!(screen.update());
        let fresh = TestScreen::new(&params, SettingsFile::none(), size);
        assert_same_picture(&screen.pixels, &fresh.pixels);
        host.block(&automation(LEVEL, 1.0));
    }
}

#[test]
fn tiny_windows_are_harmless() {
    let (mut host, params) = playing();
    for size in [(1, 1), (100, 30), (30, 500), (239, 139)] {
        let mut screen = TestScreen::new(&params, SettingsFile::none(), size);
        host.block(&automation(LEVEL, 0.25));
        screen.update();
        host.block(&automation(LEVEL, 1.0));
    }
    let mut screen = asd4op_clap::live_screen::LiveScreen::new(
        params,
        SettingsFile::none(),
        PresetFolder::none(),
    );
    assert!(screen.update().is_empty(), "no size yet");
    screen.resize(0, 0);
    assert!(screen.update().is_empty());
}

#[test]
fn resizing_draws_everything_again() {
    let (_host, params) = playing();
    let mut screen = TestScreen::new(&params, SettingsFile::none(), FULL);
    screen.live.resize(FULL.0, FULL.1);
    assert!(screen.live.update().is_empty(), "the same size");
    screen.live.resize(1200, 700);
    assert_eq!(screen.live.update(), [screen.live.whole()]);
    assert!(screen.live.update().is_empty());
}
