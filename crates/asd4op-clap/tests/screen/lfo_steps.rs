//! The LFO's steps, drawn on the screen of the plugin.

use crate::rig::*;
use asd4op_clap::params::{LFO_STEP_BASE, LFO_STEPS_ON, Params};
use asd4op_clap::settings::SettingsFile;
use asd4op_engine::MAX_STEPS;
use asd4op_ui::Point;
use clack_host::prelude::*;
use std::sync::Arc;

const FULL: (u16, u16) = (960, 560);
const LFO: Point = Point::new(73.0, 522.0);
const STEPS: Point = Point::new(790.0, 80.0);

/// The bars, from the left to the right and from +100 % to -100 %.
fn at(step: usize, level: f64) -> Point {
    let width = 604.0 / MAX_STEPS as f64;
    Point::new(308.0 + width * (step as f64 + 0.5), 226.0 - 110.0 * level)
}

fn levels(params: &Params) -> [f64; MAX_STEPS] {
    std::array::from_fn(|step| params.get(LFO_STEP_BASE + step))
}

fn picture(params: &Arc<Params>) -> Vec<u32> {
    let mut screen = TestScreen::new(params, SettingsFile::none(), FULL);
    screen.click(LFO);
    screen.update();
    screen.pixels
}

#[test]
fn a_drawn_pattern_reaches_the_host_and_comes_back_with_the_project() {
    let (mut host, params) = playing();
    let mut screen = TestScreen::new(&params, SettingsFile::none(), FULL);
    screen.click(LFO);
    screen.click(STEPS);
    let sent = host.block(&EventBuffer::new()).1;
    let on = [
        Sent::Begin(LFO_STEPS_ON),
        Sent::Value(LFO_STEPS_ON, 1.0),
        Sent::End(LFO_STEPS_ON),
    ];
    assert_eq!(sent, on);
    screen.update();

    let riff = [0.12, 0.19, -0.38, 0.69];
    screen.press(at(0, riff[0]));
    let mut sent = Vec::new();
    for (step, level) in riff.into_iter().enumerate() {
        screen.move_to(at(step, level));
        assert!(screen.update());
        sent.extend(host.block(&EventBuffer::new()).1);
    }
    screen.release();
    sent.extend(host.block(&EventBuffer::new()).1);
    for (step, level) in riff.into_iter().enumerate() {
        let id = LFO_STEP_BASE + step;
        let own = sent.iter().filter(
            |sent| matches!(sent, Sent::Begin(i) | Sent::Value(i, _) | Sent::End(i) if *i == id),
        );
        let level = f64::from(level as f32);
        let expected = [Sent::Begin(id), Sent::Value(id, level), Sent::End(id)];
        assert_eq!(own.copied().collect::<Vec<_>>(), expected, "step {step}");
    }

    let project = host.save();
    let (mut other, reopened) = playing();
    other.load(&project);
    assert_eq!(levels(&reopened), levels(&params));
    assert_eq!(reopened.get(LFO_STEPS_ON), 1.0);
    let (saved, loaded) = (picture(&params), picture(&reopened));
    assert!(saved == loaded, "the pictures differ");
}
