//! The switches of upward FM and of the soft top, on the screen of the plugin: a click reaches the host
//! as one change, the host's own changes reach the picture, and both are saved.

use crate::rig::*;
use asd4op_clap::params::{OP_FM, SOFT_TOP};
use asd4op_clap::settings::SettingsFile;
use asd4op_engine::{FmKind, OP_B};
use asd4op_ui::Point;
use clack_host::prelude::*;

const FULL: (u16, u16) = (960, 560);
/// The clicks that lead to each switch, itself the last: "up" on the wave page of B, and "soft top" on the
/// global page.
const CLICKS: [(usize, &[Point]); 2] = [
    (
        OP_FM[OP_B],
        &[
            Point::new(76.0, 190.0),
            Point::new(424.0, 80.0),
            Point::new(862.0, 372.0),
        ],
    ),
    (
        SOFT_TOP,
        &[Point::new(247.0, 522.0), Point::new(400.0, 80.0)],
    ),
];

#[test]
fn a_click_reaches_the_host_and_the_project_and_automation_the_picture() {
    for (id, clicks) in CLICKS {
        let (mut host, params) = playing();
        let mut screen = TestScreen::new(&params, SettingsFile::none(), FULL);
        let (switch, way) = clicks.split_last().unwrap();
        for at in way {
            screen.click(*at);
        }
        screen.update();
        assert_eq!(host.block(&EventBuffer::new()).1, []);
        let off = screen.pixels.clone();

        screen.click(*switch);
        let sent = host.block(&EventBuffer::new()).1;
        let one_change = [Sent::Begin(id), Sent::Value(id, 1.0), Sent::End(id)];
        assert_eq!(sent, one_change);
        assert!(screen.update());
        let on = screen.pixels.clone();
        assert_ne!(on, off);
        let project = host.save();

        host.block(&automation(id, 0.0));
        assert!(screen.update());
        assert_same_picture(&screen.pixels, &off);
        host.load(&project);
        assert_eq!(params.get(id), 1.0);
        assert!(screen.update());
        assert_same_picture(&screen.pixels, &on);
    }
}

/// Looking at a kind of FM that this version does not know leaves it in the project.
#[test]
fn an_unknown_kind_of_fm_is_kept() {
    let (mut host, params) = playing();
    let id = OP_FM[OP_B];
    host.block(&automation(id, 3.0));
    let mut screen = TestScreen::new(&params, SettingsFile::none(), FULL);
    let (_, clicks) = CLICKS[0];
    for at in &clicks[..2] {
        screen.click(*at);
        screen.update();
    }
    assert_eq!(params.patch().ops[OP_B].fm, FmKind::Phase);
    let project = host.save();
    host.block(&automation(id, 0.0));
    host.load(&project);
    assert_eq!(params.get(id), 3.0);
}
