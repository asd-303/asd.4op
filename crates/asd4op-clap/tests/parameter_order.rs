//! Hosts are given the parameters in the order they were released. Logic is said to keep the automation
//! of an Audio Unit by the place in this list and not by the id, so what comes later goes to the end,
//! whatever its id.
//!
//! A test that fails here is not mended by another order: put the ids of the new parameters at the end
//! of `ADDED` in `asd4op-instrument/src/params.rs`.

mod support;

use asd4op_clap::params::{GAIN, PARAMS, ParamDef, Params};
use clack_extensions::params::{ParamInfoBuffer, PluginParams};
use clack_extensions::state::PluginState;
use clack_host::prelude::*;
use std::fs;
use std::path::Path;

struct Shared;
struct Handlers;

impl HostHandlers for Handlers {
    type Shared<'a> = Shared;
    type MainThread<'a> = ();
    type AudioProcessor<'a> = ();
}

impl SharedHandler<'_> for Shared {
    fn request_restart(&self) {}
    fn request_process(&self) {}
    fn request_callback(&self) {}
}

/// As the plugin gives them to a host.
fn order() -> Vec<u32> {
    let params = Params::default();
    let table = params.values.table().params();
    table.iter().map(|param| param.id).collect()
}

/// In the table of a release, which has them in the order of their ids.
fn released(version: &str) -> Vec<u32> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/releases");
    let table = fs::read_to_string(folder.join(version).join("table.txt")).unwrap();
    let (_, after) = table.split_once("\n[parameters]\n").unwrap();
    after
        .lines()
        .skip_while(|line| line.starts_with('#'))
        .take_while(|line| !line.is_empty())
        .map(|line| line.split(" | ").next().unwrap().parse().unwrap())
        .collect()
}

#[test]
fn the_order_of_0_2_0_is_the_beginning_of_today() {
    let first = released("0.2.0");
    assert_eq!(first.len(), 247);
    assert_eq!(order()[..first.len()], first);
}

/// The parameters of a later release are there in any order, but before those of the next.
#[test]
fn every_later_release_added_at_the_end() {
    let now = order();
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/releases");
    for entry in fs::read_dir(folder).unwrap() {
        let version = entry.unwrap().file_name().into_string().unwrap();
        // 0.2.0 has put some between those of 0.1.0. That cannot be taken back.
        if version == "0.1.0" {
            continue;
        }
        let mut had = released(&version);
        let mut first = now[..had.len()].to_vec();
        had.sort_unstable();
        first.sort_unstable();
        assert_eq!(first, had, "{version}");
    }
}

/// One that came later, with an id between the others.
#[test]
fn a_later_one_is_at_the_end_for_the_host_and_works() {
    const LATER: usize = 59;
    let gain = PARAMS[0];
    let mut table: Vec<ParamDef> = PARAMS.to_vec();
    table.retain(|def| def.id != LATER);
    table.push(ParamDef { id: LATER, ..gain });
    let place = table.len() as u32 - 1;
    let table = table.leak();
    let (mut plugin, values) = support::load::<Handlers>(table, |_| Shared, |_| ());
    let handle = plugin.plugin_handle();
    let params: PluginParams = handle.get_extension().unwrap();
    assert_eq!(params.count(&handle), place + 1);
    for (index, def) in (0..).zip(table.iter()) {
        let mut buffer = ParamInfoBuffer::new();
        let info = params.get_info(&handle, index, &mut buffer).unwrap();
        assert_eq!(u32::from(info.id), def.id as u32);
    }

    let state: PluginState = handle.get_extension().unwrap();
    values.set(LATER, -6.0);
    let mut project = Vec::new();
    state.save(&handle, &mut project).unwrap();
    values.set(LATER, -7.0);
    values.set(GAIN, -7.0);
    state.load(&handle, &mut &project[..]).unwrap();
    let value = |id: usize| params.get_value(&handle, ClapId::new(id as u32));
    assert_eq!((value(LATER), value(GAIN)), (Some(-6.0), Some(-12.0)));
    assert_eq!(values.all().last(), Some(-6.0));
}
