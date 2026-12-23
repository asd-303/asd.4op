//! Ids are not places in the table: parameters behind a gap work like all others, for the host,
//! in projects and on the screen.

use crate::rig::*;
use asd4op_clap::params::{Kind, OP_FEEDBACK, PARAMS, ParamDef};
use asd4op_clap::settings::SettingsFile;
use clack_extensions::params::{ParamInfoBuffer, PluginParams};
use clack_host::prelude::*;

// Beyond the ids that are kept for the parts of the sound.
const FIRST: usize = 503;
const SECOND: usize = 549;
/// Between the two, so no parameter.
const GAP: usize = 504;
/// The place of a parameter in the table, which is the id of none.
const PLACE: usize = 99;

/// asd.4op's own parameters and two more, each after a gap, in the order of the ids.
fn table() -> &'static [ParamDef] {
    let more = |id, name, kind| ParamDef {
        id,
        name,
        module: "More",
        min: 0.0,
        max: 1.0,
        default: 0.25,
        kind,
        shown_as: kind,
    };
    let more = [
        more(FIRST, "First", Kind::Percent),
        more(SECOND, "Second", Kind::Level),
    ];
    let mut table: Vec<ParamDef> = PARAMS.iter().copied().chain(more).collect();
    table.sort_by_key(|def| def.id);
    table.leak()
}

fn extension(host: &mut Host) -> PluginParams {
    host.handle().get_extension().unwrap()
}

#[test]
fn the_host_lists_and_reads_them() {
    let (mut host, _) = playing_with(table());
    let params = extension(&mut host);
    let handle = host.handle();
    let count = params.count(&handle);
    let ids: Vec<u32> = (0..count)
        .map(|index| {
            let mut buffer = ParamInfoBuffer::new();
            let info = params.get_info(&handle, index, &mut buffer).unwrap();
            u32::from(info.id)
        })
        .collect();
    let expected: Vec<u32> = table().iter().map(|def| def.id as u32).collect();
    assert_eq!(ids, expected);

    let (first, second) = (ClapId::new(FIRST as u32), ClapId::new(SECOND as u32));
    assert_eq!(params.get_value(&handle, first), Some(0.25));
    let mut buffer = [0; 32];
    let shown = params.value_to_text(&handle, first, 0.5, &mut buffer);
    assert_eq!(shown.unwrap(), b"50 %");
    let shown = params.value_to_text(&handle, second, 0.1, &mut buffer);
    assert_eq!(shown.unwrap(), b"-20.0 dB");
    assert_eq!(params.text_to_value(&handle, second, c"0 dB"), Some(1.0));

    assert!(PLACE < table().len());
    // A place in the table is not taken for an id.
    for id in [PLACE, GAP, SECOND + 1] {
        let id = ClapId::new(id as u32);
        assert_eq!(params.get_value(&handle, id), None);
        assert!(params.value_to_text(&handle, id, 0.5, &mut buffer).is_err());
        assert_eq!(params.text_to_value(&handle, id, c"1"), None);
    }
}

#[test]
fn automation_and_projects_reach_them() {
    let (mut host, params) = playing_with(table());
    host.block(&automation(FIRST, 0.75));
    host.block(&automation(SECOND, 1.0));
    host.block(&automation(GAP, 0.9));
    host.block(&automation(PLACE, 0.9));
    assert_eq!((params.get(FIRST), params.get(SECOND)), (0.75, 1.0));
    let project = host.save();

    let (mut other, loaded) = playing_with(table());
    other.load(&project);
    for def in table() {
        assert_eq!(loaded.get(def.id), params.get(def.id), "{}", def.name);
    }
    assert_eq!(other.save(), project);

    // An asd.4op without them, and a project from it.
    let (mut without, _) = playing();
    without.load(&project);
    other.load(&without.save());
    assert_eq!((loaded.get(FIRST), loaded.get(SECOND)), (0.25, 0.25));
}

#[test]
fn edits_reach_the_host_under_their_ids() {
    let (mut host, params) = playing_with(table());
    for id in [SECOND, GAP, PLACE] {
        params.begin_edit(id);
        params.edit(id, 0.5);
        params.end_edit(id);
    }
    let (_, sent) = host.block(&EventBuffer::new());
    let expected = [
        Sent::Begin(SECOND),
        Sent::Value(SECOND, 0.5),
        Sent::End(SECOND),
    ];
    assert_eq!(sent, expected);
}

#[test]
fn the_screen_follows_the_right_ones() {
    let (mut host, params) = playing_with(table());
    let mut screen = TestScreen::new(&params, SettingsFile::none(), (960, 560));
    host.block(&automation(OP_FEEDBACK[0], 0.7));
    host.block(&automation(SECOND, 0.7));
    assert!(screen.update());
    assert_same_picture(&screen.pixels, &picture_of(&params, &untouched()));
    host.block(&automation(SECOND, 0.1));
    screen.update();
    assert!(!screen.update(), "nothing has changed since");
}
