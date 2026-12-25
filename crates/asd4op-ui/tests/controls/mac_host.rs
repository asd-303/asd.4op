//! The host in `asd4op-au/tests/host.swift` uses the screen by places written into it, and only runs on a
//! Mac, before a release. So that it does not fail there when something has moved, this does the same with
//! the same places.

use crate::user::*;
use asd4op_ui::{Accent, Point};

const HOST: &str = include_str!("../../../asd4op-au/tests/host.swift");

/// The place that the host calls so.
fn place(name: &str) -> Point {
    let line = format!("let {name} = NSPoint(x: ");
    let (_, rest) = HOST.split_once(&line).expect(name);
    let (place, _) = rest.split_once(')').unwrap();
    let (x, y) = place.split_once(", y: ").unwrap();
    Point::new(x.parse().unwrap(), y.parse().unwrap())
}

#[test]
fn the_places_the_mac_host_uses_are_where_it_thinks() {
    let mut user = User::new();
    user.click(place("mainPage"));
    user.edits.clear();
    user.drag(place("volumeKnob"), (0.0, -40.0));
    assert_eq!(changed(&user.edits), ["Gain"]);
    assert!(user.value("Gain") > -12.0);

    user.click(place("logo"));
    user.click(place("amber"));
    assert_eq!(user.view().accent, Accent::Amber);
}
