//! The colour belongs to the user, not to the project.

use crate::rig::*;
use asd4op_clap::settings::SettingsFile;
use asd4op_ui::{Accent, Controls};
use clack_host::prelude::*;

const FULL: (u16, u16) = (960, 560);

#[test]
fn a_colour_is_shown_at_once_and_remembered() {
    let settings = TestSettings::new();
    let (_host, params) = playing();
    let mut screen = TestScreen::new(&params, settings.file(), FULL);
    assert_same_picture(&screen.pixels, &picture_of(&params, &untouched()));
    screen.click(LOGO);
    screen.update();
    screen.click(AMBER);
    assert!(screen.update());
    let amber = picture_of(&params, &Controls::new(Accent::Amber));
    assert_same_picture(&screen.pixels, &amber);
    assert_eq!(settings.file().load().accent, Accent::Amber);

    // Another asd.4op, opened later.
    let (_host, params) = playing();
    let screen = TestScreen::new(&params, settings.file(), FULL);
    assert_same_picture(&screen.pixels, &amber);
}

#[test]
fn a_colour_does_not_reach_the_project_or_the_host() {
    let settings = TestSettings::new();
    let (mut host, params) = playing();
    let before = host.save();
    let mut screen = TestScreen::new(&params, settings.file(), FULL);
    screen.click(LOGO);
    screen.click(AMBER);
    assert_eq!(settings.file().load().accent, Accent::Amber);
    assert_eq!(host.save(), before);
    assert!(host.block(&EventBuffer::new()).1.is_empty());
}

#[test]
fn a_colour_that_cannot_be_saved_is_shown_all_the_same() {
    let (_host, params) = playing();
    let nowhere = SettingsFile::at("/dev/null/settings.conf");
    let mut screen = TestScreen::new(&params, nowhere, FULL);
    screen.click(LOGO);
    screen.click(AMBER);
    screen.update();
    let amber = picture_of(&params, &Controls::new(Accent::Amber));
    assert_same_picture(&screen.pixels, &amber);
}
