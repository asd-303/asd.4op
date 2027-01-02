//! What a host reads about a plugin before it plays it.

mod support;

use clack_extensions::audio_ports::{AudioPortInfoBuffer, AudioPortType, PluginAudioPorts};
use clack_extensions::note_ports::{NoteDialects, NotePortInfoBuffer, PluginNotePorts};
use clack_extensions::params::{ParamInfoBuffer, ParamInfoFlags, PluginParams};
use clack_host::prelude::*;
use clack_plugin::entry::DefaultPluginFactory;
use plug_clap::Clap;
use support::Rig;
use support::probe::{LEVEL, OTHER, Probe};

#[test]
fn the_host_reads_its_name() {
    let descriptor = Clap::<Probe>::get_descriptor();
    assert_eq!(descriptor.id(), Some(c"test.probe"));
    assert_eq!(descriptor.name(), Some(c"Probe"));
    assert_eq!(descriptor.vendor(), Some(c"Nobody"));
    assert_eq!(descriptor.version(), Some(c"1.2.3"));
    assert_eq!(
        descriptor.description(),
        Some(c"Notes down what it is called for")
    );
    assert!(descriptor.features().eq([c"instrument"]));
}

#[test]
fn the_host_sees_the_parameters_in_the_order_of_the_table() {
    let mut rig = Rig::idle();
    let handle = rig.plugin.plugin_handle();
    let params: PluginParams = handle.get_extension().unwrap();
    assert_eq!(params.count(&handle), 2);
    for (place, id, name) in [(0, LEVEL, b"Level"), (1, OTHER, b"Other")] {
        let mut buffer = ParamInfoBuffer::new();
        let info = params.get_info(&handle, place, &mut buffer).unwrap();
        assert_eq!((info.id, info.name), (ClapId::new(id), &name[..]));
        assert_eq!((info.min_value, info.max_value), (0.0, 1.0));
        assert_eq!(info.default_value, 1.0);
        assert_eq!(info.flags, ParamInfoFlags::IS_AUTOMATABLE);
    }
    assert!(
        params
            .get_info(&handle, 2, &mut ParamInfoBuffer::new())
            .is_none()
    );
    assert_eq!(params.get_value(&handle, ClapId::new(99)), None);

    let id = ClapId::new(LEVEL);
    let mut text = [0; 32];
    let text = params.value_to_text(&handle, id, 0.5, &mut text).unwrap();
    let text = std::ffi::CString::new(&*text).unwrap();
    assert_eq!(params.text_to_value(&handle, id, &text), Some(0.5));
}

#[test]
fn it_takes_notes_and_gives_stereo() {
    let mut rig = Rig::idle();
    let handle = rig.plugin.plugin_handle();
    let audio: PluginAudioPorts = handle.get_extension().unwrap();
    assert_eq!(
        (audio.count(&handle, true), audio.count(&handle, false)),
        (0, 1)
    );
    let mut buffer = AudioPortInfoBuffer::new();
    let port = audio.get(&handle, 0, false, &mut buffer).unwrap();
    assert_eq!(port.channel_count, 2);
    assert_eq!(port.port_type, Some(AudioPortType::STEREO));
    let notes: PluginNotePorts = handle.get_extension().unwrap();
    assert_eq!(
        (notes.count(&handle, true), notes.count(&handle, false)),
        (1, 0)
    );
    let mut buffer = NotePortInfoBuffer::new();
    let port = notes.get(&handle, 0, true, &mut buffer).unwrap();
    let both = NoteDialects::CLAP | NoteDialects::MIDI;
    assert_eq!(port.supported_dialects, both);
}
