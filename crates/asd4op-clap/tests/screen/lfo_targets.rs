//! The LFO's random levels and its second target, set on the screen of the plugin.

use crate::rig::*;
use asd4op_clap::params::{LFO_AMOUNT_2, LFO_RANDOM, LFO_TARGET_2};
use asd4op_clap::settings::SettingsFile;
use asd4op_engine::{Random, Target};
use asd4op_ui::{Key, Point};
use clack_host::prelude::*;

const FULL: (u16, u16) = (960, 560);
const LFO: Point = Point::new(73.0, 522.0);
const SMOOTH: Point = Point::new(758.0, 80.0);
const TARGET_2: Point = Point::new(691.0, 372.0);
/// The tile of the volume, while the sheet of targets is open.
const VOLUME: Point = Point::new(349.0, 235.0);
const AMOUNT_2_NUMBER: Point = Point::new(854.0, 412.0);

#[test]
fn what_is_set_reaches_the_host_and_comes_back_with_the_project() {
    let (mut host, params) = playing();
    let mut screen = TestScreen::new(&params, SettingsFile::none(), FULL);
    let mut sent = Vec::new();
    let mut take_sent = || sent.extend(host.block(&EventBuffer::new()).1);
    screen.click(LFO);
    screen.click(SMOOTH);
    take_sent();
    screen.click(TARGET_2);
    screen.click(VOLUME);
    take_sent();
    screen.click(AMOUNT_2_NUMBER);
    screen.click(AMOUNT_2_NUMBER);
    for letter in ["-", "4", "0"] {
        assert!(screen.key(Key::Text(letter.to_string())));
    }
    assert!(screen.key(Key::Enter));
    take_sent();
    let amount = f64::from(-0.4f32);
    let volume = f64::from(Target::Volume.number());
    let changes = [
        (LFO_RANDOM, 2.0),
        (LFO_TARGET_2, volume),
        (LFO_AMOUNT_2, amount),
    ];
    let whole = |(id, value)| [Sent::Begin(id), Sent::Value(id, value), Sent::End(id)];
    assert_eq!(sent, changes.map(whole).as_flattened());
    screen.update();

    let project = host.save();
    let (mut other, reopened) = playing();
    other.load(&project);
    let lfo = reopened.patch().lfo;
    assert_eq!(lfo, params.patch().lfo);
    assert_eq!(lfo.random, Some(Random::Smooth));
    assert_eq!(lfo.second.target, Target::Volume);
    assert_eq!(lfo.second.amount, -0.4);
    let pictures = [params, reopened].map(|params| {
        let mut screen = TestScreen::new(&params, SettingsFile::none(), FULL);
        screen.click(LFO);
        screen.update();
        screen.pixels
    });
    assert!(pictures[0] == pictures[1], "the pictures differ");
}
