//! What the host is told when it loads a project. Nothing here needs a display.

mod support;

use asd4op_clap::params::PARAMS;
use clack_extensions::params::{
    HostParams, HostParamsImplMainThread, HostParamsImplShared, ParamClearFlags, ParamRescanFlags,
};
use clack_extensions::state::PluginState;
use clack_host::prelude::*;
use std::sync::{Arc, Mutex};

/// What the plugin asked the host to look at again.
type Rescans = Arc<Mutex<Vec<ParamRescanFlags>>>;

struct Shared(Rescans);
struct Main(Rescans);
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
    fn rescan(&self, flags: ParamRescanFlags) {
        self.0.lock().unwrap().push(flags);
    }

    fn clear(&self, _param_id: ClapId, _flags: ParamClearFlags) {}
}

/// A host that keeps the values itself, as Audio Unit hosts do, would go on showing the old ones.
#[test]
fn the_host_reads_the_values_again_after_loading() {
    let rescans = Rescans::default();
    let (mut plugin, _) = support::load::<Handlers>(
        PARAMS,
        |_| Shared(Arc::clone(&rescans)),
        |shared| Main(Arc::clone(&shared.0)),
    );
    let handle = plugin.plugin_handle();
    let state: PluginState = handle.get_extension().unwrap();
    let mut project = Vec::new();
    state.save(&handle, &mut project).unwrap();
    assert!(rescans.lock().unwrap().is_empty(), "saving changes nothing");

    state.load(&handle, &mut &project[..]).unwrap();
    assert_eq!(*rescans.lock().unwrap(), [ParamRescanFlags::VALUES]);

    rescans.lock().unwrap().clear();
    assert!(state.load(&handle, &mut &project[..8]).is_err());
    assert!(rescans.lock().unwrap().is_empty(), "nothing was loaded");
}
