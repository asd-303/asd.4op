//! Switches on the screen of the plugin: a click reaches the host as one change, the host's own changes
//! reach the picture, and both are saved.

use crate::rig::*;
use asd4op_clap::params::{FILTER_LADDER, FILTER_SATURATION_CURVE, OP_FM, SOFT_TOP};
use asd4op_clap::settings::SettingsFile;
use asd4op_engine::params::FILTER_SATURATION;
use asd4op_engine::{FmKind, OP_B};
use asd4op_ui::Point;
use clack_host::prelude::*;

const FULL: (u16, u16) = (960, 560);
const FILTER: Point = Point::new(40.0, 522.0);

/// A switch, the clicks that lead to it, itself the last, and the values before it and with it.
struct Switch {
    id: usize,
    clicks: &'static [Point],
    values: [f64; 2],
}

/// "up" on the wave page of B, "soft top" on the global page, and "ladder" and "soft" on that of the filter.
const SWITCHES: [Switch; 4] = [
    Switch {
        id: OP_FM[OP_B],
        clicks: &[
            Point::new(76.0, 190.0),
            Point::new(424.0, 80.0),
            Point::new(862.0, 372.0),
        ],
        values: [0.0, 1.0],
    },
    Switch {
        id: SOFT_TOP,
        clicks: &[Point::new(247.0, 522.0), Point::new(400.0, 80.0)],
        values: [0.0, 1.0],
    },
    Switch {
        id: FILTER_LADDER,
        clicks: &[FILTER, Point::new(840.0, 80.0)],
        values: [0.0, 4.0],
    },
    Switch {
        id: FILTER_SATURATION_CURVE,
        clicks: &[FILTER, Point::new(705.0, 291.0)],
        values: [1.0, 0.0],
    },
];

#[test]
fn a_click_reaches_the_host_and_the_project_and_automation_the_picture() {
    for Switch { id, clicks, values } in SWITCHES {
        let (mut host, params) = playing();
        // The curve of the saturation is there while that does something.
        host.block(&automation(FILTER_SATURATION, 0.5));
        let mut screen = TestScreen::new(&params, SettingsFile::none(), FULL);
        let (switch, way) = clicks.split_last().unwrap();
        for at in way {
            screen.click(*at);
        }
        screen.update();
        assert_eq!(host.block(&EventBuffer::new()).1, []);
        let before = screen.pixels.clone();

        screen.click(*switch);
        let sent = host.block(&EventBuffer::new()).1;
        let one_change = [Sent::Begin(id), Sent::Value(id, values[1]), Sent::End(id)];
        assert_eq!(sent, one_change);
        assert!(screen.update());
        let on = screen.pixels.clone();
        assert_ne!(on, before);
        let project = host.save();

        host.block(&automation(id, values[0]));
        assert!(screen.update());
        assert_same_picture(&screen.pixels, &before);
        host.load(&project);
        assert_eq!(params.get(id), values[1]);
        assert!(screen.update());
        assert_same_picture(&screen.pixels, &on);
    }
}

/// Looking at a number that this version does not know leaves it in the project.
#[test]
fn unknown_numbers_are_kept() {
    for (Switch { id, clicks, values }, unknown) in SWITCHES.iter().zip([3.0, 1.0, 7.0, 9.0]) {
        if *id == SOFT_TOP {
            continue;
        }
        let (mut host, params) = playing();
        host.block(&automation(FILTER_SATURATION, 0.5));
        host.block(&automation(*id, unknown));
        let mut screen = TestScreen::new(&params, SettingsFile::none(), FULL);
        for at in &clicks[..clicks.len() - 1] {
            screen.click(*at);
            screen.update();
        }
        assert_eq!(params.patch().ops[OP_B].fm, FmKind::Phase);
        assert_eq!(params.patch().filter.ladder, 0);
        let project = host.save();
        host.block(&automation(*id, values[0]));
        host.load(&project);
        assert_eq!(params.get(*id), unknown);
    }
}
