//! asd.4op in a host that saves and loads projects.

use crate::support;
use asd4op_clap::params::PARAMS;
use clack_extensions::audio_ports::{AudioPortInfoBuffer, PluginAudioPorts};
use clack_extensions::note_ports::{NotePortInfoBuffer, PluginNotePorts};
use clack_extensions::state::PluginState;
use clack_host::prelude::*;

struct Host;

impl HostHandlers for Host {
    type Shared<'a> = ();
    type MainThread<'a> = ();
    type AudioProcessor<'a> = ();
}

pub struct Plugin(PluginInstance<Host>);

impl Plugin {
    pub fn new() -> Self {
        Self(support::load::<Host>(PARAMS, |_| (), |_| ()).0)
    }

    pub fn load(&mut self, project: &[u8]) {
        let handle = self.0.plugin_handle();
        let state: PluginState = handle.get_extension().unwrap();
        state.load(&handle, &mut &project[..]).unwrap();
    }

    pub fn save(&mut self) -> Vec<u8> {
        let handle = self.0.plugin_handle();
        let state: PluginState = handle.get_extension().unwrap();
        let mut project = Vec::new();
        state.save(&handle, &mut project).unwrap();
        project
    }

    /// What a host is told of the places where notes go in and sound comes out.
    pub fn ports(&mut self) -> Vec<String> {
        let handle = self.0.plugin_handle();
        let notes: PluginNotePorts = handle.get_extension().unwrap();
        let sound: PluginAudioPorts = handle.get_extension().unwrap();
        let mut ports = Vec::new();
        for (is_input, way) in [(true, "in"), (false, "out")] {
            for index in 0..notes.count(&handle, is_input) {
                let mut buffer = NotePortInfoBuffer::new();
                let port = notes.get(&handle, index, is_input, &mut buffer).unwrap();
                let name = String::from_utf8_lossy(port.name);
                ports.push(format!("notes {way} {} | {name}", port.id));
            }
            for index in 0..sound.count(&handle, is_input) {
                let mut buffer = AudioPortInfoBuffer::new();
                let port = sound.get(&handle, index, is_input, &mut buffer).unwrap();
                let name = String::from_utf8_lossy(port.name);
                let channels = port.channel_count;
                ports.push(format!(
                    "sound {way} {} | {name} | {channels} channels",
                    port.id
                ));
            }
        }
        ports
    }
}
