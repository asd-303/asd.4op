//! Hosts such as Bitwig call the plugin from inside a call of its own. So when it calls the host about a
//! project, all of that is loaded, and nothing is held that such a call would wait for.

mod support;

use asd4op_clap::params::{GAIN, PARAMS, Params};
use asd4op_engine::{Rules, Shape, wave::starting_levels};
use clack_extensions::params::{
    HostParams, HostParamsImplMainThread, HostParamsImplShared, ParamClearFlags, ParamRescanFlags,
};
use clack_extensions::state::PluginState;
use clack_host::prelude::*;
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::Duration;

/// What the host saw in its calls, and the plugin to look at.
#[derive(Default)]
struct Seen {
    params: OnceLock<Arc<Params>>,
    projects: Mutex<Vec<Vec<u8>>>,
}

struct Shared;
struct Main(Arc<Seen>);
struct Handlers;

impl HostHandlers for Handlers {
    type Shared<'a> = Shared;
    type MainThread<'a> = Main;
    type AudioProcessor<'a> = ();

    fn declare_extensions(builder: &mut HostExtensions<Self>, _shared: &Shared) {
        builder.register::<HostParams>();
    }
}

impl SharedHandler<'_> for Shared {
    fn request_restart(&self) {}
    fn request_process(&self) {}
    fn request_callback(&self) {}
}

impl HostParamsImplShared for Shared {
    fn request_flush(&self) {}
}

impl MainThreadHandler<'_> for Main {}

impl HostParamsImplMainThread for Main {
    /// Does what the plugin does when this host saves, loads that again, and plays. clack gives no way
    /// to call the plugin itself from here, but all that it has is in these. On another thread, so that
    /// something that is held fails the test instead of stopping it.
    fn rescan(&self, _flags: ParamRescanFlags) {
        let params = Arc::clone(self.0.params.get().unwrap());
        let (done, is_done) = channel();
        thread::spawn(move || {
            let project = saved(&params);
            let rest = params.load(&project).unwrap();
            params.selection.load(rest);
            params.preset.load(rest);
            assert_eq!(params.whole_patch(), Some(params.patch()));
            done.send(project).unwrap();
        });
        let project = is_done.recv_timeout(Duration::from_secs(20));
        let project = project.expect("something is held, or the sound is not whole");
        self.0.projects.lock().unwrap().push(project);
    }

    fn clear(&self, _param_id: ClapId, _flags: ParamClearFlags) {}
}

fn saved(params: &Params) -> Vec<u8> {
    [params.save(), params.selection.save(), params.preset.save()].concat()
}

#[test]
fn a_host_that_calls_back_during_a_load_finds_all_of_the_project() {
    let other = Params::default();
    let lowest: Vec<f64> = PARAMS.iter().map(|def| def.min).collect();
    other.edit_all(&lowest, Rules::FIRST);
    other.set(GAIN, -30.0);
    (other.drawn_waves()).set_partials(2, &starting_levels(Shape::Square), &[90.0; 64]);
    let mut project = other.save();
    project.extend(b"VIEW\x02\0\0\0\x02\x02");
    project.extend(b"PRES\x04\0\0\0mine");
    let seen = Arc::new(Seen::default());
    let (mut plugin, params) =
        support::load::<Handlers>(PARAMS, |_| Shared, |_| Main(Arc::clone(&seen)));
    assert!(seen.params.set(params).is_ok());

    let handle = plugin.plugin_handle();
    let state: PluginState = handle.get_extension().unwrap();
    state.load(&handle, &mut &project[..]).unwrap();
    let in_the_call = seen.projects.lock().unwrap();
    assert_eq!(in_the_call.len(), 1);
    assert!(in_the_call[0] == project);
}
