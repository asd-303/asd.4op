//! A host whose list of events has no room left loses nothing and ends nothing.

mod support;

use clack_extensions::params::PluginParams;
use clack_host::events::spaces::CoreEventSpace;
use clack_host::prelude::*;
use support::probe::{LEVEL, OTHER};
use support::{Rig, ShortList, events, note_on};

/// The edits as the host hears them, each with its sample.
fn heard(list: &ShortList) -> Vec<(u32, String)> {
    let all = list.events.iter().map(|event| {
        let time = event.header().time();
        let text = match event.as_core_event() {
            Some(CoreEventSpace::ParamGestureBegin(e)) => format!("{:?} begins", e.param_id()),
            Some(CoreEventSpace::ParamValue(e)) => format!("{:?} is {}", e.param_id(), e.value()),
            Some(CoreEventSpace::ParamGestureEnd(e)) => format!("{:?} ends", e.param_id()),
            other => panic!("{other:?}"),
        };
        (time, text)
    });
    all.collect()
}

#[test]
fn edits_wait_for_room_and_keep_their_order() {
    let mut in_one = None;
    for room in [6, 0, 1, 4] {
        let mut rig = Rig::playing(64);
        for (id, value) in [(LEVEL, 0.5), (OTHER, 0.25)] {
            rig.inside.values.begin_edit(id);
            rig.inside.values.edit(id, value);
            rig.inside.values.end_edit(id);
        }
        let mut all = Vec::new();
        for block in 0..8 {
            let mut sent = ShortList::new(if block == 7 { 6 } else { room });
            let mut out = [vec![0.0; 10], vec![0.0; 10]];
            let note = events([note_on(0)]);
            rig.process(&mut out, &note, &mut OutputEvents::from(&mut sent), None);
            assert_eq!(out[0], [0.5; 10], "it goes on playing");
            all.extend(heard(&sent));
        }
        assert_eq!(all.len(), 6, "with room for {room}");
        assert!(all.iter().all(|(time, _)| *time == 9), "the last sample");
        assert_eq!(*in_one.get_or_insert(all.clone()), all);
    }
}

#[test]
fn neither_does_a_flush_on_the_main_thread() {
    let mut rig = Rig::idle();
    rig.inside.values.begin_edit(LEVEL);
    rig.inside.values.end_edit(LEVEL);
    let params: PluginParams = rig.plugin.plugin_handle().get_extension().unwrap();
    let mut all = Vec::new();
    for room in [0, 1, 0, 1] {
        let mut sent = ShortList::new(room);
        let mut idle = rig.plugin.inactive_plugin_handle().unwrap();
        let mut output = OutputEvents::from(&mut sent);
        params.flush(&mut idle, &InputEvents::empty(), &mut output);
        all.extend(heard(&sent));
    }
    assert_eq!(all.len(), 2);
}
