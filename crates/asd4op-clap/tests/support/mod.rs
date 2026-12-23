//! Loads the real asd.4op into a test host, and keeps the handle its screen would use.

use asd4op_clap::params::{PARAMS, ParamDef, Params};
use asd4op_clap::preset_folder::PresetFolder;
use asd4op_clap::settings::SettingsFile;
use asd4op_clap::{Synth, SynthShared};
use clack_host::prelude::{HostHandlers, HostInfo, PluginEntry, PluginInstance};
use clack_plugin::entry::DefaultPluginFactory;
use clack_plugin::entry::prelude::{
    Entry, EntryFactories, EntryLoadError, HostInfo as PluginHostInfo, PluginDescriptor,
    PluginFactoryImpl, PluginFactoryWrapper, PluginInstance as SynthInstance,
};
use std::cell::{Cell, RefCell};
use std::ffi::CStr;
use std::sync::Arc;

thread_local! {
    static TABLE: Cell<&[ParamDef]> = const { Cell::new(PARAMS) };
    static LAST_CREATED: RefCell<Option<Arc<Params>>> = const { RefCell::new(None) };
}

struct Factory(PluginDescriptor);

impl PluginFactoryImpl for Factory {
    fn plugin_count(&self) -> u32 {
        1
    }

    fn plugin_descriptor(&self, index: u32) -> Option<&PluginDescriptor> {
        (index == 0).then_some(&self.0)
    }

    fn create_plugin<'a>(
        &'a self,
        host: PluginHostInfo<'a>,
        _plugin_id: &CStr,
    ) -> Option<SynthInstance<'a>> {
        Some(SynthInstance::new::<Synth>(
            host,
            &self.0,
            |_| {
                let params = Params::of(TABLE.get());
                let shared = SynthShared::new(params, SettingsFile::none(), PresetFolder::none());
                LAST_CREATED.set(Some(Arc::clone(shared.params())));
                Ok(shared)
            },
            Synth::new_main_thread,
        ))
    }
}

struct TestEntry(PluginFactoryWrapper<Factory>);

impl Entry for TestEntry {
    fn new(_path: Option<&CStr>) -> Result<Self, EntryLoadError> {
        Ok(Self(PluginFactoryWrapper::new(Factory(
            Synth::get_descriptor(),
        ))))
    }

    fn declare_factories<'a>(&'a self, builder: &mut EntryFactories<'a>) {
        builder.register_factory(&self.0);
    }
}

/// An asd.4op with these parameters in the given host, and the parameters as its window sees them.
pub fn load<H: HostHandlers>(
    table: &'static [ParamDef],
    shared: impl for<'a> FnOnce(&'a ()) -> H::Shared<'a>,
    main_thread: impl for<'a> FnOnce(&'a H::Shared<'a>) -> H::MainThread<'a>,
) -> (PluginInstance<H>, Arc<Params>) {
    TABLE.set(table);
    let info = HostInfo::new("asd4op-test", "", "", "").unwrap();
    let entry = PluginEntry::load_from_clack::<TestEntry>(c"").unwrap();
    let id = Synth::get_descriptor();
    let plugin =
        PluginInstance::<H>::new(shared, main_thread, &entry, id.id().unwrap(), &info).unwrap();
    (plugin, LAST_CREATED.take().unwrap())
}
